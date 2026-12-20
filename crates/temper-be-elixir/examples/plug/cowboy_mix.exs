# The adapter must declare Plug itself, even though the root overrides its source.
adapter = Enum.find(Mix.Dep.cached(), &(&1.app == :plug_cowboy))
%{requirement: "~> 1.14"} = Enum.find(adapter.deps, &(&1.app == :plug))
true = :plug in Application.spec(:plug_cowboy, :applications)
true = :plug_cowboy in Enum.map(Application.started_applications(), &elem(&1, 0))
paths = Mix.Project.deps_paths()
true = paths.plug == System.fetch_env!("TEMPER_MIDDLEWARE")
true = paths.plug_cowboy == Path.expand("plug_cowboy")

for {app, module} <- [
      plug: Plug,
      plug: Plug.Conn,
      plug: Temper.Middleware,
      plug_cowboy: Plug.Cowboy,
      transport: EchoRouter
    ] do
  expected =
    Path.join([Mix.Project.build_path(), "lib", Atom.to_string(app), "ebin", "#{module}.beam"])

  ^expected = List.to_string(:code.which(module))
  {:ok, ^app} = :application.get_application(module)
end

Code.require_file("cowboy_http.exs", __DIR__)
