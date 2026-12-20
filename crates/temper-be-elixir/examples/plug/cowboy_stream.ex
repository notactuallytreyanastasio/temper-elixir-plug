# The downstream app supplies the request-specific reads and writes.
# The generated Temper loop owns demand and stops on the first error.
defmodule EchoStream do
  def relay(conn, read, write) do
    Temper.Middleware.relay_body(
      {:ok, conn},
      read,
      write,
      &match?({:error, _}, &1),
      &match?({:more, _, _}, &1)
    )
  end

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

defmodule EchoProfile do
  def edit_status(text, current), do: Temper.Middleware.profile_edit_status(text, current)

  def valid?(text) do
    {error, _state} = Temper.Middleware.preferences_error(%{}, text)
    is_nil(error)
  end

  def encode(name, token, revision) do
    {body, _state} = Temper.Middleware.versioned_profile_json(%{}, name, token, revision)
    body
  end
end
