defmodule Consumer.EtsStoreTest do
  use ExUnit.Case, async: true

  @stores [Plug.Session.ETS, Temper.Plug.Session.ETS]

  test "exhaustion preserves the occupied row and the raw function clause failure" do
    for store <- @stores do
      # Every random ID collides because the payload is the ETS key.
      table = :ets.new(:collisions, [:private, keypos: 2])
      data = %{"cart" => [42]}
      row = {"original", data, {0, 0, 0}}
      :ets.insert(table, row)

      try do
        store.put(%{}, nil, data, table)
        flunk("expected exhausted reservations")
      catch
        :error, reason ->
          assert reason === :function_clause
          assert [{^store, :put_new, [^data, ^table, 100], _} | _] = __STACKTRACE__

          assert %FunctionClauseError{module: ^store, function: :put_new, arity: 3} =
                   Exception.normalize(:error, reason, __STACKTRACE__)
      end

      assert :ets.tab2list(table) == [row]
      :ets.delete(table)
    end
  end

  test "only nil reserves an identifier and existing keys can store nil or false" do
    for store <- @stores do
      table = :ets.new(:updates, [:private])

      for key <- [false, 0, "", <<255>>, make_ref()], value <- [nil, false, %{n: 1}] do
        assert store.put(%{}, key, value, table) === key
        assert store.get(%{}, key, table) === {key, value}
      end

      assert :ets.info(table, :size) == 5
      sid = store.put(%{}, nil, :new, table)
      assert byte_size(Base.decode64!(sid)) == 96
      assert store.get(%{}, sid, table) === {sid, :new}
      assert :ets.info(table, :size) == 6
      :ets.delete(table)
    end
  end

  test "protected tables allow misses but reject timestamp updates and writes" do
    for store <- @stores do
      table = :ets.new(:protected, [:protected])
      row = {"id", :original, {0, 0, 0}}
      :ets.insert(table, row)

      Task.async(fn ->
        assert {nil, %{}} == store.get(%{}, "missing", table)
        assert_raise ArgumentError, fn -> store.get(%{}, "id", table) end
        assert_raise ArgumentError, fn -> store.put(%{}, "id", :changed, table) end
        assert_raise ArgumentError, fn -> store.put(%{}, nil, :new, table) end
        assert_raise ArgumentError, fn -> store.delete(%{}, "id", table) end
      end)
      |> Task.await()

      assert :ets.tab2list(table) == [row]
      :ets.delete(table)
    end
  end
end
