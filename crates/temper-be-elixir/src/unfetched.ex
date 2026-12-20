@behaviour Access
defstruct [:aspect]
@type t :: %__MODULE__{aspect: atom()}

@impl true
def fetch(%{aspect: aspect}, key), do: unavailable(:fetch, aspect, key)

def get(%{aspect: aspect}, key, _default), do: unavailable(:get, aspect, key)

@impl true
def get_and_update(%{aspect: aspect}, key, _fun), do: unavailable(:get_and_update, aspect, key)

@impl true
def pop(%{aspect: aspect}, key), do: unavailable(:pop, aspect, key)

defp unavailable(operation, aspect, key) do
  raise ArgumentError,
        Temper.Portable.unfetched_message(Atom.to_string(operation), inspect(key), to_string(aspect), is_atom(aspect))
end
