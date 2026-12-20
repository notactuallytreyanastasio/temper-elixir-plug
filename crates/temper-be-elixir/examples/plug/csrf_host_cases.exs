defmodule Consumer.CSRFHostTest do
  use ExUnit.Case, async: true
  alias Plug.CSRFProtection, as: Reference
  alias Temper.Plug.CSRFProtection, as: Generated

  @fixture String.duplicate("synthetic-fixture", 8)
  @state :binary.copy("s", 24)

  test "relative targets reuse local tokens and need no host configuration" do
    for mod <- [Generated, Reference] do
      token = mod.get_csrf_token()

      for target <- ["/", "/path?a=b", "relative", "?q", "#anchor", "", %URI{path: "/"}] do
        assert mod.get_csrf_token_for(target) === token
      end

      assert Process.get(:plug_csrf_token_per_host) == nil
    end
  end

  test "both issuers sign the selected hostname and share the per-host cache" do
    for {issuer, reader} <- [{Generated, Reference}, {Reference, Generated}] do
      :ok = issuer.load_state(@fixture, @state)
      key = Plug.Crypto.KeyGenerator.generate(@fixture, @state)

      for host <- ["one.example", "two.example"] do
        token = issuer.get_csrf_token_for("//#{host}/a")

        assert {:ok, <<_::binary-size(24), ^host::binary>>} =
                 Plug.Crypto.MessageVerifier.verify(token, key)

        assert reader.get_csrf_token_for("https://#{host}:8443/b") === token
        assert reader.get_csrf_token_for(%URI{host: host}) === token
      end

      assert issuer.get_csrf_token_for("//one.example") ===
               reader.get_csrf_token_for("http://one.example/")

      assert Process.get(:plug_masked_csrf_token) == nil
    end
  end

  test "loading state or deleting a token discards the entire host cache" do
    for mod <- [Generated, Reference] do
      :ok = mod.load_state(@fixture, @state)
      first = mod.get_csrf_token_for("//one.example")
      assert Process.get(:plug_csrf_token_per_host)["one.example"] === first
      :ok = mod.load_state(@fixture, nil)
      assert Process.get(:plug_csrf_token_per_host) === %{secret_key_base: @fixture}
      token = mod.get_csrf_token_for("//two.example")
      assert Process.get(:plug_csrf_token_per_host)["two.example"] === token
      mod.delete_csrf_token()
      assert Process.get(:plug_csrf_token_per_host) === %{secret_key_base: @fixture}
    end
  end

  test "a separate process must load its own state before issuing host tokens" do
    :ok = Generated.load_state(@fixture, @state)
    parent = Generated.get_csrf_token_for("//one.example")

    errors =
      for mod <- [Reference, Generated] do
        Task.async(fn ->
          error = assert_raise RuntimeError, fn -> mod.get_csrf_token_for("//one.example") end
          assert Process.get(:plug_unmasked_csrf_token) == nil
          assert Process.get(:plug_csrf_token_per_host) == nil
          Exception.message(error)
        end)
        |> Task.await()
      end

    assert [message, message] = errors
    assert Generated.get_csrf_token_for("//one.example") === parent
  end
end
