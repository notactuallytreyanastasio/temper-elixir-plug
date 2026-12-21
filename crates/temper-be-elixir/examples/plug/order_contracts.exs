# Check the actual BEAM signatures against the struct selected by this consumer.
client = if Code.ensure_loaded?(Temper.Plug.Test), do: Temper.Plug.Test, else: Plug.Test
conn = client.conn(:get, "/orders")
type = inspect(conn.__struct__) <> ".t()"

{:ok, specs} = Code.Typespec.fetch_specs(Temper.Orders.Http)

for {name, arity, expected} <- [
      {:halt, 1, "halt(#{type}) :: #{type}"},
      {:put_header, 3, "put_header(#{type}, binary(), binary()) :: #{type}"}
    ] do
  [spec] = Map.fetch!(Map.new(specs), {name, arity})
  ^expected = Code.Typespec.spec_to_quoted(name, spec) |> Macro.to_string()
end

updated = Temper.Orders.Http.put_header(conn, "x-order", "test")
halted = Temper.Orders.Http.halt(updated)
false = conn.halted
false = updated.halted
true = halted.halted
true = halted.__struct__ == conn.__struct__
nil = List.keyfind(conn.resp_headers, "x-order", 0)
{"x-order", "test"} = List.keyfind(halted.resp_headers, "x-order", 0)
