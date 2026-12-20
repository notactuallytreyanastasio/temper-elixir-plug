# The downstream app supplies the request-specific reads and writes.
# The generated Temper loop owns demand and stops on the first error.
defmodule EchoStream do
  def run(conn, produce, write) do
    {result, _state} =
      Temper.Middleware.stream_response(
        %{},
        3,
        produce,
        {:ok, conn},
        write,
        &match?({:ok, _}, &1)
      )

    result
  end
end
