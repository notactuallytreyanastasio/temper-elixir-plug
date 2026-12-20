@behaviour Plug
require Logger
@csrf_digest Base.url_encode64("HS256", padding: false) <> "."

@spec call(Plug.Conn.t(), {term(), term(), term()}) :: Plug.Conn.t()
def call(%Plug.Conn{} = conn, {key, mode, allowed}) do
  state = dump_state_from_session(Temper.Connection.get_session(conn, key))
  :ok = load_state(conn.secret_key_base, state)

  checked =
    Temper.Portable.csrf_request(
      conn,
      conn.method,
      skip_csrf?(conn),
      fn ->
        case conn.body_params do
          %{"_csrf_token" => token} -> valid_request_token?(conn, state, token, allowed)
          _ -> false
        end
      end,
      fn ->
        token = List.first(Temper.Connection.get_req_header(conn, "x-csrf-token"))
        valid_request_token?(conn, state, token, allowed)
      end,
      mode == :clear_session,
      fn request ->
        request
        |> Temper.Connection.configure_session(ignore: true)
        |> Temper.Connection.clear_session()
      end,
      fn ->
        if mode == :exception do
          raise __MODULE__.InvalidCSRFTokenError
        else
          raise ArgumentError,
                "option :with should be one of :exception or :clear_session, got #{inspect(mode)}"
        end
      end
    )

  Temper.Connection.register_before_send(checked, fn response ->
    Temper.Portable.csrf_response(
      response,
      response.method,
      skip_csrf?(response),
      fn ->
        "XMLHttpRequest" in Temper.Connection.get_req_header(response, "x-requested-with")
      end,
      fn ->
        response
        |> Temper.Connection.get_resp_header("content-type")
        |> Enum.any?(&String.starts_with?(&1, ["text/javascript", "application/javascript"]))
      end,
      fn -> raise __MODULE__.InvalidCrossOriginRequestError end,
      &commit_csrf(&1, key, state)
    )
  end)
end

defp skip_csrf?(%{private: %{plug_skip_csrf_protection: true}}), do: true
defp skip_csrf?(_), do: false

defp valid_request_token?(_, state, <<_::binary-size(56)>> = token, _),
  do: valid_state_and_csrf_token?(state, token)

defp valid_request_token?(conn, <<_::binary-size(24)>> = state, @csrf_digest <> _ = token, allowed) do
  key = Plug.Crypto.KeyGenerator.generate(conn.secret_key_base, state)

  case Plug.Crypto.MessageVerifier.verify(token, key) do
    {:ok, <<_::binary-size(24), host::binary>>} ->
      if host == conn.host or
           Enum.any?(allowed, fn rule ->
             Temper.Portable.csrf_host(host, rule, &String.ends_with?/2)
           end) do
        true
      else
        Logger.error(
          "Plug.CSRFProtection generated token for host #{inspect(host)} " <>
            "but the host for the current request is #{inspect(conn.host)}. " <>
            "See Plug.CSRFProtection documentation for more information.\n"
        )

        false
      end

    _ ->
      false
  end
end

defp valid_request_token?(_, _, _, _), do: false

defp commit_csrf(conn, key, state) do
  Process.delete(:plug_masked_csrf_token)

  case Process.delete(:plug_unmasked_csrf_token) do
    ^state -> conn
    nil -> conn
    :delete -> Temper.Connection.delete_session(conn, key)
    current -> Temper.Connection.put_session(conn, key, current)
  end
end
