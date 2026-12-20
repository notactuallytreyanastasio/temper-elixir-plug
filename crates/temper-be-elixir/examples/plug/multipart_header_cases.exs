defmodule Consumer.MultipartHeaderTest do
  use ExUnit.Case, async: true
  alias Temper.Plug.Multipart

  # Function-clause errors name their own implementation. Preserve the
  # exception class and compare the unmatched byte or suffix for case errors.
  defp outcome(module, input, boundary) do
    module.parse_headers(input, boundary)
  rescue
    FunctionClauseError -> {:error, FunctionClauseError}
    error in CaseClauseError -> {:error, CaseClauseError, error.term}
  end

  defp compare(input, boundary) do
    expected = outcome(:plug_multipart, input, boundary)
    actual = outcome(Multipart, input, boundary)
    if actual !== expected, do: flunk(inspect({input, boundary, expected, actual}))
    actual
  end

  test "header scan agrees at every split and after resuming with the retained buffer" do
    for boundary <- ["b", "aba", <<0, 255, 128>>, :binary.copy("x", 70)],
        preamble <- ["", "preamble\r\n", "--noise\r\n", "prior\r\n\r\ntext\r\n"],
        suffix <- [
          "--tail",
          "\r\n\r\n",
          "\r\nX: first\r\n\tvalue\r\nY : second\r\n\r\n" <> <<0, 255>>
        ] do
      wire = preamble <> "--" <> boundary <> suffix
      compare(wire, boundary)

      for offset <- 0..byte_size(wire) do
        <<chunk::binary-size(offset), next::binary>> = wire

        case compare(chunk, boundary) do
          :more -> compare(chunk <> next, boundary)
          {:more, rest} -> compare(rest <> next, boundary)
          _ -> :ok
        end
      end
    end
  end

  test "field names fold ASCII only and duplicate values stay in reverse wire order" do
    raw = <<0, 255, 128>>

    wire =
      "--b\r\nX \t: \tfirst\r\n second\r\n\t\tthird\r\nx: \r\n" <>
        raw <> "ÜZ:" <> raw <> "\r\n\r\nbody"

    assert {:ok, fields, "body"} = compare(wire, "b")
    assert fields == [{raw <> "Üz", raw}, {"x", ""}, {"x", "firstsecond\tthird"}]
    assert {:ok, [], "data"} = compare("--b\r\n\r\ndata", "b")
    assert {:done, raw} == compare("--b--" <> raw, "b")
  end

  test "malformed fields preserve error classes and unmatched case terms" do
    for invalid <- ["not-crlf", "\r\nmissing", "\r\nbad key: x", "\r\nx: a\rb", "\r\nx \tno"] do
      assert elem(compare("--b" <> invalid <> "\r\n\r\n", "b"), 0) == :error
    end
  end

  test "all single byte names and values and very long folded fields" do
    for byte <- 0..255 do
      compare(<<"--x\r\n", byte, ": value\r\n\r\n">>, "x")
      compare(<<"--x\r\nfield: ", byte, "\r\n\r\n">>, "x")
    end

    data = :binary.copy(<<255, 0, 32>>, 32768)

    assert {:ok, [{"long", value}], ""} =
             compare("--x\r\nLong: " <> data <> "\r\n " <> data <> "\r\n\r\n", "x")

    assert value == data <> data
  end
end
