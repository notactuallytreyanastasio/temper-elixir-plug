# Inspect the compiled Mix dependencies, before protocol consolidation.
[profile] = System.argv()
true = profile in ["host", "native"]
ExUnit.start()

defmodule CallbackContractsTest do
  use ExUnit.Case
  @native hd(System.argv()) == "native"

  setup_all do
    :ok = Application.load(:plug)
    :ok
  end

  defp behaviours(module) do
    for {:behaviour, declarations} <- module.module_info(:attributes),
        owner <- declarations,
        do: owner
  end

  test "each upstream behaviour is implemented against the selected provider" do
    upstream = Application.spec(:plug, :modules)

    contracts =
      for module <- upstream, owner <- behaviours(module), owner in upstream do
        peer = Module.concat(Temper, module)
        # Protocol implementations use their own protocol in both profiles.
        expected =
          if @native or owner == Plug.Exception, do: Module.concat(Temper, owner), else: owner

        assert behaviours(peer) == [expected]
        {peer, expected}
      end

    assert length(contracts) == 18
  end

  test "Builder keeps both callbacks overridable under the selected behaviour" do
    {[{pipeline, _}], diagnostics} =
      Code.with_diagnostics(fn ->
        Code.compile_string("""
        defmodule OverridingPipeline do
          use Temper.Plug.Builder
          plug(:finish)
          def init(options), do: super([:wrapped | options])
          def call(conn, options), do: super(conn, options)
          defp finish(conn, _opts), do: assign(conn, :ran, true)
        end
        """)
      end)

    assert diagnostics == []
    assert behaviours(pipeline) == [if(@native, do: Temper.Plug, else: Plug)]
    assert pipeline.init([]) == [:wrapped]
    assert pipeline.call(Temper.Plug.Test.conn(:get, "/"), []).assigns.ran
  end

  test "Elixir diagnoses incomplete consumers of the generated Plug behaviour" do
    {_, diagnostics} =
      Code.with_diagnostics(fn ->
        Code.compile_string("""
        defmodule IncompletePipeline do
          @behaviour Temper.Plug
          @impl true
          def init(opts), do: opts
        end
        """)
      end)

    assert [%{severity: :warning, message: message}] = diagnostics
    assert message =~ "call/2"
    assert message =~ "Temper.Plug"
  end

  # Map only these exact remote types in the upstream declarations. Keep the
  # generated side untouched so accidental host references fail comparison.
  defp remote_type({{:., dot, [module, type]}, meta, []} = node, Temper.Plug.Conn) do
    case {module, type} do
      {Plug, :opts} ->
        {{:., dot, [Temper.Plug, type]}, meta, []}

      {Plug.Conn.Utils, :params} ->
        {{:., dot, [Temper.Plug.Conn.Utils, type]}, meta, []}

      {Plug.Conn.Adapter, name}
      when name in [:peer_data, :sock_data, :ssl_data, :http_protocol] ->
        {{:., dot, [Temper.Plug.Conn.Adapter, type]}, meta, []}

      _ ->
        node
    end
  end

  defp remote_type(node, _), do: node

  defp signatures(module, connection) do
    {:ok, callbacks} = Code.Typespec.fetch_callbacks(module)

    for {{name, arity}, specs} <- callbacks, spec <- specs do
      quoted =
        Code.Typespec.spec_to_quoted(name, spec)
        |> Macro.prewalk(fn
          Plug.Conn -> connection
          node -> remote_type(node, connection)
        end)

      {name, arity, Macro.to_string(quoted)}
    end
    |> Enum.sort()
  end

  test "the packaged behaviours preserve all callback contracts and optional flags" do
    connection = if @native, do: Temper.Plug.Conn, else: Plug.Conn
    assert function_exported?(Code.ensure_loaded!(Temper.Plug.Conn), :__struct__, 0) == @native

    counts =
      for module <- Application.spec(:plug, :modules),
          Code.ensure_loaded?(module),
          function_exported?(module, :behaviour_info, 1) do
        peer = Module.concat(Temper, module)

        for key <- [:callbacks, :optional_callbacks] do
          assert Enum.sort(peer.behaviour_info(key)) == Enum.sort(module.behaviour_info(key))
        end

        expected = signatures(module, connection)
        assert signatures(peer, Plug.Conn) == expected
        length(expected)
      end

    assert Enum.sum(counts) == 23
  end

  defp public_types(module, peers) do
    {:ok, types} = Code.Typespec.fetch_types(module)

    for {kind, declaration} <- types, kind in [:type, :opaque] do
      quoted =
        declaration
        |> Code.Typespec.type_to_quoted()
        |> Macro.prewalk(&Map.get(peers, &1, &1))

      {kind, Macro.to_string(quoted)}
    end
    |> Enum.sort()
  end

  test "public types and opaque types match the selected Plug profile" do
    peers =
      for module <- Application.spec(:plug, :modules),
          @native or module != Plug.Conn,
          public_types(module, %{}) != [],
          into: %{} do
        peer =
          if module == :plug_multipart,
            do: Temper.Plug.Multipart,
            else: Module.concat(Temper, module)

        {module, peer}
      end

    counts =
      for {module, peer} <- peers do
        expected = public_types(module, peers)
        assert public_types(peer, %{}) == expected
        length(expected)
      end

    assert Enum.sum(counts) == if(@native, do: 40, else: 17)
  end

  # A native connection owns its types. The host wrapper refers to Plug.Conn.
  # Elixir records self references as local types, so only the host needs expansion.
  defp expected_node({name, meta, []}, Plug.Conn, Plug.Conn)
       when name in [:t, :body, :status, :headers] do
    {{:., [], [Plug.Conn, name]}, meta, []}
  end

  defp expected_node(Plug.Conn, _, connection), do: connection
  defp expected_node(Plug.Exception, _, _), do: Temper.Plug.Exception
  defp expected_node(node, _, connection), do: remote_type(node, connection)

  defp functions(module, normalize) do
    {:ok, specs} = Code.Typespec.fetch_specs(module)
    exports = module.module_info(:exports)

    for {{name, _} = key, clauses} <- specs, key != {:__info__, 1}, key in exports, into: %{} do
      signatures =
        for clause <- clauses do
          Code.Typespec.spec_to_quoted(name, clause)
          |> Macro.prewalk(normalize)
          |> Macro.to_string()
        end

      {key, Enum.sort(signatures)}
    end
  end

  test "all upstream exported function specs preserve arguments, results and overloads" do
    connection = if @native, do: Temper.Plug.Conn, else: Plug.Conn

    counts =
      for module <- Application.spec(:plug, :modules),
          @native or module != Inspect.Plug.Conn do
        peer =
          case module do
            Inspect.Plug.Conn -> Inspect.Temper.Plug.Conn
            :plug_multipart -> Temper.Plug.Multipart
            _ -> Module.concat(Temper, module)
          end

        expected = functions(module, &expected_node(&1, module, connection))
        actual = functions(peer, &Function.identity/1)

        for {key, signatures} <- expected do
          assert {peer, key, actual[key]} == {peer, key, signatures}
        end

        map_size(expected)
      end

    assert Enum.sum(counts) == if(@native, do: 101, else: 100)
  end
end
