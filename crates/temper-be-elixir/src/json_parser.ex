@behaviour Plug.Parsers

@impl true
def init(opts) do
  {decoder, opts} = Keyword.pop(opts, :json_decoder)
  {reader, opts} = Keyword.pop(opts, :body_reader, {Temper.Connection, :read_body, []})
  {reader, decoder!(decoder), opts}
end

defp decoder!(nil), do: raise(ArgumentError, "JSON parser expects a :json_decoder option")
defp decoder!(module) when is_atom(module), do: decoder!({module, :decode!, []})

defp decoder!({module, fun, args} = decoder)
     when is_atom(module) and is_atom(fun) and is_list(args) do
  arity = length(args) + 1

  unless Code.ensure_compiled(module) == {:module, module} do
    raise ArgumentError,
          "invalid :json_decoder option. The module #{inspect(module)} is not loaded and could not be found"
  end

  unless function_exported?(module, fun, arity) do
    raise ArgumentError,
          "invalid :json_decoder option. The module #{inspect(module)} must implement #{fun}/#{arity}"
  end

  decoder
end

defp decoder!(other) do
  raise ArgumentError,
        "the :json_decoder option expects a module, or a three-element tuple in the form of {module, function, extra_args}, got: #{inspect(other)}"
end

@impl true
def parse(conn, type, subtype, _, {{mod, fun, args}, decoder, opts}) do
  if Temper.Portable.accepts_json(type, subtype) do
    decode(apply(mod, fun, [conn, opts | args]), decoder, opts)
  else
    {:next, conn}
  end
end

def parse(conn, _, _, _, _), do: {:next, conn}

defp decode({:ok, "", conn}, _, _), do: {:ok, %{}, conn}

defp decode({:ok, body, conn}, {mod, fun, args}, opts) do
  nest = Keyword.get(opts, :nest_all_json, false)

  value =
    try do
      apply(mod, fun, [body | args])
    rescue
      error -> raise Plug.Parsers.ParseError, exception: error
    end

  params = Temper.Portable.json_params(value, is_map(value), nest !== false, &%{"_json" => &1})
  {:ok, params, conn}
end

defp decode({:more, _, conn}, _, _), do: {:error, :too_large, conn}
defp decode({:error, :timeout}, _, _), do: raise(Plug.TimeoutError)
defp decode({:error, _}, _, _), do: raise(Plug.BadRequestError)
