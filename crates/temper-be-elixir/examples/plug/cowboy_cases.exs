defmodule Consumer.CowboyTest do
  use ExUnit.Case, async: false
  import ExUnit.CaptureIO
  alias Temper.Plug.Adapters.Cowboy, as: Generated
  alias Plug.Adapters.Cowboy, as: Reference

  defp calls do
    opts = [value: make_ref()]
    server = [port: 0, ref: make_ref()]

    [
      http: [__MODULE__, opts],
      http: [__MODULE__, opts, server],
      https: [__MODULE__, opts],
      https: [__MODULE__, opts, server],
      shutdown: [make_ref()],
      child_spec: [[scheme: :http, plug: __MODULE__]],
      child_spec: [:http, __MODULE__, opts],
      child_spec: [:https, __MODULE__, opts, server]
    ]
  end

  test "legacy exports, defaults and deprecation notices match Plug" do
    assert Generated.__info__(:functions) == Reference.__info__(:functions)
    assert Generated.__info__(:deprecated) == Reference.__info__(:deprecated)

    assert Enum.sort(for {fun, args} <- calls(), do: {fun, length(args)}) ==
             Generated.__info__(:functions)
  end

  test "without plug_cowboy every arity warns and exits exactly like Plug" do
    refute Code.ensure_loaded?(Plug.Cowboy)

    for {fun, args} <- calls() do
      invoke = fn module ->
        with_io(:stderr, fn -> catch_exit(apply(module, fun, args)) end)
      end

      assert {"plug_cowboy dependency missing", warning} = invoke.(Generated)
      assert warning =~ "please add the following dependency"
      assert invoke.(Reference) == {"plug_cowboy dependency missing", warning}
    end
  end

  test "late loading preserves arguments, default option lists and return values" do
    refute Code.ensure_loaded?(Plug.Cowboy)

    on_exit(fn ->
      :code.delete(Plug.Cowboy)
      :code.purge(Plug.Cowboy)
    end)

    defmodule Elixir.Plug.Cowboy do
      def http(plug, opts, server), do: {:http, plug, opts, server}
      def https(plug, opts, server), do: {:https, plug, opts, server}
      def shutdown(ref), do: {:shutdown, ref}
      def child_spec(opts), do: {:child_spec, opts}
      def child_spec(scheme, plug, opts, server), do: {:child_spec, scheme, plug, opts, server}
    end

    for {fun, args} <- calls() do
      assert apply(Generated, fun, args) === apply(Reference, fun, args)
    end
  end
end
