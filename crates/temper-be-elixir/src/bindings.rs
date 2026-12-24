//! Optional host-facing modules. Compile separately so ordinary Temper tests
//! can exercise the portable functions without loading Plug or starting Mix.
use crate::translate::{Generator, MapUpdate, indent};
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};
use temper_tmpl::{Facts, Module, Node, TypeId};

#[path = "access.rs"]
mod access;
#[path = "adapter.rs"]
mod adapter;
#[path = "behaviours.rs"]
mod behaviours;
#[path = "iodata.rs"]
mod iodata;

type BindingTarget<'a> = (
    temper_tmpl::DeclId,
    temper_tmpl::Kids,
    temper_tmpl::NodeId,
    temper_tmpl::Signature<'a>,
);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExceptionRenderer {
    field: ExceptionField,
    status: u16,
}

#[derive(Deserialize, Copy, Clone, PartialEq)]
#[serde(rename_all = "snake_case")]
enum ExceptionField {
    Exception,
    MediaType,
}

impl ExceptionRenderer {
    fn emit(&self, target: &str, params: &[TypeId], result: TypeId) -> Result<String, String> {
        if !(100..=999).contains(&self.status) {
            return Err("expected exception renderer status in 100..999".into());
        }
        let (field, args, arity) = match self.field {
            ExceptionField::Exception => (
                "exception",
                "inspect(value.__struct__), inspect(Exception.message(value))",
                2,
            ),
            ExceptionField::MediaType => ("media_type", "to_string(value)", 1),
        };
        if result != TypeId::STRING
            || params.len() != arity
            || !params.iter().all(|ty| *ty == TypeId::STRING)
        {
            return Err(format!(
                "expected {field} renderer with {arity} String arguments returning String"
            ));
        }
        // Keep the term in the struct. Message rendering may invoke user
        // protocols or an exception callback and must only happen on demand.
        Ok(format!(
            "defexception {field}: nil, plug_status: {}\n\n@impl true\ndef message(%{{{field}: value}}), do: {target}({args})",
            self.status
        ))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadErrors {
    bad_request: String,
    timeout: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExceptionProtocol {
    module: String,
    function: String,
    status: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AdapterReply {
    function: String,
    advanced: String,
    rejected: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChunkPolicy {
    empty: String,
    send: String,
    reply: Option<ChunkReply>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChunkReply {
    function: String,
    accepted: String,
    updated: String,
    failed: String,
}

const FILE: &str = "elixir.bindings.json";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TestHelpers {
    connection: String,
    delete_cookie: String,
    init_session: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HeaderChecks {
    key: String,
    value: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SessionEntries {
    get: Option<String>,
    put: String,
    delete: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SslOptions {
    steps: Option<String>,
    missing: String,
    sessions: String,
    ciphers: String,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PlugApplication {
    #[serde(default)]
    pub replace_plug: bool,
    pub module: String,
    pub keys: String,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Binding {
    PlugApplication(PlugApplication),
    ConnectionStruct {
        #[serde(default)]
        optional_plug: bool,
        #[serde(default)]
        errors: BTreeMap<String, String>,
        module: String,
        unfetched: String,
    },
    ByteEscape {
        module: String,
        function: String,
        name: String,
    },
    Plug {
        module: String,
        function: String,
        inputs: Vec<String>,
        update: String,
    },
    Conn {
        module: String,
        name: Option<String>,
        update: Option<String>,
        function: String,
        inputs: Vec<String>,
    },
    ResponseHeader {
        module: String,
        function: String,
        name: String,
        header: String,
        default: String,
    },
    UpdateHeader {
        module: String,
        function: String,
        field: String,
    },
    PutHeader {
        checks: Option<HeaderChecks>,
        module: String,
        function: String,
        field: String,
    },
    PrependHeaders {
        module: String,
        function: String,
        field: String,
    },
    ConnMap {
        #[serde(default)]
        tasks: bool,
        module: String,
        function: String,
        field: String,
    },
    AdapterQuery {
        module: String,
        function: String,
        callback: String,
    },
    PlugParsers {
        resolve: Option<String>,
        unsupported_media: Option<String>,
        too_large: Option<String>,
        module: String,
        function: String,
        connection: String,
        form_parser: String,
        multipart: Option<String>,
        json: Option<String>,
        media: String,
        steps: String,
        methods: String,
        accepts: String,
    },
    JsonParser {
        parse_error: Option<String>,
        read_errors: Option<ReadErrors>,
        read_failure: Option<String>,
        module: String,
        function: String,
        accepts: String,
        connection: String,
    },
    PlugStatic {
        module: String,
        function: String,
        reserved: String,
        delimiter: String,
        variant: String,
        cache: String,
        match_etag: Option<String>,
        range: String,
        connection: String,
        utils: String,
        router_utils: String,
    },
    PlugBuilder {
        module: String,
        function: String,
        connection: String,
    },
    Router {
        builder: Option<String>,
        module: String,
        function: String,
        nested: String,
        utils: String,
        connection: String,
        forward: String,
        wrapper: String,
    },
    RouterUtils {
        module: String,
        function: String,
        host: String,
        split: String,
        forward: String,
        wrapper: String,
    },
    Upload {
        upload_error: Option<String>,
        module: String,
        function: String,
        transfer: String,
    },
    MultipartParser {
        #[serde(default)]
        native_upload: bool,
        parse_error: Option<String>,
        bad_encoding: Option<String>,
        upload: Option<String>,
        module: String,
        function: String,
        accepts: String,
        budget: String,
        consume: String,
        params: String,
        reader: String,
        connection: String,
        query_module: String,
        utils: String,
    },
    FormParser {
        bad_encoding: Option<String>,
        read_errors: Option<ReadErrors>,
        read_failure: Option<String>,
        module: String,
        function: String,
        connection: String,
        query_module: String,
    },
    QueryPair {
        module: String,
        function: String,
    },
    QueryEncoder {
        module: String,
        function: String,
    },
    Utf8Validator {
        module: String,
        function: String,
    },
    QueryDecoder {
        finish: Option<String>,
        groups: String,
        validator: Option<String>,
        path: String,
        module: String,
        function: String,
    },
    FetchQuery {
        length_error: Option<String>,
        module: String,
        function: String,
        query_module: String,
    },
    ServerPush {
        module: String,
        function: String,
    },
    Inform {
        module: String,
        function: String,
    },
    AccessError {
        #[serde(default)]
        connection_marker: bool,
        module: String,
        function: String,
        field: String,
    },
    // Compatibility spelling for the original aspect marker.
    Unfetched {
        module: String,
        function: String,
    },
    TestConnection {
        unfetched: Option<String>,
        module: String,
        function: String,
        split: String,
        query_module: String,
        client: String,
        helpers: Option<TestHelpers>,
    },
    TestTransport {
        module: String,
        function: String,
        read: String,
    },
    AdapterConn {
        module: String,
        function: String,
    },
    UpgradeAdapter {
        module: String,
        function: String,
        reply: Option<AdapterReply>,
    },
    CsrfProtection {
        module: String,
        function: String,
        response: String,
        host: String,
        connection: String,
    },
    CsrfState {
        module: String,
        function: String,
        session_size: String,
        session_key: String,
        token: Option<String>,
    },
    MultipartContent {
        module: String,
        function: String,
        parameter: String,
        form: String,
    },
    MultipartBuilder {
        module: String,
        function: String,
        boundary: String,
    },
    MultipartHeaders {
        module: String,
        function: String,
    },
    MultipartBody {
        module: String,
        function: String,
    },
    MultipartReader {
        module: String,
        body_module: Option<String>,
        headers_module: Option<String>,
        function: String,
        media: String,
    },
    ReadBody {
        module: String,
        function: String,
        reply: Option<AdapterReply>,
    },
    PlugForward {
        module: String,
        function: String,
    },
    PlugRun {
        module: String,
        function: String,
    },
    BeforeSend {
        module: String,
        function: String,
    },
    SendFile {
        module: String,
        function: String,
    },
    ResponseCookie {
        module: String,
        function: String,
        wire: Option<String>,
        update: Option<String>,
    },
    Debugger {
        module: String,
        function: String,
        html: String,
        markdown: String,
        clause: String,
        reference: String,
        snippet: String,
        actions: String,
        return_path: String,
        parsers: String,
        connection: String,
        protocol: String,
        wrapper: String,
        escape: String,
    },
    ErrorHandler {
        protocol: Option<ExceptionProtocol>,
        module: String,
        function: String,
        connection: String,
        wrapper: String,
    },
    Exception {
        render: Option<ExceptionRenderer>,
        module: String,
        function: String,
    },
    ExceptionWrapper {
        module: String,
        function: String,
    },
    Logger {
        module: String,
        function: String,
        connection: String,
        response: String,
    },
    Telemetry {
        module: String,
        function: String,
        connection: String,
    },
    BasicAuth {
        module: String,
        function: String,
        connection: String,
        challenge: String,
        credentials: String,
        header: String,
    },
    PlugSsl {
        excluded: Option<String>,
        configure: Option<SslOptions>,
        module: String,
        function: String,
        connection: String,
        rewrite: String,
        hsts: String,
        location: String,
    },
    RewriteOn {
        module: String,
        function: String,
        connection: String,
        header: String,
        scheme: String,
    },
    RequestId {
        module: String,
        function: String,
        connection: String,
    },
    CookieStore {
        module: String,
        function: String,
        write: String,
    },
    EtsStore {
        save: Option<String>,
        module: String,
        function: String,
        load: String,
    },
    ModuleResolver {
        module: String,
        namespace: String,
        function: String,
    },
    PlugSession {
        get: Option<String>,
        load: Option<String>,
        resolver: Option<String>,
        ets: Option<String>,
        cookie: Option<String>,
        module: String,
        function: String,
        connection: String,
    },
    ConnSession {
        resolve: Option<String>,
        entries: Option<SessionEntries>,
        module: String,
        function: String,
        action: String,
    },
    FetchCookies {
        module: String,
        function: String,
        response: String,
        values: String,
    },
    CookieEncoder {
        module: String,
        function: String,
        expiry: String,
    },
    SendResp {
        module: String,
        function: String,
        action: Option<String>,
        delivery: Option<String>,
        state_error: Option<String>,
        cookie_headers: Option<String>,
        chunk: Option<ChunkPolicy>,
        unsent: Option<String>,
        status_module: Option<String>,
        cookie_module: Option<String>,
        cookie_overflow: Option<String>,
    },
    Status {
        module: String,
        function: String,
    },
    RunBeforeSend {
        module: String,
        state_error: Option<String>,
        states: Option<String>,
        function: String,
    },
    OptionalDelegate {
        module: String,
        function: String,
        target: String,
        name: String,
        params: Vec<String>,
        #[serde(default)]
        default_options: bool,
        #[serde(default)]
        deprecated: bool,
    },
    LegacyMime {
        module: String,
        function: String,
    },
    MediaType {
        module: String,
        function: String,
    },
    BinaryList {
        module: String,
        function: String,
    },
    BinaryMap {
        module: String,
        function: String,
        name: String,
    },
    StringOrFalse {
        module: String,
        function: String,
    },
}

// Standalone decoders retain a private validator without depending on a
// diagnostic export. Both forms use exactly the same binary patterns.
fn utf8_validator(diagnostic: Option<&str>) -> String {
    let template = include_str!("validate_utf8.ex").trim_end();
    match diagnostic {
        Some(target) => template.replace(
            ":temper_diagnostic",
            &format!("{target}(to_string(context), byte)"),
        ),
        None => template
            .replace("def validate_utf8!", "defp validate_utf8!")
            .replace(
                ":temper_diagnostic",
                r#""invalid UTF-8 on #{context}, got byte #{byte}""#,
            ),
    }
}

// Only known host fields can appear as atoms in the generated source.
fn field(name: &str) -> Result<TypeId, String> {
    match name {
        "method" | "host" | "request_path" | "query_string" => Ok(TypeId::STRING),
        "port" => Ok(TypeId::INT32),
        "halted" => Ok(TypeId::BOOLEAN),
        _ => Err(format!("unsupported Plug.Conn field {name:?}")),
    }
}

fn plug_state(state: &str) -> bool {
    matches!(
        state,
        "unset" | "set" | "set_chunked" | "set_file" | "sent" | "chunked" | "file" | "upgraded"
    )
}

#[derive(Clone, Copy)]
struct Connection<'a> {
    native_types: Option<&'a behaviours::Behaviours<'a>>,
    module: &'a str,
    errors: &'a BTreeMap<String, String>,
}

impl Connection<'_> {
    fn contract(self, source: &str) -> String {
        let template = connection_template(source, self.module);
        match self
            .native_types
            .and_then(|providers| providers.owner("Plug"))
        {
            Some(owner) => template.replace("Plug.opts()", &format!("{owner}.opts()")),
            None => template,
        }
    }

    fn parser_contract(self, media: &str) -> String {
        let template = self.contract(include_str!("parsers.ex"));
        if self.native_types.is_some() {
            template.replace("Plug.Conn.Utils.params()", &format!("{media}.params()"))
        } else {
            template
        }
    }

    fn already_sent(&self) -> &str {
        self.errors
            .get("Plug.Conn.AlreadySentError")
            .map_or("Plug.Conn.AlreadySentError", String::as_str)
    }

    fn template(self, source: &str) -> String {
        if self.errors.is_empty() {
            return connection_template(source, self.module);
        }
        // Replace whole module tokens in compiler templates once. A selected
        // module can contain or even equal another host contract name.
        let mut output = String::with_capacity(source.len());
        let separator = |c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '_';
        for part in source.split_inclusive(separator) {
            let token = part.trim_end_matches(separator);
            output.push_str(self.errors.get(token).map_or(token, String::as_str));
            output.push_str(&part[token.len()..]);
        }
        connection_template(&output, self.module)
    }
}

#[test]
fn native_types_follow_unique_providers_and_explicit_media() {
    let errors = BTreeMap::new();
    let host = Connection {
        module: "Plug.Conn",
        native_types: None,
        errors: &errors,
    };
    let source = include_str!("session_store.ex");
    assert_eq!(host.contract(source), source);
    assert!(
        host.parser_contract("Demo.Media")
            .contains("Plug.Conn.Utils.params()")
    );

    let mut providers = behaviours::Behaviours::default();
    let pipeline = Binding::PlugRun {
        module: "Z.Pipeline".into(),
        function: "run".into(),
    };
    let adapter = Binding::AdapterConn {
        module: "Z.Adapter".into(),
        function: "conn".into(),
    };
    let render = |owners: &behaviours::Behaviours<'_>| {
        let native = Connection {
            module: "Demo.Conn",
            native_types: Some(owners),
            errors: &errors,
        };
        (
            native.contract(source),
            native.parser_contract("Demo.Media"),
        )
    };
    assert!(render(&providers).0.contains("Plug.opts()"));
    providers.register("Z.Pipeline", &pipeline);
    providers.register("Z.Adapter", &adapter);
    let (store, parser) = render(&providers);
    assert!(store.contains("Z.Pipeline.opts()"));
    assert!(parser.contains("Demo.Media.params(), opts :: Z.Pipeline.opts()"));
    assert_eq!(providers.owner("Plug.Conn.Adapter"), Some("Z.Adapter"));

    providers.register("Y.Pipeline", &pipeline);
    providers.register("Y.Adapter", &adapter);
    let (store, parser) = render(&providers);
    assert!(store.contains("Plug.opts()"));
    assert!(parser.contains("Demo.Media.params(), opts :: Plug.opts()"));
    assert_eq!(providers.owner("Plug.Conn.Adapter"), None);
}

#[test]
fn connection_exceptions_only_replace_selected_module_tokens_once() {
    let errors = BTreeMap::from([
        (
            "Plug.Conn.InvalidHeaderError".into(),
            "Other.Invalid".into(),
        ),
        (
            "Plug.Conn.InvalidQueryError".into(),
            "My.Plug.Conn.InvalidHeaderError".into(),
        ),
    ]);
    let profile = Connection {
        native_types: None,
        module: "My.Conn",
        errors: &errors,
    };
    assert_eq!(
        profile.template(
            "raise(Plug.Conn.InvalidHeaderError)\nPlug.Conn.InvalidQueryError -> %Plug.Conn{}"
        ),
        "raise(Other.Invalid)\nMy.Plug.Conn.InvalidHeaderError -> %My.Conn{}"
    );
    let untouched = "Plug.Conn.InvalidHeaderError.Extra Plug.Conn.InvalidHeaderError2 Plug.Conn.AlreadySentError";
    assert_eq!(profile.template(untouched), untouched);
    assert_eq!(profile.already_sent(), "Plug.Conn.AlreadySentError");
}

// Select the concrete struct only in compiler templates, before inserting
// user strings or module names. Keep Plug.Conn.* exceptions and helpers intact.
fn connection_template(template: &str, conn_type: &str) -> String {
    if conn_type == "Plug.Conn" {
        return template.to_owned();
    }
    template
        .replace("%Plug.Conn{", &format!("%{conn_type}{{"))
        .replace("Plug.Conn.t()", &format!("{conn_type}.t()"))
        .replace("Plug.Conn.adapter()", &format!("{conn_type}.adapter()"))
        .replace("Plug.Conn.method()", &format!("{conn_type}.method()"))
        .replace("Plug.Conn.headers()", &format!("{conn_type}.headers()"))
        .replace("Plug.Conn.status()", &format!("{conn_type}.status()"))
        .replace("Plug.Conn.body()", &format!("{conn_type}.body()"))
        .replace("Plug.Conn.params()", &format!("{conn_type}.params()"))
        .replace("import Plug.Conn", &format!("import {conn_type}"))
}

fn send_clauses(
    profile: Connection<'_>,
    cases: &[(Option<&str>, usize)],
) -> Result<String, String> {
    let conn_type = profile.module;
    let sent = format!("raise({})", profile.already_sent());
    let mut seen = HashSet::new();
    let mut clauses = Vec::new();
    for &(state, action) in cases {
        let pattern = match state {
            Some(name) if plug_state(name) && seen.insert(name) => format!("state: :{name}"),
            Some(_) => return Err("expected unique literal Plug states in send action".into()),
            None => String::new(),
        };
        let (bind, call) = match action {
            0 => (
                "",
                r#"raise(ArgumentError, "cannot send a response that was not set")"#,
            ),
            1 if state == Some("set") => (" = conn", "deliver_response(conn)"),
            1 => return Err("send action can only deliver a set response".into()),
            2 => ("", sent.as_str()),
            _ => unreachable!(),
        };
        clauses.push(format!(
            "def send_resp(%{conn_type}{{{pattern}}}{bind}), do: {call}"
        ));
    }
    Ok(clauses.join("\n"))
}

// The adapter arities and result tags belong to the Plug ABI. Only a
// file send has a range. Never emit a mismatched or partial dispatcher.
fn delivery_clauses(cases: &[(Option<&str>, usize)]) -> Result<String, String> {
    let Some(((None, 3), modes)) = cases.split_last() else {
        return Err("delivery must reject unrecognized states".into());
    };
    let mut seen = HashSet::new();
    let mut clauses = vec![];
    for &(state, action) in modes {
        let Some(state) = state else {
            return Err("unexpected delivery fallback".into());
        };
        if !seen.insert(state) {
            return Err("expected unique delivery states".into());
        }
        let operation = match (state, action) {
            ("set", 0) => {
                "{:sent, adapter.send_resp(payload, ready.status, headers, ready.resp_body)}"
            }
            ("set_chunked", 1) => {
                "{:chunked, adapter.send_chunked(payload, ready.status, headers)}"
            }
            ("set_file", 2) => {
                "{path, offset, length} = file_range\n          {:file, adapter.send_file(payload, ready.status, headers, path, offset, length)}"
            }
            _ => return Err("delivery state does not match its adapter operation".into()),
        };
        clauses.push(format!(":{state} ->\n          {operation}"));
    }
    if seen.len() != 3 {
        return Err("delivery must cover all three prepared states".into());
    }
    // An unmatched case raises CaseClauseError, as in the original adapter.
    Ok(clauses.join("\n\n        "))
}

// Plug checks response state before validating the remaining arguments.
fn unsent_guard(profile: Connection<'_>, name: &str, extra: usize) -> String {
    let conn_type = profile.module;
    let error = profile.already_sent();
    let ignored = ", _".repeat(extra);
    format!(
        "def {name}(%{conn_type}{{state: state}}{ignored}) when state not in @unsent, do: raise({error})\n"
    )
}

fn check_name(name: &str) -> Result<(), String> {
    if !name.starts_with(|c: char| c.is_ascii_lowercase())
        || !name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        || crate::names::RESERVED.contains(&name)
    {
        return Err(format!("invalid Elixir function name {name:?}"));
    }
    Ok(())
}

fn binding_module(name: &str, replacement: bool) -> bool {
    if !replacement {
        return name.starts_with("Temper.") && alias_name(name);
    }
    // A replacement owns the Plug application, never its dependencies.
    let mut parts = name.split('.');
    parts.next() == Some("Plug")
        && !matches!(parts.next(), Some("Crypto" | "Cowboy" | "MissingAdapter"))
        && alias_name(name)
}

#[test]
fn replacement_names_do_not_overlap_other_packages() {
    for name in ["Plug", "Plug.Conn", "Plug.Adapters.Cowboy"] {
        assert!(binding_module(name, true));
        assert!(!binding_module(name, false));
    }
    for name in [
        "Plug.Cowboy",
        "Plug.Cowboy.Conn",
        "Plug.Crypto",
        "Plug.Crypto.KeyGenerator",
        "Plug.MissingAdapter",
        "Plug.bad",
        "Plug.",
        "PlugExtra",
        "Elixir.Plug",
        "Kernel",
    ] {
        assert!(!binding_module(name, true));
    }
    assert!(!binding_module("Temper.Plug", true));
    assert!(binding_module("Temper.Plug", false));
}

pub(super) fn alias_name(name: &str) -> bool {
    name.split('.').all(|part| {
        part.starts_with(|c: char| c.is_ascii_uppercase())
            && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    })
}

pub(crate) struct HostModule {
    pub text: String,
    pub needs_plug: bool,
    pub optional_plug: bool,
    pub needs_telemetry: bool,
    pub needs_mime: bool,
    pub needs_crypto: bool,
    pub needs_plug_crypto: bool,
    pub needs_ssl: bool,
    pub debugger: bool,
    pub children: Vec<String>,
    pub application: Option<PlugApplication>,
}

// Manifests without portable checks retain the native byte tests.
fn header_test(checks: Option<&(String, String)>, arg: &str) -> String {
    if let Some((key, value)) = checks {
        let target = if arg == "key" { key } else { value };
        return format!("{target}({arg})");
    }
    let patterns = if arg == "key" {
        r#"[":", "\n", "\r", "\0"]"#
    } else {
        r#"["\n", "\r", "\0"]"#
    };
    format!(":binary.match({arg}, {patterns}) != :nomatch")
}

impl Generator<'_> {
    pub(crate) fn bindings(&self, m: &Module) -> Result<Option<HostModule>, String> {
        let Some(file) = self.p.host.files.iter().find(|file| file.path == FILE) else {
            return Ok(None);
        };
        let bindings: Vec<Binding> =
            serde_json::from_str(&file.text).map_err(|e| format!("{FILE}: {e}"))?;
        let mut native = None;
        let mut optional_plug = false;
        let default_errors = BTreeMap::new();
        let mut errors = &default_errors;
        for binding in &bindings {
            if let Binding::ConnectionStruct {
                module,
                unfetched,
                optional_plug: optional,
                errors: selected,
            } = binding
            {
                if native.replace((module, unfetched)).is_some() {
                    return Err(format!("{FILE}: duplicate connection_struct"));
                }
                optional_plug = *optional;
                errors = selected;
            }
        }
        let conn_type = native.map_or("Plug.Conn", |(name, _)| name.as_str());
        // Remote types can reference modules declared later. These two
        // bindings always supply the named types and must pass validation
        // before any output is returned.
        let mut behaviours = behaviours::Behaviours::default();
        if native.is_some() {
            for binding in &bindings {
                if let Binding::PlugRun { module, .. } | Binding::AdapterConn { module, .. } =
                    binding
                {
                    behaviours.register(module, binding);
                }
            }
        }
        let profile = Connection {
            native_types: native.map(|_| &behaviours),
            module: conn_type,
            errors,
        };
        let mut application = None;
        for binding in &bindings {
            if let Binding::PlugApplication(config) = binding {
                if application.replace(config).is_some() {
                    return Err(format!("{FILE}: duplicate plug_application"));
                }
            }
        }
        let replacement = application.is_some_and(|app| app.replace_plug);
        if replacement {
            if optional_plug
                || conn_type != "Plug.Conn"
                || native.is_none()
                || !application
                    .is_some_and(|app| app.module == "Plug.Application" && app.keys == "Plug.Keys")
            {
                return Err(format!(
                    "{FILE}: replace_plug requires Plug.Application, Plug.Keys and a native Plug.Conn without optional_plug"
                ));
            }
            if behaviours.owner("Plug") != Some("Plug")
                || behaviours.owner("Plug.Conn.Adapter") != Some("Plug.Conn.Adapter")
            {
                return Err(format!(
                    "{FILE}: replace_plug requires Plug and Plug.Conn.Adapter providers"
                ));
            }
        }
        let module_name = |name: &str| binding_module(name, replacement);
        // Resolve once, before emitting shared header helpers. Prepending
        // and cookie delivery can precede put_header in the manifest.
        let mut predicates = BTreeMap::new();
        for binding in &bindings {
            if let Binding::PutHeader {
                module,
                field,
                checks: Some(checks),
                ..
            } = binding
            {
                if field != "resp_headers" {
                    return Err(format!("{FILE}: header checks require resp_headers"));
                }
                let key = self.delimiter_predicate(m, &checks.key, &[":", "\n", "\r", "\0"])?;
                let value = self.delimiter_predicate(m, &checks.value, &["\n", "\r", "\0"])?;
                predicates.insert(module, (key, value));
            }
        }
        let mut definitions = BTreeMap::new();
        let mut states = BTreeMap::<&str, String>::new();
        let mut header_checks = HashSet::new();
        // Accept host and generated markers on input. Construction is opt-in
        // because callers may pattern match the upstream struct by module.
        let markers: Vec<_> = bindings
            .iter()
            .filter_map(|binding| match binding {
                Binding::AccessError {
                    module,
                    connection_marker: true,
                    ..
                } => Some(module.as_str()),
                Binding::Unfetched { module, .. } => Some(module.as_str()),
                _ => None,
            })
            .collect();
        let marker_types = format!(
            "[{}]",
            std::iter::once("Plug.Conn.Unfetched")
                .chain(
                    markers
                        .iter()
                        .copied()
                        .filter(|name| *name != "Plug.Conn.Unfetched")
                )
                .collect::<Vec<_>>()
                .join(", ")
        );
        let mut modules = BTreeMap::<&str, Vec<String>>::new();
        for (index, binding) in bindings.iter().enumerate() {
            let (module, function) = match binding {
                Binding::ConnectionStruct { .. } | Binding::PlugApplication(_) => continue,
                Binding::ByteEscape {
                    module, function, ..
                }
                | Binding::Plug {
                    module, function, ..
                }
                | Binding::Conn {
                    module, function, ..
                }
                | Binding::Debugger {
                    module, function, ..
                }
                | Binding::ErrorHandler {
                    module, function, ..
                }
                | Binding::Exception {
                    module, function, ..
                }
                | Binding::ExceptionWrapper { module, function }
                | Binding::ResponseCookie {
                    module, function, ..
                }
                | Binding::Logger {
                    module, function, ..
                }
                | Binding::Telemetry {
                    module, function, ..
                }
                | Binding::BasicAuth {
                    module, function, ..
                }
                | Binding::PlugSsl {
                    module, function, ..
                }
                | Binding::RewriteOn {
                    module, function, ..
                }
                | Binding::RequestId {
                    module, function, ..
                }
                | Binding::ModuleResolver {
                    module, function, ..
                }
                | Binding::CookieStore {
                    module, function, ..
                }
                | Binding::EtsStore {
                    module, function, ..
                }
                | Binding::PlugSession {
                    module, function, ..
                }
                | Binding::ConnSession {
                    module, function, ..
                }
                | Binding::FetchCookies {
                    module, function, ..
                }
                | Binding::CookieEncoder {
                    module, function, ..
                }
                | Binding::SendResp {
                    module, function, ..
                }
                | Binding::ResponseHeader {
                    module, function, ..
                }
                | Binding::UpdateHeader {
                    module, function, ..
                }
                | Binding::PutHeader {
                    module, function, ..
                }
                | Binding::PrependHeaders {
                    module, function, ..
                }
                | Binding::ConnMap {
                    module, function, ..
                }
                | Binding::SendFile { module, function }
                | Binding::AdapterQuery {
                    module, function, ..
                }
                | Binding::PlugParsers {
                    module, function, ..
                }
                | Binding::JsonParser {
                    module, function, ..
                }
                | Binding::PlugStatic {
                    module, function, ..
                }
                | Binding::PlugBuilder {
                    module, function, ..
                }
                | Binding::Router {
                    module, function, ..
                }
                | Binding::RouterUtils {
                    module, function, ..
                }
                | Binding::Upload {
                    module, function, ..
                }
                | Binding::MultipartParser {
                    module, function, ..
                }
                | Binding::FormParser {
                    module, function, ..
                }
                | Binding::QueryPair { module, function }
                | Binding::QueryEncoder { module, function }
                | Binding::QueryDecoder {
                    module, function, ..
                }
                | Binding::FetchQuery {
                    module, function, ..
                }
                | Binding::ServerPush { module, function }
                | Binding::Inform { module, function }
                | Binding::AccessError {
                    module, function, ..
                }
                | Binding::Unfetched { module, function }
                | Binding::TestConnection {
                    module, function, ..
                }
                | Binding::TestTransport {
                    module, function, ..
                }
                | Binding::AdapterConn { module, function }
                | Binding::UpgradeAdapter {
                    module, function, ..
                }
                | Binding::CsrfProtection {
                    module, function, ..
                }
                | Binding::CsrfState {
                    module, function, ..
                }
                | Binding::MultipartContent {
                    module, function, ..
                }
                | Binding::MultipartBuilder {
                    module, function, ..
                }
                | Binding::MultipartHeaders { module, function }
                | Binding::MultipartBody { module, function }
                | Binding::MultipartReader {
                    module, function, ..
                }
                | Binding::ReadBody {
                    module, function, ..
                }
                | Binding::PlugForward { module, function }
                | Binding::PlugRun { module, function }
                | Binding::Status { module, function }
                | Binding::RunBeforeSend {
                    module, function, ..
                }
                | Binding::BeforeSend { module, function }
                | Binding::BinaryMap {
                    module, function, ..
                }
                | Binding::Utf8Validator { module, function }
                | Binding::OptionalDelegate {
                    module, function, ..
                }
                | Binding::LegacyMime { module, function }
                | Binding::MediaType { module, function }
                | Binding::BinaryList { module, function }
                | Binding::StringOrFalse { module, function } => (module, function),
            };
            let context = format!("{FILE} binding {} ({function})", index + 1);
            // Plug ships its scanner as an Erlang module. Only checked
            // multipart operations may emit this single atom module name.
            let multipart = replacement
                && module == ":plug_multipart"
                && matches!(
                    binding,
                    Binding::MultipartBuilder { .. }
                        | Binding::MultipartContent { .. }
                        | Binding::MultipartHeaders { .. }
                        | Binding::MultipartBody { .. }
                );
            if (!module_name(module) && !multipart)
                || module == self.root
                || module.starts_with(&format!("{}.", self.root))
            {
                return Err(format!(
                    "{context}: invalid, conflicting or duplicate module {module:?}"
                ));
            }
            let (name, arity, mut body) = self
                .binding(m, function, binding, &marker_types, application, profile)
                .map_err(|e| format!("{context}: {e}"))?;
            // A binding can be used alone or share a module with its type provider.
            match binding {
                Binding::PlugForward { .. } => {
                    let opts = if bindings.iter().any(
                        |b| matches!(b, Binding::PlugRun { module: owner, .. } if owner == module),
                    ) {
                        "opts()".to_owned()
                    } else {
                        profile.contract("Plug.opts()")
                    };
                    body.insert_str(0, &format!("@spec forward({conn_type}.t(), [String.t()], atom(), {opts}) :: {conn_type}.t()\n"));
                }
                Binding::BinaryMap { .. } => {
                    let result = if bindings.iter().any(|b| matches!(b, Binding::MediaType { module: owner, .. } if owner == module)) {
                        "params()"
                    } else {
                        "%{optional(binary()) => binary()}"
                    };
                    body.insert_str(0, &format!("@spec {name}(binary()) :: {result}\n"));
                }
                Binding::MultipartContent { .. } | Binding::MultipartHeaders { .. } => {
                    let headers = if bindings.iter().any(|b| matches!(b, Binding::MultipartBuilder { module: owner, .. } if owner == module)) {
                        "headers()"
                    } else {
                        "[{binary(), binary()}]"
                    };
                    body = body.replace(":temper_header_type", headers);
                }
                _ => {}
            }
            let iodata;
            let merge;
            let access_definitions;
            let additional: &[(&str, usize)] = match binding {
                Binding::ByteEscape { .. } => {
                    iodata = format!("{name}_to_iodata");
                    &[(&iodata, 1), (&iodata, 4)]
                }
                Binding::ResponseHeader { .. } => {
                    if !bindings.iter().any(|b| matches!(b, Binding::PutHeader { module: target, field, .. } if target == module && field == "resp_headers")) {
                        return Err(format!("{context}: response_header requires put_header for resp_headers in {module}"));
                    }
                    &[(name.as_str(), 2)]
                }
                Binding::UpdateHeader { field, .. } => {
                    if !bindings.iter().any(|b| matches!(b, Binding::PutHeader {module: target, field: updated, ..} if target == module && updated == field)) {
                        return Err(format!("{context}: update_header requires put_header for {field} in {module}"));
                    }
                    &[]
                }
                Binding::PutHeader { field, .. } => {
                    merge = format!("merge_{field}");
                    &[(&merge, 2)]
                }
                Binding::Plug { .. } => &[("init", 1)],
                Binding::OptionalDelegate {
                    default_options: true,
                    ..
                } => &[(name.as_str(), arity - 1)],
                Binding::LegacyMime { .. } => &[("extensions", 1), ("type", 1), ("path", 1)],
                Binding::MediaType { .. } => &[("content_type", 1)],
                Binding::PlugParsers {
                    connection,
                    media,
                    form_parser,
                    multipart,
                    json,
                    ..
                } => {
                    if !bindings
                        .iter()
                        .any(|b| matches!(b, Binding::MediaType {module, ..} if module == media))
                    {
                        return Err(format!(
                            "{context}: plug_parsers requires media_type in {media}"
                        ));
                    }
                    let query = bindings
                        .iter()
                        .find_map(|b| match b {
                            Binding::FetchQuery {
                                module,
                                query_module,
                                ..
                            } if module == connection => Some(query_module),
                            _ => None,
                        })
                        .ok_or_else(|| {
                            format!("{context}: plug_parsers requires fetch_query in {connection}")
                        })?;
                    if !bindings.iter().any(|b| matches!(b, Binding::FormParser { module, connection: owner, query_module, .. } if module == form_parser && owner == connection && query_module == query)) {
                        return Err(format!("{context}: plug_parsers requires a form_parser using {connection} and {query}"));
                    }
                    if let Some(parser) = json && !bindings.iter().any(|b| matches!(b, Binding::JsonParser {module,connection: owner,..} if module == parser && owner == connection)) {
                        return Err(format!("{context}: json must name a json_parser sharing the connection"));
                    }
                    body = body.replace(
                        ":temper_json",
                        json.as_deref().unwrap_or("Plug.Parsers.JSON"),
                    );
                    if let Some(parser) = multipart {
                        if !bindings.iter().any(|b| matches!(b, Binding::MultipartParser {module,connection: owner,query_module,utils,..}
                            if module == parser && owner == connection && query_module == query && utils == media)) {
                            return Err(format!("{context}: multipart must name a multipart_parser sharing the connection, query and media modules"));
                        }
                    }
                    body = body.replace(
                        ":temper_multipart",
                        multipart.as_deref().unwrap_or("Plug.Parsers.MULTIPART"),
                    );
                    &[
                        ("init", 1),
                        ("behaviour_info", 1),
                        ("parser_module", 1),
                        ("invoke_parser", 3),
                        ("try_parsers", 3),
                        ("finish", 3),
                        ("merge_params", 3),
                        ("fetched", 1),
                    ]
                }
                Binding::JsonParser { connection, .. } => {
                    if !bindings
                        .iter()
                        .any(|b| matches!(b, Binding::ReadBody {module,..} if module == connection))
                    {
                        return Err(format!(
                            "{context}: json_parser requires read_body in {connection}"
                        ));
                    }
                    &[("init", 1), ("decoder!", 1), ("decode", 3)]
                }
                Binding::RouterUtils {
                    forward, wrapper, ..
                } => {
                    if !bindings
                        .iter()
                        .any(|b| matches!(b,Binding::PlugForward{module,..} if module == forward))
                    {
                        return Err(format!(
                            "{context}: router_utils requires plug_forward in {forward}"
                        ));
                    }
                    if !bindings.iter().any(
                        |b| matches!(b,Binding::ExceptionWrapper{module,..} if module == wrapper),
                    ) {
                        return Err(format!(
                            "{context}: router_utils requires exception_wrapper in {wrapper}"
                        ));
                    }
                    &[
                        ("decode_path_info!", 1),
                        ("normalize_method", 1),
                        ("build_host_match", 1),
                        ("build_path_match", 1),
                        ("build_path_match", 2),
                        ("build_path_params_match", 1),
                        ("build_path_params_match", 2),
                        ("build_path_clause", 2),
                        ("build_path_clause", 3),
                        ("forward", 4),
                        ("finish_pattern", 2),
                        ("glob_pattern", 3),
                        ("suffix_checks", 4),
                    ]
                }
                Binding::Upload { .. } => &[
                    ("__struct__", 0),
                    ("__struct__", 1),
                    ("random_file!", 1),
                    ("give_away", 2),
                    ("give_away", 3),
                    ("start_link", 1),
                    ("init", 1),
                    ("handle_call", 3),
                    ("handle_info", 2),
                    ("terminate", 2),
                    ("child_spec", 1),
                ],
                Binding::MultipartParser {
                    upload,
                    bad_encoding,
                    connection,
                    reader,
                    utils,
                    query_module,
                    ..
                } => {
                    // The upload service and multipart writer must raise the same
                    // type. Keep host callback failures in the rescue list too.
                    let upload_error = if let Some(name) = upload {
                        let Some(Binding::Upload { upload_error, .. }) = bindings.iter().find(
                            |b| matches!(b, Binding::Upload { module, .. } if module == name),
                        ) else {
                            return Err(format!(
                                "{context}: multipart_parser requires upload in {name}"
                            ));
                        };
                        upload_error.as_deref()
                    } else {
                        None
                    };
                    let mut passthrough = vec!["Plug.UploadError", "Plug.Parsers.BadEncodingError"];
                    passthrough.extend(upload_error.filter(|name| *name != "Plug.UploadError"));
                    passthrough.extend(
                        bad_encoding
                            .as_deref()
                            .filter(|name| *name != "Plug.Parsers.BadEncodingError"),
                    );
                    body = body
                        .replace(":temper_passthrough", &passthrough.join(", "))
                        .replace(
                            ":temper_upload_error",
                            upload_error.unwrap_or("Plug.UploadError"),
                        )
                        .replace(
                            ":temper_bad_encoding",
                            bad_encoding
                                .as_deref()
                                .unwrap_or("Plug.Parsers.BadEncodingError"),
                        );
                    if !bindings.iter().any(|b| matches!(b, Binding::MultipartReader {module, function,media,..} if module == connection && function == reader && media == utils)) {
                        return Err(format!("{context}: multipart_parser requires matching multipart_reader in {connection}"));
                    }
                    if !bindings.iter().any(|b| matches!(b, Binding::QueryDecoder {module,..} if module == query_module)) {
                        return Err(format!("{context}: multipart_parser requires query_decoder in {query_module}"));
                    }
                    if !bindings
                        .iter()
                        .any(|b| matches!(b, Binding::Utf8Validator {module,..} if module == utils))
                    {
                        return Err(format!(
                            "{context}: multipart_parser requires utf8_validator in {utils}"
                        ));
                    }
                    &[
                        ("init", 1),
                        ("multipart_to_params", 3),
                        ("parse_parts", 2),
                        ("read_field", 5),
                        ("consume", 5),
                        ("header", 2),
                        ("write_chunk", 2),
                    ]
                }
                Binding::FormParser {
                    connection,
                    query_module,
                    ..
                } => {
                    if !bindings.iter().any(
                        |b| matches!(b, Binding::ReadBody {module, ..} if module == connection),
                    ) {
                        return Err(format!(
                            "{context}: form_parser requires read_body in {connection}"
                        ));
                    }
                    if !bindings.iter().any(|b| matches!(b, Binding::QueryDecoder {module, ..} if module == query_module)) {
                        return Err(format!("{context}: form_parser requires query_decoder in {query_module}"));
                    }
                    &[("init", 1)]
                }
                Binding::QueryEncoder { .. } => &[
                    ("encode", 1),
                    ("query_value", 3),
                    ("query_named", 3),
                    ("query_scalar", 3),
                ],
                Binding::QueryDecoder { validator, .. } => {
                    if let Some(owner) = validator {
                        if !bindings.iter().any(|b| matches!(b, Binding::Utf8Validator { module, .. } if module == owner)) {
                            return Err(format!("{context}: validator must name a utf8_validator binding"));
                        }
                        if module != owner {
                            body = body
                                .replace("validate_utf8!(", &format!("{owner}.validate_utf8!("));
                        }
                    }
                    let functions = &[
                        ("validate_utf8!", 3),
                        ("decode", 1),
                        ("decode", 2),
                        ("decode", 3),
                        ("decode_field", 3),
                        ("decode_init", 0),
                        ("decode_each", 2),
                        ("decode_done", 1),
                        ("decode_done", 2),
                        ("record_field", 4),
                        ("expand_field", 2),
                        ("expand_map", 3),
                    ];
                    if validator.is_some() {
                        &functions[1..]
                    } else {
                        functions
                    }
                }
                Binding::FetchQuery { query_module, .. } => {
                    if !bindings.iter().any(|b| matches!(b, Binding::QueryDecoder { module, .. } if module == query_module)) {
                        return Err(format!("{context}: query_module must name a query_decoder binding"));
                    }
                    &[("fetch_query_params", 1)]
                }
                Binding::CsrfProtection { .. } => &[
                    ("skip_csrf?", 1),
                    ("valid_request_token?", 4),
                    ("commit_csrf", 3),
                ],
                Binding::CsrfState { token, .. } => {
                    let functions = &[
                        ("get_csrf_token", 0),
                        ("get_csrf_token_for", 1),
                        ("issue_token", 2),
                        ("valid_state_and_csrf_token?", 2),
                        ("init", 1),
                        ("load_state", 2),
                        ("dump_state_from_session", 1),
                        ("delete_csrf_token", 0),
                        ("fresh_state", 1),
                    ];
                    if token.is_some() {
                        functions
                    } else {
                        &functions[4..]
                    }
                }
                Binding::MultipartContent { .. } => &[
                    ("parse_content_transfer_encoding", 1),
                    ("parse_content_type", 1),
                    ("form_data", 1),
                    ("content", 2),
                    ("invalid_content", 0),
                    ("lower", 3),
                    ("parameters", 4),
                    ("unescape", 2),
                ],
                Binding::MultipartBuilder { .. } => {
                    &[("boundary", 0), ("part", 2), ("close", 1), ("frame", 4)]
                }
                Binding::MultipartHeaders { .. } => &[
                    ("header_block", 1),
                    ("header_name", 3),
                    ("header_space", 3),
                    ("header_start", 3),
                    ("header_value", 4),
                ],
                Binding::MultipartBody { .. } => &[("offset", 1)],
                Binding::MultipartReader {
                    media,
                    body_module,
                    headers_module,
                    ..
                } => {
                    if let Some(scanner) = headers_module
                        && !bindings.iter().any(|b| matches!(b, Binding::MultipartHeaders { module, .. } if module == scanner))
                    {
                        return Err(format!("{context}: multipart_reader requires multipart_headers in {scanner}"));
                    }
                    if let Some(scanner) = body_module
                        && !bindings.iter().any(|b| matches!(b, Binding::MultipartBody { module, .. } if module == scanner))
                    {
                        return Err(format!("{context}: multipart_reader requires multipart_body in {scanner}"));
                    }
                    if !bindings
                        .iter()
                        .any(|b| matches!(b, Binding::MediaType {module, ..} if module == media))
                    {
                        return Err(format!(
                            "{context}: multipart_reader requires media_type in {media}"
                        ));
                    }
                    &[
                        ("read_part_headers", 1),
                        ("read_part_body", 2),
                        ("read_part", 3),
                        ("multipart_cursor", 1),
                        ("store_cursor", 4),
                        ("scan_part", 5),
                        ("refill_part", 5),
                    ]
                }
                Binding::ServerPush { .. } => &[
                    ("push", 2),
                    ("push!", 2),
                    ("push!", 3),
                    ("dispatch_push", 4),
                ],
                Binding::ConnMap { tasks: true, .. } => {
                    if name != "assign" {
                        return Err(format!("{context}: tasks requires an assigns insertion"));
                    }
                    body.push_str("\n\n");
                    body.push_str(
                        connection_template(include_str!("assign_tasks.ex"), conn_type).trim_end(),
                    );
                    &[
                        ("async_assign", 3),
                        ("await_assign", 2),
                        ("await_assign", 3),
                    ]
                }
                Binding::ReadBody { .. } => &[("read_body", 1)],
                // Only a resolver selected by PlugSession is a store behaviour.
                Binding::ModuleResolver { .. }
                    if bindings.iter().any(|b| {
                        matches!(b,
                            Binding::PlugSession { resolver: Some(store), .. } if store == module
                        )
                    }) =>
                {
                    body.insert_str(0, &profile.contract(include_str!("session_store.ex")));
                    &[("behaviour_info", 1)]
                }
                Binding::AdapterConn { .. } => &[("behaviour_info", 1)],
                Binding::PlugRun { .. } => &[
                    ("behaviour_info", 1),
                    ("run", 2),
                    ("run_steps", 3),
                    ("invoke_plug", 2),
                    ("check_plug_result", 3),
                ],
                Binding::Status { .. } => &[("reason_atom", 1), ("reason_phrase", 1)],
                Binding::SendFile { .. } | Binding::Inform { .. } => {
                    let (kind, extra): (_, &[(&str, usize)]) =
                        if matches!(binding, Binding::Inform { .. }) {
                            (
                                "inform",
                                &[
                                    ("inform", 2),
                                    ("inform!", 2),
                                    ("inform!", 3),
                                    ("dispatch_inform", 4),
                                ],
                            )
                        } else {
                            ("send_file", &[("send_file", 3), ("send_file", 4)])
                        };
                    let status = bindings
                        .iter()
                        .find_map(|b| match b {
                            Binding::SendResp {
                                module: sender,
                                status_module,
                                ..
                            } if sender == module => {
                                Some(status_module.as_deref().unwrap_or("Plug.Conn.Status"))
                            }
                            _ => None,
                        })
                        .ok_or_else(|| {
                            format!("{context}: {kind} requires send_resp in {module}")
                        })?;
                    body = body.replace("Plug.Conn.Status", status);
                    extra
                }
                Binding::ResponseCookie { .. } => &[
                    ("put_resp_cookie", 3),
                    ("delete_resp_cookie", 2),
                    ("delete_resp_cookie", 3),
                    ("cookie_age", 1),
                    ("write_cookie", 5),
                ],
                Binding::Debugger { .. } => &[
                    ("__using__", 1),
                    ("__before_compile__", 1),
                    ("render", 6),
                    ("get_mfa", 1),
                    ("encoded_actions_for_exception", 2),
                    ("run_action", 1),
                ],
                Binding::ErrorHandler { .. } => &[
                    ("__using__", 1),
                    ("__before_compile__", 1),
                    ("behaviour_info", 1),
                ],
                Binding::Exception { .. } => {
                    &[("message", 1), ("__struct__", 0), ("__struct__", 1)]
                }
                Binding::ExceptionWrapper { .. } => &[
                    ("reraise", 1),
                    ("reraise", 3),
                    ("message", 1),
                    ("exception", 1),
                    ("__struct__", 0),
                    ("__struct__", 1),
                ],
                Binding::Logger { .. } | Binding::Telemetry { .. } => &[("init", 1)],
                Binding::RewriteOn { .. } => &[("init", 1), ("apply_rule", 2), ("rewrite", 3)],
                Binding::BasicAuth { .. } => &[
                    ("basic_auth", 1),
                    ("request_basic_auth", 1),
                    ("request_basic_auth", 2),
                    ("parse_basic_auth", 1),
                    ("encode_basic_auth", 2),
                ],
                Binding::RequestId { .. } => &[("init", 1), ("generate_request_id", 0)],
                Binding::AccessError { .. } | Binding::Unfetched { .. } => {
                    access_definitions = access::additional();
                    &access_definitions
                }
                Binding::TestConnection { .. } => &[
                    ("request_fields", 4),
                    ("metadata", 3),
                    ("normalize_param", 2),
                    ("normalize_pairs", 2),
                ],
                Binding::TestTransport { .. } => &[
                    ("read_req_body", 1),
                    ("read_req_body", 2),
                    ("send_file", 6),
                    ("deliver", 4),
                    ("send_chunked", 3),
                    ("chunk", 2),
                    ("inform", 3),
                    ("push", 3),
                    ("upgrade", 3),
                    ("notify", 3),
                    ("get_peer_data", 1),
                    ("get_sock_data", 1),
                    ("get_ssl_data", 1),
                    ("get_http_protocol", 1),
                ],
                Binding::EtsStore { .. } => {
                    &[("init", 1), ("get", 3), ("delete", 3), ("put_new", 3)]
                }
                Binding::CookieStore { .. } => &[("init", 1), ("get", 3), ("delete", 3)],
                Binding::PlugSession { .. } => {
                    &[("init", 1), ("load_session", 2), ("commit_session", 3)]
                }
                Binding::ConnSession { .. } => {
                    if !bindings.iter().any(|b| matches!(b, Binding::FetchCookies {module: owner, ..} if owner == module)) {
                        return Err(format!("{context}: conn_session requires fetch_cookies in {module}"));
                    }
                    &[
                        ("fetch_session", 1),
                        ("get_session", 1),
                        ("get_session", 2),
                        ("get_session", 3),
                        ("put_session", 3),
                        ("delete_session", 2),
                        ("clear_session", 1),
                        ("configure_session", 2),
                        ("session_key", 1),
                        ("store_session", 2),
                    ]
                }
                Binding::FetchCookies { .. } => &[
                    ("fetch_cookies", 1),
                    ("get_cookies", 1),
                    ("get_resp_cookies", 1),
                ],
                Binding::CookieEncoder { .. } => &[
                    ("encode", 1),
                    ("cookie_bytes", 1),
                    ("cookie_expiry", 2),
                    ("encode_same_site", 1),
                ],
                Binding::SendResp {
                    unsent,
                    status_module,
                    cookie_module,
                    ..
                } => {
                    body = body.replace(
                        "invalid_cookie_value(cookie)",
                        &header_test(predicates.get(module), "cookie"),
                    );
                    if let Some(target) = cookie_module
                        && !bindings.iter().any(|b| matches!(b, Binding::CookieEncoder {module, ..} if module == target))
                    {
                        return Err(format!("{context}: cookie_module must name a cookie_encoder binding"));
                    }
                    if let Some(target) = status_module
                        && !bindings.iter().any(
                            |b| matches!(b, Binding::Status { module, .. } if module == target),
                        )
                    {
                        return Err(format!(
                            "{context}: status_module must name a status binding"
                        ));
                    }
                    if let Some(predicate) = unsent {
                        let values = self.state_literals(m, predicate).ok_or_else(|| format!(
                            "{context}: unsent must name an exported String predicate comparing its argument to literal Plug states"
                        ))?;
                        states.insert(module, values);
                    }
                    &[
                        ("send_resp", 3),
                        ("resp", 3),
                        ("put_status", 2),
                        ("send_chunked", 2),
                        ("deliver_response", 1),
                        ("deliver_response", 2),
                        ("verify_cookie!", 2),
                        ("chunk", 2),
                    ]
                }
                _ => &[],
            };
            for (name, arity) in [(name.as_str(), arity)]
                .into_iter()
                .chain(additional.iter().copied())
            {
                let name = name.to_owned();
                if definitions
                    .insert((module, name.clone(), arity), binding)
                    .is_some()
                {
                    return Err(format!(
                        "{context}: duplicate definition in {module} for {name}/{arity}"
                    ));
                }
            }
            if matches!(
                binding,
                Binding::BeforeSend { .. }
                    | Binding::ServerPush { .. }
                    | Binding::Inform { .. }
                    | Binding::UpgradeAdapter { .. }
                    | Binding::SendResp { .. }
                    | Binding::ResponseCookie { .. }
                    | Binding::ConnSession { .. }
                    | Binding::PrependHeaders { .. }
                    | Binding::PutHeader { .. }
            ) || matches!(binding, Binding::Conn { update: Some(field), .. } if matches!(field.as_str(), "req_headers" | "resp_headers"))
            {
                states
                    .entry(module)
                    .or_insert_with(|| ":unset, :set, :set_chunked, :set_file".into());
            }
            let functions = modules.entry(module).or_default();
            if let Binding::PrependHeaders { field, .. } | Binding::PutHeader { field, .. } =
                binding
            {
                if header_checks.insert((module, "case")) {
                    let mut adapters = vec!["Plug.Adapters.Test.Conn"];
                    for binding in &bindings {
                        if let Binding::TestTransport { module, .. } = binding
                            && module != "Plug.Adapters.Test.Conn"
                        {
                            adapters.push(module);
                        }
                    }
                    functions.push(
                        profile
                            .template(include_str!("header_key.ex"))
                            .trim()
                            .replace("Temper.TestAdapters", &adapters.join(", ")),
                    );
                }
                if header_checks.insert((module, field.as_str())) {
                    if field == "req_headers" {
                        functions.push(
                            profile
                                .template(include_str!("request_header.ex"))
                                .trim()
                                .into(),
                        );
                    } else {
                        let checks = predicates.get(module);
                        functions.push(
                            profile
                                .template(include_str!("response_header.ex"))
                                .trim()
                                .replace("invalid_header_key(key)", &header_test(checks, "key"))
                                .replace(
                                    "invalid_header_value(value)",
                                    &header_test(checks, "value"),
                                ),
                        );
                    }
                }
            }
            functions.push(body);
        }
        // Resolve after collecting all definitions so declaration order does
        // not affect the parser. A module with exception/1 alone is insufficient.
        let require_error =
            |owner: &str, name: &String, expected: Option<i32>| -> Result<(), String> {
                if let Some(Binding::Exception {
                    function,
                    render: None,
                    ..
                }) = definitions.get(&(name, "exception".to_owned(), 1))
                {
                    // Every exception definition has already passed the literal
                    // check. Only message-only exceptions lack a status pair.
                    let (_, _, body, _) = self.exported_binding(m, function)?;
                    let status = self
                        .exception_literal(body)
                        .and_then(|item| self.status_pair(item))
                        .map(|(code, _)| code);
                    if status == expected {
                        return Ok(());
                    }
                }
                let shape = expected.map_or_else(
                    || "without a status".into(),
                    |code| format!("with status {code}"),
                );
                Err(format!(
                    "{FILE}: {owner} requires an exception binding {shape} in {name}"
                ))
            };
        for (host, target) in errors {
            let status = match host.as_str() {
                "Plug.Conn.InvalidQueryError"
                | "Plug.Static.InvalidPathError"
                | "Plug.Router.MalformedURIError" => Some(400),
                "Plug.Conn.AlreadySentError"
                | "Plug.Conn.CookieOverflowError"
                | "Plug.Conn.InvalidHeaderError"
                | "Plug.Router.InvalidSpecError" => None,
                _ => {
                    return Err(format!(
                        "{FILE}: unknown connection_struct exception {host}"
                    ));
                }
            };
            require_error(host, target, status)?;
        }
        // A wrapped cause and a plain message can share HTTP status 400,
        // but they have different constructor fields.
        let require_renderer = |owner: &str,
                                name: &String,
                                field: ExceptionField,
                                status: u16|
         -> Result<(), String> {
            if matches!(definitions.get(&(name, "exception".to_owned(), 1)),
                Some(Binding::Exception { render: Some(renderer), .. })
                if renderer.field == field && renderer.status == status)
            {
                return Ok(());
            }
            let field = match field {
                ExceptionField::Exception => "exception",
                ExceptionField::MediaType => "media_type",
            };
            Err(format!(
                "{FILE}: {owner} requires {field} renderer with status {status} in {name}"
            ))
        };
        for binding in &bindings {
            match binding {
                Binding::JsonParser {
                    module,
                    parse_error: Some(name),
                    ..
                }
                | Binding::MultipartParser {
                    module,
                    parse_error: Some(name),
                    ..
                } => require_renderer(module, name, ExceptionField::Exception, 400)?,
                Binding::PlugParsers {
                    module,
                    unsupported_media: Some(name),
                    ..
                } => require_renderer(module, name, ExceptionField::MediaType, 415)?,
                _ => {}
            }
            match binding {
                Binding::JsonParser {
                    module,
                    read_errors: Some(errors),
                    ..
                }
                | Binding::FormParser {
                    module,
                    read_errors: Some(errors),
                    ..
                } => {
                    require_error(module, &errors.bad_request, Some(400))?;
                    require_error(module, &errors.timeout, Some(408))?;
                }
                Binding::PlugParsers {
                    module,
                    too_large: Some(name),
                    ..
                } => require_error(module, name, Some(413))?,
                Binding::Upload {
                    module,
                    upload_error: Some(name),
                    ..
                } => require_error(module, name, None)?,
                _ => {}
            }
            if let Binding::FormParser {
                module,
                bad_encoding: Some(name),
                ..
            }
            | Binding::MultipartParser {
                module,
                bad_encoding: Some(name),
                ..
            } = binding
            {
                require_error(module, name, Some(400))?;
            }
            if let Binding::PlugSsl {
                module,
                rewrite,
                connection,
                ..
            } = binding
            {
                if modules[module.as_str()].len() != 1 {
                    return Err(format!(
                        "{FILE}: plug_ssl requires a dedicated module {module}"
                    ));
                }
                if !matches!(definitions.get(&(rewrite,"call".into(),2)),
                    Some(Binding::RewriteOn{connection: owner,..}) if owner == connection)
                {
                    return Err(format!(
                        "{FILE}: plug_ssl requires rewrite_on using {connection} in {rewrite}"
                    ));
                }
            }
            if let Binding::PlugStatic {
                module,
                utils,
                router_utils,
                ..
            } = binding
            {
                if modules[module.as_str()].len() != 1 {
                    return Err(format!(
                        "{FILE}: plug_static requires a dedicated module {module}"
                    ));
                }
                if !matches!(
                    definitions.get(&(router_utils, "split".into(), 1)),
                    Some(Binding::RouterUtils { .. })
                ) {
                    return Err(format!(
                        "{FILE}: plug_static requires router_utils in {router_utils}"
                    ));
                }
                if !matches!(
                    definitions.get(&(utils, "params".into(), 1)),
                    Some(Binding::BinaryMap { .. })
                ) || !matches!(
                    definitions.get(&(utils, "list".into(), 1)),
                    Some(Binding::BinaryList { .. })
                ) {
                    return Err(format!(
                        "{FILE}: plug_static requires params/1 and list/1 in {utils}"
                    ));
                }
            }
            if let Binding::Debugger { connection, .. }
            | Binding::PlugStatic { connection, .. }
            | Binding::PlugSsl { connection, .. }
            | Binding::BasicAuth { connection, .. } = binding
            {
                let (kind, extra): (_, &[(&str, usize)]) = match binding {
                    Binding::PlugStatic { .. } => (
                        "plug_static",
                        &[
                            ("send_resp", 3),
                            ("merge_resp_headers", 2),
                            ("prepend_resp_headers", 2),
                            ("send_file", 5),
                        ],
                    ),
                    Binding::Debugger { .. } => ("debugger", &[]),
                    Binding::BasicAuth { .. } => ("basic_auth", &[("resp", 3)]),
                    _ => ("plug_ssl", &[("send_resp", 3)]),
                };
                for &(name, arity) in [("put_resp_header", 3), ("halt", 1)].iter().chain(extra) {
                    let owner = definitions
                        .get(&(connection, name.to_owned(), arity))
                        .copied();
                    let valid = match (name, owner) {
                        (
                            "put_resp_header" | "merge_resp_headers",
                            Some(Binding::PutHeader { field, .. }),
                        )
                        | ("prepend_resp_headers", Some(Binding::PrependHeaders { field, .. })) => {
                            field == "resp_headers"
                        }
                        (
                            "halt",
                            Some(Binding::Conn {
                                update: Some(field),
                                ..
                            }),
                        ) => field == "halted",
                        ("send_file", Some(Binding::SendFile { .. }))
                        | ("send_resp" | "resp", Some(Binding::SendResp { .. })) => true,
                        _ => false,
                    };
                    if !valid {
                        return Err(format!(
                            "{FILE}: {kind} requires {name}/{arity} in {connection}"
                        ));
                    }
                }
            }
            if let Binding::PlugBuilder {
                module, connection, ..
            } = binding
            {
                if modules[module.as_str()].len() != 1 {
                    return Err(format!(
                        "{FILE}: plug_builder requires a dedicated module {module}"
                    ));
                }
                if !matches!(
                    definitions.get(&(connection, "assign".to_owned(), 3)),
                    Some(Binding::ConnMap { .. })
                ) {
                    return Err(format!(
                        "{FILE}: plug_builder requires assign/3 in {connection}"
                    ));
                }
            }
            if let Binding::Router {
                builder,
                module,
                utils,
                connection,
                forward,
                wrapper,
                ..
            } = binding
            {
                if modules[module.as_str()].len() != 1 {
                    return Err(format!(
                        "{FILE}: router requires a dedicated module {module}"
                    ));
                }
                if let Some(name) = builder
                    && !matches!(definitions.get(&(name,"compile".to_owned(),3)),
                        Some(Binding::PlugBuilder{connection:c,..}) if c==connection)
                {
                    return Err(format!(
                        "{FILE}: router requires plug_builder in {name} with matching connection"
                    ));
                }
                if !matches!(definitions.get(&(utils,"split".to_owned(),1)),Some(Binding::RouterUtils{forward:f,wrapper:w,..}) if f==forward && w==wrapper)
                {
                    return Err(format!(
                        "{FILE}: router requires router_utils in {utils} with matching forward and wrapper"
                    ));
                }
                if !matches!(
                    definitions.get(&(connection, "put_private".to_owned(), 3)),
                    Some(Binding::ConnMap { .. })
                ) {
                    return Err(format!(
                        "{FILE}: router requires put_private/3 in {connection}"
                    ));
                }
            }
            if let Binding::TestConnection {
                unfetched,
                module,
                query_module,
                client,
                helpers,
                ..
            } = binding
            {
                if !matches!(
                    definitions.get(&(module, "send_resp".to_owned(), 4)),
                    Some(Binding::TestTransport { .. })
                ) {
                    return Err(format!(
                        "{FILE}: test_connection requires test_transport in {module}"
                    ));
                }
                if !matches!(
                    definitions.get(&(query_module, "decode".to_owned(), 1)),
                    Some(Binding::QueryDecoder { .. })
                ) || !matches!(
                    definitions.get(&(query_module, "encode".to_owned(), 1)),
                    Some(Binding::QueryEncoder { .. })
                ) {
                    return Err(format!(
                        "{FILE}: test_connection requires query_decoder and query_encoder in {query_module}"
                    ));
                }
                if !module_name(client)
                    || client == self.root
                    || client.starts_with(&format!("{}.", self.root))
                    || modules.contains_key(client.as_str())
                {
                    return Err(format!(
                        "{FILE}: invalid or conflicting test client module {client}"
                    ));
                }
                // The generated struct already owns the checked cookie defaults.
                // Only override them for native markers on a host connection.
                let initial = if let Some(name) = unfetched
                    && native.is_none()
                {
                    if !markers.contains(&name.as_str()) {
                        return Err(format!(
                            "{FILE}: test_connection requires an unfetched binding in {name}"
                        ));
                    }
                    format!(
                        "%{conn_type}{{cookies: %{name}{{aspect: :cookies}}, req_cookies: %{name}{{aspect: :cookies}}}}"
                    )
                } else {
                    format!("%{conn_type}{{}}")
                };
                let mut client_functions = vec![
                    connection_template(include_str!("test_client.ex"), conn_type)
                        .trim_end()
                        .replace("Temper.Adapter", module)
                        .replace(&format!("%{conn_type}{{}}"), &initial),
                ];
                if let Some(helpers) = helpers {
                    let connection = &helpers.connection;
                    let owner = |name: &str, arity| {
                        definitions
                            .get(&(connection, name.to_owned(), arity))
                            .copied()
                    };
                    let Some(Binding::FetchCookies { response, .. }) = owner("fetch_cookies", 1)
                    else {
                        return Err(format!(
                            "{FILE}: test helpers require fetch_cookies in {connection}"
                        ));
                    };
                    if !matches!(owner("put_private", 3), Some(Binding::ConnMap { .. }))
                        || !matches!(owner("put_session", 3), Some(Binding::ConnSession { .. }))
                    {
                        return Err(format!(
                            "{FILE}: test helpers require put_private and session operations in {connection}"
                        ));
                    }
                    client_functions.push(self.test_cookie_helpers(
                        m,
                        helpers,
                        response,
                        &marker_types,
                        conn_type,
                    )?);
                    client_functions.push(format!(
                        r#"@deprecated "Please use `import {client}` and `import {connection}` directly instead."
defmacro __using__(_) do
  quote do
    import {client}
    import {connection}
  end
end"#
                    ));
                }
                modules.insert(client, client_functions);
            }
            if let Binding::Debugger {
                connection,
                wrapper,
                protocol,
                escape,
                parsers,
                ..
            } = binding
            {
                if !matches!(definitions.get(&(parsers, "call".to_owned(), 2)),
                    Some(Binding::PlugParsers {connection: receiver, ..}) if receiver == connection)
                {
                    return Err(format!(
                        "{FILE}: debugger requires plug_parsers in {parsers} for {connection}"
                    ));
                }
                let owner = |name: &str, arity| {
                    definitions
                        .get(&(connection, name.to_owned(), arity))
                        .copied()
                };
                if !matches!(owner("send_resp", 3), Some(Binding::SendResp { .. }))
                    || !matches!(owner("fetch_session", 1), Some(Binding::ConnSession { .. }))
                    || !matches!(
                        owner("fetch_query_params", 1),
                        Some(Binding::FetchQuery { .. })
                    )
                    || !matches!(owner("put_resp_content_type", 2), Some(Binding::ResponseHeader { header, .. }) if header == "content-type")
                    || !matches!(owner("delete_resp_header", 2), Some(Binding::Conn {inputs, update: Some(field), ..}) if inputs == &["resp_headers", "arg"] && field == "resp_headers")
                {
                    return Err(format!(
                        "{FILE}: debugger requires response, session and query operations in {connection}"
                    ));
                }
                if !matches!(
                    definitions.get(&(escape, "html_escape".to_owned(), 1)),
                    Some(Binding::ByteEscape { .. })
                ) {
                    return Err(format!(
                        "{FILE}: debugger requires html_escape/1 in {escape}"
                    ));
                }
                if !bindings.iter().any(|b| matches!(b, Binding::ErrorHandler { protocol: Some(config), wrapper: w, connection: c, .. } if &config.module == protocol && w == wrapper && c == connection)) {
                    return Err(format!("{FILE}: debugger requires matching error_handler protocol and wrapper"));
                }
            }
            if let Binding::ErrorHandler {
                connection,
                wrapper,
                ..
            } = binding
            {
                for (name, arity) in [("put_status", 2), ("send_resp", 3)] {
                    if !matches!(
                        definitions.get(&(connection, name.to_owned(), arity)),
                        Some(Binding::SendResp { .. })
                    ) {
                        return Err(format!(
                            "{FILE}: error_handler requires {name}/{arity} in {connection}"
                        ));
                    }
                }
                if !matches!(
                    definitions.get(&(wrapper, "reraise".to_owned(), 4)),
                    Some(Binding::ExceptionWrapper { .. })
                ) {
                    return Err(format!(
                        "{FILE}: error_handler requires exception_wrapper in {wrapper}"
                    ));
                }
            }
            if let Binding::Debugger { connection, .. }
            | Binding::BasicAuth { connection, .. }
            | Binding::RequestId { connection, .. }
            | Binding::RewriteOn { connection, .. }
            | Binding::PlugStatic { connection, .. } = binding
            {
                let kind = if matches!(binding, Binding::Debugger { .. }) {
                    "debugger"
                } else if matches!(binding, Binding::BasicAuth { .. }) {
                    "basic_auth"
                } else if matches!(binding, Binding::PlugStatic { .. }) {
                    "plug_static"
                } else if matches!(binding, Binding::RequestId { .. }) {
                    "request_id"
                } else {
                    "rewrite_on"
                };
                let owner = |name: &str, arity| {
                    definitions
                        .get(&(connection, name.to_owned(), arity))
                        .copied()
                };
                let Some(Binding::Conn {
                    function,
                    inputs,
                    update: None,
                    ..
                }) = owner("get_req_header", 2)
                else {
                    return Err(format!(
                        "{FILE}: {kind} requires get_req_header/2 in {connection}"
                    ));
                };
                if inputs != &["req_headers", "arg"]
                    || !m.items.iter().any(|&id| {
                        let Node::Function { decl, .. } = self.p.nodes.get(id) else {
                            return false;
                        };
                        self.p.name(decl) == function
                            && self.p.signature(decl).is_some_and(|sig| {
                                self.core_type(sig.result, "core.type List")
                                    && self.p.types.args(sig.result) == [TypeId::STRING]
                            })
                    })
                {
                    return Err(format!(
                        "{FILE}: {kind} requires a request header lookup returning List<String> in {connection}"
                    ));
                }
                if matches!(
                    binding,
                    Binding::Debugger { .. }
                        | Binding::RewriteOn { .. }
                        | Binding::PlugStatic { .. }
                        | Binding::BasicAuth { .. }
                ) {
                    continue;
                }
                if !matches!(owner("assign", 3), Some(Binding::ConnMap { field, .. }) if field == "assigns")
                {
                    return Err(format!(
                        "{FILE}: request_id requires assign/3 in {connection}"
                    ));
                }
                if !matches!(owner("put_resp_header", 3), Some(Binding::PutHeader { field, .. }) if field == "resp_headers")
                {
                    return Err(format!(
                        "{FILE}: request_id requires put_resp_header/3 in {connection}"
                    ));
                }
            }
            if let Binding::CsrfProtection {
                module, connection, ..
            } = binding
            {
                if !matches!(
                    definitions.get(&(module, "dump_state".to_owned(), 0)),
                    Some(Binding::CsrfState { token: Some(_), .. })
                ) {
                    return Err(format!(
                        "{FILE}: csrf_protection requires csrf_state with token in {module}"
                    ));
                }
                for error in ["InvalidCSRFTokenError", "InvalidCrossOriginRequestError"] {
                    require_error(module, &format!("{module}.{error}"), Some(403))?;
                }
                let owner = |name: &str, arity| {
                    definitions
                        .get(&(connection, name.to_owned(), arity))
                        .copied()
                };
                if !matches!(owner("get_session", 2), Some(Binding::ConnSession { .. }))
                    || !matches!(
                        owner("register_before_send", 2),
                        Some(Binding::BeforeSend { .. })
                    )
                {
                    return Err(format!(
                        "{FILE}: csrf_protection requires conn_session and before_send in {connection}"
                    ));
                }
                for (name, field) in [
                    ("get_req_header", "req_headers"),
                    ("get_resp_header", "resp_headers"),
                ] {
                    if !matches!(owner(name, 2), Some(Binding::Conn { inputs, update: None, function, .. })
                        if inputs == &[field, "arg"] && self.exported_binding(m, function).is_ok_and(|(_, _, _, sig)|
                            self.core_type(sig.result, "core.type List") && self.p.types.args(sig.result) == [TypeId::STRING]))
                    {
                        return Err(format!(
                            "{FILE}: csrf_protection requires {name}/2 returning List<String> in {connection}"
                        ));
                    }
                }
            }
            if let Binding::Logger { connection, .. } | Binding::Telemetry { connection, .. } =
                binding
                && !matches!(
                    definitions.get(&(connection, "register_before_send".to_owned(), 2)),
                    Some(Binding::BeforeSend { .. })
                )
            {
                return Err(format!(
                    "{FILE}: instrumentation requires register_before_send/2 in {connection}"
                ));
            }
            if let Binding::PlugSession {
                connection,
                ets,
                cookie,
                resolver,
                ..
            } = binding
            {
                if let Some(module) = resolver
                    && !matches!(
                        definitions.get(&(module, "get".to_owned(), 1)),
                        Some(Binding::ModuleResolver { namespace, .. }) if namespace == "Plug.Session"
                    )
                {
                    return Err(format!(
                        "{FILE}: plug_session requires module_resolver for Plug.Session in {module}"
                    ));
                }
                if let Some(store) = cookie
                    && !matches!(
                        definitions.get(&(store, "put".to_owned(), 4)),
                        Some(Binding::CookieStore { .. })
                    )
                {
                    return Err(format!(
                        "{FILE}: plug_session requires cookie_store in {store}"
                    ));
                }
                if let Some(store) = ets
                    && !matches!(
                        definitions.get(&(store, "put".to_owned(), 4)),
                        Some(Binding::EtsStore { .. })
                    )
                {
                    return Err(format!(
                        "{FILE}: plug_session requires ets_store in {store}"
                    ));
                }
                for (name, arity) in [
                    ("put_private", 3),
                    ("get_cookies", 1),
                    ("register_before_send", 2),
                    ("put_resp_cookie", 4),
                    ("delete_resp_cookie", 3),
                ] {
                    // A same-name function from an arbitrary projection does
                    // not satisfy the connection contract.
                    let owner = definitions
                        .get(&(connection, name.to_owned(), arity))
                        .copied();
                    if !matches!(
                        (name, owner),
                        ("put_private", Some(Binding::ConnMap { .. }))
                            | ("get_cookies", Some(Binding::FetchCookies { .. }))
                            | ("register_before_send", Some(Binding::BeforeSend { .. }))
                            | (
                                "put_resp_cookie" | "delete_resp_cookie",
                                Some(Binding::ResponseCookie { .. })
                            )
                    ) {
                        return Err(format!(
                            "{FILE}: plug_session requires {name}/{arity} in {connection}"
                        ));
                    }
                }
            }
        }
        if let Some((module, marker)) = native {
            if !matches!(
                definitions.get(&(module, "assign".into(), 3)),
                Some(Binding::ConnMap { .. })
            ) || !matches!(
                definitions.get(&(module, "send_resp".into(), 1)),
                Some(Binding::SendResp { .. })
            ) {
                return Err(format!(
                    "{FILE}: connection_struct requires assign/3 and send_resp/1 in {module}"
                ));
            }
            if matches!(
                definitions.get(&(module, "first_part".into(), 2)),
                Some(Binding::MultipartBuilder { .. })
            ) {
                return Err(format!(
                    "{FILE}: conflicting connection and multipart headers types in {module}"
                ));
            }
            if matches!(
                definitions.get(&(module, "media_type".into(), 1)),
                Some(Binding::MediaType { .. })
            ) {
                return Err(format!(
                    "{FILE}: conflicting connection and media params types in {module}"
                ));
            }
            if !markers.contains(&marker.as_str()) {
                return Err(format!(
                    "{FILE}: connection_struct requires an unfetched binding in {marker}"
                ));
            }
            if bindings.iter().any(|b| matches!(b, Binding::TestConnection {unfetched, ..} if unfetched.as_ref()!=Some(marker))) {
                return Err(format!("{FILE}: test_connection must use the connection_struct unfetched marker"));
            }
            if [0, 1]
                .iter()
                .any(|&arity| definitions.contains_key(&(module, "__struct__".into(), arity)))
            {
                return Err(format!("{FILE}: conflicting connection_struct in {module}"));
            }
            modules.get_mut(conn_type).unwrap().insert(
                0,
                include_str!("connection_struct.ex")
                    .trim_end()
                    .replace("Temper.Marker", marker),
            );
        }
        let children = bindings
            .iter()
            .filter_map(|binding| {
                if let Binding::Upload { module, .. } = binding {
                    Some(module.clone())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        for child in &children {
            if modules[child.as_str()].len() != 1 {
                return Err(format!(
                    "{FILE}: upload requires a dedicated module {child}"
                ));
            }
        }
        let needs_crypto = !children.is_empty()
            || bindings.iter().any(|b| {
                matches!(
                    b,
                    Binding::EtsStore { .. }
                        | Binding::MultipartBuilder { .. }
                        | Binding::CsrfState { .. }
                )
            });
        let needs_telemetry = bindings
            .iter()
            .any(|b| matches!(b, Binding::Telemetry { .. } | Binding::Router { .. }));
        let needs_plug = bindings.iter().any(|b| {
            !matches!(
                b,
                Binding::ModuleResolver { .. }
                    | Binding::ByteEscape { .. }
                    | Binding::AccessError { .. }
                    | Binding::Unfetched { .. }
                    | Binding::Exception { .. }
                    | Binding::ExceptionWrapper { .. }
                    | Binding::QueryPair { .. }
                    | Binding::QueryEncoder { .. }
                    | Binding::Utf8Validator { .. }
                    | Binding::BinaryList { .. }
                    | Binding::OptionalDelegate { .. }
                    | Binding::LegacyMime { .. }
                    | Binding::MultipartBuilder { .. }
                    | Binding::CsrfState { .. }
                    | Binding::MultipartContent { .. }
                    | Binding::MultipartHeaders { .. }
                    | Binding::MultipartBody { .. }
                    | Binding::MediaType { .. }
                    | Binding::BinaryMap { .. }
                    | Binding::StringOrFalse { .. }
                    | Binding::Status { .. }
                    | Binding::CookieEncoder { .. }
            )
        });
        // Reserve both names after all implicit client modules have been added.
        let mut reserved: HashSet<String> = modules.keys().map(|name| name.to_string()).collect();
        if let Some(config) = application {
            if children.is_empty() {
                return Err(format!(
                    "{FILE}: plug_application requires an upload binding"
                ));
            }
            for name in [&config.module, &config.keys] {
                if !module_name(name)
                    || name == self.root
                    || name.starts_with(&format!("{}.", self.root))
                    || !reserved.insert(name.clone())
                {
                    return Err(format!(
                        "{FILE}: invalid or conflicting plug_application name {name:?}"
                    ));
                }
            }
        }
        let mut protocols = Vec::new();
        for binding in &bindings {
            let Binding::ErrorHandler {
                protocol: Some(config),
                ..
            } = binding
            else {
                continue;
            };
            let name = &config.module;
            if !module_name(name)
                || name == self.root
                || name.starts_with(&format!("{}.", self.root))
                || !reserved.insert(name.clone())
                || !reserved.insert(format!("{name}.Any"))
            {
                return Err(format!(
                    "{FILE}: invalid or conflicting exception protocol {name:?}"
                ));
            }
            if !matches!(
                definitions.get(&(&config.status, "code".to_owned(), 1)),
                Some(Binding::Status { .. })
            ) {
                return Err(format!(
                    "{FILE}: exception protocol requires status binding in {}",
                    config.status
                ));
            }
            let (decl, _, _, sig) = self
                .exported_binding(m, &config.function)
                .map_err(|e| format!("{FILE}: exception protocol {}: {e}", config.function))?;
            if !self.p.decls.type_params(decl).is_empty()
                || sig.result != TypeId::INT32
                || !matches!(sig.params, [TypeId::BOOLEAN, resolve] if self.matches_callback(*resolve, &[], TypeId::INT32))
            {
                return Err(format!(
                    "{FILE}: expected exception status selector (Boolean, fn (): Int): Int"
                ));
            }
            let fallback = if replacement {
                include_str!("exception_local.ex")
            } else {
                include_str!("exception_fallback.ex")
            };
            let body = fallback
                .trim_end()
                .replace(
                    "Temper.Portable.exception_status",
                    &format!("{}.{}", self.root, self.names.get(decl)),
                )
                .replace("Temper.Status.code", &format!("{}.code", config.status));
            // The standalone exception protocol has no Plug dependency.
            let status = if needs_plug {
                format!("{conn_type}.status()")
            } else {
                "integer()".into()
            };
            let contract = format!(
                "@type action :: %{{label: String.t(), handler: {{module(), atom(), list()}}}}\n@spec status(t()) :: {status}\ndef status(exception)\n@spec actions(t()) :: [action()]\ndef actions(exception)"
            );
            protocols.push(Self::render_protocol(name, &contract, Some(&body)));
        }
        if native.is_some() {
            for ((module, name, arity), binding) in &definitions {
                if name == "behaviour_info"
                    && *arity == 1
                    && !matches!(
                        binding,
                        Binding::PlugRun { .. } | Binding::AdapterConn { .. }
                    )
                {
                    behaviours.register(module, binding);
                }
            }
        }
        // Struct syntax needs the marker and upload modules compiled before a client
        // constructs it. Preserve lexical order within each group.
        let mut modules: Vec<_> = modules.into_iter().collect();
        modules.sort_by_key(|(name, _)| {
            if markers.contains(name) || children.iter().any(|module| module == name) {
                0
            } else if *name == conn_type {
                1
            } else {
                behaviours.priority(name)
            }
        });
        let mut available = Vec::new();
        let text = protocols
            .into_iter()
            .chain(modules.into_iter().map(|(module, mut functions)| {
                if let Some(values) = states.get(module) {
                    functions.insert(0, format!("@unsent [{values}]"));
                }
                let mut body = functions.join("\n\n");
                if native.is_some() {
                    body = behaviours.resolve(&body, &available);
                    available.push(module);
                }
                format!("defmodule {module} do\n{}\nend\n", indent(&body))
            }))
            .collect::<Vec<_>>()
            .join("\n");
        Ok(Some(HostModule {
            debugger: bindings
                .iter()
                .any(|b| matches!(b, Binding::Debugger { .. })),
            text,
            needs_plug: needs_plug && !replacement,
            optional_plug,
            needs_telemetry,
            needs_mime: bindings.iter().any(|b| {
                matches!(
                    b,
                    Binding::PlugStatic { .. }
                        | Binding::ServerPush { .. }
                        | Binding::LegacyMime { .. }
                )
            }),
            needs_crypto,
            needs_plug_crypto: bindings.iter().any(|b| {
                matches!(
                    b,
                    Binding::CookieStore { .. } | Binding::CsrfState { token: Some(_), .. }
                )
            }),
            needs_ssl: bindings.iter().any(|b| {
                matches!(
                    b,
                    Binding::PlugSsl {
                        configure: Some(_),
                        ..
                    }
                )
            }),
            children,
            application: application.cloned(),
        }))
    }

    // The host may supply arbitrary bytes. Check the entire predicate
    // before passing it binaries or trusting it to reject delimiters.
    fn delimiter_predicate(
        &self,
        m: &Module,
        name: &str,
        required: &[&str],
    ) -> Result<String, String> {
        let n = &self.p.nodes;
        let error =
            || format!("{FILE}: expected {name} to search its argument for exactly {required:?}");
        let (decl, params, body) = m
            .items
            .iter()
            .find_map(|&id| match n.get(id) {
                Node::Function { decl, params, body } if self.p.name(decl) == name => {
                    Some((decl, params, body))
                }
                _ => None,
            })
            .ok_or_else(error)?;
        let ([arg], [stmt]) = (n.list(params), n.kids(body)) else {
            return Err(error());
        };
        let (subject, patterns) = self.search_literals(*stmt).ok_or_else(error)?;
        if !self.p.decls.get(decl).facts.contains(Facts::EXPORTED)
            || !self.p.decls.type_params(decl).is_empty()
            || !self.p.signature(decl).is_some_and(|f| {
                f.params == [TypeId::STRING]
                    && f.result == TypeId::BOOLEAN
                    && !f.bubbles
                    && !f.optional.iter().any(|&x| x)
            })
            || self.effects.needs(decl)
            || !matches!(n.get(*arg), Node::Param {decl} if decl == subject)
            || patterns.len() != required.len()
            || !required.iter().all(|p| patterns.contains(p))
        {
            return Err(error());
        }
        Ok(format!("{}.{}", self.root, self.names.get(decl)))
    }

    // Project only a complete, effect-free literal predicate. Never
    // interpolate arbitrary source text into the host atom vocabulary.
    fn state_literals(&self, module: &Module, name: &str) -> Option<String> {
        let nodes = &self.p.nodes;
        let (decl, params, body) = module.items.iter().find_map(|&id| match nodes.get(id) {
            Node::Function { decl, params, body } if self.p.name(decl) == name => {
                Some((decl, params, body))
            }
            _ => None,
        })?;
        let d = self.p.decls.get(decl);
        let sig = self.p.types.signature(d.ty)?;
        if !d.facts.contains(Facts::EXPORTED)
            || sig.params != [TypeId::STRING]
            || sig.result != TypeId::BOOLEAN
            || sig.optional != [false]
            || sig.bubbles
            || !self.p.decls.type_params(decl).is_empty()
        {
            return None;
        }
        let ([param], [stmt]) = (nodes.list(params), nodes.kids(body)) else {
            return None;
        };
        let (subject, literals) = self.membership_literals(*stmt)?;
        if !matches!(nodes.get(*param), Node::Param {decl} if decl == subject) {
            return None;
        }
        let mut states = vec![];
        for literal in literals {
            let Node::StringLit { value } = nodes.get(literal) else {
                return None;
            };
            let state = self.p.strings.get(value);
            if !plug_state(state) {
                return None;
            }
            states.push(format!(":{state}"));
        }
        Some(states.join(", "))
    }

    // A chain of ASCII scalar comparisons has the same meaning on UTF-8
    // bytes. Reject other code points, effects and non-literal fallbacks.
    fn byte_replacements(
        &self,
        param: temper_tmpl::NodeId,
        mut block: temper_tmpl::NodeId,
    ) -> Option<String> {
        use Node::*;
        let nodes = &self.p.nodes;
        let Param { decl } = nodes.get(param) else {
            return None;
        };
        let mut replacements = BTreeMap::new();
        loop {
            let [stmt] = nodes.kids(block) else {
                return None;
            };
            if let Return { value: Some(value) } = nodes.get(*stmt) {
                if !matches!(nodes.get(value), Null {}) || replacements.is_empty() {
                    return None;
                }
                break;
            }
            let If {
                cond,
                then,
                els: Some(rest),
            } = nodes.get(*stmt)
            else {
                return None;
            };
            let Op { op, args, .. } = nodes.get(cond) else {
                return None;
            };
            let [subject, key] = nodes.list(args) else {
                return None;
            };
            if op.info()?.name != "Int32.eq"
                || !matches!(nodes.get(*subject), Local {local} if local == decl)
            {
                return None;
            }
            let Int32Lit { value: byte } = nodes.get(*key) else {
                return None;
            };
            let [yes] = nodes.kids(then) else { return None };
            let Return {
                value: Some(result),
            } = nodes.get(*yes)
            else {
                return None;
            };
            let AsNullable { value } = nodes.get(result) else {
                return None;
            };
            let StringLit { value } = nodes.get(value) else {
                return None;
            };
            if !(0..128).contains(&byte) || replacements.insert(byte, value).is_some() {
                return None;
            }
            block = rest;
        }
        let pairs = replacements
            .into_iter()
            .map(|(byte, value)| {
                format!(
                    "{{{byte}, {}}}",
                    crate::translate::string(self.p.strings.get(value))
                )
            })
            .collect::<Vec<_>>();
        Some(format!("[{}]", pairs.join(", ")))
    }

    // Extract data without executing user code during Elixir compilation.
    // The declaration must be safe to embed at module compile time.
    fn status_pair(&self, item: temper_tmpl::NodeId) -> Option<(i32, temper_tmpl::NodeId)> {
        let n = &self.p.nodes;
        let Node::New { args, .. } = n.get(item) else {
            return None;
        };
        if !self.core_type(n.ty(item), "core.type Pair") {
            return None;
        }
        let [key, text] = n.list(args) else {
            return None;
        };
        let Node::Int32Lit { value: code } = n.get(*key) else {
            return None;
        };
        (100..=999).contains(&code).then_some((code, *text))
    }

    fn exception_literal(&self, body: temper_tmpl::NodeId) -> Option<temper_tmpl::NodeId> {
        let n = &self.p.nodes;
        let [stmt] = n.kids(body) else { return None };
        let Node::Return { value: Some(item) } = n.get(*stmt) else {
            return None;
        };
        Some(item)
    }

    fn exception_defaults(&self, body: temper_tmpl::NodeId, result: TypeId) -> Option<String> {
        let n = &self.p.nodes;
        let item = self.exception_literal(body)?;
        let (status, message, ty) = if self.core_type(result, "core.type Pair") {
            let [TypeId::INT32, ty] = self.p.types.args(result) else {
                return None;
            };
            let (code, message) = self.status_pair(item)?;
            (Some(code), message, *ty)
        } else {
            (None, item, result)
        };
        let nullable = self.p.types.nullable_of(TypeId::STRING) == Some(ty);
        if ty != TypeId::STRING && !nullable {
            return None;
        }
        // Widening a literal String to String? inserts a representation-only
        // conversion. Do not peel calls, non-null assertions or other casts.
        let message = match n.get(message) {
            Node::AsNullable { value } if nullable => value,
            _ => message,
        };
        let message = match n.get(message) {
            Node::Null {} if nullable && status.is_none() => {
                return Some("defexception [:message]".into());
            }
            Node::Null {} if nullable => "nil".into(),
            _ => self.literal_string(message)?,
        };
        Some(match status {
            Some(code) => format!("defexception message: {message}, plug_status: {code}"),
            None => format!("defexception message: {message}"),
        })
    }

    fn status_table(&self, body: temper_tmpl::NodeId) -> Option<String> {
        let n = &self.p.nodes;
        let [stmt] = n.kids(body) else { return None };
        let Node::Return { value: Some(list) } = n.get(*stmt) else {
            return None;
        };
        let Node::ListLit { items } = n.get(list) else {
            return None;
        };
        let mut table = BTreeMap::new();
        for &item in n.list(items) {
            let (code, text) = self.status_pair(item)?;
            let Node::StringLit { value } = n.get(text) else {
                return None;
            };
            if table.insert(code, self.p.strings.get(value)).is_some() {
                return None;
            }
        }
        let rows = table
            .into_iter()
            .map(|(code, value)| format!("  {code} => {}", crate::translate::string(value)))
            .collect::<Vec<_>>();
        Some(format!("%{{\n{}\n}}", rows.join(",\n")))
    }

    fn header_list(&self, ty: TypeId) -> bool {
        self.string_pairs(ty, TypeId::STRING)
    }

    fn string_pairs(&self, ty: TypeId, value: TypeId) -> bool {
        let [pair] = self.p.types.args(ty) else {
            return false;
        };
        self.core_type(ty, "core.type List")
            && self.core_type(*pair, "core.type Pair")
            && self.p.types.args(*pair) == [TypeId::STRING, value]
    }

    // Host callbacks are called with a fixed argument list and return
    // directly. Resolve generic @fun interfaces before comparing types.
    pub(super) fn host_callback(&self, ty: TypeId) -> Option<temper_tmpl::Signature<'_>> {
        let ty = temper_tmpl::analysis::fun_signature(self.p, ty)?;
        let sig = self.p.types.signature(ty)?;
        (!sig.bubbles && !sig.optional.contains(&true)).then_some(sig)
    }

    pub(super) fn matches_callback(&self, ty: TypeId, args: &[TypeId], result: TypeId) -> bool {
        self.host_callback(ty)
            .is_some_and(|f| f.params == args && f.result == result)
    }

    // Enum.reduce accepts native maps directly. Materializing a list first
    // can change their traversal order. Never expose the map to list operations
    // or to a callback that captures the original parameter.
    fn direct_entry_fold(&self, params: temper_tmpl::Kids, body: temper_tmpl::NodeId) -> bool {
        let n = &self.p.nodes;
        let ([source, seed, _], [stmt]) = (n.list(params), n.kids(body)) else {
            return false;
        };
        let Node::Return { value: Some(call) } = n.get(*stmt) else {
            return false;
        };
        let Node::CallMethod {
            receiver,
            method,
            args,
            ..
        } = n.get(call)
        else {
            return false;
        };
        let [initial, step] = n.list(args) else {
            return false;
        };
        let Node::Param { decl } = n.get(*source) else {
            return false;
        };
        if self.qname(method) != "core.type Listed.reduceFrom()"
            || !matches!(n.get(receiver), Node::Local { local } if local == decl)
            || !matches!((n.get(*seed), n.get(*initial)), (Node::Param { decl }, Node::Local { local }) if decl == local)
        {
            return false;
        }
        let mut captured = false;
        temper_tmpl::analysis::walk(self.p, *step, &mut |id| {
            captured |= matches!(n.get(id), Node::Local { local } if local == decl);
        });
        !captured
    }

    // The host supplies an opaque connection type for T. No concrete
    // Temper type can safely stand in for an arbitrary Plug.Conn.
    fn callback_list(
        &self,
        params: &[temper_tmpl::DeclId],
        sig: &temper_tmpl::Signature<'_>,
        binding: &Binding,
    ) -> bool {
        let ([param], [list, arg, rest @ ..]) = (params, sig.params) else {
            return false;
        };
        let types = &self.p.types;
        let [callback] = types.args(*list) else {
            return false;
        };
        let Some(f) = self.host_callback(*callback) else {
            return false;
        };
        self.p.decls.supers(*param).is_empty()
            && self.core_type(*list, "core.type List")
            && match binding {
                Binding::BeforeSend { .. } => {
                    rest.is_empty() && arg == callback && sig.result == *list
                }
                Binding::RunBeforeSend { .. } => {
                    rest.is_empty() && *arg == f.result && sig.result == f.result
                }
                Binding::SendResp { .. } => {
                    let [deliver, notify] = rest else {
                        return false;
                    };
                    *arg == f.result
                        && sig.result == f.result
                        && deliver == callback
                        && self.matches_callback(*notify, &[], TypeId::VOID)
                }
                _ => false,
            }
            && f.params == [f.result]
            && matches!(types.get(f.result), temper_tmpl::TypeData::TypeParam { decl } if decl == *param)
    }

    // Keep the connection and step descriptor distinct. Both are opaque
    // host values, and only the host-supplied callbacks know their layout.
    fn pipeline_signature(
        &self,
        params: &[temper_tmpl::DeclId],
        sig: &temper_tmpl::Signature<'_>,
    ) -> bool {
        let ([conn, step], [initial, steps, halted, invoke]) = (params, sig.params) else {
            return false;
        };
        let types = &self.p.types;
        let [item] = types.args(*steps) else {
            return false;
        };
        let is_param = |ty, param| matches!(types.get(ty), temper_tmpl::TypeData::TypeParam { decl } if decl == param);
        params.iter().all(|&d| self.p.decls.supers(d).is_empty())
            && is_param(*initial, *conn)
            && sig.result == *initial
            && self.core_type(*steps, "core.type List")
            && is_param(*item, *step)
            && self.matches_callback(*halted, &[*initial], TypeId::BOOLEAN)
            && self.matches_callback(*invoke, &[*initial, *item], *initial)
    }

    // Both the entry and the resulting iodata are opaque. The host
    // supplies callbacks for the map, keyword and list representations.
    fn query_encoder_signature(
        &self,
        params: &[temper_tmpl::DeclId],
        sig: &temper_tmpl::Signature<'_>,
    ) -> bool {
        let ([e, i], [TypeId::STRING, entries, omit, name, encode]) = (params, sig.params) else {
            return false;
        };
        let types = &self.p.types;
        let ([entry], [fragment], Some(nullable)) = (
            types.args(*entries),
            types.args(sig.result),
            types.nullable_of(TypeId::STRING),
        ) else {
            return false;
        };
        params.iter().all(|&d| self.p.decls.supers(d).is_empty())
            && self.core_type(*entries, "core.type List")
            && self.core_type(sig.result, "core.type List")
            && matches!(types.get(*entry), temper_tmpl::TypeData::TypeParam {decl} if decl == *e)
            && matches!(types.get(*fragment), temper_tmpl::TypeData::TypeParam {decl} if decl == *i)
            && self.matches_callback(*omit, &[*entry], TypeId::BOOLEAN)
            && self.matches_callback(*name, &[*entry], nullable)
            && self.matches_callback(*encode, &[TypeId::STRING, *entry], *fragment)
    }

    fn generic_map(&self, params: &[temper_tmpl::DeclId], map: TypeId) -> bool {
        let types = &self.p.types;
        let [k, v] = params else {
            return false;
        };
        let [key, value] = types.args(map) else {
            return false;
        };
        let [bound] = self.p.decls.supers(*k) else {
            return false;
        };
        self.core_type(map, "core.type Map")
            && matches!(types.get(*key), temper_tmpl::TypeData::TypeParam {decl} if decl == *k)
            && matches!(types.get(*value), temper_tmpl::TypeData::TypeParam {decl} if decl == *v)
            && self.core_type(*bound, "core.type MapKey")
            && types.args(*bound) == [*key]
            && self.p.decls.supers(*v).is_empty()
    }

    // Plug passes host atoms and arbitrary enumerable entries. The body
    // proof additionally prevents observing keys as strings or indexing a stream.
    fn map_signature(
        &self,
        binding: &Binding,
        params: &[temper_tmpl::DeclId],
        sig: &temper_tmpl::Signature<'_>,
    ) -> bool {
        let types = &self.p.types;
        let map = sig.result;
        let [key, value] = types.args(map) else {
            return false;
        };
        let pairs = |ty| {
            self.core_type(ty, "core.type List")
                && matches!(types.args(ty), [pair] if self.core_type(*pair, "core.type Pair") && types.args(*pair) == [*key,*value])
        };
        self.generic_map(params, map)
            && match (binding, sig.params) {
                (Binding::PlugParsers { .. }, args) => args == [map; 4],
                (Binding::FetchQuery { .. }, [query, existing]) => {
                    *query == map && types.nullable_of(map) == Some(*existing)
                }
                (Binding::ConnSession { .. }, [source, data_key, data, info_key, info]) => {
                    *source == map
                        && data_key == key
                        && data == value
                        && info_key == key
                        && info == value
                }
                (Binding::ConnMap { .. }, [source, a, b]) => {
                    *source == map && a == key && b == value
                }
                (Binding::ConnMap { .. }, [source, entries]) => *source == map && pairs(*entries),
                (Binding::ResponseCookie { .. }, [https, defaults, entries, forced]) => {
                    *https == TypeId::BOOLEAN
                        && *defaults == map
                        && pairs(*entries)
                        && *forced == map
                }
                _ => false,
            }
    }

    // The response attributes and the visible payload are independent
    // opaque types. Only the latter may flow through the lazy loader.
    fn cookie_update_signature(
        &self,
        params: &[temper_tmpl::DeclId],
        sig: &temper_tmpl::Signature<'_>,
    ) -> bool {
        use temper_tmpl::TypeData::TypeParam;
        let types = &self.p.types;
        let pair = types.non_null(sig.result);
        let (
            [a, v],
            [
                response,
                TypeId::STRING,
                attrs,
                TypeId::BOOLEAN,
                TypeId::BOOLEAN,
                load,
                TypeId::BOOLEAN,
                value,
            ],
            [next, visible],
        ) = (params, sig.params, types.args(pair))
        else {
            return false;
        };
        let cookies = types.non_null(*visible);
        params.iter().all(|&d| self.p.decls.supers(d).is_empty())
            && matches!(types.get(*attrs), TypeParam { decl } if decl == *a)
            && matches!(types.get(*value), TypeParam { decl } if decl == *v)
            && types.is_nullable(sig.result)
            && self.core_type(pair, "core.type Pair")
            && response == next
            && self.core_type(*response, "core.type Map")
            && types.args(*response) == [TypeId::STRING, *attrs]
            && types.is_nullable(*visible)
            && self.core_type(cookies, "core.type Map")
            && types.args(cookies) == [TypeId::STRING, *value]
            && self.matches_callback(*load, &[], cookies)
    }

    // Store ids and session values can be arbitrary host terms. The
    // callback and loader must agree on both parts of the returned pair.
    fn session_loader(
        &self,
        params: &[temper_tmpl::DeclId],
        sig: &temper_tmpl::Signature<'_>,
    ) -> bool {
        use temper_tmpl::TypeData::TypeParam;
        let types = &self.p.types;
        let ([id, value], [TypeId::BOOLEAN, fetch, absent, overrides], [key, data]) =
            (params, sig.params, types.args(sig.result))
        else {
            return false;
        };
        let [TypeId::STRING, item] = types.args(*data) else {
            return false;
        };
        params.iter().all(|&d| self.p.decls.supers(d).is_empty())
            && self.matches_callback(*fetch, &[], sig.result)
            && self.core_type(sig.result, "core.type Pair")
            && absent == key
            && overrides == data
            && matches!(types.get(*key), TypeParam {decl} if decl == *id)
            && self.core_type(*data, "core.type Map")
            && matches!(types.get(*item), TypeParam {decl} if decl == *value)
    }

    // The selector receives opaque host atoms, including nil for no change.
    fn session_selector(&self, decl: temper_tmpl::DeclId) -> bool {
        let [param] = self.p.decls.type_params(decl) else {
            return false;
        };
        let Some(sig) = self.p.signature(decl) else {
            return false;
        };
        let [renew, drop, ignore, unchanged, enabled] = sig.params else {
            return false;
        };
        self.p.decls.get(decl).facts.contains(Facts::EXPORTED)
            && self.p.decls.supers(*param).is_empty()
            && !self.effects.needs(decl)
            && !sig.bubbles
            && !sig.optional.iter().any(|&x| x)
            && matches!(self.p.types.get(sig.result), temper_tmpl::TypeData::TypeParam {decl} if decl == *param)
            && [renew, drop, ignore, unchanged]
                .iter()
                .all(|&&ty| ty == sig.result)
            && self.matches_callback(*enabled, &[sig.result], TypeId::BOOLEAN)
    }

    // Only describe values with a known, stable host representation. Propagate
    // an unsupported nested type to the whole spec instead of guessing a shape.
    pub(super) fn host_type(&self, ty: TypeId) -> Option<String> {
        self.host_type_with(ty, &[])
    }

    pub(super) fn host_type_with(
        &self,
        ty: TypeId,
        bindings: &[(TypeId, String)],
    ) -> Option<String> {
        if let Some((_, name)) = bindings.iter().find(|(param, _)| *param == ty) {
            return Some(name.clone());
        }
        match ty {
            TypeId::STRING => return Some("binary()".into()),
            TypeId::BOOLEAN => return Some("boolean()".into()),
            TypeId::INT32 | TypeId::INT64 => return Some("integer()".into()),
            _ => {}
        }
        if let temper_tmpl::TypeData::Nullable(inner) = self.p.types.get(ty) {
            return Some(format!("{} | nil", self.host_type_with(inner, bindings)?));
        }
        match self.p.types.args(ty) {
            [item] if self.core_type(ty, "core.type List") => {
                Some(format!("[{}]", self.host_type_with(*item, bindings)?))
            }
            [left, right] if self.core_type(ty, "core.type Pair") => Some(format!(
                "{{{}, {}}}",
                self.host_type_with(*left, bindings)?,
                self.host_type_with(*right, bindings)?
            )),
            _ => None,
        }
    }

    fn exported_binding(&self, m: &Module, function: &str) -> Result<BindingTarget<'_>, String> {
        self.exported_with_default(m, function, None)
    }

    // A host adapter may opt into a single defaulted slot when it
    // always supplies a non-null value at that position.
    fn exported_with_default(
        &self,
        m: &Module,
        function: &str,
        allowed: Option<usize>,
    ) -> Result<BindingTarget<'_>, String> {
        let (decl, params, body) = m
            .items
            .iter()
            .find_map(|&id| match self.p.nodes.get(id) {
                Node::Function { decl, params, body } if self.p.name(decl) == function => {
                    Some((decl, params, body))
                }
                _ => None,
            })
            .ok_or("expected an exported top-level function")?;
        let sig = self.p.signature(decl).ok_or("missing function signature")?;
        if !self.p.decls.get(decl).facts.contains(Facts::EXPORTED)
            || sig.bubbles
            || sig
                .optional
                .iter()
                .enumerate()
                .any(|(index, &opt)| opt && Some(index) != allowed)
            || self.effects.needs(decl)
        {
            return Err(
                "expected an exported function with required arguments, no bubbles and no mutable heap".into(),
            );
        }
        Ok((decl, params, body, sig))
    }

    fn test_cookie_helpers(
        &self,
        m: &Module,
        helpers: &TestHelpers,
        response: &str,
        marker_types: &str,
        conn_type: &str,
    ) -> Result<String, String> {
        let (delete, _, _, remove) = self.exported_binding(m, &helpers.delete_cookie)?;
        if !self.p.decls.type_params(delete).is_empty()
            || !self.header_list(remove.result)
            || remove.params != [remove.result, TypeId::STRING]
        {
            return Err("expected test cookie deletion (List<Pair<String, String>>, String): List<Pair<String, String>>".into());
        }
        let (init, _, _, setup) = self.exported_binding(m, &helpers.init_session)?;
        if !matches!((self.p.decls.type_params(init), setup.params),
            ([c], [TypeId::BOOLEAN, fetch, fresh, merge]) if self.p.decls.supers(*c).is_empty()
            && matches!(self.p.types.get(setup.result), temper_tmpl::TypeData::TypeParam { decl } if decl == *c)
            && self.matches_callback(*fetch, &[], setup.result)
            && self.matches_callback(*fresh, &[], setup.result)
            && self.matches_callback(*merge, &[setup.result], setup.result))
        {
            return Err(
                "expected generic test session setup with fetch, fresh and merge callbacks".into(),
            );
        }
        // The owning fetch_cookies binding has already checked this exact overlay.
        let (overlay, _, _, _) = self.exported_binding(m, response)?;
        let target = |decl| format!("{}.{}", self.root, self.names.get(decl));
        Ok(
            connection_template(include_str!("test_cookie_helpers.ex"), conn_type)
                .trim_end()
                .replace("Temper.Connection", &helpers.connection)
                .replace("Temper.Portable.delete_request_cookie", &target(delete))
                .replace("Temper.Portable.response_cookies", &target(overlay))
                .replace("Temper.Portable.init_test_session", &target(init))
                .replace(":temper_unfetched_types", marker_types),
        )
    }

    // Return the only field value that can require work, plus the hit
    // block. A miss must return the original parameter without any effects.
    fn field_guard(
        &self,
        param: temper_tmpl::NodeId,
        body: temper_tmpl::NodeId,
    ) -> Option<(String, temper_tmpl::NodeId)> {
        use Node::*;
        let n = &self.p.nodes;
        let [stmt] = n.kids(body) else { return None };
        let Param { decl } = n.get(param) else {
            return None;
        };
        let If {
            cond,
            then,
            els: Some(other),
        } = n.get(*stmt)
        else {
            return None;
        };
        let (test, hit, miss) = match n.get(cond) {
            Op { op, args, .. } if op.info()?.name == "Boolean.not" => {
                let [inner] = n.list(args) else { return None };
                (*inner, other, then)
            }
            _ => (cond, then, other),
        };
        let Op { op, args, .. } = n.get(test) else {
            return None;
        };
        let [left, right] = n.list(args) else {
            return None;
        };
        let (Local { local }, StringLit { value }) = (n.get(*left), n.get(*right)) else {
            return None;
        };
        if op.info()?.name != "String.eq" || local != decl {
            return None;
        }
        let [stmt] = n.kids(miss) else { return None };
        let Return { value: Some(expr) } = n.get(*stmt) else {
            return None;
        };
        if !matches!(n.get(expr), Local { local } if local == decl) {
            return None;
        }
        Some((crate::translate::string(self.p.strings.get(value)), hit))
    }

    fn binding(
        &self,
        m: &Module,
        function: &str,
        binding: &Binding,
        marker_types: &str,
        application: Option<&PlugApplication>,
        profile: Connection<'_>,
    ) -> Result<(String, usize, String), String> {
        let replacement = application.is_some_and(|app| app.replace_plug);
        let module_name = |name: &str| binding_module(name, replacement);
        let conn_type = profile.module;
        let wrapper_types = |wrapper: &str| {
            if wrapper == "Plug.Conn.WrapperError" {
                "[Plug.Conn.WrapperError]".to_owned()
            } else {
                format!("[{wrapper}, Plug.Conn.WrapperError]")
            }
        };
        let cookie_cache = |fallback: &str| match application {
            Some(config) => format!("cache: {}", config.keys),
            None => format!("{fallback}: Plug.Keys"),
        };
        let exported = |function: &str| self.exported_binding(m, function);
        // Both session adapters accept opaque host terms. Require a direct
        // lookup to keep the distinction between a missing key and stored nil.
        let session_lookup = |name: Option<&str>| -> Result<String, String> {
            let Some(name) = name else {
                return Ok("Map.get".to_owned());
            };
            let (decl, params, body, sig) = exported(name)?;
            if !matches!(sig.params, [map, key, fallback]
                        if self.generic_map(self.p.decls.type_params(decl), *map)
                            && self.p.types.args(*map) == [*key, *fallback]
                            && sig.result == *fallback)
                || !self.direct_map_lookup(params, body)
            {
                return Err(format!(
                    "expected a generic session map lookup using getOr for {name}"
                ));
            }
            Ok(format!("{}.{}", self.root, self.names.get(decl)))
        };
        let path_splitter = |split: &str| -> Result<String, String> {
            let (path, _, _, parts) = exported(split)?;
            if !self.p.decls.type_params(path).is_empty()
                || parts.params != [TypeId::STRING]
                || !self.core_type(parts.result, "core.type List")
                || self.p.types.args(parts.result) != [TypeId::STRING]
            {
                return Err("expected test path splitter (String): List<String>".into());
            }
            Ok(format!("{}.{}", self.root, self.names.get(path)))
        };
        let media_predicate = |name: &str, kind: &str| -> Result<String, String> {
            let (accept, _, _, predicate) = exported(name)?;
            if !self.p.decls.type_params(accept).is_empty()
                || predicate.params != [TypeId::STRING; 2]
                || predicate.result != TypeId::BOOLEAN
            {
                return Err(format!(
                    "expected {kind} predicate (String, String): Boolean"
                ));
            }
            Ok(format!("{}.{}", self.root, self.names.get(accept)))
        };
        let (decl, params, body, sig) = exported(function)?;
        if !matches!(
            binding,
            Binding::BeforeSend { .. }
                | Binding::RunBeforeSend { .. }
                | Binding::SendResp { .. }
                | Binding::PlugRun { .. }
                | Binding::AdapterQuery { .. }
                | Binding::MediaType { .. }
                | Binding::PlugParsers { .. }
                | Binding::JsonParser { .. }
                | Binding::PlugBuilder { .. }
                | Binding::Router { .. }
                | Binding::RouterUtils { .. }
                | Binding::Upload { .. }
                | Binding::MultipartParser { .. }
                | Binding::FormParser { .. }
                | Binding::QueryPair { .. }
                | Binding::QueryEncoder { .. }
                | Binding::QueryDecoder { .. }
                | Binding::FetchQuery { .. }
                | Binding::ServerPush { .. }
                | Binding::Inform { .. }
                | Binding::TestConnection { .. }
                | Binding::TestTransport { .. }
                | Binding::AdapterConn { .. }
                | Binding::UpgradeAdapter { .. }
                | Binding::MultipartBuilder { .. }
                | Binding::CsrfProtection { .. }
                | Binding::CsrfState { .. }
                | Binding::MultipartContent { .. }
                | Binding::MultipartHeaders { .. }
                | Binding::MultipartBody { .. }
                | Binding::MultipartReader { .. }
                | Binding::ReadBody { .. }
                | Binding::ErrorHandler { .. }
                | Binding::ExceptionWrapper { .. }
                | Binding::Logger { .. }
                | Binding::Telemetry { .. }
                | Binding::BasicAuth { .. }
                | Binding::RequestId { .. }
                | Binding::PlugSsl { .. }
                | Binding::RewriteOn { .. }
                | Binding::ModuleResolver { .. }
                | Binding::CookieStore { .. }
                | Binding::EtsStore { .. }
                | Binding::PlugSession { .. }
                | Binding::ConnMap { .. }
                | Binding::ConnSession { .. }
                | Binding::ResponseCookie { .. }
        ) && !self.p.decls.type_params(decl).is_empty()
        {
            return Err("expected a non-generic function".into());
        }
        let name = self.names.get(decl);
        let target = format!("{}.{name}", self.root);
        let opaque = |ty, param| {
            self.p.decls.supers(param).is_empty()
                && matches!(self.p.types.get(ty), temper_tmpl::TypeData::TypeParam { decl } if decl == param)
        };
        let check_state = |policy: &Option<String>,
                           expected: &str,
                           actual: &str|
         -> Result<String, String> {
            let Some(name) = policy else {
                // Older manifests checked the state directly in the host.
                return Ok(format!(
                    r#"if {actual} != {expected} do
  raise ArgumentError, "cannot send/change response from run_before_send callback"
end"#
                ));
            };
            let (func, _, _, sig) = exported(name)?;
            if !matches!((self.p.decls.type_params(func), sig.params),
                ([t], [before, after, same]) if opaque(*before, *t) && before == after
                && self.matches_callback(*same, &[*before, *before], TypeId::BOOLEAN)
                && self.p.types.nullable_of(TypeId::STRING) == Some(sig.result))
            {
                return Err(
                    "expected state_error policy <T>(T, T, fn (T, T): Boolean): String?".into(),
                );
            }
            Ok(format!(
                "case {}.{}({expected}, {actual}, &Kernel.===/2) do\n  nil -> :ok\n  message -> raise ArgumentError, message\nend",
                self.root,
                self.names.get(func)
            ))
        };
        let parser_errors = |template: String,
                             errors: Option<&ReadErrors>,
                             policy: Option<&str>|
         -> Result<String, String> {
            let bad = errors.map_or("Plug.BadRequestError", |e| e.bad_request.as_str());
            let timeout = errors.map_or("Plug.TimeoutError", |e| e.timeout.as_str());
            let helper = if let Some(policy) = policy {
                let (func, _, _, sig) = exported(policy)?;
                if !matches!((self.p.decls.type_params(func), sig.params),
                    ([r, t], [reason, sentinel, slow, invalid, same])
                    if opaque(*reason, *r) && reason == sentinel && opaque(*slow, *t)
                    && slow == invalid && sig.result == *slow
                    && self.matches_callback(*same, &[*reason, *reason], TypeId::BOOLEAN))
                {
                    return Err(
                        "expected read failure policy <R, T>(R, R, T, T, fn (R, R): Boolean): T"
                            .into(),
                    );
                }
                format!(
                    "defp read_error(reason) do\n  raise {}.{}(reason, :timeout, {timeout}, {bad}, &Kernel.===/2)\nend",
                    self.root,
                    self.names.get(func)
                )
            } else {
                format!(
                    "defp read_error(:timeout), do: raise {timeout}\ndefp read_error(_), do: raise({bad})"
                )
            };
            Ok(format!("{}\n\n{helper}", template.trim_end()))
        };
        let (inputs, update) = match binding {
            Binding::PlugApplication(_) | Binding::ConnectionStruct { .. } => {
                unreachable!("handled separately")
            }
            Binding::ResponseHeader {
                name,
                header,
                default,
                ..
            } => {
                check_name(name)?;
                if header.is_empty()
                    || !header.bytes().all(|byte| {
                        byte.is_ascii_lowercase()
                            || byte.is_ascii_digit()
                            || b"!#$%&'*+-.^_`|~".contains(&byte)
                    })
                {
                    return Err("expected a lowercase HTTP header token".into());
                }
                if !matches!(sig.params, [TypeId::STRING, option]
                    if self.p.types.nullable_of(TypeId::STRING) == Some(*option))
                    || sig.result != TypeId::STRING
                {
                    return Err("expected (String, String?) returning String".into());
                }
                // Dispatch on the formatter arguments before invoking the
                // setter. Explicit nil must bypass the omitted-argument default.
                let header = crate::translate::string(header);
                let default = crate::translate::string(default);
                let [first, second] = self.p.nodes.list(params) else {
                    return Err("expected two formatter parameters".into());
                };
                let param = |id| match self.p.nodes.get(id) {
                    Node::Param { decl } => Ok(self.names.get(decl)),
                    _ => Err("invalid formatter parameter"),
                };
                let (value, option) = (param(*first)?, param(*second)?);
                let (value, option) = if [value, option]
                    .iter()
                    .any(|&arg| arg == "conn" || arg.starts_with('_'))
                {
                    ("value", "option")
                } else {
                    (value, option)
                };
                let text = format!(
                    r"@spec {name}({conn_type}.t(), binary(), binary() | nil) :: {conn_type}.t()
def {name}(conn, {value}, {option} \\ {default})
    when is_binary({value}) and (is_binary({option}) or is_nil({option})) do
  put_resp_header(conn, {header}, {target}({value}, {option}))
end"
                );
                return Ok((name.clone(), 3, text));
            }
            Binding::UpdateHeader { field, .. }
            | Binding::PrependHeaders { field, .. }
            | Binding::PutHeader { field, .. } => {
                let side = match field.as_str() {
                    "req_headers" => "req",
                    "resp_headers" => "resp",
                    _ => return Err("expected req_headers or resp_headers".into()),
                };
                if matches!(binding, Binding::UpdateHeader { .. }) {
                    let valid = matches!(sig.params, [headers, TypeId::STRING, TypeId::STRING, callback]
                        if self.header_list(*headers) && sig.result == TypeId::STRING
                        && self.matches_callback(*callback, &[TypeId::STRING], TypeId::STRING));
                    if !valid {
                        return Err("expected header list, key, initial value and a String to String callback returning a String".into());
                    }
                    let name = format!("update_{side}_header");
                    let guard = unsent_guard(profile, &name, 3);
                    let text = format!(
                        "@spec {name}({conn_type}.t(), binary(), binary(), (binary() -> binary())) :: {conn_type}.t()
{guard}def {name}(%{conn_type}{{}} = conn, key, initial, transform)
    when is_binary(key) and is_binary(initial) and is_function(transform, 1) do
  value = {target}(conn.{field}, key, initial, transform)
  put_{side}_header(conn, key, value)
end"
                    );
                    return Ok((name, 4, text));
                }
                if matches!(binding, Binding::PutHeader { .. }) {
                    if !self.header_list(sig.result)
                        || sig.params != [sig.result, TypeId::STRING, TypeId::STRING]
                        || !self.pair_store(params, body)
                    {
                        return Err("expected first-match replacement and append on List<Pair<String, String>>".into());
                    }
                    let name = format!("put_{side}_header");
                    let merge = format!("merge_{field}");
                    let single_guard = unsent_guard(profile, &name, 2);
                    let merge_guard = unsent_guard(profile, &merge, 1);
                    // Validate in the reducer so a failed entry never pulls
                    // another item from a potentially effectful enumerable.
                    let text = format!("@spec {name}({conn_type}.t(), binary(), binary()) :: {conn_type}.t()
{single_guard}def {name}(%{conn_type}{{}} = conn, key, value) when is_binary(key) and is_binary(value) do
  check_{side}_header!(conn.adapter, key, value)
  %{{conn | {field}: {target}(conn.{field}, key, value)}}
end

@spec {merge}({conn_type}.t(), Enum.t()) :: {conn_type}.t()
{merge_guard}def {merge}(conn, headers) when headers == %{{}}, do: conn

def {merge}(%{conn_type}{{}} = conn, headers) do
  updated = Enum.reduce(headers, conn.{field}, fn {{key, value}}, current when is_binary(key) and is_binary(value) ->
    check_{side}_header!(conn.adapter, key, value)
    {target}(current, key, value)
  end)

  %{{conn | {field}: updated}}
end");
                    return Ok((name, 3, text));
                }
                let n = &self.p.nodes;
                let [current, incoming] = n.list(params) else {
                    return Err("expected current and incoming header lists".into());
                };
                // Plug skips non-pairs during validation but keeps them in the
                // concatenation. Only expose these lists to a proven pure append.
                if !self.header_list(sig.result)
                    || sig.params != [sig.result, sig.result]
                    || !self
                        .concat_operands(n.kids(body))
                        .is_some_and(|(left, right)| {
                            matches!(n.get(*current), Node::Param { decl } if decl == right)
                                && matches!((n.get(*incoming), n.get(left)),
                                (Node::Param { decl }, Node::Local { local }) if decl == local)
                        })
                {
                    return Err(
                        "expected incoming ++ current on two List<Pair<String, String>> arguments"
                            .into(),
                    );
                }
                let name = format!("prepend_{field}");
                let guard = unsent_guard(profile, &name, 1);
                let text = format!(
                    "@spec {name}({conn_type}.t(), {conn_type}.headers()) :: {conn_type}.t()
{guard}def {name}(%{conn_type}{{}} = conn, headers) when is_list(headers) do
  for {{key, value}} <- headers, reduce: :ok do
    _ -> check_{side}_header!(conn.adapter, key, value)
  end

  %{{conn | {field}: {target}(conn.{field}, headers)}}
end"
                );
                return Ok((name, 2, text));
            }
            Binding::ConnMap { field, .. } => {
                if !self.map_signature(binding, self.p.decls.type_params(decl), &sig) {
                    return Err(
                        "expected a generic Map<K, V> update with K extends MapKey<K>".into(),
                    );
                }
                let operation = self
                    .map_update(params, body)
                    .ok_or("expected a single map insertion or an unmodified entry fold")?;
                let name = match (field.as_str(), operation) {
                    ("assigns", MapUpdate::Put) => "assign",
                    ("assigns", MapUpdate::Merge) => "merge_assigns",
                    ("private", MapUpdate::Put) => "put_private",
                    ("private", MapUpdate::Merge) => "merge_private",
                    _ => {
                        return Err(
                            "expected assigns or private as the connection map field".into()
                        );
                    }
                };
                let (args, guard, types) = match operation {
                    MapUpdate::Put => ("key, value", " when is_atom(key)", "atom(), term()"),
                    MapUpdate::Merge => ("entries", "", "Enumerable.t()"),
                    MapUpdate::PutNew | MapUpdate::Delete | MapUpdate::Overlay => {
                        return Err("unsupported connection map update".into());
                    }
                };
                let text = format!(
                    "@spec {name}({conn_type}.t(), {types}) :: {conn_type}.t()\ndef {name}(%{conn_type}{{}} = conn, {args}){guard} do\n  %{{conn | {field}: {target}(conn.{field}, {args})}}\nend"
                );
                return Ok((name.into(), sig.params.len(), text));
            }
            Binding::AdapterQuery { callback, .. } => {
                let optional = match callback.as_str() {
                    "get_peer_data" | "get_http_protocol" => false,
                    "get_sock_data" | "get_ssl_data" => true,
                    _ => return Err("expected a Plug metadata callback".into()),
                };
                if !self.forwards_query(self.p.decls.type_params(decl), &sig, params, body) {
                    return Err(
                        "expected a single query of the original opaque adapter state".into(),
                    );
                }
                let call = format!("adapter.{callback}(state)");
                let expr = if optional {
                    format!(
                        "if function_exported?(adapter, :{callback}, 1) do\n  {call}\nelse\n  raise \"{callback} not supported by #{{inspect(adapter)}}\"\nend"
                    )
                } else {
                    call
                };
                let result = callback.strip_prefix("get_").unwrap();
                let adapter = profile
                    .native_types
                    .and_then(|providers| providers.owner("Plug.Conn.Adapter"))
                    .unwrap_or("Plug.Conn.Adapter");
                let text = format!(
                    "@spec {callback}({conn_type}.t()) :: {adapter}.{result}()\ndef {callback}(%{conn_type}{{adapter: {{adapter, state}}}}) do\n{}\nend",
                    indent(&expr)
                );
                return Ok((callback.clone(), 1, text));
            }
            Binding::PlugParsers {
                resolve,
                unsupported_media,
                too_large,
                connection,
                form_parser,
                media,
                steps,
                methods,
                accepts,
                ..
            } => {
                if !self.map_signature(binding, self.p.decls.type_params(decl), &sig) {
                    return Err(
                        "expected four maps with the same generic key and value types".into(),
                    );
                }
                let (method, _, _, m_sig) = exported(methods)?;
                if !self.p.decls.type_params(method).is_empty()
                    || m_sig.params != [TypeId::STRING]
                    || m_sig.result != TypeId::BOOLEAN
                {
                    return Err("expected methods(String): Boolean".into());
                }
                let (accept, _, _, a_sig) = exported(accepts)?;
                if !self.p.decls.type_params(accept).is_empty()
                    || a_sig.result != TypeId::BOOLEAN
                    || !matches!(a_sig.params,[TypeId::STRING,TypeId::STRING,list] if self.core_type(*list,"core.type List") && self.p.types.args(*list)==[TypeId::STRING])
                {
                    return Err("expected accepts(String, String, List<String>): Boolean".into());
                }
                let (step, params, body, s_sig) = exported(steps)?;
                if !self.pipeline_signature(self.p.decls.type_params(step), &s_sig) {
                    return Err(
                        "expected generic parser steps with stop and update callbacks".into(),
                    );
                }
                let traversal = self
                    .callback_fold(params, body)
                    .ok_or("expected ordered parser steps with early termination")?
                    .emit(
                        "defp",
                        "try_parsers",
                        &["media"],
                        "not match?({:next, _}, current)",
                        "invoke_parser(current, step, media)",
                    );
                let resolver = if let Some(name) = resolve {
                    let (resolver, _, _, signature) = exported(name)?;
                    if !matches!((self.p.decls.type_params(resolver), signature.params),
                        ([t], [TypeId::STRING, original, json, multipart, form, upper, expand])
                        if opaque(signature.result, *t)
                        && [*original, *json, *multipart, *form] == [signature.result; 4]
                        && self.matches_callback(*upper, &[TypeId::STRING], TypeId::STRING)
                        && self.matches_callback(*expand, &[TypeId::STRING], signature.result))
                    {
                        return Err("expected a parser resolver with four opaque modules, uppercase and expansion callbacks".into());
                    }
                    format!(
                        r#"defp parser_module(name) do
  {}.{}(
    Atom.to_string(name), name, :temper_json, :temper_multipart, :temper_form,
    &String.upcase/1, &Module.concat(Plug.Parsers, &1)
  )
end"#,
                        self.root,
                        self.names.get(resolver)
                    )
                } else {
                    include_str!("legacy_parser_module.ex")
                        .trim_end()
                        .to_owned()
                };
                let code = profile
                    .parser_contract(media)
                    .replace(":temper_parser_module", &resolver)
                    .trim_end()
                    .replace(
                        "Temper.Connection.fetch_query_params",
                        &format!("{connection}.fetch_query_params"),
                    )
                    .replace(
                        ":temper_too_large",
                        too_large
                            .as_deref()
                            .unwrap_or("Plug.Parsers.RequestTooLargeError"),
                    )
                    .replace(
                        ":temper_unsupported_media",
                        unsupported_media
                            .as_deref()
                            .unwrap_or("Plug.Parsers.UnsupportedMediaTypeError"),
                    )
                    .replace(":temper_form", form_parser)
                    .replace(
                        "Temper.Media.content_type",
                        &format!("{media}.content_type"),
                    )
                    .replace("Temper.Portable.parser_params", &target)
                    .replace(
                        "Temper.Portable.parses_body",
                        &format!("{}.{}", self.root, self.names.get(method)),
                    )
                    .replace(
                        "Temper.Portable.accepts_media",
                        &format!("{}.{}", self.root, self.names.get(accept)),
                    )
                    .replace(":temper_unfetched_types", marker_types);
                return Ok(("call".into(), 2, format!("{code}\n\n{traversal}")));
            }
            Binding::JsonParser {
                parse_error,
                read_errors,
                read_failure,
                connection,
                accepts,
                ..
            } => {
                let types = &self.p.types;
                if !matches!((self.p.decls.type_params(decl),sig.params),
                    ([param],[value,TypeId::BOOLEAN,TypeId::BOOLEAN,wrap])
                    if self.p.decls.supers(*param).is_empty() && sig.result == *value
                    && matches!(types.get(*value),temper_tmpl::TypeData::TypeParam{decl} if decl == *param)
                    && self.matches_callback(*wrap, &[*value], *value))
                {
                    return Err(
                        "expected JSON nesting policy <T>(T, Boolean, Boolean, fn (T): T): T"
                            .into(),
                    );
                }
                let code = include_str!("json_parser.ex")
                    .replace("Temper.Connection", connection)
                    .replace("Temper.Portable.json_params", &target)
                    .replace(
                        "Temper.Portable.accepts_json",
                        &media_predicate(accepts, "JSON")?,
                    );
                let code = parser_errors(code, read_errors.as_ref(), read_failure.as_deref())?
                    .replace(
                        ":temper_parse_error",
                        parse_error.as_deref().unwrap_or("Plug.Parsers.ParseError"),
                    );
                return Ok(("parse".into(), 5, code));
            }
            Binding::PlugStatic {
                reserved,
                delimiter,
                variant,
                cache,
                match_etag,
                range,
                connection,
                utils,
                router_utils,
                ..
            } => {
                if !matches!(sig.params,[TypeId::STRING,path,mount,only,prefixes]
                    if [*path,*mount,*only,*prefixes].iter().all(|&t|t==sig.result)
                    && self.core_type(sig.result,"core.type List") && self.p.types.args(sig.result)==[TypeId::STRING])
                {
                    return Err("expected static path selector with four string lists".into());
                }
                let (check, params, body, signature) = exported(reserved)?;
                let n = &self.p.nodes;
                let valid = matches!((n.list(params),n.kids(body)),([arg],[stmt])
                    if self.membership_literals(*stmt).is_some_and(|(subject,literals)|
                        matches!(n.get(*arg),Node::Param{decl} if decl==subject)
                        && literals.len()==3 && ["",".",".."].iter().all(|&part| literals.iter().any(|&id|
                            matches!(n.get(id),Node::StringLit{value} if self.p.strings.get(value)==part)))));
                if !valid
                    || !self.p.decls.type_params(check).is_empty()
                    || signature.params != [TypeId::STRING]
                    || signature.result != TypeId::BOOLEAN
                {
                    return Err(
                        "expected static segment predicate for empty, dot and double dot".into(),
                    );
                }
                let separators = self.delimiter_predicate(m, delimiter, &["/", "\\", ":", "\0"])?;
                let (select, _, _, choice) = exported(variant)?;
                let result = self.p.types.non_null(choice.result);
                if !matches!((self.p.decls.type_params(select),choice.params),
                    ([c,t],[TypeId::BOOLEAN,variants,accepted,coding,probe])
                    if opaque(result,*t) && result != choice.result && *accepted == sig.result
                    && self.core_type(*variants,"core.type List")
                    && matches!(self.p.types.args(*variants),[item] if opaque(*item,*c)
                        && self.matches_callback(*coding,&[*item],TypeId::STRING)
                        && self.matches_callback(*probe,&[*item],choice.result)))
                {
                    return Err(
                        "expected static variant selector with coding and nullable probe callbacks"
                            .into(),
                    );
                }
                let (policy, _, _, action) = exported(cache)?;
                if !matches!((self.p.decls.type_params(policy),action.params),
                    ([t],[TypeId::STRING,TypeId::BOOLEAN,TypeId::BOOLEAN,a,b,c])
                    if opaque(action.result,*t) && [*a,*b,*c]==[action.result;3])
                {
                    return Err("expected static cache selector with three opaque results".into());
                }
                let (interval, _, _, bounds) = exported(range)?;
                if !matches!((self.p.decls.type_params(interval),bounds.params),
                    ([t],[TypeId::INT64,TypeId::INT64,last,TypeId::BOOLEAN,whole,partial])
                    if self.p.types.nullable_of(TypeId::INT64)==Some(*last)
                    && opaque(bounds.result,*t) && *whole==bounds.result
                    && self.matches_callback(*partial,&[TypeId::INT64;2],bounds.result))
                {
                    return Err("expected static range with inclusive Int64 endpoints".into());
                }
                let portable = |d| format!("{}.{}", self.root, self.names.get(d));
                let matches_tag = if let Some(name) = match_etag {
                    let (matcher, _, _, predicate) = exported(name)?;
                    if !self.p.decls.type_params(matcher).is_empty()
                        || predicate.params != [sig.result, TypeId::STRING]
                        || predicate.result != TypeId::BOOLEAN
                    {
                        return Err(
                            "expected static ETag matcher (List<String>, String): Boolean".into(),
                        );
                    }
                    format!("{}(validators, tag)", portable(matcher))
                } else {
                    "tag in validators".to_owned()
                };
                let code = profile
                    .template(include_str!("static.ex"))
                    .trim_end()
                    .replace("Temper.Portable.static_path", &target)
                    .replace("Temper.Portable.invalid_static_segment", &portable(check))
                    .replace("Temper.Portable.static_delimiter", &separators)
                    .replace("Temper.Portable.static_variant", &portable(select))
                    .replace("Temper.Portable.static_cache", &portable(policy))
                    .replace("Temper.Portable.match_etag(validators, tag)", &matches_tag)
                    .replace("Temper.Portable.static_range", &portable(interval))
                    .replace("Temper.RouterUtils", router_utils)
                    .replace("Temper.Connection", connection)
                    .replace("Temper.Utils", utils);
                return Ok(("call".into(), 2, code));
            }
            Binding::PlugBuilder { connection, .. } => {
                if !matches!((self.p.decls.type_params(decl),sig.params),
                    ([s,a], [steps,initial,TypeId::BOOLEAN,classify,local,eager,lazy])
                        if opaque(sig.result,*a) && *initial==sig.result
                        && self.core_type(*steps,"core.type List")
                        && matches!(self.p.types.args(*steps),[step] if opaque(*step,*s)
                            && self.matches_callback(*classify,&[*step],TypeId::BOOLEAN)
                            && [*local,*eager,*lazy].iter().all(|&cb|
                                self.matches_callback(cb,&[*step,*initial],sig.result))))
                {
                    return Err("expected builder fold with distinct step and syntax types and three emitters".into());
                }
                let code = profile
                    .contract(include_str!("builder.ex"))
                    .trim_end()
                    .replace("Temper.Portable.compile_pipeline", &target)
                    .replace("Temper.Connection", connection);
                return Ok(("compile".into(), 3, code));
            }
            Binding::Router {
                builder,
                nested,
                utils,
                connection,
                forward,
                wrapper,
                ..
            } => {
                if !matches!((self.p.decls.type_params(decl),sig.params),
                    ([t],[methods,any,single,multiple]) if opaque(sig.result,*t) && *any==sig.result
                    && self.core_type(*methods,"core.type List") && self.p.types.args(*methods)==[TypeId::STRING]
                    && self.matches_callback(*single,&[TypeId::STRING],sig.result)
                    && self.matches_callback(*multiple,&[*methods],sig.result))
                {
                    return Err(
                        "expected route methods with wildcard, single and multiple cases".into(),
                    );
                }
                let (path, _, _, policy) = exported(nested)?;
                if !self.p.decls.type_params(path).is_empty()
                    || policy.result != TypeId::STRING
                    || !matches!(policy.params,[base,TypeId::STRING] if self.p.types.nullable_of(TypeId::STRING)==Some(*base))
                {
                    return Err("expected nested route (String?, String): String".into());
                }
                let code = connection_template(include_str!("router.ex"), conn_type)
                    .trim_end()
                    .replace(
                        "use Plug.Builder",
                        &format!("use {}", builder.as_deref().unwrap_or("Plug.Builder")),
                    )
                    .replace("Temper.Portable.route_methods", &target)
                    .replace(
                        "Temper.Portable.nested_route",
                        &format!("{}.{}", self.root, self.names.get(path)),
                    )
                    .replace("Temper.Utils", utils)
                    .replace("Temper.Connection", connection)
                    .replace("Temper.Forward", forward)
                    .replace("Temper.Wrapper", wrapper)
                    .replace(":temper_unfetched_types", marker_types);
                return Ok(("match_path".into(), 1, code));
            }
            Binding::RouterUtils {
                host,
                split,
                forward,
                wrapper,
                ..
            } => {
                if !matches!((self.p.decls.type_params(decl),sig.params),
                    ([t],[TypeId::STRING,TypeId::BOOLEAN,literal,capture,invalid]) if opaque(sig.result,*t) && *literal==sig.result
                    && self.matches_callback(*capture,&[TypeId::STRING,TypeId::STRING,TypeId::STRING,TypeId::BOOLEAN],sig.result)
                    && self.matches_callback(*invalid,&[TypeId::STRING,TypeId::STRING,TypeId::BOOLEAN],sig.result))
                {
                    return Err("expected route segment with capture and invalid callbacks".into());
                }
                let (policy, _, _, action) = exported(host)?;
                if !matches!((self.p.decls.type_params(policy),action.params),
                    ([t],[value,last,wildcard,prefix,exact]) if self.p.types.nullable_of(TypeId::STRING)==Some(*value)
                    && self.matches_callback(*last,&[TypeId::STRING],*value)
                    && opaque(action.result,*t) && *wildcard==action.result
                    && [*prefix,*exact].iter().all(|&cb|self.matches_callback(cb,&[TypeId::STRING],action.result)))
                {
                    return Err(
                        "expected route host with grapheme, prefix and exact callbacks".into(),
                    );
                }
                let code = profile
                    .template(include_str!("router_utils.ex"))
                    .trim_end()
                    .replace("Temper.Portable.route_segment", &target)
                    .replace(
                        "Temper.Portable.route_host",
                        &format!("{}.{}", self.root, self.names.get(policy)),
                    )
                    .replace("Temper.Portable.split_path", &path_splitter(split)?)
                    .replace("Temper.Forward", forward)
                    .replace("Temper.Wrapper", wrapper);
                return Ok(("split".into(), 1, code));
            }
            Binding::Upload {
                transfer,
                upload_error,
                ..
            } => {
                if !matches!((self.p.decls.type_params(decl), sig.params),
                    ([t], [create, exhausted]) if opaque(sig.result, *t)
                    && self.p.types.nullable_of(sig.result).is_some_and(|nullable|
                        self.matches_callback(*create, &[TypeId::INT32], nullable))
                    && self.matches_callback(*exhausted, &[TypeId::INT32], sig.result))
                {
                    return Err("expected upload reservation with nullable attempt and exhaustion callbacks".into());
                }
                let (policy, _, _, action) = exported(transfer)?;
                if !matches!((self.p.decls.type_params(policy), action.params),
                    ([p,r], [owner,from,to,same,unknown,unchanged,moved])
                    if opaque(*from, *p) && *to == *from
                    && self.p.types.nullable_of(*from) == Some(*owner)
                    && opaque(action.result, *r) && *unknown == action.result && *unchanged == action.result
                    && self.matches_callback(*same, &[*from, *from], TypeId::BOOLEAN)
                    && self.matches_callback(*moved, &[*from, *from], action.result))
                {
                    return Err(
                        "expected upload transfer with opaque owners and distinct result type"
                            .into(),
                    );
                }
                let code = include_str!("upload.ex")
                    .trim_end()
                    .replace("# :temper_host_upload\n", if replacement { "" } else {
                        "def give_away(%{__struct__: Plug.Upload, path: path}, to, from), do: give_away(path, to, from)\n"
                    })
                    .replace("Temper.Portable.reserve_upload", &target)
                    .replace(
                        "Temper.Portable.transfer_upload",
                        &format!("{}.{}", self.root, self.names.get(policy)),
                    );
                let code = code.replace(
                    ":temper_upload_error",
                    upload_error.as_deref().unwrap_or("Plug.UploadError"),
                );
                return Ok(("random_file".into(), 1, code));
            }
            Binding::MultipartParser {
                parse_error,
                native_upload,
                upload,
                connection,
                utils,
                query_module,
                accepts,
                budget,
                consume,
                params: converter,
                reader,
                ..
            } => {
                let types = &self.p.types;
                if !matches!((self.p.decls.type_params(decl),sig.params),
                    ([param],[raw,field,skip,file]) if self.p.decls.supers(*param).is_empty()
                    && matches!(types.get(*skip),temper_tmpl::TypeData::TypeParam{decl} if decl == *param)
                    && *skip == sig.result && types.nullable_of(TypeId::STRING) == Some(*raw)
                    && self.matches_callback(*field,&[*raw],sig.result) && self.matches_callback(*file,&[TypeId::STRING,TypeId::STRING,TypeId::BOOLEAN],sig.result))
                {
                    return Err("expected a multipart disposition with nullable field name, opaque skip and file callback".into());
                }
                let predicate = media_predicate(accepts, "multipart")?;
                let (budget, _, _, check) = exported(budget)?;
                if !self.p.decls.type_params(budget).is_empty()
                    || check.params != [TypeId::INT64, TypeId::BOOLEAN]
                    || check.result != TypeId::BOOLEAN
                {
                    return Err(
                        "expected multipart budget predicate (Int64, Boolean): Boolean".into(),
                    );
                }
                let (consumer, _, _, stream) = exported(consume)?;
                if !matches!((self.p.decls.type_params(consumer), stream.params),
                    ([state, chunk], [initial, read, remaining, append, discard, more])
                    if opaque(*initial, *state) && stream.result == *initial
                    && matches!(self.host_callback(*read), Some(callback)
                        if opaque(callback.result, *chunk)
                        && callback.params == [*initial]
                        && self.matches_callback(*remaining, &[callback.result], TypeId::INT64)
                        && self.matches_callback(*append, &[callback.result], *initial)
                        && self.matches_callback(*discard, &[callback.result], *initial)
                        && self.matches_callback(*more, &[callback.result], TypeId::BOOLEAN)))
                {
                    return Err("expected multipart consumer with opaque state and chunk, remaining budget, append, discard and continuation callbacks".into());
                }
                let (convert, _, _, fold) = exported(converter)?;
                if !matches!((self.p.decls.type_params(convert), fold.params),
                    ([p, d], [parts, initial, name, add])
                    if self.core_type(*parts, "core.type List")
                    && opaque(*initial, *d) && fold.result == *initial
                    && matches!(types.args(*parts), [part] if opaque(*part, *p)
                        && types.nullable_of(TypeId::STRING).is_some_and(|nullable|
                            self.matches_callback(*name, &[*part], nullable))
                        && self.matches_callback(*add, &[*initial, TypeId::STRING, *part], *initial)))
                {
                    return Err("expected multipart parameter fold with opaque parts, nullable names and decoder accumulator".into());
                }
                // The matching multipart_reader checks the full loop signature and body.
                let (read, _, _, _) = exported(reader)?;
                let value = if *native_upload {
                    upload
                        .as_deref()
                        .ok_or("native_upload requires an upload binding")?
                } else {
                    "Plug.Upload"
                };
                let code = include_str!("multipart_parser.ex")
                    .trim_end()
                    .replace(
                        "Plug.Upload.random_file!",
                        &format!(
                            "{}.random_file!",
                            upload.as_deref().unwrap_or("Plug.Upload")
                        ),
                    )
                    .replace("%Plug.Upload{", &format!("%{value}{{"))
                    .replace(
                        "Temper.Portable.multipart_params",
                        &format!("{}.{}", self.root, self.names.get(convert)),
                    )
                    .replace(
                        "Temper.Portable.consume_multipart",
                        &format!("{}.{}", self.root, self.names.get(consumer)),
                    )
                    .replace("Temper.Portable.multipart_field", &target)
                    .replace("Temper.Portable.accepts_multipart", &predicate)
                    .replace(
                        "Temper.Portable.multipart_budget",
                        &format!("{}.{}", self.root, self.names.get(budget)),
                    )
                    .replace(
                        "Temper.Portable.read_while",
                        &format!("{}.{}", self.root, self.names.get(read)),
                    )
                    .replace("Temper.Connection.", &format!("{connection}."))
                    .replace("Temper.Decoder.", &format!("{query_module}."))
                    .replace("Temper.Utils.", &format!("{utils}."));
                let code = code.replace(
                    ":temper_parse_error",
                    parse_error.as_deref().unwrap_or("Plug.Parsers.ParseError"),
                );
                return Ok(("parse".into(), 5, code));
            }
            Binding::FormParser {
                read_errors,
                read_failure,
                bad_encoding,
                connection,
                query_module,
                ..
            } => {
                if !matches!((self.p.decls.type_params(decl), sig.params),
                    ([param], [TypeId::STRING, TypeId::STRING, read, fallback])
                    if self.p.decls.supers(*param).is_empty()
                    && matches!(self.p.types.get(*fallback), temper_tmpl::TypeData::TypeParam {decl} if decl == *param)
                    && sig.result == *fallback
                    && self.matches_callback(*read, &[], sig.result))
                    || self.literal_dispatch(params, body)
                        != Some(("application", "x-www-form-urlencoded"))
                {
                    return Err("expected exact form media type dispatch with one lazy reader and an opaque fallback".into());
                }
                let code = include_str!("form_parser.ex")
                    .replace("Temper.Connection", connection)
                    .replace("Temper.Decoder.decode", &format!("{query_module}.decode"));
                let code = parser_errors(code, read_errors.as_ref(), read_failure.as_deref())?
                    .replace(
                        ":temper_bad_encoding",
                        bad_encoding
                            .as_deref()
                            .unwrap_or("Plug.Parsers.BadEncodingError"),
                    );
                return Ok(("parse".into(), 5, code));
            }
            Binding::QueryPair { .. } => {
                let valid = matches!((self.p.decls.type_params(decl), sig.params),
                    ([param], [TypeId::STRING, value, initial, missing, empty, TypeId::BOOLEAN,
                        absent, nonempty, container, lookup, put, prepend])
                    if self.p.decls.supers(*param).is_empty()
                    && matches!(self.p.types.get(*value), temper_tmpl::TypeData::TypeParam {decl} if decl == *param)
                    && [*initial, *missing, *empty, sig.result] == [*value; 4]
                    && [*absent, *nonempty, *container].into_iter().all(|ty|
                        self.matches_callback(ty, &[*value], TypeId::BOOLEAN))
                    && self.host_callback(*lookup).is_some_and(|f|
                        f.params == [*value, TypeId::STRING]
                        && self.core_type(f.result, "core.type Pair")
                        && self.p.types.args(f.result) == [TypeId::BOOLEAN, *value])
                    && self.matches_callback(*put, &[*value, TypeId::STRING, *value], *value)
                    && self.matches_callback(*prepend, &[*value, *value], *value));
                if !valid {
                    return Err("expected a query pair decoder with opaque values and checked lookup, put and prepend callbacks".into());
                }
                let code = include_str!("query_pair.ex")
                    .trim_end()
                    .replace("Temper.Portable.decode_pair", &target);
                return Ok(("decode_pair".into(), 2, code));
            }
            Binding::QueryEncoder { .. } => {
                if !self.query_encoder_signature(self.p.decls.type_params(decl), &sig) {
                    return Err("expected a generic query encoder with opaque entries, nullable field names and opaque fragments".into());
                }
                let code = include_str!("query_encoder.ex")
                    .trim_end()
                    .replace("Temper.Portable.query_fields", &target);
                return Ok(("encode".into(), 2, code));
            }
            Binding::Utf8Validator { .. } => {
                if sig.params != [TypeId::STRING, TypeId::INT32] || sig.result != TypeId::STRING {
                    return Err("expected UTF-8 diagnostic (String, Int): String".into());
                }
                return Ok(("validate_utf8!".into(), 3, utf8_validator(Some(&target))));
            }
            Binding::QueryDecoder {
                finish,
                path,
                groups,
                validator,
                ..
            } => {
                if !matches!((self.p.decls.type_params(decl), sig.params),
                    ([param], [TypeId::STRING, state, insert])
                    if self.p.decls.supers(*param).is_empty()
                    && matches!(self.p.types.get(*state), temper_tmpl::TypeData::TypeParam {decl} if decl == *param)
                    && sig.result == *state
                    && self.matches_callback(*insert, &[*state, TypeId::STRING, TypeId::STRING], *state))
                {
                    return Err("expected a generic query fold <D>(String, D, fn (D, String, String): D): D".into());
                }
                let path_decl = m
                    .items
                    .iter()
                    .find_map(|&id| {
                        let Node::Function { decl, .. } = self.p.nodes.get(id) else {
                            return None;
                        };
                        let path_sig = self.p.signature(decl)?;
                        (self.p.name(decl) == path
                            && self.p.decls.get(decl).facts.contains(Facts::EXPORTED)
                            && self.p.decls.type_params(decl).is_empty()
                            && !self.effects.needs(decl)
                            && !path_sig.bubbles
                            && !path_sig.optional.iter().any(|&opt| opt)
                            && path_sig.params == [TypeId::STRING]
                            && self.core_type(path_sig.result, "core.type List")
                            && self.p.types.args(path_sig.result) == [TypeId::STRING])
                        .then_some(decl)
                    })
                    .ok_or("expected an exported query path (String): List<String>")?;
                let (fold, _, _, group) = exported(groups)?;
                let types = &self.p.types;
                let segments =
                    |ty| self.core_type(ty, "core.type List") && types.args(ty) == [TypeId::STRING];
                let insert = match (self.p.decls.type_params(fold), group.params) {
                    // Original manifests delegate the parent-link decision to Elixir.
                    ([t], [TypeId::STRING, parts, state, bytes, link])
                        if opaque(*state, *t)
                            && segments(*parts)
                            && self.matches_callback(*bytes, &[TypeId::STRING], TypeId::INT64)
                            && self.core_type(group.result, "core.type Pair")
                            && matches!(types.args(group.result), [result, field]
                                if *result == *state && types.nullable_of(TypeId::STRING) == Some(*field)
                                && self.matches_callback(*link, &[*state, TypeId::INT64, *field], *state)) =>
                        include_str!("query_link_legacy.ex"),
                    // Keep the decoder, group identifier and stored value distinct.
                    ([d, g, v], [TypeId::STRING, parts, cursor, value, bytes, prefix, exists, open, pointer, record])
                        if segments(*parts)
                            && opaque(*value, *v)
                            && self.core_type(*cursor, "core.type Pair")
                            && self.matches_callback(*bytes, &[TypeId::STRING], TypeId::INT64)
                            && matches!(types.args(*cursor), [state, key]
                                if opaque(*state, *d) && opaque(*key, *g)
                                && group.result == *state
                                && self.matches_callback(*prefix, &[TypeId::INT64], *key)
                                && self.matches_callback(*exists, &[*state, *key], TypeId::BOOLEAN)
                                && self.matches_callback(*open, &[*state, *key], *state)
                                && self.matches_callback(*pointer, &[*key], *value)
                                && types.nullable_of(TypeId::STRING).is_some_and(|field|
                                    self.matches_callback(*record, &[*state, *key, field, *value], *state))) =>
                        include_str!("query_insert.ex"),
                    _ => return Err("expected a generic query group fold or insertion with Int64 byte offsets and nullable field names".into()),
                };
                let mut code = profile
                    .template(include_str!("query_decoder.ex"))
                    .trim_end()
                    .replace("  # INSERT_FIELD", insert.trim_end())
                    .replace("Temper.Portable.query_pairs", &target)
                    .replace(
                        "Temper.Portable.query_groups",
                        &format!("{}.{}", self.root, self.names.get(fold)),
                    )
                    .replace(
                        "Temper.Portable.query_path",
                        &format!("{}.{}", self.root, self.names.get(path_decl)),
                    );
                code.push_str("\n\n");
                if let Some(finish) = finish {
                    let (finalizer, _, _, f) = exported(finish)?;
                    if !matches!((self.p.decls.type_params(finalizer), f.params),
                        ([t], [entries, TypeId::BOOLEAN, seed, empty, linked, expand, put, prepend])
                        if opaque(*seed, *t) && seed == empty && f.result == *seed
                        && self.core_type(*entries, "core.type List")
                        && matches!(types.args(*entries), [pair]
                            if self.core_type(*pair, "core.type Pair")
                            && matches!(types.args(*pair), [key, value]
                                if types.nullable_of(TypeId::STRING) == Some(*key) && value == seed
                                && self.matches_callback(*put, &[*seed,*key,*seed], *seed)))
                        && self.matches_callback(*linked, &[*seed], TypeId::BOOLEAN)
                        && self.matches_callback(*expand, &[*seed], *seed)
                        && self.matches_callback(*prepend, &[*seed, *seed], *seed))
                    {
                        return Err("expected a generic query finalizer over List<Pair<String?, T>> with one opaque value type".into());
                    }
                    code.push_str(&include_str!("query_finish.ex").trim_end().replace(
                        "Temper.Portable.query_finish",
                        &format!("{}.{}", self.root, self.names.get(finalizer)),
                    ));
                } else {
                    code.push_str(include_str!("query_decoder_legacy.ex").trim_end());
                }
                if validator.is_none() {
                    code.push_str("\n\n");
                    code.push_str(&utf8_validator(None));
                }
                return Ok(("decode".into(), 4, code));
            }
            Binding::FetchQuery {
                query_module,
                length_error,
                ..
            } => {
                if !self.map_signature(binding, self.p.decls.type_params(decl), &sig) {
                    return Err(
                        "expected a generic query merge (Map<K, V>, Map<K, V>?): Map<K, V>".into(),
                    );
                }
                let check = if let Some(name) = length_error {
                    let (check, _, _, signature) = exported(name)?;
                    if !matches!((self.p.decls.type_params(check), signature.params),
                        ([t], [size, limit, exceeds, render]) if opaque(*size, *t)
                        && size == limit
                        && self.matches_callback(*exceeds, &[*size; 2], TypeId::BOOLEAN)
                        && self.matches_callback(*render, &[*size], TypeId::STRING)
                        && self.p.types.nullable_of(TypeId::STRING) == Some(signature.result))
                    {
                        return Err("expected a query length check <T>(T, T, fn (T, T): Boolean, fn (T): String): String?".into());
                    }
                    format!(
                        "{}.{}(size, limit, &Kernel.>/2, &String.Chars.to_string/1)",
                        self.root,
                        self.names.get(check)
                    )
                } else {
                    r#"if(size > limit, do: "maximum query string length is #{limit}, got a query with #{size} bytes")"#.to_owned()
                };
                let code = profile
                    .template(include_str!("fetch_query.ex"))
                    .replace(":temper_length_error", &check)
                    .trim_end()
                    .replace("Temper.Portable.query_params", &target)
                    .replace("Temper.Decoder.decode", &format!("{query_module}.decode"))
                    .replace(":temper_unfetched_types", marker_types);
                return Ok(("fetch_query_params".into(), 2, code));
            }
            Binding::ServerPush { .. } => {
                if !matches!((self.p.decls.type_params(decl), sig.params),
                    ([param], [TypeId::BOOLEAN, TypeId::BOOLEAN, dispatch, sent, unsupported, keep])
                    if opaque(sig.result, *param)
                    && [*sent, *unsupported, *keep] == [sig.result; 3]
                    && self.matches_callback(*dispatch, &[], TypeId::BOOLEAN))
                {
                    return Err(
                        "expected push policy <T>(Boolean, Boolean, fn (): Boolean, T, T, T): T"
                            .into(),
                    );
                }
                let code = profile
                    .template(include_str!("server_push.ex"))
                    .trim_end()
                    .replace("Temper.Portable.push_action", &target);
                return Ok(("push".into(), 3, code));
            }
            Binding::Inform { .. } => {
                if !matches!((self.p.decls.type_params(decl), sig.params),
                    ([param], [TypeId::INT32, TypeId::BOOLEAN, TypeId::BOOLEAN, invalid, sent, optional, required])
                    if self.p.decls.supers(*param).is_empty()
                    && matches!(self.p.types.get(sig.result), temper_tmpl::TypeData::TypeParam {decl} if decl == *param)
                    && [*invalid, *sent, *optional, *required] == [sig.result; 4])
                {
                    return Err(
                        "expected an inform selector <T>(Int, Boolean, Boolean, T, T, T, T): T"
                            .into(),
                    );
                }
                let code = profile
                    .template(include_str!("inform.ex"))
                    .trim_end()
                    .replace("Temper.Portable.inform_action", &target);
                return Ok(("inform".into(), 3, code));
            }
            Binding::AccessError {
                field,
                connection_marker,
                ..
            } => {
                if *connection_marker && field != "aspect" {
                    return Err("connection_marker requires the aspect field".into());
                }
                return access::emit(Some(field), &target, sig.params, sig.result);
            }
            Binding::Unfetched { .. } => {
                return access::emit(None, &target, sig.params, sig.result);
            }
            Binding::TestConnection {
                unfetched,
                split,
                query_module,
                ..
            } => {
                if !matches!((self.p.decls.type_params(decl), sig.params),
                    ([v, r], [TypeId::STRING, map, normalize, query, body]) if opaque(sig.result, *r)
                    && self.core_type(*map, "core.type Map")
                    && matches!(self.p.types.args(*map), [TypeId::STRING, value] if opaque(*value, *v))
                    && self.matches_callback(*normalize, &[TypeId::BOOLEAN], *map)
                    && [*query, *body].iter().all(|&callback| self.matches_callback(callback, &[*map, *map], sig.result)))
                {
                    return Err("expected generic test parameter policy with normalization, query and body callbacks".into());
                }
                let code = connection_template(include_str!("test_connection.ex"), conn_type)
                    .trim_end()
                    .replace("Temper.Query", query_module)
                    .replace("Temper.Portable.test_params", &target)
                    .replace("Temper.Portable.split_path", &path_splitter(split)?)
                    .replace(
                        "Plug.Conn.Unfetched",
                        unfetched.as_deref().unwrap_or("Plug.Conn.Unfetched"),
                    );
                return Ok(("conn".into(), 4, code));
            }
            Binding::TestTransport { read, .. } => {
                if !matches!((self.p.decls.type_params(decl), sig.params),
                    ([t], [TypeId::STRING, empty, body]) if opaque(sig.result, *t)
                    && *empty == sig.result && self.matches_callback(*body, &[], sig.result))
                {
                    return Err("expected lazy response payload (String, T, fn (): T): T".into());
                }
                let (reader, _, _, segment) = exported(read)?;
                if !matches!((self.p.decls.type_params(reader), segment.params),
                    ([r], [TypeId::INT64, TypeId::INT64, take]) if opaque(segment.result, *r)
                    && self.matches_callback(*take, &[TypeId::INT64, TypeId::BOOLEAN], segment.result))
                {
                    return Err(
                        "expected segment reader (Int64, Int64, fn (Int64, Boolean): R): R".into(),
                    );
                }
                let code = include_str!("test_transport.ex")
                    .trim_end()
                    .replace("Temper.Portable.response_payload", &target)
                    .replace(
                        "Temper.Portable.read_segment",
                        &format!("{}.{}", self.root, self.names.get(reader)),
                    );
                return Ok(("send_resp".into(), 4, code));
            }
            Binding::AdapterConn { .. } => {
                if !matches!((self.p.decls.type_params(decl), sig.params),
                ([c], [TypeId::STRING, query, build]) if opaque(sig.result, *c)
                && self.p.types.nullable_of(TypeId::STRING) == Some(*query)
                && self.host_callback(*build).is_some_and(|f| {
                    f.result == sig.result
                        && matches!(f.params, [parts, TypeId::STRING]
                            if self.core_type(*parts, "core.type List")
                            && self.p.types.args(*parts) == [TypeId::STRING])
                })) {
                    return Err("expected request builder (String, String?, fn (List<String>, String): C): C".into());
                }
                let code = connection_template(include_str!("adapter_conn.ex"), conn_type)
                    .trim_end()
                    .replace("Temper.Portable.build_request", &target);
                return Ok(("conn".into(), 5, code));
            }
            Binding::UpgradeAdapter { reply, .. } => {
                if !self.adapter_signature(
                    self.p.decls.type_params(decl),
                    &sig,
                    adapter::Operation::Upgrade,
                ) {
                    return Err("expected opaque connection, payload, protocol and arguments with upgrade and update callbacks".into());
                }
                self.forwards_adapter_state(params, body).ok_or(
                    "expected one upgrade forwarding protocol, arguments and the returned payload",
                )?;
                return Ok((
                    "upgrade_adapter".into(),
                    3,
                    profile.template(&self.adapter_code(
                        m,
                        adapter::Operation::Upgrade,
                        reply.as_ref(),
                    )?),
                ));
            }
            Binding::CsrfProtection {
                response,
                host,
                connection,
                ..
            } => {
                if !module_name(connection) {
                    return Err("invalid csrf_protection connection module".into());
                }
                let predicate = |ty| self.matches_callback(ty, &[], TypeId::BOOLEAN);
                if !matches!((self.p.decls.type_params(decl), sig.params),
                    ([c], [conn, TypeId::STRING, TypeId::BOOLEAN, body, header, TypeId::BOOLEAN, ignore, deny])
                    if opaque(*conn, *c) && sig.result == *conn && predicate(*body) && predicate(*header)
                    && self.matches_callback(*ignore, &[*conn], *conn) && self.matches_callback(*deny, &[], *conn))
                {
                    return Err(
                        "expected CSRF request policy with lazy verification and failure callbacks"
                            .into(),
                    );
                }
                let (finish, _, _, end) = exported(response)?;
                if !matches!((self.p.decls.type_params(finish), end.params),
                    ([c], [conn, TypeId::STRING, TypeId::BOOLEAN, xhr, script, deny, commit])
                    if opaque(*conn, *c) && end.result == *conn && predicate(*xhr) && predicate(*script)
                    && self.matches_callback(*deny, &[], *conn) && self.matches_callback(*commit, &[*conn], *conn))
                {
                    return Err(
                        "expected CSRF response policy with origin checks and commit callback"
                            .into(),
                    );
                }
                let (allow, _, _, rule) = exported(host)?;
                if !self.p.decls.type_params(allow).is_empty()
                    || rule.result != TypeId::BOOLEAN
                    || !matches!(rule.params, [TypeId::STRING, TypeId::STRING, suffix]
                        if self.matches_callback(*suffix, &[TypeId::STRING; 2], TypeId::BOOLEAN))
                {
                    return Err("expected CSRF host policy with suffix predicate".into());
                }
                let code = connection_template(include_str!("csrf_protection.ex"), conn_type)
                    .trim_end()
                    .replace("Temper.Connection", connection)
                    .replace("Temper.Portable.csrf_request", &target)
                    .replace(
                        "Temper.Portable.csrf_response",
                        &format!("{}.{}", self.root, self.names.get(finish)),
                    )
                    .replace(
                        "Temper.Portable.csrf_host",
                        &format!("{}.{}", self.root, self.names.get(allow)),
                    );
                return Ok(("call".into(), 2, code));
            }
            Binding::CsrfState {
                session_size,
                session_key,
                token,
                ..
            } => {
                if !matches!((self.p.decls.type_params(decl), sig.params),
                    ([t], [current, fresh]) if opaque(sig.result, *t)
                    && self.p.types.nullable_of(sig.result) == Some(*current)
                    && self.matches_callback(*fresh, &[TypeId::INT32], sig.result))
                {
                    return Err("expected CSRF state policy <T>(T?, fn (Int): T): T".into());
                }
                let (size, _, _, check) = exported(session_size)?;
                if !self.p.decls.type_params(size).is_empty()
                    || check.params != [TypeId::INT64]
                    || check.result != TypeId::BOOLEAN
                {
                    return Err("expected CSRF session size predicate (Int64): Boolean".into());
                }
                let (key, _, _, default) = exported(session_key)?;
                if !self.p.decls.type_params(key).is_empty()
                    || !default.params.is_empty()
                    || default.result != TypeId::STRING
                {
                    return Err("expected CSRF session key default (): String".into());
                }
                let mut code = include_str!("csrf_state.ex")
                    .trim_end()
                    .replace("Temper.Portable.csrf_state", &target)
                    .replace(
                        "Temper.Portable.csrf_session_size",
                        &format!("{}.{}", self.root, self.names.get(size)),
                    )
                    .replace(
                        "Temper.Portable.csrf_session_key",
                        &format!("{}.{}", self.root, self.names.get(key)),
                    );
                if let Some(token) = token {
                    let (policy, _, _, issue) = exported(token)?;
                    if !matches!((self.p.decls.type_params(policy), issue.params),
                        ([t], [cached, state, mask, remember]) if opaque(issue.result, *t)
                        && self.p.types.nullable_of(issue.result) == Some(*cached)
                        && self.matches_callback(*state, &[], issue.result)
                        && self.matches_callback(*mask, &[issue.result, TypeId::INT32], issue.result)
                        && self.matches_callback(*remember, &[issue.result], TypeId::VOID))
                    {
                        return Err("expected CSRF token policy with nullable cache, state lookup, masking and cache write".into());
                    }
                    code.push_str("\n\n");
                    code.push_str(&include_str!("csrf_token.ex").trim_end().replace(
                        "Temper.Portable.csrf_token",
                        &format!("{}.{}", self.root, self.names.get(policy)),
                    ));
                }
                return Ok(("dump_state".into(), 0, code));
            }
            Binding::MultipartContent {
                parameter, form, ..
            } => {
                let (param, _, _, scan) = exported(parameter)?;
                let (fields, _, _, extract) = exported(form)?;
                let byte_at = |f| self.matches_callback(f, &[TypeId::INT64], TypeId::INT32);
                let generic =
                    |id, result| matches!(self.p.decls.type_params(id), [t] if opaque(result, *t));
                if !generic(decl, sig.result)
                    || !matches!(sig.params, [TypeId::BOOLEAN, TypeId::INT64, byte, invalid, accept]
                        if byte_at(*byte) && self.matches_callback(*invalid, &[], sig.result)
                        && self.matches_callback(*accept, &[TypeId::INT64; 2], sig.result))
                {
                    return Err(
                        "expected multipart content policy with byte lookup and token offsets"
                            .into(),
                    );
                }
                if !generic(param, scan.result)
                    || !matches!(scan.params, [TypeId::INT64, TypeId::INT64, byte, done, invalid, emit]
                        if byte_at(*byte) && *done == scan.result
                        && self.matches_callback(*invalid, &[], scan.result)
                        && self.matches_callback(*emit, &[TypeId::INT64, TypeId::INT64, TypeId::INT64, TypeId::INT64, TypeId::BOOLEAN], scan.result))
                {
                    return Err(
                        "expected multipart parameter policy with byte ranges and quoting flag"
                            .into(),
                    );
                }
                if !generic(fields, extract.result)
                    || !matches!(extract.params, [TypeId::STRING, filename, header, data, file]
                        if self.p.types.nullable_of(TypeId::STRING) == Some(*filename)
                        && self.matches_callback(*header, &[TypeId::STRING; 2], TypeId::STRING)
                        && self.matches_callback(*data, &[TypeId::STRING], extract.result)
                        && self.matches_callback(*file, &[TypeId::STRING; 4], extract.result))
                {
                    return Err("expected multipart form policy with nullable filename and data/file callbacks".into());
                }
                let code = include_str!("multipart_content.ex")
                    .trim_end()
                    .replace("Temper.Portable.multipart_content", &target)
                    .replace(
                        "Temper.Portable.multipart_parameter",
                        &format!("{}.{}", self.root, self.names.get(param)),
                    )
                    .replace(
                        "Temper.Portable.multipart_form",
                        &format!("{}.{}", self.root, self.names.get(fields)),
                    );
                return Ok(("parse_content_disposition".into(), 1, code));
            }
            Binding::MultipartBuilder { boundary, .. } => {
                let (random, _, _, generator) = exported(boundary)?;
                if !self.p.decls.type_params(random).is_empty()
                    || generator.result != TypeId::STRING
                    || !matches!(generator.params, [encode] if self.matches_callback(*encode, &[TypeId::INT32], TypeId::STRING))
                {
                    return Err(
                        "expected multipart boundary policy (fn (Int): String): String".into(),
                    );
                }
                let list_of = |list, item| {
                    self.core_type(list, "core.type List") && self.p.types.args(list) == [item]
                };
                if !matches!((self.p.decls.type_params(decl), sig.params),
                    ([t], [item, fields, TypeId::BOOLEAN, TypeId::BOOLEAN, literal, nest])
                    if opaque(*item, *t) && list_of(sig.result, *item)
                    && self.core_type(*fields, "core.type List")
                    && matches!(self.p.types.args(*fields), [pair] if self.core_type(*pair, "core.type Pair")
                        && self.p.types.args(*pair) == [*item, *item])
                    && self.matches_callback(*literal, &[TypeId::STRING], *item)
                    && self.host_callback(*nest).is_some_and(|cb| cb.result == *item
                        && matches!(cb.params, [rows, tail] if *tail == *item && list_of(*rows, sig.result))))
                {
                    return Err("expected multipart frame policy with opaque header pairs, literal and nested row callbacks".into());
                }
                let code = include_str!("multipart_builder.ex")
                    .trim_end()
                    .replace("Temper.Portable.multipart_frame", &target)
                    .replace(
                        "Temper.Portable.multipart_boundary",
                        &format!("{}.{}", self.root, self.names.get(random)),
                    );
                return Ok(("first_part".into(), 2, code));
            }
            Binding::MultipartHeaders { .. } => {
                if !matches!((self.p.decls.type_params(decl), sig.params),
                    ([t], [TypeId::BOOLEAN, TypeId::BOOLEAN, TypeId::INT64, TypeId::INT64,
                           find, closing, complete, more, retain, finish, parse])
                    if opaque(sig.result, *t) && *more == sig.result
                    && self.p.types.nullable_of(TypeId::INT64).is_some_and(|offset|
                        self.matches_callback(*find, &[], offset))
                    && [closing, complete].iter().all(|&&f|
                        self.matches_callback(f, &[TypeId::INT64], TypeId::BOOLEAN))
                    && [retain, finish, parse].iter().all(|&&f|
                        self.matches_callback(f, &[TypeId::INT64], sig.result)))
                {
                    return Err("expected multipart header policy with nullable Int64 search, predicates and opaque result callbacks".into());
                }
                let code = include_str!("multipart_headers.ex")
                    .trim_end()
                    .replace("Temper.Portable.multipart_headers", &target);
                return Ok(("parse_headers".into(), 2, code));
            }
            Binding::MultipartBody { .. } => {
                if !matches!((self.p.decls.type_params(decl),sig.params),
                    ([t], [TypeId::BOOLEAN, TypeId::INT64, TypeId::INT64, find, tail, done, whole, split])
                    if opaque(sig.result,*t) && *done == sig.result && *whole == sig.result
                    && self.p.types.nullable_of(TypeId::INT64).is_some_and(|offset|
                        self.matches_callback(*find, &[], offset)
                        && self.matches_callback(*tail, &[TypeId::INT64], offset))
                    && self.matches_callback(*split, &[TypeId::INT64,TypeId::BOOLEAN], sig.result))
                {
                    return Err("expected multipart body policy with nullable Int64 searches and an opaque split result".into());
                }
                let template = include_str!("multipart_body.ex").trim_end();
                let code = if let Some(policy) =
                    self.inline_size_policy(decl, params, body, &[1, 2], "scan_body")
                {
                    let host = template.replace("Temper.Portable.multipart_body", "scan_body");
                    format!("@compile {{:inline, offset: 1}}\n{host}\n\n{policy}")
                } else {
                    template.replace("Temper.Portable.multipart_body", &target)
                };
                return Ok(("parse_body".into(), 2, code));
            }
            Binding::MultipartReader {
                media,
                body_module,
                headers_module,
                ..
            } => {
                if !matches!((self.p.decls.type_params(decl),sig.params),
                    ([param],[input,test,step]) if self.p.decls.supers(*param).is_empty()
                    && matches!(self.p.types.get(*input),temper_tmpl::TypeData::TypeParam{decl} if decl == *param)
                    && sig.result == *input
                    && [(*test,TypeId::BOOLEAN),(*step,*input)].iter().all(|&(ty,result)|
                        self.matches_callback(ty, &[*input], result)))
                {
                    return Err(
                        "expected an opaque reader loop <T>(T, fn (T): Boolean, fn (T): T): T"
                            .into(),
                    );
                }
                if !self.callback_while(params, body) {
                    return Err("expected one reader step per pending cursor".into());
                }
                // callback_while proves the only update is advance(cursor).
                // For this binding only refills produce a pending cursor, so
                // they tail-call the scan directly with its fields unboxed.
                let code = connection_template(include_str!("multipart_reader.ex"), conn_type)
                    .trim_end()
                    .replace(
                        "Temper.Media.content_type",
                        &format!("{media}.content_type"),
                    )
                    .replace(
                        "Temper.Scanner.parse_headers",
                        &format!(
                            "{}.parse_headers",
                            headers_module.as_deref().unwrap_or(":plug_multipart")
                        ),
                    )
                    .replace(
                        "Temper.Scanner.parse_body",
                        &format!(
                            "{}.parse_body",
                            body_module.as_deref().unwrap_or(":plug_multipart")
                        ),
                    );
                return Ok(("read_part_headers".into(), 2, code));
            }
            Binding::ReadBody { reply, .. } => {
                if !self.adapter_signature(
                    self.p.decls.type_params(decl),
                    &sig,
                    adapter::Operation::Read,
                ) {
                    return Err("expected opaque connection, state, options and result types with reader and update callbacks".into());
                }
                self.forwards_adapter_state(params, body)
                    .ok_or("expected one read forwarding options and the returned adapter state")?;
                return Ok((
                    "read_body".into(),
                    2,
                    connection_template(
                        &self.adapter_code(m, adapter::Operation::Read, reply.as_ref())?,
                        conn_type,
                    ),
                ));
            }
            Binding::PlugForward { .. } => {
                let valid = matches!(sig.params, [path, script, requested]
                    if path == script && path == requested
                        && self.core_type(*path, "core.type List")
                        && self.p.types.args(*path) == [TypeId::STRING]
                        && self.core_type(sig.result, "core.type Pair")
                        && self.p.types.args(sig.result) == [*path, *path]);
                if !valid {
                    return Err("expected three List<String> arguments returning Pair<List<String>, List<String>>".into());
                }
                let body = connection_template(include_str!("plug_forward.ex"), conn_type)
                    .trim_end()
                    .replace("Temper.Portable.forward_path", &target);
                return Ok(("forward".into(), 4, body));
            }
            Binding::PlugRun { .. } => {
                if !self.pipeline_signature(self.p.decls.type_params(decl), &sig) {
                    return Err(
                        "expected <T, S>(T, List<S>, fn (T): Boolean, fn (T, S): T): T".into(),
                    );
                }
                let template = connection_template(include_str!("plug_run.ex"), conn_type);
                let template = template.trim_end();
                let body = if let Some(fold) = self.callback_fold(params, body) {
                    let traversal = fold.emit(
                        "defp",
                        "run_steps",
                        &["level"],
                        "current.halted === true",
                        "check_plug_result(invoke_plug(current, step), step, level)",
                    );
                    let host =
                        template.replace(":temper_traversal", "run_steps(conn, steps, level)");
                    format!(
                        "@compile {{:inline, [invoke_plug: 2, check_plug_result: 3]}}\n{host}\n\n{traversal}"
                    )
                } else {
                    let invoke = "&check_plug_result(invoke_plug(&1, &2), &2, level)";
                    template.replace(
                        ":temper_traversal",
                        &format!("{target}(conn, steps, &(&1.halted === true), {invoke})"),
                    )
                };
                return Ok(("run".into(), 3, body));
            }
            Binding::ByteEscape { name, .. } => {
                check_name(name)?;
                if sig.params != [TypeId::INT32]
                    || self.p.types.nullable_of(TypeId::STRING) != Some(sig.result)
                {
                    return Err("expected (Int): String?".into());
                }
                let table = self.byte_replacements(self.p.nodes.list(params)[0], body)
                    .ok_or("expected distinct ASCII comparisons with string literal results and a null fallback")?;
                let body = include_str!("byte_escape.ex")
                    .trim_end()
                    .replace("escape_bytes", name)
                    .replace(":byte_replacements", &table);
                return Ok((name.clone(), 1, body));
            }
            Binding::Exception {
                render: Some(renderer),
                ..
            } => {
                let code = renderer.emit(&target, sig.params, sig.result)?;
                return Ok(("exception".into(), 1, code));
            }
            Binding::Exception { render: None, .. } => {
                let error = "expected a nullary literal String or Pair<Int, String> with status in 100..999 (the message may be String?)";
                if !sig.params.is_empty() {
                    return Err(error.into());
                }
                let code = self.exception_defaults(body, sig.result).ok_or(error)?;
                return Ok(("exception".into(), 1, code));
            }
            Binding::Status { .. } => {
                let error = "expected a literal List<Pair<Int, String>> with unique status codes in 100..999";
                let [pair] = self.p.types.args(sig.result) else {
                    return Err(error.into());
                };
                if !sig.params.is_empty()
                    || !self.core_type(sig.result, "core.type List")
                    || !self.core_type(*pair, "core.type Pair")
                    || self.p.types.args(*pair) != [TypeId::INT32, TypeId::STRING]
                {
                    return Err(error.into());
                }
                let table = self.status_table(body).ok_or(error)?;
                let code = include_str!("status.ex")
                    .trim_end()
                    .replace(":temper_status_table", &table);
                return Ok(("code".into(), 1, code));
            }
            Binding::SendFile { .. } => {
                let n = &self.p.nodes;
                // The host may pass arbitrary bytes. Require the complete
                // predicate to be a direct NUL search on the path argument.
                let valid = matches!((n.list(params), n.kids(body)), ([arg], [ret])
                    if matches!(n.get(*ret), Node::Return {value: Some(test)}
                        if self.literal_search(test).is_some_and(|(receiver, needle)|
                            needle == "\0" && matches!((n.get(*arg), n.get(receiver)),
                                (Node::Param {decl}, Node::Local {local}) if decl == local))));
                if sig.params != [TypeId::STRING] || sig.result != TypeId::BOOLEAN || !valid {
                    return Err("expected a direct NUL search on the file path".into());
                }
                let body = profile
                    .template(include_str!("send_file.ex"))
                    .trim_end()
                    .replace("Temper.Portable.invalid_file_path", &target);
                return Ok(("send_file".into(), 5, body));
            }
            Binding::ResponseCookie { wire, update, .. } => {
                if !self.map_signature(binding, self.p.decls.type_params(decl), &sig) {
                    return Err("expected generic cookie options (Boolean, Map<K, V>, List<Pair<K, V>>, Map<K, V>): Map<K, V>".into());
                }
                let wire = if let Some(wire) = wire {
                    let (policy, _, _, select) = exported(wire)?;
                    if !matches!(self.p.decls.type_params(policy), [t] if opaque(select.result, *t))
                        || select.params.len() != 7
                        || select.params[..3] != [TypeId::BOOLEAN; 3]
                        || !select.params[3..6]
                            .iter()
                            .all(|&f| self.matches_callback(f, &[], select.result))
                        || !self.matches_callback(
                            select.params[6],
                            &[TypeId::STRING],
                            select.result,
                        )
                    {
                        return Err("expected generic cookie wire policy with three Boolean flags, three producers and a String error callback".into());
                    }
                    include_str!("cookie_wire.ex").trim_end().replace(
                        "Temper.Portable.cookie_wire",
                        &format!("{}.{}", self.root, self.names.get(policy)),
                    )
                } else {
                    include_str!("legacy_cookie_wire.ex").trim_end().to_owned()
                };
                let update = if let Some(update) = update {
                    let (policy, _, _, signature) = exported(update)?;
                    if !self.cookie_update_signature(self.p.decls.type_params(policy), &signature) {
                        return Err("expected generic cookie update with separate attribute and payload maps and a lazy cookie loader".into());
                    }
                    include_str!("cookie_update.ex").trim_end().replace(
                        "Temper.Portable.update_cookies",
                        &format!("{}.{}", self.root, self.names.get(policy)),
                    )
                } else {
                    include_str!("legacy_cookie_update.ex")
                        .trim_end()
                        .to_owned()
                };
                let source = include_str!("response_cookie.ex")
                    .replace("COOKIE_WIRE", &wire)
                    .replace("COOKIE_UPDATE", &update);
                let code = profile
                    .template(&source)
                    .trim_end()
                    .replace(":temper_cookie_cache", &cookie_cache("keys"))
                    .replace("Temper.Portable.cookie_options", &target)
                    .replace(":temper_unfetched_types", marker_types);
                return Ok(("put_resp_cookie".into(), 4, code));
            }
            Binding::Debugger {
                connection,
                wrapper,
                protocol,
                escape,
                html,
                markdown,
                clause,
                reference,
                snippet,
                actions,
                return_path,
                parsers,
                ..
            } => {
                if !matches!(sig.params, [TypeId::BOOLEAN, status, sent, render, log]
                    if sig.result == TypeId::VOID && self.matches_callback(*status, &[], TypeId::INT32)
                    && self.matches_callback(*sent, &[], TypeId::BOOLEAN)
                    && self.matches_callback(*render, &[TypeId::INT32], TypeId::VOID)
                    && self.matches_callback(*log, &[TypeId::INT32], TypeId::VOID))
                {
                    return Err("expected debugger dispatch policy".into());
                }
                let (select, _, _, accept) = exported(html)?;
                if !self.p.decls.type_params(select).is_empty()
                    || !matches!(accept.params, [headers]
                    if self.core_type(*headers, "core.type List") && self.p.types.args(*headers) == [TypeId::STRING]
                    && accept.result == TypeId::BOOLEAN)
                {
                    return Err("expected debugger HTML selector".into());
                }
                let (text, _, _, md) = exported(markdown)?;
                if !self.p.decls.type_params(text).is_empty()
                    || md.params.len() != 10
                    || md.params[..7] != [TypeId::STRING; 7]
                    || !self.header_list(md.params[7])
                    || md.params[8..] != [TypeId::STRING, TypeId::BOOLEAN]
                    || md.result != TypeId::STRING
                {
                    return Err("expected debugger Markdown renderer".into());
                }
                let (format_clause, _, _, clause_sig) = exported(clause)?;
                if !self.p.decls.type_params(format_clause).is_empty()
                    || !matches!(clause_sig.params, [TypeId::STRING, TypeId::STRING, patterns, guards]
                    if [*patterns, *guards].into_iter().all(|ty| self.core_type(ty, "core.type List")
                        && self.p.types.args(ty) == [TypeId::STRING]) && clause_sig.result == TypeId::STRING)
                {
                    return Err("expected debugger clause formatter".into());
                }
                let (parser, _, _, parse) = exported(reference)?;
                if !matches!((self.p.decls.type_params(parser), parse.params),
                    ([t], [TypeId::STRING, invalid, resolve])
                    if opaque(*invalid, *t) && parse.result == *invalid
                        && self.host_callback(*resolve).is_some_and(|cb|
                            cb.result == *invalid && matches!(cb.params,
                                [names, TypeId::STRING, TypeId::STRING]
                                if self.core_type(*names, "core.type List") && self.p.types.args(*names) == [TypeId::STRING])))
                {
                    return Err("expected debugger reference parser with opaque result".into());
                }
                let (window, _, _, bounds) = exported(snippet)?;
                if !self.p.decls.type_params(window).is_empty()
                    || bounds.params != [TypeId::INT32]
                    || !self.core_type(bounds.result, "core.type Pair")
                    || self.p.types.args(bounds.result) != [TypeId::INT32; 2]
                {
                    return Err("expected debugger snippet window (Int): Pair<Int, Int>".into());
                }
                let (encode, _, _, action) = exported(actions)?;
                let list_param = |list, param| {
                    self.core_type(list, "core.type List")
                        && matches!(self.p.types.args(list), [item] if opaque(*item, param))
                };
                if !matches!((self.p.decls.type_params(encode), action.params),
                    ([a, t], [TypeId::BOOLEAN, lookup, sign])
                    if list_param(action.result, *t)
                    && self.host_callback(*lookup).is_some_and(|get| get.params.is_empty() && list_param(get.result, *a))
                    && self.host_callback(*sign).is_some_and(|f| matches!(f.params, [input] if opaque(*input, *a)) && opaque(f.result, *t)))
                {
                    return Err(
                        "expected debugger action mapping with opaque input and result".into(),
                    );
                }
                let (redirect, _, _, path) = exported(return_path)?;
                if !self.p.decls.type_params(redirect).is_empty()
                    || !matches!(path.params, [TypeId::STRING, TypeId::STRING, TypeId::STRING, referer]
                        if self.matches_callback(*referer, &[], TypeId::STRING) && path.result == TypeId::STRING)
                {
                    return Err("expected debugger return path policy".into());
                }
                let code = profile
                    .template(include_str!("debugger.ex"))
                    .trim_end()
                    .replace(
                        "  :temper_debugger_template",
                        &indent(include_str!("debugger.html.eex")),
                    )
                    .replace(
                        ":temper_debugger_styles",
                        include_str!("debugger_styles.ex").trim_end(),
                    )
                    .replace(
                        "Temper.Portable.debugger_clause(",
                        &format!("{}.{}(", self.root, self.names.get(format_clause)),
                    )
                    .replace(
                        "Temper.Portable.debugger_reference(",
                        &format!("{}.{}(", self.root, self.names.get(parser)),
                    )
                    .replace(
                        "Temper.Portable.debugger_snippet(",
                        &format!("{}.{}(", self.root, self.names.get(window)),
                    )
                    .replace(
                        "Temper.Portable.debugger_actions(",
                        &format!("{}.{}(", self.root, self.names.get(encode)),
                    )
                    .replace(
                        "Temper.Portable.debugger_return_path(",
                        &format!("{}.{}(", self.root, self.names.get(redirect)),
                    )
                    .replace("Temper.Parsers.", &format!("{parsers}."))
                    .replace("Temper.Portable.debugger_catch(", &format!("{target}("))
                    .replace(
                        "Temper.Portable.debugger_html(",
                        &format!("{}.{}(", self.root, self.names.get(select)),
                    )
                    .replace(
                        "Temper.Portable.debugger_markdown(",
                        &format!("{}.{}(", self.root, self.names.get(text)),
                    )
                    .replace("Temper.Connection.", &format!("{connection}."))
                    .replace("Temper.Protocol.", &format!("{protocol}."))
                    .replace(
                        "Temper.Escape.html_escape(",
                        &format!("{escape}.html_escape("),
                    )
                    .replace(
                        "[Temper.Wrapper, Plug.Conn.WrapperError]",
                        &wrapper_types(wrapper),
                    )
                    .replace(":temper_unfetched_types", marker_types);
                return Ok(("__catch__".into(), 5, code));
            }
            Binding::ErrorHandler {
                protocol,
                connection,
                wrapper,
                ..
            } => {
                if !module_name(connection) || !module_name(wrapper) {
                    return Err("invalid error handler connection or wrapper module".into());
                }
                if !matches!((self.p.decls.type_params(decl), sig.params),
                    ([r, t], [TypeId::BOOLEAN, TypeId::BOOLEAN, initial, normalize, status, respond])
                    if opaque(*initial, *t) && sig.result == *initial
                    && self.host_callback(*normalize).is_some_and(|f| f.params.is_empty() && opaque(f.result, *r)
                        && self.matches_callback(*status, &[f.result], TypeId::INT32)
                        && self.matches_callback(*respond, &[TypeId::INT32, f.result], *initial)))
                {
                    return Err("expected error response selector with opaque reason and response, normalization, status and delivery callbacks".into());
                }
                let code = connection_template(include_str!("error_handler.ex"), conn_type)
                    .trim_end()
                    .replace("Temper.Portable.error_response(", &format!("{target}("))
                    .replace(
                        "Temper.Connection.send_resp(",
                        &format!("{connection}.send_resp("),
                    )
                    .replace(
                        "Temper.Connection.put_status(",
                        &format!("{connection}.put_status("),
                    )
                    .replace(
                        "&Plug.Exception.status/1",
                        &format!(
                            "&{}.status/1",
                            protocol
                                .as_ref()
                                .map_or("Plug.Exception", |p| p.module.as_str())
                        ),
                    )
                    .replace(
                        "[Temper.Wrapper, Plug.Conn.WrapperError]",
                        &wrapper_types(wrapper),
                    );
                return Ok(("__catch__".into(), 6, code));
            }
            Binding::ExceptionWrapper { .. } => {
                // Both terms are opaque to Temper. The callback result and
                // pair order must agree with the BEAM raise convention.
                if !matches!((self.p.decls.type_params(decl), sig.params),
                    ([r, s], [reason, stack, TypeId::BOOLEAN, TypeId::BOOLEAN, original, wrap])
                    if opaque(*reason, *r) && opaque(*stack, *s)
                    && self.matches_callback(*original, &[*reason], *stack)
                    && self.matches_callback(*wrap, &[*reason, *stack], *reason)
                    && self.core_type(sig.result, "core.type Pair")
                    && self.p.types.args(sig.result) == [*reason, *stack])
                {
                    return Err("expected exception selector with opaque reason and stack, stack lookup, wrapper and Pair<R, S> result".into());
                }
                let code = include_str!("exception_wrapper.ex")
                    .trim_end()
                    .replace(
                        "[__MODULE__, Plug.Conn.WrapperError]",
                        if replacement {
                            "[__MODULE__]"
                        } else {
                            "[__MODULE__, Plug.Conn.WrapperError]"
                        },
                    )
                    .replace("Temper.Portable.exception_for_reraise", &target);
                return Ok(("reraise".into(), 4, code));
            }
            Binding::Logger { connection, .. } | Binding::Telemetry { connection, .. } => {
                let kind = if matches!(binding, Binding::Logger { .. }) {
                    "logger"
                } else {
                    "telemetry"
                };
                if !module_name(connection) {
                    return Err(format!("invalid {kind} connection module"));
                }
                if !matches!((self.p.decls.type_params(decl), sig.params),
                    ([c, t], [conn, start, stop, register]) if opaque(*conn, *c) && sig.result == *conn
                    && self.host_callback(*start).is_some_and(|f| f.params == [*conn] && opaque(f.result, *t)
                        && self.matches_callback(*stop, &[*conn, f.result], TypeId::VOID))
                    && self.host_callback(*register).is_some_and(|f| f.result == *conn
                        && matches!(f.params, [input, finish] if input == conn
                            && self.matches_callback(*finish, &[*conn], *conn))))
                {
                    return Err(format!(
                        "expected opaque {kind} connection and token with start, stop and before-send registration callbacks"
                    ));
                }
                let template = if let Binding::Logger { response, .. } = binding {
                    let (formatter, _, _, format) = exported(response)?;
                    if !self.p.decls.type_params(formatter).is_empty()
                        || format.params != [TypeId::BOOLEAN, TypeId::STRING, TypeId::INT64]
                        || format.result != TypeId::STRING
                    {
                        return Err(
                            "expected logger response formatter (Boolean, String, Int64): String"
                                .into(),
                        );
                    }
                    include_str!("logger.ex").replace(
                        "Temper.Portable.log_response",
                        &format!("{}.{}", self.root, self.names.get(formatter)),
                    )
                } else {
                    include_str!("telemetry.ex").to_owned()
                };
                let code = template
                    .trim_end()
                    .replace("Temper.Portable.instrument", &target)
                    .replace("Temper.Connection", connection);
                return Ok(("call".into(), 2, code));
            }
            Binding::BasicAuth {
                connection,
                challenge,
                credentials,
                header,
                ..
            } => {
                if !module_name(connection) {
                    return Err("invalid basic_auth connection module".into());
                }
                if !matches!((self.p.decls.type_params(decl), sig.params),
                    ([c], [conn, TypeId::STRING, TypeId::STRING, TypeId::STRING, TypeId::STRING, compare, deny])
                    if opaque(*conn,*c) && sig.result == *conn
                    && self.matches_callback(*compare, &[TypeId::STRING; 2], TypeId::BOOLEAN)
                    && self.matches_callback(*deny, &[], *conn))
                {
                    return Err("expected basic access policy with a binary comparator and lazy rejection returning the opaque connection".into());
                }
                let (formatter, _, _, signature) = exported(challenge)?;
                if !self.p.decls.type_params(formatter).is_empty()
                    || signature.params != [TypeId::STRING]
                    || signature.result != TypeId::STRING
                {
                    return Err("expected basic challenge formatter (String): String".into());
                }
                let (parser, _, _, parse) = exported(credentials)?;
                let types = &self.p.types;
                let pair = types.non_null(parse.result);
                if !self.p.decls.type_params(parser).is_empty()
                    || pair == parse.result
                    || !self.core_type(pair, "core.type Pair")
                    || types.args(pair) != [TypeId::STRING; 2]
                    || !matches!(parse.params, [headers, decode]
                        if self.core_type(*headers, "core.type List")
                        && types.args(*headers) == [TypeId::STRING]
                        && types.nullable_of(TypeId::STRING).is_some_and(|text|
                            self.matches_callback(*decode, &[TypeId::STRING], text)))
                {
                    return Err("expected basic credentials parser (List<String>, fn (String): String?): Pair<String, String>?".into());
                }
                let (encoder, _, _, encode) = exported(header)?;
                if !self.p.decls.type_params(encoder).is_empty()
                    || encode.result != TypeId::STRING
                    || !matches!(encode.params, [TypeId::STRING, TypeId::STRING, codec]
                        if self.matches_callback(*codec, &[TypeId::STRING], TypeId::STRING))
                {
                    return Err("expected basic header encoder (String, String, fn (String): String): String".into());
                }
                let code = connection_template(include_str!("basic_auth.ex"), conn_type)
                    .trim_end()
                    .replace(":auth_policy.basic_access", &target)
                    .replace(
                        ":auth_policy.basic_credentials",
                        &format!("{}.{}", self.root, self.names.get(parser)),
                    )
                    .replace(
                        ":auth_policy.basic_header",
                        &format!("{}.{}", self.root, self.names.get(encoder)),
                    )
                    .replace(
                        ":auth_policy.basic_challenge",
                        &format!("{}.{}", self.root, self.names.get(formatter)),
                    )
                    .replace(":auth_conn.", &format!("{connection}."));
                return Ok(("basic_auth".into(), 2, code));
            }
            Binding::PlugSsl {
                excluded,
                configure,
                connection,
                rewrite,
                hsts,
                location,
                ..
            } => {
                if !module_name(connection) || !module_name(rewrite) {
                    return Err("invalid SSL dependency module".into());
                }
                if !matches!((self.p.decls.type_params(decl), sig.params),
                    ([c], [TypeId::BOOLEAN, TypeId::BOOLEAN, TypeId::STRING, conn, protect, redirect])
                    if opaque(*conn,*c) && sig.result == *conn
                    && self.matches_callback(*protect, &[], *conn)
                    && self.matches_callback(*redirect, &[TypeId::INT32], *conn))
                {
                    return Err("expected SSL policy with lazy protection and redirect callbacks returning the opaque connection".into());
                }
                let formatter = |name, params: &[TypeId]| -> Result<String, String> {
                    let (decl, _, _, sig) = exported(name)?;
                    if !self.p.decls.type_params(decl).is_empty()
                        || sig.params != params
                        || sig.result != TypeId::STRING
                    {
                        return Err(format!(
                            "expected SSL formatter {name} with matching inputs and String result"
                        ));
                    }
                    Ok(format!("{}.{}", self.root, self.names.get(decl)))
                };
                let exclusion = if let Some(name) = excluded {
                    let (matcher, _, _, predicate) = exported(name)?;
                    if !matches!((self.p.decls.type_params(matcher), predicate.params),
                        ([t], [hosts, host, same]) if opaque(*host, *t)
                        && self.core_type(*hosts, "core.type List")
                        && self.p.types.args(*hosts) == [*host]
                        && self.matches_callback(*same, &[*host; 2], TypeId::BOOLEAN)
                        && predicate.result == TypeId::BOOLEAN)
                    {
                        return Err("expected SSL exclusion policy <T>(List<T>, T, fn (T, T): Boolean): Boolean".into());
                    }
                    format!(
                        "{}.{}(hosts, host, &Kernel.===/2)",
                        self.root,
                        self.names.get(matcher)
                    )
                } else {
                    "host in hosts".to_owned()
                };
                let mut code = include_str!("plug_ssl.ex")
                    .trim_end()
                    .replace(":ssl_portable.secure_request", &target)
                    .replace(":ssl_portable.excluded(hosts, host)", &exclusion)
                    .replace(
                        ":ssl_portable.hsts_header",
                        &formatter(hsts, &[TypeId::STRING, TypeId::BOOLEAN, TypeId::BOOLEAN])?,
                    )
                    .replace(
                        ":ssl_portable.redirect_location",
                        &formatter(location, &[TypeId::STRING; 3])?,
                    )
                    .replace(":ssl_connection.", &format!("{connection}."))
                    .replace(":ssl_rewriter.", &format!("{rewrite}."));
                if let Some(options) = configure {
                    let (missing, _, _, check) = exported(&options.missing)?;
                    let (sessions, _, _, defaults) = exported(&options.sessions)?;
                    let (ciphers, _, _, names) = exported(&options.ciphers)?;
                    if !self.p.decls.type_params(missing).is_empty()
                        || check.params != [TypeId::BOOLEAN; 4]
                        || self.p.types.nullable_of(TypeId::STRING) != Some(check.result)
                    {
                        return Err("expected SSL credential check with four Boolean arguments returning String?".into());
                    }
                    if !self.p.decls.type_params(ciphers).is_empty()
                        || names.params != [TypeId::BOOLEAN]
                        || !self.core_type(names.result, "core.type List")
                        || self.p.types.args(names.result) != [TypeId::STRING]
                    {
                        return Err("expected SSL cipher profile (Boolean): List<String>".into());
                    }
                    if !self.p.decls.type_params(sessions).is_empty()
                        || defaults.params != [names.result]
                        || defaults.result != TypeId::BOOLEAN
                    {
                        return Err("expected SSL session defaults (List<String>): Boolean".into());
                    }
                    let portable = |d| format!("{}.{}", self.root, self.names.get(d));
                    code.push_str("\n\n");
                    code.push_str(
                        &include_str!("ssl_options.ex")
                            .trim_end()
                            .replace(":ssl_portable.ssl_missing_option", &portable(missing))
                            .replace(":ssl_portable.ssl_session_defaults", &portable(sessions))
                            .replace(":ssl_portable.ssl_ciphers", &portable(ciphers)),
                    );

                    let fold = if let Some(steps) = &options.steps {
                        let (step, params, body, signature) = exported(steps)?;
                        if !self.pipeline_signature(self.p.decls.type_params(step), &signature) {
                            return Err(
                                "expected generic SSL steps with stop and update callbacks".into(),
                            );
                        }
                        Some(
                            self.callback_fold(params, body)
                                .ok_or("expected ordered SSL steps with early termination")?,
                        )
                    } else {
                        None
                    };
                    for (name, update) in
                        [("ssl_files", "ssl_file"), ("ssl_credentials", "ssl_pair")]
                    {
                        code.push_str("\n\n");
                        if fold.is_none() || name == "ssl_credentials" {
                            let guard = if fold.is_some() {
                                " when not is_list(entries)"
                            } else {
                                ""
                            };
                            code.push_str(&format!(
                                "defp {name}(state, entries, app){guard},\n  do: ssl_reduce(state, entries, &{update}(&1, &2, app))"
                            ));
                        }
                        if let Some(fold) = &fold {
                            code.push_str("\n\n");
                            code.push_str(&fold.emit(
                                "defp",
                                name,
                                &["app"],
                                "match?({:error, _}, current)",
                                &format!("{update}(current, step, app)"),
                            ));
                        }
                    }
                }
                return Ok(("call".into(), 2, code));
            }
            Binding::RewriteOn {
                connection,
                header,
                scheme,
                ..
            } => {
                if !module_name(connection) {
                    return Err("invalid rewrite connection module".into());
                }
                if !matches!((self.p.decls.type_params(decl), sig.params),
                    ([c, r], [conn, rules, invoke]) if opaque(*conn, *c) && sig.result == *conn
                    && self.core_type(*rules, "core.type List")
                    && matches!(self.p.types.args(*rules), [rule] if opaque(*rule, *r)
                        && self.matches_callback(*invoke, &[*conn, *rule], *conn)))
                {
                    return Err(
                        "expected a rewrite fold with distinct opaque connection and rule types"
                            .into(),
                    );
                }
                let (select, _, _, selector) = exported(header)?;
                if !matches!((self.p.decls.type_params(select), selector.params),
                    ([t], [values, initial, TypeId::BOOLEAN, apply])
                    if opaque(*initial, *t) && selector.result == *initial
                    && self.core_type(*values, "core.type List")
                    && self.p.types.args(*values) == [TypeId::STRING]
                    && self.matches_callback(*apply, &[TypeId::STRING], *initial))
                {
                    return Err("expected a rewrite header selector with an opaque result".into());
                }
                let (switch, _, _, transition) = exported(scheme)?;
                if !matches!((self.p.decls.type_params(switch), transition.params),
                    ([t], [TypeId::STRING, TypeId::INT32, TypeId::STRING, initial, http, https])
                    if opaque(*initial, *t) && transition.result == *initial
                    && self.matches_callback(*http, &[TypeId::INT32], *initial)
                    && self.matches_callback(*https, &[TypeId::INT32], *initial))
                {
                    return Err("expected a rewrite scheme selector with two port callbacks".into());
                }
                let code = include_str!("rewrite_on.ex")
                    .trim_end()
                    .replace("Temper.Portable.rewrite_on", &target)
                    .replace(
                        "Temper.Portable.rewrite_header",
                        &format!("{}.{}", self.root, self.names.get(select)),
                    )
                    .replace(
                        "Temper.Portable.rewrite_scheme",
                        &format!("{}.{}", self.root, self.names.get(switch)),
                    )
                    .replace("Temper.Connection", connection);
                return Ok(("call".into(), 2, code));
            }
            Binding::RequestId { connection, .. } => {
                if !module_name(connection) {
                    return Err("invalid request ID connection module".into());
                }
                let valid = match (self.p.decls.type_params(decl), sig.params) {
                    ([c, k], [conn, values, assignment, size, generate, log, assign, put]) => {
                        let key = self.p.types.non_null(*assignment);
                        opaque(*conn, *c)
                            && sig.result == *conn
                            && key != *assignment
                            && opaque(key, *k)
                            && self.core_type(*values, "core.type List")
                            && self.p.types.args(*values) == [TypeId::STRING]
                            && self.matches_callback(*size, &[TypeId::STRING], TypeId::INT32)
                            && self.matches_callback(*generate, &[], TypeId::STRING)
                            && self.matches_callback(*log, &[TypeId::STRING], TypeId::VOID)
                            && self.matches_callback(*assign, &[*conn, key, TypeId::STRING], *conn)
                            && self.matches_callback(*put, &[*conn, TypeId::STRING], *conn)
                    }
                    _ => false,
                };
                if !valid {
                    return Err("expected request ID policy with opaque connection, nullable assignment key, byte length, generation, logging, assignment and response callbacks".into());
                }
                let code = include_str!("request_id.ex")
                    .trim_end()
                    .replace("Temper.Portable.trace_request", &target)
                    .replace("Temper.Connection", connection);
                return Ok(("call".into(), 2, code));
            }
            Binding::ModuleResolver { namespace, .. } => {
                if !alias_name(namespace) {
                    return Err("invalid resolver namespace".into());
                }
                if !matches!((self.p.decls.type_params(decl), sig.params),
                    ([t], [TypeId::STRING, module, expand]) if opaque(sig.result, *t)
                    && *module == sig.result
                    && self.matches_callback(*expand, &[TypeId::STRING], sig.result))
                {
                    return Err("expected module resolver (String, T, fn (String): T): T".into());
                }
                let code = format!(
                    r#"@spec get(atom()) :: module()
def get(reference) do
  {target}(Atom.to_string(reference), reference, fn name ->
    Module.concat({namespace}, String.upcase(name))
  end)
end"#
                );
                return Ok(("get".into(), 1, code));
            }
            Binding::CookieStore { write, .. } => {
                let reads = |c, r, profiles, read, accepted| {
                    self.core_type(profiles, "core.type List")
                        && matches!(self.p.types.args(profiles), [item] if opaque(*item, c)
                            && self.matches_callback(read, &[*item], r))
                        && self.matches_callback(accepted, &[r], TypeId::BOOLEAN)
                };
                let reader = match (self.p.decls.type_params(decl), sig.params) {
                    ([c, r, t], [profiles, read, accepted, decode, missing])
                        if opaque(sig.result, *t)
                        && self.host_callback(*read).is_some_and(|f| opaque(f.result, *r)
                            && reads(*c, f.result, *profiles, *read, *accepted)
                            && self.matches_callback(*decode, &[f.result], sig.result))
                        && self.matches_callback(*missing, &[], sig.result) => target,
                    ([c, r], [profiles, read, accepted, missing])
                        if opaque(sig.result, *r) && *missing == sig.result
                        && reads(*c, sig.result, *profiles, *read, *accepted) => format!(
                            "(fn profiles, read, accepted, decode, missing ->\n    case {target}(profiles, read, accepted, :error) do\n      :error -> missing.()\n      result -> decode.(result)\n    end\n  end)."
                        ),
                    _ => return Err("expected cookie reader with opaque profiles, read, acceptance and fallback".into()),
                };
                let (writer, _, _, output) = exported(write)?;
                let target_writer = format!("{}.{}", self.root, self.names.get(writer));
                let writer = match (self.p.decls.type_params(writer), output.params) {
                    ([b, r], [encode, mode, sign, encrypt])
                        if opaque(output.result, *r)
                        && self.host_callback(*encode).is_some_and(|encoder| {
                            encoder.params.is_empty() && opaque(encoder.result, *b)
                            && self.matches_callback(*sign, &[encoder.result], output.result)
                            && self.matches_callback(*encrypt, &[encoder.result], output.result)
                        })
                        && self.matches_callback(*mode, &[], TypeId::BOOLEAN) => target_writer,
                    // Earlier policies only select between two ready-to-run writers.
                    ([r], [TypeId::BOOLEAN, sign, encrypt]) if opaque(output.result, *r)
                        && self.matches_callback(*sign, &[], output.result)
                        && self.matches_callback(*encrypt, &[], output.result) => format!(
                            "(fn encode, mode, sign, encrypt ->\n    bytes = encode.()\n    {target_writer}(mode.(), fn -> sign.(bytes) end, fn -> encrypt.(bytes) end)\n  end)."
                        ),
                    _ => return Err("expected cookie writer with lazy signing and encryption callbacks sharing the serialized payload".into()),
                };
                let code = include_str!("cookie_store.ex")
                    .trim_end()
                    .replace(":temper_cookie_cache", &cookie_cache("cache"))
                    .replace("Temper.Portable.read_stored_cookie", &reader)
                    .replace("Temper.Portable.write_stored_cookie", &writer);
                return Ok(("put".into(), 4, code));
            }
            Binding::EtsStore { load, save, .. } => {
                let exhausted = match (self.p.decls.type_params(decl), sig.params) {
                    ([t], [candidate, claim, exhausted]) if opaque(sig.result, *t)
                        && self.matches_callback(*candidate, &[], sig.result)
                        && self.matches_callback(*claim, &[sig.result], TypeId::BOOLEAN) => {
                        if self.matches_callback(*exhausted, &[TypeId::INT32], sig.result) {
                            Some("fn attempts -> put_new(data, table, attempts) end")
                        } else if self.matches_callback(*exhausted, &[], sig.result) {
                            // Legacy policies cannot report their count. Use Plug's original limit.
                            Some("fn -> put_new(data, table, 100) end")
                        } else {
                            None
                        }
                    }
                    _ => None,
                }.ok_or("expected opaque record reservation with candidate, claim and exhaustion callbacks (Int): T or (): T")?;
                let (read, _, _, lookup) = self.exported_with_default(m, load, Some(2))?;
                if !matches!((self.p.decls.type_params(read), lookup.params),
                    ([t], [record, missing, touch]) if opaque(lookup.result, *t)
                    && *missing == lookup.result
                    && self.p.types.nullable_of(*missing) == Some(*record)
                    && self.matches_callback(if lookup.optional[2] { self.p.types.non_null(*touch) } else { *touch }, &[], TypeId::VOID))
                {
                    return Err(
                        "expected nullable record lookup with a fallback and timestamp callback"
                            .into(),
                    );
                }
                let writer = if let Some(save) = save {
                    let (write, _, _, output) = exported(save)?;
                    if !matches!((self.p.decls.type_params(write), output.params),
                        ([t], [id, reserve, replace]) if opaque(output.result, *t)
                        && self.p.types.nullable_of(output.result) == Some(*id)
                        && self.matches_callback(*reserve, &[], output.result)
                        && self.matches_callback(*replace, &[output.result], TypeId::VOID))
                    {
                        return Err("expected a generic record writer with nullable identifier, reservation and replacement callbacks".into());
                    }
                    format!("{}.{}", self.root, self.names.get(write))
                } else {
                    // Older manifests supply only the reservation and read policies.
                    "(fn nil, reserve, _ -> reserve.(); id, _, replace -> replace.(id); id end)."
                        .into()
                };
                let code = include_str!("ets_store.ex")
                    .trim_end()
                    .replace("Temper.Portable.reserve_record", &target)
                    .replace("Temper.Portable.exhausted", exhausted)
                    .replace("Temper.Portable.save_record", &writer)
                    .replace(
                        "Temper.Portable.load_record",
                        &format!("{}.{}", self.root, self.names.get(read)),
                    );
                return Ok(("put".into(), 4, code));
            }
            Binding::PlugSession {
                connection,
                get,
                load,
                ets,
                cookie,
                resolver,
                ..
            } => {
                use temper_tmpl::TypeData::TypeParam;
                let boolean = TypeId::BOOLEAN;
                let params = self.p.decls.type_params(decl);
                let opaque = |ty, param| {
                    self.p.decls.supers(param).is_empty()
                        && matches!(self.p.types.get(ty), TypeParam {decl} if decl == param)
                };
                let commit = match (params, sig.params) {
                    (
                        [param, key],
                        [
                            conn,
                            id,
                            absent,
                            has_id,
                            write,
                            drop,
                            renew,
                            remove,
                            expire,
                            save,
                        ],
                    ) if opaque(*conn, *param)
                        && opaque(*id, *key)
                        && sig.result == *conn
                        && absent == id
                        && [*has_id, *write, *drop, *renew] == [boolean; 4]
                        && self.matches_callback(*remove, &[*id], TypeId::VOID)
                        && self.matches_callback(*expire, &[], *conn)
                        && self.matches_callback(*save, &[*id], *conn) =>
                    {
                        include_str!("plug_session_commit.ex")
                    }
                    ([param], [conn, has_id, drop, renew, remove, expire, save])
                        if opaque(*conn, *param)
                            && sig.result == *conn
                            && [*has_id, *drop, *renew] == [boolean; 3]
                            && self.matches_callback(*remove, &[], TypeId::VOID)
                            && self.matches_callback(*expire, &[], *conn)
                            && self.matches_callback(*save, &[boolean], *conn) =>
                    {
                        include_str!("plug_session_legacy.ex")
                    }
                    _ => return Err(
                        "expected generic session commit with remove, expire and save callbacks"
                            .into(),
                    ),
                };
                if !module_name(connection) {
                    return Err("invalid session connection module".into());
                }
                let resolver = match resolver.as_deref() {
                    Some(module) if module_name(module) => module,
                    Some(_) => return Err("invalid session resolver module".into()),
                    None => "Plug.Session.Store",
                };
                let mut routes = String::new();
                for (key, label, module) in [("ets", "ETS", ets), ("cookie", "cookie", cookie)] {
                    if let Some(module) = module {
                        if !module_name(module) {
                            return Err(format!("invalid {label} store module"));
                        }
                        routes.push_str(&format!("    :{key} -> {module}\n"));
                    }
                }
                let store = if routes.is_empty() {
                    format!("{resolver}.get(Keyword.fetch!(opts, :store))")
                } else {
                    format!(
                        "case Keyword.fetch!(opts, :store) do\n{routes}    other -> {resolver}.get(other)\n  end"
                    )
                };
                let loader = if let Some(name) = load {
                    let (loader, _, _, signature) = exported(name)?;
                    if !self.session_loader(self.p.decls.type_params(loader), &signature) {
                        return Err("expected generic session loader returning Pair<I, Map<String, V>> with a lazy store callback".into());
                    }
                    format!("{}.{}", self.root, self.names.get(loader))
                } else {
                    // Manifests predating the portable loader only name a commit function.
                    "(fn present, read, absent, private ->\n    {sid, stored} = if present, do: read.(), else: {absent, %{}}\n    {sid, Map.merge(stored, private)}\n  end).".into()
                };
                let code = format!("{}\n{commit}", include_str!("plug_session.ex"));
                let code = code
                    .trim_end()
                    .replace("Temper.Connection", connection)
                    .replace("Temper.Portable.load_session", &loader)
                    .replace(
                        "Temper.Portable.get_entry",
                        &session_lookup(get.as_deref())?,
                    )
                    .replace("Temper.Portable.commit_session", &target)
                    .replace("Temper.Store.resolve(opts)", &store);
                return Ok(("call".into(), 2, code));
            }
            Binding::ConnSession {
                action,
                entries,
                resolve,
                ..
            } => {
                if !self.map_signature(binding, self.p.decls.type_params(decl), &sig) {
                    return Err("expected generic session metadata update (Map<K, V>, K, V, K, V): Map<K, V>".into());
                }
                let selector = m
                    .items
                    .iter()
                    .find_map(|&id| match self.p.nodes.get(id) {
                        Node::Function { decl, .. } if self.p.name(decl) == action => Some(decl),
                        _ => None,
                    })
                    .ok_or("missing session action selector")?;
                if !self.session_selector(selector) {
                    return Err(
                        "expected exported session selector <T>(T, T, T, T, fn (T): Boolean): T"
                            .into(),
                    );
                }
                let get = session_lookup(entries.as_ref().and_then(|e| e.get.as_deref()))?;
                let (put, delete) = if let Some(entries) = entries {
                    let entry = |name: &str, operation| -> Result<String, String> {
                        let (decl, params, body, sig) = exported(name)?;
                        let map = sig.result;
                        let args_match = match self.p.types.args(map) {
                            [key, value] if operation == MapUpdate::Put => {
                                sig.params == [map, *key, *value]
                            }
                            [key, _] => sig.params == [map, *key],
                            _ => false,
                        };
                        if !args_match
                            || !self.generic_map(self.p.decls.type_params(decl), map)
                            || self.map_update(params, body) != Some(operation)
                        {
                            return Err(format!(
                                "expected a generic session map update for {name} matching the requested operation"
                            ));
                        }
                        Ok(format!("{}.{}", self.root, self.names.get(decl)))
                    };
                    (
                        entry(&entries.put, MapUpdate::Put)?,
                        entry(&entries.delete, MapUpdate::Delete)?,
                    )
                } else {
                    ("Map.put".to_owned(), "Map.delete".to_owned())
                };
                let resolver = if let Some(name) = resolve {
                    let (resolver, _, _, sig) = exported(name)?;
                    let t = sig.result;
                    let valid = matches!(self.p.decls.type_params(resolver), [param]
                        if self.p.decls.supers(*param).is_empty()
                        && matches!(self.p.types.get(t), temper_tmpl::TypeData::TypeParam {decl} if decl == *param))
                        && matches!(sig.params, [conn, TypeId::BOOLEAN, TypeId::BOOLEAN, cookies, fetch, missing]
                            if *conn == t && self.matches_callback(*cookies, &[t], t)
                            && self.matches_callback(*fetch, &[t], t)
                            && self.matches_callback(*missing, &[], t));
                    if !valid {
                        return Err("expected session resolver <T>(T, Boolean, Boolean, fn (T): T, fn (T): T, fn (): T): T".into());
                    }
                    format!("{}.{}", self.root, self.names.get(resolver))
                } else {
                    // Manifests predating portable session resolution.
                    "(fn conn, configured, done, cookies, fetch, missing ->\n    cond do\n      !configured -> missing.()\n      done -> conn\n      true -> fetch.(cookies.(conn))\n    end\n  end).".into()
                };
                let code = profile
                    .template(include_str!("conn_session.ex"))
                    .replace("Temper.Portable.get_entry", &get)
                    .trim_end()
                    .replace("Temper.Portable.put_entry", &put)
                    .replace("Temper.Portable.delete_entry", &delete)
                    .replace("Temper.Portable.store_session", &target)
                    .replace("Temper.Portable.resolve_session", &resolver)
                    .replace(
                        "Temper.Portable.session_action",
                        &format!("{}.{}", self.root, self.names.get(selector)),
                    );
                return Ok(("fetch_session".into(), 2, code));
            }
            Binding::FetchCookies {
                response, values, ..
            } => {
                let string = TypeId::STRING;
                if !matches!(sig.params, [headers] if self.core_type(*headers, "core.type List") && self.p.types.args(*headers) == [string])
                    || !self.core_type(sig.result, "core.type Map")
                    || self.p.types.args(sig.result) != [string, string]
                {
                    return Err("expected (List<String>): Map<String, String>".into());
                }
                let overlay = m
                    .items
                    .iter()
                    .find_map(|&id| match self.p.nodes.get(id) {
                        Node::Function { decl, .. } if self.p.name(decl) == response => Some(decl),
                        _ => None,
                    })
                    .ok_or("missing response cookie overlay")?;
                let valid = self.p.signature(overlay).is_some_and(|f| {
                    let [request, changes] = f.params else {
                        return false;
                    };
                    !f.bubbles
                        && !f.optional.iter().any(|&x| x)
                        && *request == sig.result
                        && f.result == sig.result
                        && self
                            .p
                            .types
                            .nullable_of(string)
                            .is_some_and(|ty| self.string_pairs(*changes, ty))
                });
                if !valid
                    || !self.p.decls.get(overlay).facts.contains(Facts::EXPORTED)
                    || !self.p.decls.type_params(overlay).is_empty()
                    || self.effects.needs(overlay)
                {
                    return Err(
                        "expected exported response cookie overlay accepting nullable values"
                            .into(),
                    );
                }
                let (reader, _, _, fold) = exported(values)?;
                let types = &self.p.types;
                let invalid = "expected a cookie fold with nullable request lookup, opaque replies and a separate payload callback";
                // The original fold takes one ready list. The two-pass
                // policy takes lazy option readers and paired codecs.
                let [cookies, inputs @ .., accepted, payload] = fold.params else {
                    return Err(invalid.into());
                };
                let (lookup, read, template) = match inputs {
                    [names, lookup, read] if *names == sig.params[0] => {
                        (lookup, read, include_str!("legacy_cookie_reads.ex"))
                    }
                    [signed, encrypted, lookup, verify, decrypt]
                        if self.matches_callback(*signed, &[], sig.params[0])
                            && self.matches_callback(*encrypted, &[], sig.params[0])
                            && self.host_callback(*verify).is_some_and(|f| {
                                self.matches_callback(*decrypt, &[string, string], f.result)
                            }) =>
                    {
                        (lookup, verify, include_str!("cookie_reads.ex"))
                    }
                    _ => return Err(invalid.into()),
                };
                if !matches!(self.p.decls.type_params(reader),
                    [v, r] if fold.result == *cookies
                    && self.core_type(*cookies, "core.type Map")
                    && types.nullable_of(string).is_some_and(|ty| self.matches_callback(*lookup, &[string], ty))
                    && matches!((types.args(*cookies), self.host_callback(*read)),
                        ([TypeId::STRING, value], Some(callback))
                        if opaque(*value, *v) && opaque(callback.result, *r)
                        && callback.params == [string, string]
                        && self.matches_callback(*accepted, &[callback.result], TypeId::BOOLEAN)
                        && self.matches_callback(*payload, &[callback.result], *value)))
                {
                    return Err(invalid.into());
                }
                let code = connection_template(include_str!("fetch_cookies.ex"), conn_type)
                    .replace("COOKIE_READS", template.trim_end())
                    .trim_end()
                    .replace(":temper_cookie_cache", &cookie_cache("keys"))
                    .replace("Temper.Portable.request_cookies", &target)
                    .replace(
                        "Temper.Portable.read_cookie_values",
                        &format!("{}.{}", self.root, self.names.get(reader)),
                    )
                    .replace(
                        "Temper.Portable.response_cookies",
                        &format!("{}.{}", self.root, self.names.get(overlay)),
                    )
                    .replace(":temper_unfetched_types", marker_types);
                return Ok(("fetch_cookies".into(), 2, code));
            }
            Binding::CookieEncoder { expiry, .. } => {
                let string = TypeId::STRING;
                let int = TypeId::INT32;
                let boolean = TypeId::BOOLEAN;
                let nullable = self
                    .p
                    .types
                    .nullable_of(string)
                    .ok_or("expected nullable cookie attributes")?;
                if sig.params
                    != [
                        string, string, string, nullable, string, boolean, boolean, nullable,
                        nullable,
                    ]
                    || sig.result != string
                {
                    return Err(
                        "expected cookie strings, optional attributes and two Boolean flags".into(),
                    );
                }
                let date = m
                    .items
                    .iter()
                    .find_map(|&id| match self.p.nodes.get(id) {
                        Node::Function { decl, .. } if self.p.name(decl) == expiry => Some(decl),
                        _ => None,
                    })
                    .ok_or("missing cookie expiry formatter")?;
                if !self.p.decls.get(date).facts.contains(Facts::EXPORTED)
                    || !self.p.decls.type_params(date).is_empty()
                    || self.effects.needs(date)
                    || !self.p.signature(date).is_some_and(|f| {
                        !f.bubbles
                            && !f.optional.contains(&true)
                            && f.params == [int, string, int, int, int, int, int, string]
                            && f.result == string
                    })
                {
                    return Err("expected exported cookie expiry formatter with weekday, year, month, day, time and age".into());
                }
                let code = include_str!("cookie_encoder.ex")
                    .trim_end()
                    .replace("Temper.Portable.encode_cookie", &target)
                    .replace(
                        "Temper.Portable.cookie_expiry",
                        &format!("{}.{}", self.root, self.names.get(date)),
                    );
                return Ok(("encode".into(), 2, code));
            }
            Binding::SendResp {
                action,
                delivery,
                state_error,
                cookie_headers,
                chunk,
                cookie_overflow,
                status_module,
                cookie_module,
                ..
            } => {
                if !self.callback_list(self.p.decls.type_params(decl), &sig, binding) {
                    return Err(
                        "expected <T>(List<fn (T): T>, T, fn (T): T, fn (): Void): T".into(),
                    );
                }
                let cases = if let Some(action) = action {
                    let (selector, params, body, signature) = exported(action)?;
                    if !matches!(self.p.decls.type_params(selector), [t] if opaque(signature.result, *t))
                        || signature.params
                            != [
                                TypeId::STRING,
                                signature.result,
                                signature.result,
                                signature.result,
                            ]
                    {
                        return Err("expected send action <T>(String, T, T, T): T".into());
                    }
                    self.literal_actions(params, body).ok_or(
                        "expected literal state comparisons returning send action parameters",
                    )?
                } else {
                    // Compatibility for existing manifests without an action selector.
                    vec![(Some("unset"), 0), (Some("set"), 1), (None, 2)]
                };
                let clauses = send_clauses(profile, &cases)?;
                let clauses = format!(
                    "@spec send_resp({conn_type}.t()) :: {conn_type}.t() | no_return()\n{clauses}"
                );
                let modes = if let Some(name) = delivery {
                    let (selector, params, body, signature) = exported(name)?;
                    if !matches!(self.p.decls.type_params(selector), [t] if opaque(signature.result, *t))
                        || !matches!(signature.params, [TypeId::STRING, rest @ ..]
                            if rest == [signature.result; 4])
                    {
                        return Err("expected delivery selector <T>(String, T, T, T, T): T".into());
                    }
                    self.literal_actions(params, body)
                        .ok_or("expected literal state comparisons returning delivery parameters")?
                } else {
                    // Manifests predating the portable delivery selector.
                    vec![
                        (Some("set"), 0),
                        (Some("set_chunked"), 1),
                        (Some("set_file"), 2),
                        (None, 3),
                    ]
                };
                let dispatch = delivery_clauses(&modes)?;
                let limit = if let Some(predicate) = cookie_overflow {
                    let (decl, params, body, sig) = exported(predicate)?;
                    if !self.p.decls.type_params(decl).is_empty()
                        || sig.params != [TypeId::INT64]
                        || sig.result != TypeId::BOOLEAN
                    {
                        return Err("expected cookie overflow predicate (Int64): Boolean".into());
                    }
                    self.byte_limit(params, body).ok_or(
                        "expected a direct comparison of encoded bytes exceeding a nonnegative literal limit",
                    )?
                } else {
                    4096
                };
                let headers = if let Some(name) = cookie_headers {
                    let (fold, params, body, signature) = exported(name)?;
                    let pair_value = |list| {
                        let types = &self.p.types;
                        let [pair] = types.args(list) else {
                            return None;
                        };
                        let [TypeId::STRING, value] = types.args(*pair) else {
                            return None;
                        };
                        (self.core_type(list, "core.type List")
                            && self.core_type(*pair, "core.type Pair"))
                        .then_some(*value)
                    };
                    if !matches!((self.p.decls.type_params(fold), signature.params),
                        ([v], [entries, headers, encode])
                        if pair_value(*entries).is_some_and(|value| opaque(value, *v)
                            && self.matches_callback(*encode, &[TypeId::STRING, value], TypeId::STRING))
                        && pair_value(*headers) == Some(TypeId::STRING) && *headers == signature.result)
                    {
                        return Err("expected generic cookie entries, string headers and a matching cookie encoder".into());
                    }
                    if !self.direct_entry_fold(params, body) {
                        return Err(
                            "expected a direct cookie fold with no other reads of the entries"
                                .into(),
                        );
                    }
                    format!(
                        "{}.{}(ready.resp_cookies, ready.resp_headers, &encode_cookie!/2)",
                        self.root,
                        self.names.get(fold)
                    )
                } else {
                    // Compatibility with manifests that predate the portable fold.
                    r#"Enum.reduce(ready.resp_cookies, ready.resp_headers, fn {key, options}, headers ->
        [{"set-cookie", encode_cookie!(key, options)} | headers]
      end)"#.to_owned()
                };
                let traversal = self.chunk_traversal(m, chunk.as_ref())?;
                let replies =
                    self.chunk_replies(m, chunk.as_ref().and_then(|c| c.reply.as_ref()))?;
                let check = check_state(state_error, "expected", "ready.state")?;
                let body = profile
                    .template(include_str!("send_resp.ex"))
                    .replace("    CHECK_RESPONSE_STATE", &indent(&indent(&check)))
                    .replace("CHUNK_REPLIES", &replies)
                    .replace("IODATA_CLAUSES", &traversal)
                    .replace("COOKIE_HEADERS", &headers)
                    .trim_end()
                    .replace("DELIVERY_CLAUSES", &dispatch)
                    .replace("COOKIE_BYTE_LIMIT", &limit.to_string())
                    .replace("Temper.Portable.send_response", &target)
                    .replace(
                        "Plug.Conn.Cookies",
                        cookie_module.as_deref().unwrap_or("Plug.Conn.Cookies"),
                    )
                    .replace(
                        "Plug.Conn.Status",
                        status_module.as_deref().unwrap_or("Plug.Conn.Status"),
                    );
                return Ok(("send_resp".to_owned(), 1, format!("{clauses}\n\n{body}")));
            }
            Binding::RunBeforeSend {
                states,
                state_error,
                ..
            } => {
                if !self.callback_list(self.p.decls.type_params(decl), &sig, binding) {
                    return Err("expected <T>(List<fn (T): T>, T): T".into());
                }
                let allowed = match states {
                    Some(name) => self.state_literals(m, name).ok_or(
                        "states must name an exported String predicate comparing its argument to literal Plug states",
                    )?,
                    None => ":set, :set_file, :set_chunked".into(),
                };
                let check = indent(&check_state(state_error, "state", "result.state")?);
                let body = format!(
                    r#"def {name}(%{conn_type}{{private: private}} = conn, state) when state in [{allowed}] do
  result = {target}(private[:before_send] || [], %{{conn | state: state}})

{check}

  result
end"#
                );
                return Ok((name.to_owned(), 2, body));
            }
            Binding::BeforeSend { .. } => {
                if !self.callback_list(self.p.decls.type_params(decl), &sig, binding) {
                    return Err("expected <T>(List<fn (T): T>, fn (T): T): List<fn (T): T>".into());
                }
                let guard = unsent_guard(profile, name, 1);
                let body = format!(
                    "@spec {name}({conn_type}.t(), ({conn_type}.t() -> {conn_type}.t())) :: {conn_type}.t()\n{guard}def {name}(%{conn_type}{{}} = conn, callback) when is_function(callback, 1) do\n  update_in(conn.private[:before_send], &{target}(&1 || [], callback))\nend"
                );
                return Ok((name.to_owned(), 2, body));
            }
            Binding::OptionalDelegate {
                module,
                target: host,
                name,
                params: args,
                default_options,
                deprecated,
                ..
            } => {
                if !sig.params.is_empty()
                    || !self.core_type(sig.result, "core.type Pair")
                    || self.p.types.args(sig.result) != [TypeId::STRING; 2]
                {
                    return Err(
                        "expected optional dependency failure policy (): Pair<String, String>"
                            .into(),
                    );
                }
                if !alias_name(host)
                    || host == module
                    || host.starts_with("Temper.")
                    || host == "Temper"
                    || host.starts_with("Elixir.")
                    || host == "Elixir"
                {
                    return Err("expected an external Elixir module for optional delegate".into());
                }
                check_name(name)?;
                let arity = args.len();
                if arity > 255 || (*default_options && arity == 0) {
                    return Err(
                        "invalid optional delegate arity or missing final options parameter".into(),
                    );
                }
                let mut seen = HashSet::new();
                for arg in args {
                    check_name(arg)?;
                    if !seen.insert(arg) {
                        return Err(format!("duplicate optional delegate parameter {arg}"));
                    }
                }
                let arguments = args.join(", ");
                let default = if *default_options { r" \\ []" } else { "" };
                let deprecation = if *deprecated {
                    format!("@deprecated \"Use {host}.{name}/{arity} instead\"\n")
                } else {
                    String::new()
                };
                let code = format!(
                    r#"@compile {{:no_warn_undefined, {{{host}, :{name}, {arity}}}}}
{deprecation}def {name}({arguments}{default}) do
  if Code.ensure_loaded?({host}) do
    {host}.{name}({arguments})
  else
    {{warning, reason}} = {target}()
    IO.warn(warning, [])
    :erlang.raise(:exit, reason, [])
  end
end"#
                );
                return Ok((name.clone(), arity, code));
            }
            Binding::LegacyMime { .. } => {
                if !matches!(sig.params, [list] if self.core_type(*list, "core.type List")
                    && self.p.types.args(*list) == [TypeId::STRING])
                    || sig.result != TypeId::BOOLEAN
                {
                    return Err("expected MIME validity policy (List<String>): Boolean".into());
                }
                let code = include_str!("legacy_mime.ex")
                    .trim_end()
                    .replace("Temper.Portable.valid_mime", &target);
                return Ok(("valid?".into(), 1, code));
            }
            Binding::MediaType { .. } => {
                if !matches!((self.p.decls.type_params(decl), sig.params),
                    ([param], [TypeId::STRING, TypeId::BOOLEAN, fallback, accept])
                    if self.p.decls.supers(*param).is_empty()
                    && matches!(self.p.types.get(*fallback), temper_tmpl::TypeData::TypeParam {decl} if decl == *param)
                    && sig.result == *fallback
                    && self.host_callback(*accept).is_some_and(|f| f.result == sig.result
                        && matches!(f.params, [TypeId::STRING,TypeId::STRING,map]
                            if self.core_type(*map, "core.type Map") && self.p.types.args(*map) == [TypeId::STRING,TypeId::STRING])))
                {
                    return Err("expected a media parser with a generic fallback and a (String, String, Map<String, String>) callback".into());
                }
                let code = [("media_type",true),("content_type",false)].map(|(name,wildcards)| format!(
                    "@spec {name}(binary()) :: {{:ok, type :: binary(), subtype :: binary(), params()}} | :error\ndef {name}(text) when is_binary(text), do: {target}(text, {wildcards}, :error, &{{:ok, &1, &2, &3}})"
                )).join("\n\n");
                let code = format!("@type params :: %{{optional(binary()) => binary()}}\n\n{code}");
                return Ok(("media_type".into(), 1, code));
            }
            Binding::BinaryList { .. } => {
                if sig.params != [TypeId::STRING]
                    || !self.core_type(sig.result, "core.type List")
                    || self.p.types.args(sig.result) != [TypeId::STRING]
                {
                    return Err("expected (String): List<String>".into());
                }
                return Ok((
                    name.to_owned(),
                    1,
                    format!(
                        "@spec {name}(binary()) :: [binary()]\ndef {name}(text) when is_binary(text), do: {target}(text)"
                    ),
                ));
            }
            Binding::BinaryMap { name, .. } => {
                check_name(name)?;
                if sig.params != [TypeId::STRING]
                    || !self.core_type(sig.result, "core.type Map")
                    || self.p.types.args(sig.result) != [TypeId::STRING, TypeId::STRING]
                {
                    return Err("expected (String): Map<String, String>".into());
                }
                return Ok((
                    name.clone(),
                    1,
                    format!("def {name}(data) when is_binary(data), do: {target}(data)"),
                ));
            }
            Binding::StringOrFalse { .. } => {
                if sig.params != [TypeId::STRING]
                    || self.p.types.nullable_of(TypeId::STRING) != Some(sig.result)
                {
                    return Err("expected (String): String?".into());
                }
                return Ok((
                    name.to_owned(),
                    1,
                    format!(
                        "@spec {name}(binary()) :: binary() | false\ndef {name}(text) when is_binary(text), do: {target}(text) || false"
                    ),
                ));
            }
            Binding::Conn { inputs, .. } => (inputs, None),
            Binding::Plug { inputs, update, .. } => (inputs, Some(update)),
        };
        if inputs.len() != sig.params.len() {
            return Err(format!("expected {} inputs", sig.params.len()));
        }
        let mut extra = vec![];
        let mut body_key = None;
        let mut args = vec![];
        for ((input, &ty), &param) in inputs.iter().zip(sig.params).zip(self.p.nodes.list(params)) {
            if input == "arg" && update.is_none() {
                let Node::Param { decl } = self.p.nodes.get(param) else {
                    return Err("invalid parameter".into());
                };
                let arg = self.names.get(decl);
                if ty != TypeId::STRING || arg == "conn" {
                    return Err("arg requires a String parameter distinct from conn".into());
                }
                extra.push(arg);
                args.push(arg.to_owned());
                continue;
            }
            if matches!(input.as_str(), "req_headers" | "resp_headers") {
                if !self.header_list(ty) {
                    return Err(format!("{input} requires List<Pair<String, String>>"));
                }
                args.push(format!("conn.{input}"));
                continue;
            }
            let (expected, value) = if let Some(key) = input.strip_prefix("body_params.") {
                if update.is_none()
                    || body_key.is_some()
                    || key.is_empty()
                    || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                {
                    return Err("expected one simple body_params key on a plug".into());
                }
                body_key = Some(key);
                (TypeId::STRING, "value".to_owned())
            } else if input == "scheme" {
                (TypeId::STRING, "Atom.to_string(conn.scheme)".to_owned())
            } else {
                (field(input)?, format!("conn.{input}"))
            };
            if ty != expected {
                return Err(format!("incompatible input type for {input}"));
            }
            args.push(value);
        }
        // Only inline a complete literal body with no inputs. Otherwise
        // evaluating the projections or the body may have observable effects.
        let call = if args.is_empty()
            && let Some(literal) = self.literal_return(body)
        {
            literal?
        } else {
            format!("{target}({})", args.join(", "))
        };
        let Some(update) = update else {
            let name = match binding {
                Binding::Conn {
                    name: Some(alias), ..
                } => {
                    check_name(alias)?;
                    alias.as_str()
                }
                _ => name,
            };
            let mut precondition = String::new();
            let mut result = call;
            let update = match binding {
                Binding::Conn { update, .. } => update.as_deref(),
                _ => None,
            };
            if let Some(field) = update {
                match field {
                    "halted" => {
                        if sig.result != TypeId::BOOLEAN {
                            return Err("halted update requires Boolean".into());
                        }
                    }
                    "req_headers" | "resp_headers" => {
                        if !self.header_list(sig.result) {
                            return Err(format!(
                                "{field} update requires List<Pair<String, String>>"
                            ));
                        }
                        precondition = unsent_guard(profile, name, extra.len());
                    }
                    _ => return Err(format!("unsupported connection update {field:?}")),
                }
                result = format!("%{{conn | {field}: {result}}}");
            }
            // Infer projections from the checked Temper result, never the host alias.
            let return_type = if update.is_some() {
                Some(format!("{conn_type}.t()"))
            } else {
                self.host_type(sig.result)
            };
            let spec = return_type.map_or_else(String::new, |ty| {
                let arguments = ", binary()".repeat(extra.len());
                format!("@spec {name}({conn_type}.t(){arguments}) :: {ty}\n")
            });
            let conn = if args.len() == extra.len() && update.is_none() {
                "_conn"
            } else {
                "conn"
            };
            let mut params = format!("%{conn_type}{{}} = {conn}");
            for arg in &extra {
                params.push_str(&format!(", {arg}"));
            }
            let guard = if extra.is_empty() {
                String::new()
            } else {
                format!(
                    " when {}",
                    extra
                        .iter()
                        .map(|arg| format!("is_binary({arg})"))
                        .collect::<Vec<_>>()
                        .join(" and ")
                )
            };
            return Ok((
                name.to_owned(),
                extra.len() + 1,
                format!("{spec}{precondition}def {name}({params}){guard}, do: {result}"),
            ));
        };
        if field(update)? != sig.result {
            return Err(format!("incompatible result type for {update}"));
        }
        let write = format!("%{{conn | {update}: {call}}}");
        // Only project the updated field and, optionally, one checked
        // body parameter. Other projections can have observable conversions.
        let guard = if sig.result == TypeId::STRING
            && inputs.len() == 1 + usize::from(body_key.is_some())
            && let Some(index) = inputs.iter().position(|input| input == update)
        {
            self.field_guard(self.p.nodes.list(params)[index], body)
        } else {
            None
        };
        let callback = if let Some(key) = body_key {
            let prefix = guard
                .map(|(pattern, _)| format!("{update}: {pattern}, "))
                .unwrap_or_default();
            // Structs can implement Access. Skip only known unfetched markers
            // and keep the lookup behind the proven field guard.
            format!(
                r#"def call(%{conn_type}{{{prefix}body_params: %kind{{}}}} = conn, []) when kind in {marker_types}, do: conn
def call(%{conn_type}{{{prefix}body_params: params}} = conn, []) do
  case params["{key}"] do
    value when is_binary(value) ->
      if String.valid?(value), do: {write}, else: conn
    _ -> conn
  end
end"#
            )
        } else if let Some((pattern, hit)) = guard
            && let Some(replacement) = self.literal_return(hit)
        {
            let replacement = replacement?;
            format!(
                "def call(%{conn_type}{{{update}: {pattern}}} = conn, []), do: %{{conn | {update}: {replacement}}}"
            )
        } else {
            format!("def call(%{conn_type}{{}} = conn, []), do: {write}")
        };
        let fallback = if body_key.is_some() {
            format!("%{conn_type}{{}} = conn")
        } else {
            "conn".to_owned()
        };
        Ok((
            "call".into(),
            2,
            format!(
                "@behaviour Plug\n\n@impl true\ndef init([]), do: []\n\n@impl true\n{callback}\ndef call({fallback}, []), do: conn"
            ),
        ))
    }
}
