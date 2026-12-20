@spec inform(Plug.Conn.t(), Plug.Conn.status(), Keyword.t()) :: Plug.Conn.t()
def inform(%Plug.Conn{adapter: {_, _}} = conn, status, headers \\ []),
  do: dispatch_inform(conn, Plug.Conn.Status.code(status), headers, false)

@spec inform!(Plug.Conn.t(), Plug.Conn.status(), Keyword.t()) :: Plug.Conn.t()
def inform!(%Plug.Conn{adapter: {_, _}} = conn, status, headers \\ []),
  do: dispatch_inform(conn, Plug.Conn.Status.code(status), headers, true)

defp dispatch_inform(
       %Plug.Conn{adapter: {adapter, payload}, state: state} = conn,
       code,
       headers,
       strict
     ) do
  action =
    Temper.Portable.inform_action(
      code,
      state in @unsent,
      strict,
      :invalid,
      :sent,
      :optional,
      :required
    )

  case action do
    value when value == :invalid or not is_integer(code) ->
      raise ArgumentError, "inform expects a status code between 100 and 199, got: #{code}"

    :sent ->
      raise Plug.Conn.AlreadySentError

    policy when policy in [:optional, :required] ->
      case adapter.inform(payload, code, headers) do
        :ok ->
          conn

        {:ok, next} ->
          %{conn | adapter: {adapter, next}}

        {:error, :not_supported} when policy == :optional ->
          conn

        {:error, :not_supported} ->
          raise "inform is not supported by #{inspect(adapter)}." <>
                  "You should either delete the call to `inform!/3` or switch to an " <>
                  "adapter that does support informational such as Plug.Cowboy"
      end
  end
end
