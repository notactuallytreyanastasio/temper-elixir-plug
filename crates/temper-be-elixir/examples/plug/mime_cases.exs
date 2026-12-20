defmodule Consumer.MimeTest do
  use ExUnit.Case
  import ExUnit.CaptureIO
  alias Temper.Plug.MIME, as: Generated

  defp invoke(module, function, value) do
    {outcome, output} =
      with_io(:stderr, fn ->
        try do
          {:ok, apply(module, function, [value])}
        rescue
          error -> {:error, error}
        end
      end)

    [warning, stack] = String.split(output, "\n", parts: 2)
    assert stack =~ "Consumer.MimeTest.invoke/3"
    {outcome, warning, hd(String.split(stack, "\n", parts: 2))}
  end

  test "legacy metadata and warnings match Plug while MIME owns byte handling" do
    assert Generated.__info__(:deprecated) == Plug.MIME.__info__(:deprecated)
    assert Generated.__info__(:functions) == Plug.MIME.__info__(:functions)

    for function <- [:valid?, :extensions, :type, :path],
        value <- [
          "text/html; charset=utf-8",
          "application/vnd.tempest+json",
          "application/x-unknown-temper",
          "image/jpeg",
          "JPEG",
          ".png",
          "png",
          "/img/Icon.PNG",
          "no-extension",
          "",
          <<255>>,
          <<255, 46, 106, 115>>,
          nil
        ] do
      assert invoke(Generated, function, value) === invoke(Plug.MIME, function, value)
    end
  end

  test "compiled calls use MIME and the Temper policy directly" do
    {Generated, beam, _} = :code.get_object_code(Generated)
    {:ok, {Generated, [imports: calls]}} = :beam_lib.chunks(beam, [:imports])
    assert {Temper.Middleware, :valid_mime, 1} in calls
    for name <- [:extensions, :type, :from_path], do: assert({MIME, name, 1} in calls)
    refute Enum.any?(calls, &match?({Plug.MIME, _, _}, &1))
  end
end
