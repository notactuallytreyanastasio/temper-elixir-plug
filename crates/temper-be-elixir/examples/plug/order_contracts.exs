# Check the actual BEAM signatures against the struct selected by this consumer.
client = if Code.ensure_loaded?(Temper.Plug.Test), do: Temper.Plug.Test, else: Plug.Test
conn = client.conn(:get, "/orders")
type = inspect(conn.__struct__) <> ".t()"

{:ok, specs} = Code.Typespec.fetch_specs(Temper.Orders.Http)

for {name, arity, expected} <- [
      {:transfer_upload, 3, "transfer_upload(#{type}, binary(), pid()) :: boolean()"},
      {:halt, 1, "halt(#{type}) :: #{type}"},
      {:put_header, 3, "put_header(#{type}, binary(), binary()) :: #{type}"}
    ] do
  [spec] = Map.fetch!(Map.new(specs), {name, arity})
  ^expected = Code.Typespec.spec_to_quoted(name, spec) |> Macro.to_string()
end

# These specs come from resolved type arguments in the Temper bodies.
for {module, name, arity, expected} <- [
      {Temper.Orders, :queue_attachment, 2, "queue_attachment(#{type}, pid()) :: #{type}"},
      {Temper.Orders, :audit_order, 2, "audit_order(#{type}, binary()) :: #{type}"},
      {Temper.Orders, :require_order, 1, "require_order(#{type}) :: #{type}"},
      {Temper.Orders, :attachment, 1, "attachment(#{type}) :: #{type}"},
      {Temper.Orders, :prepare_submission, 1, "prepare_submission(#{type}) :: #{type}"},
      {Temper.Orders, :finish_submission, 4,
       "finish_submission(#{type}, integer(), binary(), binary() | nil) :: #{type}"},
      {Temper.Orders, :search_orders, 1, "search_orders(#{type}) :: #{type}"},
      {Temper.Orders, :preview_note, 1, "preview_note(#{type}) :: #{type}"},
      {Temper.Orders, :preview_after_query, 1, "preview_after_query(#{type}) :: #{type}"},
      {Temper.Orders, :preview_after_form, 1, "preview_after_form(#{type}) :: #{type}"},
      {Temper.Orders.Search, :search, 1, "search(#{type}) :: #{type}"},
      {Temper.Orders.Notes, :preview, 1, "preview(#{type}) :: #{type}"}
    ] do
  {:ok, contracts} = Code.Typespec.fetch_specs(module)
  [spec] = Map.fetch!(Map.new(contracts), {name, arity})

  ^expected =
    Code.Typespec.spec_to_quoted(name, spec)
    |> Code.quoted_to_algebra()
    |> Inspect.Algebra.format(:infinity)
    |> IO.iodata_to_binary()
end

updated = Temper.Orders.Http.put_header(conn, "x-order", "test")
halted = Temper.Orders.Http.halt(updated)
false = conn.halted
false = updated.halted
true = halted.halted
true = halted.__struct__ == conn.__struct__
nil = List.keyfind(conn.resp_headers, "x-order", 0)
{"x-order", "test"} = List.keyfind(halted.resp_headers, "x-order", 0)

alias Temper.Orders.Http.Connection
{:ok, wrapper_types} = Code.Typespec.fetch_types(Connection)
{:type, {:t, _, []} = wrapper} = List.keyfind(wrapper_types, :type, 0)
expected_wrapper = "t() :: %Temper.Orders.Http.Connection{value: #{type}}"
^expected_wrapper = Code.Typespec.type_to_quoted(wrapper) |> Macro.to_string()

{:ok, methods} = Code.Typespec.fetch_specs(Connection)
20 = length(methods)

for {name, arity, expected} <- [
      {:new, 1, "new(#{type}) :: t()"},
      {:upload_name, 2, "upload_name(t(), binary()) :: binary() | nil"},
      {:upload_type, 2, "upload_type(t(), binary()) :: binary() | nil"},
      {:method, 1, "method(t()) :: binary()"},
      {:has_query_param, 2, "has_query_param(t(), binary()) :: boolean()"},
      {:fetch_query, 2, "fetch_query(t(), integer()) :: #{type}"},
      {:respond, 3, "respond(t(), integer(), binary()) :: #{type}"},
      {:send_file, 3, "send_file(t(), integer(), binary()) :: #{type}"},
      {:send_file_from, 4, "send_file_from(t(), integer(), binary(), integer()) :: #{type}"},
      {:send_file_range, 5, "send_file_range(t(), integer(), binary(), integer(), integer()) :: #{type}"},
      {:send_chunked, 2, "send_chunked(t(), integer()) :: #{type}"},
      {:before_send, 2, "before_send(t(), (#{type} -> #{type})) :: #{type}"}
    ] do
  [spec] = Map.fetch!(Map.new(methods), {name, arity})
  ^expected = Code.Typespec.spec_to_quoted(name, spec) |> Macro.to_string()
end

# Exercise raw filename bytes without depending on a multipart header decoder.
for module <- [Plug.Upload, Temper.Plug.Upload], Code.ensure_loaded?(module) do
  filename = <<255, 0, 47, 128>>
  expected = Base.url_encode64(filename, padding: false)
  upload = struct!(module, filename: filename, content_type: "text/plain", path: "unused")
  body = %{"file" => upload, "map" => Map.from_struct(upload), "list" => [upload]}
  record = Connection.new(%{conn | body_params: body})
  ^expected = Connection.upload_name(record, "file")
  "text/plain" = Connection.upload_type(record, "file")

  for key <- ["missing", "map", "list"] do
    nil = Connection.upload_name(record, key)
    nil = Connection.upload_type(record, key)
  end
end

request = client.conn(:get, "/orders?name=tea")
fetched = request |> Connection.new() |> Connection.fetch_query(64)
%{"name" => "tea"} = fetched.query_params
wrapped = Connection.new(fetched)
"GET" = Connection.method(wrapped)
true = Connection.has_query_param(wrapped, "name")
false = Connection.has_query_param(wrapped, "missing")

for {query, status, body} <- [
      {"", 400, "missing query"},
      {"q[]=", 422, "expected text"},
      {"q=", 400, "empty query"},
      {"q=tea", 200, "tea"}
    ] do
  reply = client.conn(:get, "/orders?" <> query) |> Temper.Orders.search_orders()
  {^status, _, ^body} = client.sent_resp(reply)
  true = reply.halted == (status != 200)
end

pending =
  Connection.before_send(Connection.new(fetched), fn reply ->
    Temper.Orders.Http.put_header(reply, "x-name", reply.query_params["name"])
  end)

nil = List.keyfind(pending.resp_headers, "x-name", 0)
sent = Connection.respond(Connection.new(pending), 200, "saved")
{200, headers, "saved"} = client.sent_resp(sent)
{"x-name", "tea"} = List.keyfind(headers, "x-name", 0)
