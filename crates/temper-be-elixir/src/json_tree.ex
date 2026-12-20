defp temper_json_read(state, text, key) do
  {previous, error} = Elixir.Map.fetch!(state, key)
  result = try do
    tree = temper_json_parse(text, :tree)
    {if(previous == nil, do: tree, else: :multiple), error}
  catch
    :temper_bubble -> {previous, temper_json_diagnostic(text)}
  end
  Elixir.Map.replace!(state, key, result)
end
