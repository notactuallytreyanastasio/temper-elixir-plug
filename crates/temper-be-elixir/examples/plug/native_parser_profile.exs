# Build a separate fixture so the compatibility build stays untouched.
[destination] = System.argv()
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
    %{"kind" => kind} = parser when kind in ["json_parser", "form_parser"] ->
      Map.put(parser, "read_errors", errors)

    %{"kind" => "plug_parsers"} = parser ->
      Map.put(parser, "too_large", "Temper.Plug.Parsers.RequestTooLargeError")

    binding ->
      binding
  end)

File.write!(path, JSON.encode!(native))
