# Network Access

*NetRequest* is a builder class for an HTTP send.
None of the methods except *send* actually initiate anything.

    export class NetRequest(

The URL to request.

      private url: String,
    ) {
      private var method: String = "GET";
      private var bodyContent: String? = null;
      private var bodyMimeType: String? = null;

*Post* switches the HTTP method to "POST" and makes sure that
a body with the given textual content and mime-type will be sent
along.

      public post(content: String, mimeType: String): Void {
        this.method = "POST";
        this.bodyContent = content;
        this.bodyMimeType = mimeType;
      }

*Send* makes a best effort to actual send an HTTP method.
Backends may or may not support all request features in which
case, send should return a broken promise.

      public send(): Promise<NetResponse> {
        sendRequest(
          this.url,
          this.method,
          this.bodyContent,
          this.bodyMimeType,
        )
      }
    }

Response bundles together parts of an HTTP response.

    @connected
    export interface NetResponse {

*status* is an [HTTP Status Code](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Status).

      @connected
      get status(): Int;

*contentType* describes the content type of the body if any.

      @connected
      get contentType(): String?;

*bodyContent* is the textual content of the body if it is textual.

      @connected
      get bodyContent(): Promise<String?>;
    }

This connected method does the work but is not directly
accessible to Temper code.

    @connected
    let sendRequest(
      url: String,
      method: String,
      bodyContent: String?,
      bodyMimeType: String?,
    ): Promise<NetResponse>;

*getIfNoneMatch* sends a GET with one If-None-Match field on the
initial request. A 304 is a response with an empty body. Backends
without conditional GET support break the promise without sending.

    @connected(["interp", "elixir"])
    export let getIfNoneMatch(url: String, validator: String): Promise<NetResponse> {
      let result = new PromiseBuilder<NetResponse>();
      result.breakPromise();
      result.promise
    }

*responseEtag* returns the final response's single ASCII entity tag,
including quotes and any weak prefix. Missing, ambiguous, malformed or
unsupported tags yield null.

    @connected(["interp", "elixir"])
    export let responseEtag(response: NetResponse): String? {
      null
    }

*postIfMatch* sends a POST with one If-Match field. Only the initial
request receives the validator. Unsupported targets break the promise
without sending an unguarded write.

    @connected(["interp", "elixir"])
    export let postIfMatch(
      url: String, content: String, mimeType: String, validator: String,
    ): Promise<NetResponse> {
      let result = new PromiseBuilder<NetResponse>();
      result.breakPromise();
      result.promise
    }
