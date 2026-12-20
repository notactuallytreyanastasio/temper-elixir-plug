def forward(%Plug.Conn{path_info: path, script_name: script} = conn, requested, target, opts) do
  {suffix, prefix} = Temper.Portable.forward_path(path, script, requested)
  scoped = %{conn | path_info: suffix, script_name: prefix}

  result =
    case target do
      {mod, fun} -> apply(mod, fun, [scoped, opts])
      mod -> mod.call(scoped, opts)
    end

  %{result | path_info: path, script_name: script}
end
