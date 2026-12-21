//! A web client for std's `net`, the interpreter's `sendRequest`. It
//! knows nothing of the interpreter, so it can move to connected code
//! later. With the `net` feature it uses `ureq`, as Kotlin Temper's Rust
//! backend does; without it, as in the wasm build, every request fails.

/// What a server answered. An HTTP error status is still a response.
#[derive(Debug)]
pub struct Response {
    pub status: i32,
    pub etag: Option<String>,
    pub content_type: Option<String>,
    /// The body, if it's text (UTF-8).
    pub body: Option<String>,
}

/// Sends a request and waits for its response, or says why there was none.
#[cfg(feature = "net")]
pub fn send(
    url: &str,
    method: &str,
    body: Option<&str>,
    mime_type: Option<&str>,
    validator: Option<&str>,
) -> Result<Response, String> {
    use ureq::http;
    let mut uri: http::Uri = url.parse().map_err(|_| "invalid request URL")?;
    let mut request = http::Request::builder().uri(&uri).method(method);
    if let Some(mime_type) = mime_type {
        request = request.header(http::header::CONTENT_TYPE, mime_type);
    }
    if let Some(value) = validator {
        if value.is_empty() || !value.bytes().all(|b| (32..=126).contains(&b)) {
            return Err("invalid HTTP validator".into());
        }
        let field = match method {
            "GET" => http::header::IF_NONE_MATCH,
            "POST" => http::header::IF_MATCH,
            _ => return Err("unsupported conditional method".into()),
        };
        request = request.header(field, value);
    }
    // ureq would make a 4xx or 5xx status an error, as no backend does.
    let agent: ureq::Agent = ureq::Agent::config_builder()
        // ureq 3.1.2 reuses the original body size on a redirected
        // GET. A server waiting for those bytes can block indefinitely.
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into();
    let sent = match body {
        Some(body) => request.body(body).map(|r| agent.run(r)),
        None => request.body(()).map(|r| agent.run(r)),
    };
    let mut response = sent
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    for hop in 0..=10 {
        let status = response.status();
        if !status.is_redirection() || status == http::StatusCode::NOT_MODIFIED {
            break;
        }
        if hop == 10 {
            return Err("too many redirects".into());
        }
        // Only the initial request can have a body. Do not repeat a write.
        if hop == 0 && method == "POST" && matches!(status.as_u16(), 307 | 308) {
            return Err("cannot replay POST body".into());
        }
        let location = response
            .headers()
            .get(http::header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .ok_or("invalid or missing Location")?;
        uri = redirect(&uri, location)?;
        drop(response);
        response = agent.get(uri.clone()).call().map_err(|e| e.to_string())?;
    }
    let content_type = response
        .headers()
        .get(http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(String::from);
    let mut tags = response.headers().get_all(http::header::ETAG).iter();
    let etag = tags.next().and_then(|value| {
        let tag = value.to_str().ok()?.trim_matches([' ', '\t']);
        let opaque = tag.strip_prefix("W/").unwrap_or(tag);
        let inner = opaque.strip_prefix('"')?.strip_suffix('"')?;
        (tags.next().is_none() && inner.bytes().all(|b| b == b'!' || (35..=126).contains(&b)))
            .then(|| tag.to_owned())
    });
    Ok(Response {
        etag,
        status: response.status().as_u16().into(),
        content_type,
        // read_to_string replaces invalid bytes with '?' for text MIME
        // types. Preserve the same bounded read, but only expose valid UTF-8.
        body: response
            .body_mut()
            .read_to_vec()
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok()),
    })
}

#[cfg(not(feature = "net"))]
pub fn send(
    _url: &str,
    _method: &str,
    _body: Option<&str>,
    _mime_type: Option<&str>,
    _validator: Option<&str>,
) -> Result<Response, String> {
    Err("web client not supported here".into())
}

/// Resolve an HTTP Location against the last request, retaining the query
/// only for an empty path without a new query. Fragments never go on the wire.
#[cfg(feature = "net")]
fn redirect(base: &ureq::http::Uri, location: &str) -> Result<ureq::http::Uri, String> {
    use ureq::http::Uri;
    let reference = location.split('#').next().unwrap_or_default();
    if reference.is_empty() {
        return Ok(base.clone());
    }
    let uri: Uri = if reference.starts_with("//") {
        format!("{}:{reference}", base.scheme_str().ok_or("missing scheme")?)
            .parse()
            .map_err(|_| "invalid redirect authority")?
    } else if reference
        .split(['/', '?'])
        .next()
        .is_some_and(|part| part.contains(':'))
    {
        reference.parse().map_err(|_| "invalid redirect URL")?
    } else {
        let path = if reference.starts_with('?') {
            format!("{}{reference}", base.path())
        } else if reference.starts_with('/') {
            reference.to_owned()
        } else {
            let dir = base.path().rsplit_once('/').map_or("", |(dir, _)| dir);
            format!("{dir}/{reference}")
        };
        let mut parts = base.clone().into_parts();
        parts.path_and_query = Some(path.parse().map_err(|_| "invalid redirect path")?);
        Uri::from_parts(parts).map_err(|e| e.to_string())?
    };
    if !matches!(uri.scheme_str(), Some("http" | "https")) || uri.host().is_none() {
        return Err("expected HTTP redirect".into());
    }

    // Remove literal dot segments without decoding escapes or collapsing
    // meaningful empty segments (e.g. /items//id).
    let mut segments = Vec::new();
    for part in uri.path().split('/').skip(1) {
        match part {
            "." => (),
            ".." => {
                segments.pop();
            }
            _ => segments.push(part),
        }
    }
    if uri.path().ends_with("/.") || uri.path().ends_with("/..") {
        segments.push("");
    }
    let mut path = format!("/{}", segments.join("/"));
    if let Some(query) = uri.query() {
        path.push('?');
        path.push_str(query);
    }
    let mut parts = uri.into_parts();
    parts.path_and_query = Some(path.parse().map_err(|_| "invalid redirect path")?);
    Uri::from_parts(parts).map_err(|e| e.to_string())
}

#[cfg(all(test, feature = "net"))]
#[test]
fn redirect_targets() {
    let base = "https://example.org:444/a/b?old".parse().unwrap();
    for (location, expected) in [
        (
            "../result?via=303#top",
            "https://example.org:444/result?via=303",
        ),
        ("?page=2", "https://example.org:444/a/b?page=2"),
        ("#top", "https://example.org:444/a/b?old"),
        ("../../../../ab/.", "https://example.org:444/ab/"),
        (
            "./nested//%2e%2e",
            "https://example.org:444/a/nested//%2e%2e",
        ),
        (
            "/path?next=/../x",
            "https://example.org:444/path?next=/../x",
        ),
        ("//other.example/path", "https://other.example/path"),
        ("http://other.example/p", "http://other.example/p"),
    ] {
        assert_eq!(redirect(&base, location).unwrap(), expected, "{location}");
    }
    for bad in ["file:///tmp/path", "https://", "a b", "foo:bar"] {
        assert!(redirect(&base, bad).is_err(), "{bad}");
    }
}
