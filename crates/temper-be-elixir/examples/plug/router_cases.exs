defmodule Consumer.RouteProbe do
  def init(key), do: Process.get(key)
  def call(conn, value), do: %{conn | resp_body: value}
end

defmodule Consumer.RouterTest do
  use ExUnit.Case
  alias Temper.Plug.Router, as: Generated

  test "all router functions and macros match Plug's exported surface" do
    for kind <- [:functions, :macros] do
      assert Generated.__info__(kind) == Plug.Router.__info__(kind)
    end
  end

  # Suffix matches reject explicit guards and guards introduced by method lists.
  defp route(router, verb, path, guard, options) do
    router.__route__(verb, path, guard, options)
  rescue
    error in ArgumentError -> {:error, error}
  end

  test "route syntax preserves variable contexts, guards, trims and map merges" do
    for verb <- [nil, :get, [:put, :patch]],
        path <- ["/", "/items/:id.json", "/api/*parts"],
        guard <- [true, quote(do: byte_size(var!(id)) > 0)],
        options <- [
          [],
          [via: :get, host: "api."],
          [
            via: [:post, :delete],
            host: "example.org",
            private: %{key: :value},
            assigns: %{attrs: {1, 2, 3}}
          ]
        ] do
      assert route(Generated, verb, path, guard, options) ===
               route(Plug.Router, verb, path, guard, options)
    end
  end

  test "nested matches keep the previous path and replace the callback" do
    for {router, client} <- [{Plug.Router, Plug.Test}, {Generated, Temper.Plug.Test}] do
      conn = client.conn(:get, "/")
      callback = fn c, _ -> c end
      base = router.__put_route__(conn, "/teams/:id/*glob", &Map.put(&1, :status, &2))
      result = router.__put_route__(base, "/items/:id", callback)
      assert router.match_path(result) == "/teams/:id/*glob/items/:id"
      assert result.private.plug_route == {router.match_path(result), callback}
      refute Map.has_key?(conn.private, :plug_route)
    end
  end

  test "target registration returns the same capture name, attributes and unused options" do
    for {router, name} <- [
          {Plug.Router, Consumer.ReferenceRegistry},
          {Generated, Consumer.NativeRegistry}
        ] do
      {:module, ^name, _, result} =
        Module.create(
          name,
          quote do
            @plug_router_to %{}
            first =
              unquote(router).__to__(__MODULE__,
                to: Consumer.RouteProbe,
                init_opts: [:a],
                via: :get
              )

            second = unquote(router).__to__(__MODULE__, to: :local, host: "example.org")
            {first, second, @plug_router_to}
          end,
          Macro.Env.location(__ENV__)
        )

      assert result ==
               {{{:plug_router_to_0, [], nil}, [via: :get]},
                {{:plug_router_to_1, [], nil}, [host: "example.org"]},
                %{plug_router_to_0: {Consumer.RouteProbe, [:a]}, plug_router_to_1: {:local, []}}}
    end
  end

  test "compile-time targets initialize after declarations and runtime targets at dispatch" do
    for {router, client, name, mode} <- [
          {Plug.Router, Plug.Test, Consumer.ReferenceStatic, :compile},
          {Generated, Temper.Plug.Test, Consumer.GeneratedStatic, :compile},
          {Plug.Router, Plug.Test, Consumer.ReferenceDynamic, :runtime},
          {Generated, Temper.Plug.Test, Consumer.GeneratedDynamic, :runtime}
        ] do
      Module.create(
        name,
        quote do
          use unquote(router), init_mode: unquote(mode)
          plug(:match)
          plug(:dispatch)
          Process.put(:route_phase, :declaration)
          get("/", to: Consumer.RouteProbe, init_opts: :route_phase)
          Process.put(:route_phase, :before_compile)
        end,
        Macro.Env.location(__ENV__)
      )

      Process.put(:route_phase, :match)
      conn = name.match(client.conn(:get, "/"), [])

      for phase <- [:first, :second] do
        Process.put(:route_phase, phase)
        expected = if mode == :compile, do: :before_compile, else: phase
        assert name.dispatch(conn, []).resp_body == expected
      end
    end
  end
end
