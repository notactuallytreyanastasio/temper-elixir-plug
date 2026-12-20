def status(exception) do
  case host_implementation(exception) do
    Plug.Exception.Any ->
      Temper.Portable.exception_status(
        match?(%{plug_status: _}, exception),
        fn -> Temper.Status.code(exception.plug_status) end
      )

    implementation ->
      implementation.status(exception)
  end
end

def actions(exception) do
  case host_implementation(exception) do
    Plug.Exception.Any -> []
    implementation -> implementation.actions(exception)
  end
end

@compile {:no_warn_undefined, {Plug.Exception, :impl_for, 1}}
defp host_implementation(exception) do
  if Code.ensure_loaded?(Plug.Exception) do
    Plug.Exception.impl_for(exception)
  else
    Plug.Exception.Any
  end
end
