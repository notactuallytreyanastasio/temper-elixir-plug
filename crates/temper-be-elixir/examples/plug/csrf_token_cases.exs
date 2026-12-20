defmodule Consumer.CSRFTokenTest do
  use ExUnit.Case, async: true
  alias Plug.CSRFProtection, as: Reference
  alias Temper.Plug.CSRFProtection, as: Generated

  test "both implementations accept masked tokens issued by the other" do
    for {issuer, verifier} <- [{Generated, Reference}, {Reference, Generated}],
        input <- [nil, :binary.copy(<<0, 255>>, 12)] do
      issuer.delete_csrf_token()
      :ok = issuer.load_state("fixture", input)
      token = issuer.get_csrf_token()
      state = issuer.dump_state()
      assert byte_size(token) == 56
      assert issuer.valid_state_and_csrf_token?(state, token)
      assert verifier.valid_state_and_csrf_token?(state, token)
      assert verifier.get_csrf_token() === token
    end
  end

  test "deletion clears both caches and issuance stays local to the task" do
    for mod <- [Generated, Reference] do
      Task.async(fn ->
        :ok = mod.load_state("fixture", nil)
        token = mod.get_csrf_token()
        assert token === mod.get_csrf_token()
        assert token === mod.delete_csrf_token()
        assert Process.get(:plug_masked_csrf_token) == nil
        assert Process.get(:plug_unmasked_csrf_token) == :delete
        fresh = mod.get_csrf_token()
        assert mod.valid_state_and_csrf_token?(mod.dump_state(), fresh)
        assert fresh === Process.get(:plug_masked_csrf_token)
      end)
      |> Task.await()

      assert Process.get(:plug_masked_csrf_token) == nil
      assert Process.get(:plug_unmasked_csrf_token) == nil
    end
  end

  test "malformed values are rejected without allocating request state" do
    synthetic = :binary.copy("x", 24)
    invalid = [nil, :invalid, [], %{}, 0, <<0::191>>, "", :binary.copy("!", 56)]

    for state <- [synthetic | invalid], token <- invalid do
      refute Reference.valid_state_and_csrf_token?(state, token)
      refute Generated.valid_state_and_csrf_token?(state, token)
    end

    assert Process.get(:plug_masked_csrf_token) == nil
    assert Process.get(:plug_unmasked_csrf_token) == nil
  end

  test "a different synthetic state does not validate a well-formed token" do
    :ok = Generated.load_state("fixture", :binary.copy("a", 24))
    token = Generated.get_csrf_token()

    for mod <- [Reference, Generated] do
      refute mod.valid_state_and_csrf_token?(:binary.copy("b", 24), token)
    end
  end
end
