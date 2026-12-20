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

  defp signatures(module, connection) do
    {:ok, callbacks} = Code.Typespec.fetch_callbacks(module)

    for {{name, arity}, specs} <- callbacks, spec <- specs do
      quoted =
        Code.Typespec.spec_to_quoted(name, spec)
        |> Macro.prewalk(fn
          Plug.Conn -> connection
          node -> node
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
end
