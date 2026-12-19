defmodule Checks do
  alias Elixir.{Enum, Map}
  import Elixir.ExUnit.Assertions, only: [assert: 2]

  def run(body) do
    test = make_ref()

    failures =
      try do
        {_, state} = body.(test, %{})
        messages(state, test)
      catch
        {:temper_return, {_, state}} ->
          messages(state, test)

        {:temper_bubble, state} ->
          errors = messages(state, test)
          if Map.has_key?(state, {:hard, test}), do: errors, else: errors ++ ["Bubble"]

        :temper_bubble ->
          ["Bubble"]
      end

    assert failures == [], Enum.join(failures, ", ")
  end

  def messages(state, test), do: Enum.reverse(Map.get(state, test, []))

  def assert_soft(state, _test, true, _message), do: {nil, state}

  def assert_soft(state, test, false, message) do
    {text, state} = message.(state)
    {nil, Map.update(state, test, [text], &[text | &1])}
  end

  def assert_hard(state, test, success, message) do
    {nil, state} = assert_soft(state, test, success, message)
    if success, do: {nil, state}, else: fail(state, test)
  end

  def harden(state, test) do
    if Map.has_key?(state, test) and not Map.has_key?(state, {:hard, test}) do
      fail(state, test)
    else
      {nil, state}
    end
  end

  defp fail(state, test), do: throw({:temper_bubble, Map.put(state, {:hard, test}, true)})
end
