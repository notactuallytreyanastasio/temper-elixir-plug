# Compile the two module bodies in a fresh VM to observe compile_env diagnostics.
[_reference, lib] = System.argv()
Code.require_file("main.ex", lib)
ExUnit.start()

defmodule MimeConfigTest do
  use ExUnit.Case
  import ExUnit.CaptureIO

  defp compile(source, module, name) do
    block = source |> File.read!() |> Code.string_to_quoted!()

    modules =
      case block do
        {:__block__, _, items} -> items
        single -> [single]
      end

    body =
      Enum.find_value(modules, fn
        {:defmodule, _, [{:__aliases__, _, parts}, [do: body]]} ->
          if Module.concat(parts) == module, do: body

        _ ->
          nil
      end)

    assert body

    capture_io(:stderr, fn ->
      Module.create(name, body, Macro.Env.location(__ENV__))
    end)
  end

  test "obsolete :plug MIME configuration emits the same migration instructions" do
    [reference, lib] = System.argv()
    Application.put_env(:plug, :mimes, %{"text/test" => ["test"]})
    expected = compile(reference, Plug.MIME, ReferenceMime)
    assert expected =~ "config :mime, :types"
    assert compile(Path.join(lib, "bindings.ex"), Temper.Plug.MIME, GeneratedMime) == expected
  end
end
