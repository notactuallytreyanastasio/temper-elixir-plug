@moduledoc false

if Application.compile_env(:plug, :mimes) do
  IO.puts(:stderr, """
  warning: you have set the :mimes configuration for the :plug
  application but it is no longer supported. Instead of:

      config :plug, :mimes, %{...}

  You must write:

      config :mime, :types, %{...}

  After adding the configuration, MIME needs to be recompiled.
  If you are using mix, it can be done with:

      $ mix deps.clean mime --build
      $ mix deps.get

  """)
end

@deprecated "Use MIME.extensions(type) != [] instead"
@spec valid?(binary()) :: boolean()
def valid?(type) do
  IO.puts(
    :stderr,
    "Plug.MIME.valid?/1 is deprecated, please use MIME.extensions(type) != [] instead\n" <>
      Exception.format_stacktrace()
  )

  Temper.Portable.valid_mime(MIME.extensions(type))
end

for {name, target} <- [extensions: :extensions, type: :type, path: :from_path] do
  advice = "Use MIME.#{target}/1 instead"
  warning = "Plug.MIME.#{name}/1 is deprecated, please use MIME.#{target}/1 instead\n"

  @deprecated advice
  def unquote(name)(value) do
    IO.puts(:stderr, unquote(warning) <> Exception.format_stacktrace())
    MIME.unquote(target)(value)
  end
end
