defaults = :temper_status_table
custom = Application.compile_env(:plug, :statuses, %{})

# Only trusted build-time phrases become atoms. Request values are matched
# by function clauses and never converted to atoms.
name = fn phrase ->
  phrase
  |> String.downcase()
  |> String.replace("'", "")
  |> String.replace(~r/[^a-z0-9]/, "_")
  |> String.to_atom()
end

@spec code(integer() | atom()) :: integer()
def code(status) when status in 100..999, do: status

for {code, phrase} <- Map.to_list(defaults) ++ Map.to_list(custom) do
  def code(unquote(name.(phrase))), do: unquote(code)
end

@spec reason_atom(integer()) :: atom()
for {code, phrase} <- Map.merge(defaults, custom) do
  def reason_atom(unquote(code)), do: unquote(name.(phrase))
end

def reason_atom(code), do: raise(ArgumentError, "unknown status code #{inspect(code)}")

@spec reason_phrase(integer()) :: String.t()
for {code, phrase} <- Map.merge(defaults, custom) do
  def reason_phrase(unquote(code)), do: unquote(phrase)
end

def reason_phrase(code) do
  raise ArgumentError, """
  unknown status code #{inspect(code)}

  Custom codes can be defined in the configuration for the :plug application,
  under the :statuses key (which contains a map of status codes as keys and
  reason phrases as values). For example:

      config :plug, :statuses, %{998 => "Not An RFC Status Code"}

  After defining the config for custom statuses, Plug must be recompiled for
  the changes to take place using:

      MIX_ENV=dev mix deps.clean plug --build

  Doing this will allow the use of the integer status code 998 as
  well as the atom :not_an_rfc_status_code in many Plug functions.
  For example:

      put_status(conn, :not_an_rfc_status_code)
  """
end
