defmodule Consumer.CSRFStateTest do
  use ExUnit.Case, async: true
  alias Temper.Plug.CSRFProtection, as: Generated
  alias Plug.CSRFProtection, as: Reference

  test "configuration preserves supplied terms, duplicate order and defaults" do
    assert Generated.init([]) == {"_csrf_token", :exception, []}

    for opts <- [
          [],
          [with: :clear_session, session_key: :custom, allow_hosts: ["one.example", ".example"]],
          [session_key: "first", session_key: "second", with: nil, allow_hosts: false],
          [unknown: true, session_key: nil]
        ] do
      assert Generated.init(opts) === Reference.init(opts)
    end
  end

  test "session values require exactly 24 bytes, including non-text binary values" do
    for value <-
          [nil, false, :delete, 24, [], %{}, <<0::191>>, String.duplicate("π", 12)] ++
            for(n <- 0..64, do: :binary.copy(<<255>>, n)) do
      assert Generated.dump_state_from_session(value) === Reference.dump_state_from_session(value)
    end
  end

  test "explicit state loading and deletion agree in both directions" do
    for {writer, reader} <- [{Generated, Reference}, {Reference, Generated}] do
      for raw <- ["", <<0, 255>>, :binary.copy("x", 24)] do
        assert :ok = writer.load_state("fixture", raw)
        assert reader.dump_state() === raw
        assert_raise FunctionClauseError, fn -> writer.load_state("fixture", false) end
        assert reader.dump_state() === raw
      end

      Process.put(:plug_masked_csrf_token, :binary.copy("m", 56))

      Process.put(:plug_csrf_token_per_host, %{
        "example.test" => "old",
        secret_key_base: "fixture"
      })

      assert reader.delete_csrf_token() === :binary.copy("m", 56)
      assert Process.get(:plug_csrf_token_per_host) === %{secret_key_base: "fixture"}
      assert Process.get(:plug_unmasked_csrf_token) === :delete
      assert Process.get(:plug_masked_csrf_token) === nil
      fresh = writer.dump_state()
      assert {:ok, <<_::144>>} = Base.url_decode64(fresh)
      assert reader.dump_state() === fresh
    end
  end

  test "independent tasks keep their own state and generate once on a miss" do
    :ok = Generated.load_state("parent", "parent-state")

    for mod <- [Reference, Generated] do
      tasks =
        for i <- 1..16 do
          Task.async(fn ->
            assert Process.get(:plug_unmasked_csrf_token) == nil
            initial = mod.dump_state()
            assert {:ok, <<_::144>>} = Base.url_decode64(initial)
            assert mod.delete_csrf_token() == nil
            assert mod.dump_state() === initial
            :ok = mod.load_state("fixture", nil)
            fresh = mod.dump_state()
            assert {:ok, <<_::144>>} = Base.url_decode64(fresh)
            assert fresh === mod.dump_state()
            :ok = mod.load_state("fixture", <<i>>)
            mod.dump_state()
          end)
        end

      assert Task.await_many(tasks) == for(i <- 1..16, do: <<i>>)
      assert Generated.dump_state() == "parent-state"
    end
  end
end
