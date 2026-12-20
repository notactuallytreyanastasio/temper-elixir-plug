def status(exception) do
  case Plug.Exception.impl_for(exception) do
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
  case Plug.Exception.impl_for(exception) do
    Plug.Exception.Any -> []
    implementation -> implementation.actions(exception)
  end
end
