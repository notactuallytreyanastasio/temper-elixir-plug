    case {sign, encrypt} do
      {s, e} when is_boolean(s) and is_boolean(e) ->
        Temper.Portable.cookie_wire(
          s,
          e,
          is_binary(value),
          fn -> value end,
          fn -> Plug.Crypto.sign(conn.secret_key_base, key <> "_cookie", value, cookie_age(opts)) end,
          fn -> Plug.Crypto.encrypt(conn.secret_key_base, key <> "_cookie", value, cookie_age(opts)) end,
          fn message -> raise ArgumentError, message end
        )
    end
