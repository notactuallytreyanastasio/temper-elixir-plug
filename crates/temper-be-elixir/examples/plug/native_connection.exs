[lib] = System.argv()
{:ok, _} = Application.ensure_all_started(:telemetry)
Application.put_env(:plug, :validate_header_keys_during_test, true)
Code.require_file("main.ex", lib)
Code.require_file("bindings.ex", lib)

ExUnit.start()
Code.require_file("native_connection_cases.exs", __DIR__)
