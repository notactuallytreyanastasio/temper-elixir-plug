# This is a source compatibility test. Recompile the pinned transport against
# generated peers, leaving Plug.Cowboy itself and the handler logic intact.
[dir] = System.argv()
false = Code.ensure_loaded?(Plug.Cowboy)

{_, diagnostics} =
  Code.with_diagnostics(fn ->
    for file <- Path.wildcard(Path.join(dir, "lib/plug/**/*.ex")) do
      file
      |> File.read!()
      |> Code.string_to_quoted!(file: file)
      |> Macro.prewalk(fn
        {:__aliases__, meta, [:Plug, mod | rest]} when mod in [:Conn, :SSL, :Exception] ->
          {:__aliases__, meta, [:Temper, :Plug, mod | rest]}

        node ->
          node
      end)
      |> Code.compile_quoted(file)
    end
  end)

if diagnostics != [], do: raise("Cowboy compile diagnostics: #{inspect(diagnostics)}")
[Temper.Plug.Conn.Adapter] = Plug.Cowboy.Conn.__info__(:attributes)[:behaviour]

%Temper.Plug.Conn{} =
  Plug.Cowboy.Conn.conn(%{
    path: "/",
    host: "localhost",
    port: 80,
    method: "GET",
    headers: %{},
    qs: "",
    peer: {{127, 0, 0, 1}, 1234},
    scheme: "http"
  })

Code.require_file("cowboy_http.exs", __DIR__)
