def status(exception) do
  Temper.Portable.exception_status(
    match?(%{plug_status: _}, exception),
    fn -> Temper.Status.code(exception.plug_status) end
  )
end

def actions(_exception), do: []
