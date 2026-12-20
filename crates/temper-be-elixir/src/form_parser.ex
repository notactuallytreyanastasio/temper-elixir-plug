@behaviour Plug.Parsers

@impl true
def init(opts) do
  opts
  |> Keyword.put_new(:length, 1_000_000)
  |> Keyword.pop(:body_reader, {Temper.Connection, :read_body, []})
end

@impl true
def parse(conn, "application", "x-www-form-urlencoded", _, {{mod, fun, args}, opts}) do
  case apply(mod, fun, [conn, opts | args]) do
    {:ok, raw, next} ->
      validation = Keyword.get(opts, :validate_utf8, true)
      params = Temper.Decoder.decode(raw, %{}, Plug.Parsers.BadEncodingError, validation)
      {:ok, params, next}

    {:more, _, next} ->
      {:error, :too_large, next}

    {:error, :timeout} ->
      raise Plug.TimeoutError

    {:error, _} ->
      raise Plug.BadRequestError
  end
end

def parse(conn, _, _, _, _), do: {:next, conn}
