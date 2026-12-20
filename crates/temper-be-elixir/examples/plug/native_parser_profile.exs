# Build a separate fixture so the compatibility build stays untouched.
[destination | options] = System.argv()
File.mkdir!(destination)
File.cp_r!("src", Path.join(destination, "src"))
path = Path.join(destination, "src/elixir.bindings.json")
bindings = path |> File.read!() |> JSON.decode!()

errors = %{
  "bad_request" => "Temper.Plug.BadRequestError",
  "timeout" => "Temper.Plug.TimeoutError"
}

native =
  Enum.map(bindings, fn
    %{"kind" => "test_connection"} = connection ->
      Map.put(connection, "unfetched", "Temper.Plug.Conn.Unfetched")

    %{"kind" => "form_parser"} = parser ->
      parser
      |> Map.put("read_errors", errors)
      |> Map.put("bad_encoding", "Temper.Plug.Parsers.BadEncodingError")

    %{"kind" => "multipart_parser"} = parser ->
      parser
      |> Map.put("native_upload", true)
      |> Map.put("bad_encoding", "Temper.Plug.Parsers.BadEncodingError")
      |> Map.put("parse_error", "Temper.Plug.Parsers.ParseError")

    %{"kind" => "upload"} = upload ->
      Map.put(upload, "upload_error", "Temper.Plug.UploadError")

    %{"kind" => "json_parser"} = parser ->
      parser
      |> Map.put("read_errors", errors)
      |> Map.put("parse_error", "Temper.Plug.Parsers.ParseError")

    %{"kind" => "plug_parsers"} = parser ->
      parser
      |> Map.put("too_large", "Temper.Plug.Parsers.RequestTooLargeError")
      |> Map.put("unsupported_media", "Temper.Plug.Parsers.UnsupportedMediaTypeError")

    binding ->
      binding
  end)

profile =
  case options do
    [] ->
      native

    ["connection"] ->
      [
        %{
          "kind" => "connection_struct",
          "optional_plug" => true,
          "module" => "Temper.Plug.Conn",
          "errors" => %{
            "Plug.Conn.AlreadySentError" => "Temper.Plug.Conn.AlreadySentError",
            "Plug.Conn.CookieOverflowError" => "Temper.Plug.Conn.CookieOverflowError",
            "Plug.Conn.InvalidHeaderError" => "Temper.Plug.Conn.InvalidHeaderError",
            "Plug.Conn.InvalidQueryError" => "Temper.Plug.Conn.InvalidQueryError",
            "Plug.Router.MalformedURIError" => "Temper.Plug.Router.MalformedURIError",
            "Plug.Router.InvalidSpecError" => "Temper.Plug.Router.InvalidSpecError",
            "Plug.Static.InvalidPathError" => "Temper.Plug.Static.InvalidPathError"
          },
          "unfetched" => "Temper.Plug.Conn.Unfetched"
        }
        | native
      ]
  end

File.write!(path, JSON.encode!(profile))
