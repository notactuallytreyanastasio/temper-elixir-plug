@behaviour Plug
require Logger

@impl true
def init(opts), do: Keyword.get(opts, :log, :info)

@impl true
def call(conn, level) do
  Temper.Portable.instrument(
    conn,
    fn initial ->
      Logger.log(level, fn -> [initial.method, ?\s, initial.request_path] end)
      System.monotonic_time()
    end,
    fn updated, start ->
      Logger.log(level, fn ->
        elapsed = System.monotonic_time() - start
        micros = System.convert_time_unit(elapsed, :native, :microsecond)
        status = Integer.to_string(updated.status)
        Temper.Portable.log_response(updated.state == :set_chunked, status, micros)
      end)
    end,
    &Temper.Connection.register_before_send/2
  )
end
