@spec validate_utf8!(binary(), module(), binary()) :: :ok | no_return()
def validate_utf8!(<<_::utf8, rest::binary>>, exception, context),
  do: validate_utf8!(rest, exception, context)

def validate_utf8!(<<>>, _, _), do: :ok

def validate_utf8!(<<byte, _::binary>>, exception, context),
  do: raise(exception, :temper_diagnostic)
