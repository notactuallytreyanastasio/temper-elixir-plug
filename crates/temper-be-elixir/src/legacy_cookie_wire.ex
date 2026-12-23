    case {sign, encrypt} do
      {false, false} when is_binary(value) ->
        value

      {false, false} ->
        raise ArgumentError, "cookie value must be a binary unless the cookie is signed/encrypted"

      {true, true} ->
        raise ArgumentError,
              ":encrypt automatically implies :sign. Please pass only one or the other"

      {true, false} ->
        Plug.Crypto.sign(conn.secret_key_base, key <> "_cookie", value, cookie_age(opts))

      {false, true} ->
        Plug.Crypto.encrypt(conn.secret_key_base, key <> "_cookie", value, cookie_age(opts))
    end
