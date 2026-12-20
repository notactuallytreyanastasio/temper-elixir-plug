def decode_path_info!(conn) do
  Enum.map(conn.path_info, &URI.decode/1)
rescue
  e in ArgumentError ->
    reason = struct!(Plug.Router.MalformedURIError, message: e.message)
    Temper.Wrapper.reraise(conn, :error, reason, __STACKTRACE__)
end

def normalize_method(method), do: method |> to_string() |> String.upcase()
def split(path), do: Temper.Portable.split_path(path)

def build_host_match(host) do
  Temper.Portable.route_host(
    host,
    &String.last/1,
    quote(context: Plug.Router.Utils, do: _),
    fn prefix -> quote context: Plug.Router.Utils, do: unquote(prefix) <> _ end,
    & &1
  )
end

def build_path_match(path, context \\ nil) when is_binary(path) do
  case build_path_clause(path, true, context) do
    {names, pattern, true, _} ->
      {Enum.map(names, &String.to_atom/1), pattern}

    _ ->
      raise Plug.Router.InvalidSpecError,
            "invalid dynamic path. Only letters, numbers, and underscore are allowed after : in " <>
              inspect(path)
  end
end

def build_path_params_match(params, context \\ nil) do
  for param <- params, name = to_string(param), not String.starts_with?(name, "_") do
    {name, Macro.var(String.to_atom(name), context)}
  end
end

# Only trusted route declarations introduce atoms. Incoming requests use decode_path_info!/1.
def build_path_clause(path, guard, context \\ nil) when is_binary(path) do
  parts = split(path)
  last = length(parts) - 1

  {names, patterns, checks, trims, tail} =
    parts
    |> Enum.with_index()
    |> Enum.reduce({[], [], [], [], nil}, fn {part, i}, {names, patterns, checks, trims, nil} ->
      Temper.Portable.route_segment(
        part,
        i == last,
        {names, [part | patterns], checks, trims, nil},
        fn prefix, name, suffix, glob ->
          var = Macro.var(String.to_atom(name), context)

          if glob do
            {[name | names], patterns, checks, trims, glob_pattern(prefix, var, part)}
          else
            pattern =
              if prefix == "",
                do: var,
                else: quote(context: Plug.Router.Utils, do: unquote(prefix) <> unquote(var))

            {checks, trims} = suffix_checks(suffix, var, checks, trims)
            {[name | names], [pattern | patterns], checks, trims, nil}
          end
        end,
        fn reason, detail, quoted ->
          raise Plug.Router.InvalidSpecError,
                reason <> if(quoted, do: inspect(detail), else: detail)
        end
      )
    end)

  if guard != true and checks != [] do
    raise ArgumentError, "cannot use \"when\" guards in route when using suffix matches"
  end

  condition =
    Enum.reduce(checks, guard, fn check, acc ->
      quote context: Plug.Router.Utils, do: unquote(check) and unquote(acc)
    end)

  {names |> Enum.uniq() |> Enum.reverse(), finish_pattern(patterns, tail), condition, trims}
end

defp finish_pattern(patterns, nil), do: Enum.reverse(patterns)
defp finish_pattern([], tail), do: tail
defp finish_pattern([last | rest], tail), do: Enum.reverse([{:|, [], [last, tail]} | rest])

defp glob_pattern("", var, _part), do: var

defp glob_pattern(prefix, var, part) do
  IO.warn("""
  doing a prefix match with globs is deprecated, invalid segment #{inspect(part)}.

  You can either replace by a single segment match:

      /foo/bar-:var

  Or by mixing single segment match with globs:

      /foo/bar-:var/*rest
  """)

  quote context: Plug.Router.Utils, do: [unquote(prefix) <> _ | _] = unquote(var)
end

defp suffix_checks("", _, checks, trims), do: {checks, trims}

defp suffix_checks(suffix, var, checks, trims) do
  size = byte_size(suffix)

  check =
    quote context: Plug.Router.Utils do
      binary_part(unquote(var), byte_size(unquote(var)) - unquote(size), unquote(size)) ==
        unquote(suffix)
    end

  trim =
    quote context: Plug.Router.Utils do
      unquote(var) = String.trim_trailing(unquote(var), unquote(suffix))
    end

  {[check | checks], [trim | trims]}
end

@deprecated "Use Plug.forward/4 instead"
def forward(conn, path, target, opts), do: Temper.Forward.forward(conn, path, target, opts)
