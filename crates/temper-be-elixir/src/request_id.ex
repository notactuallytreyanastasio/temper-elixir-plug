@behaviour Plug

@impl true
def init(options) do
  {Keyword.get(options, :http_header, "x-request-id"),
   Keyword.get(options, :assign_as),
   Keyword.get(options, :logger_metadata_key, :request_id)}
end

@impl true
def call(conn, {header, assignment, metadata}) do
  candidates = Temper.Connection.get_req_header(conn, header)
  id = Temper.Portable.request_id(candidates, &byte_size/1, &generate_request_id/0)
  Logger.metadata([{metadata, id}])
  conn = if assignment, do: Temper.Connection.assign(conn, assignment, id), else: conn
  Temper.Connection.put_resp_header(conn, header, id)
end

# Match Plug's 15-byte wire layout using the local VM's time, process and counter.
defp generate_request_id do
  time = System.system_time(:nanosecond)
  process = :erlang.phash2({node(), self()}, 16_777_216)
  sequence = :erlang.unique_integer()
  Base.url_encode64(<<time::64, process::24, sequence::32>>)
end
