@spec get_csrf_token() :: binary()
def get_csrf_token do
  Temper.Portable.csrf_token(
    Process.get(:plug_masked_csrf_token) || nil,
    &dump_state/0,
    &issue_token/2,
    &Process.put(:plug_masked_csrf_token, &1)
  )
end

defp issue_token(state, bytes) do
  mask = Base.url_encode64(:crypto.strong_rand_bytes(bytes))
  Base.url_encode64(Plug.Crypto.mask(state, mask)) <> mask
end

@spec valid_state_and_csrf_token?(term(), term()) :: boolean()
def valid_state_and_csrf_token?(
      <<state::binary-size(24)>>,
      <<encoded::binary-size(32), mask::binary-size(24)>>
    ) do
  case Base.url_decode64(encoded) do
    {:ok, masked} -> Plug.Crypto.masked_compare(state, masked, mask)
    :error -> false
  end
end

def valid_state_and_csrf_token?(_, _), do: false
