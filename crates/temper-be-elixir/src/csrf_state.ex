@spec init(keyword()) :: {term(), term(), term()}
def init(options) do
  key = Keyword.get(options, :session_key, Temper.Portable.csrf_session_key())
  mode = Keyword.get(options, :with, :exception)
  hosts = Keyword.get(options, :allow_hosts, [])
  {key, mode, hosts}
end

@spec dump_state_from_session(term()) :: binary() | nil
def dump_state_from_session(value) do
  if is_binary(value) and Temper.Portable.csrf_session_size(byte_size(value)), do: value
end

@spec load_state(term(), binary() | nil) :: :ok
def load_state(secret_key_base, state) when is_binary(state) or is_nil(state) do
  Process.put(:plug_unmasked_csrf_token, state)
  Process.put(:plug_csrf_token_per_host, %{secret_key_base: secret_key_base})
  :ok
end

@spec dump_state() :: binary()
def dump_state do
  current = Process.get(:plug_unmasked_csrf_token)
  Temper.Portable.csrf_state(if(is_binary(current), do: current), &fresh_state/1)
end

defp fresh_state(bytes) do
  state = Base.url_encode64(:crypto.strong_rand_bytes(bytes))
  Process.put(:plug_unmasked_csrf_token, state)
  state
end

@spec delete_csrf_token() :: binary() | nil
def delete_csrf_token do
  case Process.get(:plug_csrf_token_per_host) do
    %{secret_key_base: base} ->
      Process.put(:plug_csrf_token_per_host, %{secret_key_base: base})
      Process.put(:plug_unmasked_csrf_token, :delete)

    _ ->
      :ok
  end

  Process.delete(:plug_masked_csrf_token)
end
