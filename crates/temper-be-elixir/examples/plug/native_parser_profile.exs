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

    [mode] when mode in ["connection", "replacement"] ->
      [
        %{
          "kind" => "connection_struct",
          "optional_plug" => mode == "connection",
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

# Select canonical module identities in the fixture manifest, before compiling.
defmodule Replacement do
  def select(%{"kind" => "plug_application"} = app) do
    app |> Map.put("replace_plug", true) |> fields()
  end

  def select(map) when is_map(map), do: fields(map)
  def select("Temper.Plug.Multipart"), do: ":plug_multipart"
  def select("Temper.Plug"), do: "Plug"
  def select("Temper.Plug." <> name), do: "Plug." <> name
  def select(value), do: value

  defp fields(map), do: Map.new(map, fn {key, value} -> {key, select(value)} end)
end

profile =
  if options == ["replacement"] do
    # The debugger links to the matching upstream release after dropping
    # the prerelease suffix. Keep the generated package distinguishable.
    File.write!(
      Path.join(destination, "src/config.temper.md"),
      ~s(    export let version = "1.18.1-temper.0";\n),
      [:append]
    )

    Enum.map(profile, &Replacement.select/1)
  else
    profile
  end

File.write!(path, JSON.encode!(profile))
