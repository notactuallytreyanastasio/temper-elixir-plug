defmodule Consumer.CookieStoreTest do
  use ExUnit.Case

  @stores [Plug.Session.COOKIE, Temper.Plug.Session.COOKIE]
  @secret String.duplicate("k", 64)
  @conn %{secret_key_base: @secret}

  defmodule Codec do
    def encode(bytes), do: {:ok, bytes}

    def decode(bytes) do
      send(self(), {:decode, bytes})

      case bytes do
        "bad" -> :error
        "raise" -> raise ArgumentError, "codec failed"
        "stop" -> throw(:stopped)
        "nil" -> {:ok, nil}
        "false" -> {:ok, false}
        other -> {:ok, other}
      end
    end
  end

  defmodule Encoder do
    def encode(value) do
      send(self(), {:encode, value})

      case value do
        :throw -> throw(:stopped)
        :invalid -> :error
        bytes -> {:ok, bytes}
      end
    end
  end

  test "missing writer fields fail before the serializer runs" do
    for store <- @stores do
      opts = store.init(signing_salt: "current", serializer: Encoder)

      for field <- [:serializer, :signing_salt, :key_opts] do
        invalid = Map.delete(opts, field)
        error = assert_raise MatchError, fn -> store.put(@conn, nil, "value", invalid) end
        assert error.term === invalid
        refute_received {:encode, _}
      end
    end
  end

  test "encoding happens once before mode selection or connection access" do
    for store <- @stores do
      opts = store.init(signing_salt: "current", serializer: Encoder)
      invalid = Map.delete(opts, :encryption_salt)
      error = assert_raise CaseClauseError, fn -> store.put(%{}, nil, "ok", invalid) end
      assert error.term === invalid
      assert_received {:encode, "ok"}

      assert catch_throw(store.put(%{}, nil, :throw, invalid)) == :stopped
      assert_received {:encode, :throw}
      error = assert_raise MatchError, fn -> store.put(%{}, nil, :invalid, invalid) end
      assert error.term == :error
      assert_received {:encode, :invalid}
      refute_received {:encode, _}
    end
  end

  defp issue(bytes, opts) do
    config = Plug.Session.COOKIE.init([serializer: Codec] ++ opts)
    Plug.Session.COOKIE.put(@conn, nil, bytes, config)
  end

  defp outcome(store, wire, options) do
    store.get(@conn, wire, store.init(options))
  rescue
    error -> {:raised, error.__struct__, Exception.message(error)}
  end

  test "authentication and term decoding have separate logging policies" do
    opts = [signing_salt: "current"]
    invalid = issue("not an external term", opts)
    valid = issue(:erlang.term_to_binary(%{"key" => 7}), opts)

    for level <- [false, nil, :warning],
        {wire, phase} <- [{"missing", :auth}, {invalid, :decode}, {valid, :success}] do
      options = [log: level] ++ opts

      [expected, actual] =
        for store <- @stores do
          {result, log} =
            ExUnit.CaptureLog.with_log([format: "$message"], fn ->
              outcome(store, wire, options)
            end)

          {result, log}
        end

      assert actual == expected

      case {phase, level} do
        {:auth, false} ->
          assert actual == {{nil, %{}}, ""}

        {:auth, :warning} ->
          assert elem(actual, 1) =~ "could not verify incoming session cookie"

        {:decode, :warning} ->
          assert elem(actual, 1) =~ "could not decode incoming session cookie"

        {:success, _} ->
          assert actual == {{:term, %{"key" => 7}}, ""}

        _ ->
          :ok
      end
    end
  end

  test "a missing read mode fails before selecting a decoder" do
    for store <- @stores do
      opts = store.init(signing_salt: "current", serializer: Codec, log: false)
      invalid = Map.delete(opts, :encryption_salt)
      error = assert_raise CaseClauseError, fn -> store.get(@conn, "missing", invalid) end
      assert error.term === Map.put(invalid, :secret_key_base, @secret)
      refute_received {:decode, _}
    end
  end

  test "a throwing decoder stops rotation and all rejected profiles skip decoding" do
    old = [signing_salt: "old", secret_key_base: @secret]
    wire = issue("stop", old)
    for store <- @stores do
      opts = store.init(signing_salt: "new", serializer: Codec, log: false, rotating_options: [old])
      assert {nil, %{}} == store.get(@conn, "invalid", opts)
      refute_received {:decode, _}
      assert catch_throw(store.get(@conn, wire, opts)) == :stopped
      assert_received {:decode, "stop"}
      refute_received {:decode, _}
    end
  end

  test "rotation authenticates once before the current codec runs and retries start fresh" do
    for encryption <- [nil, "encrypted"] do
      old = [signing_salt: "old", encryption_salt: encryption, secret_key_base: @secret]
      # Reaching the last profile would raise because it lacks a secret.
      options = [
        signing_salt: "new",
        serializer: Codec,
        log: false,
        rotating_options: [old, [signing_salt: "unused"]]
      ]

      for {bytes, expected} <- [
            {"bad", {:custom, %{}}},
            {"raise", {:raised, ArgumentError, "codec failed"}},
            {"nil", {:custom, nil}},
            {"false", {:custom, false}},
            {"retry", {:custom, "retry"}}
          ] do
        wire = issue(bytes, old)

        for store <- @stores do
          assert outcome(store, wire, options) === expected
          assert_received {:decode, ^bytes}
          refute_received {:decode, _}
        end
      end
    end
  end
end
