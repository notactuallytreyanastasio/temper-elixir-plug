defmodule Consumer.MultipartBodyTest do
  use ExUnit.Case, async: true
  alias Temper.Plug.Multipart

  defp compare(data, boundary) do
    expected = :plug_multipart.parse_body(data, boundary)
    actual = Multipart.parse_body(data, boundary)
    if actual !== expected, do: flunk(inspect({data, boundary, expected, actual}))
    actual
  end

  test "every short combination of delimiter bytes and invalid UTF-8 matches Plug" do
    Enum.reduce(0..6, [""], fn _, streams ->
      for stream <- streams, boundary <- ["", "-", <<255>>, "\r\n"] do
        compare(stream, boundary)
      end

      for stream <- streams, byte <- [13, 10, 45, 255], do: <<stream::binary, byte>>
    end)
  end

  test "split chunks retain a possible boundary and resume without dropping bytes" do
    for boundary <- ["x", "aba", <<255, 0, 128>>, :binary.copy("-", 70)],
        payload <- ["", <<255, 0, 13, 128>>, "first\r\n--?\r\n\r\nlast", "π\r\n"] do
      rest = "--" <> boundary <> "--\r\n"
      wire = payload <> "\r\n" <> rest
      assert {:done, ^payload, ^rest} = compare(wire, boundary)
      assert :done = compare(rest, boundary)

      for pos <- 0..byte_size(wire) do
        <<chunk::binary-size(pos), next::binary>> = wire

        case compare(chunk, boundary) do
          {:ok, body} ->
            assert {:done, tail, ^rest} = compare(next, boundary)
            assert body <> tail == payload

          {:ok, body, prefix} ->
            assert {:done, tail, ^rest} = compare(prefix <> next, boundary)
            assert body <> tail == payload

          {:done, ^payload, buffered} ->
            assert buffered <> next == rest
        end
      end
    end
  end

  test "only the first carriage return in the final width plus three bytes is retained" do
    assert {:ok, "a\rb123456"} = compare("a\rb123456", "abc")
    assert {:ok, "a", "\r\nbcd\r"} = compare("a\r\nbcd\r", "abc")
    bytes = :binary.copy(<<255, 13, 10, 0>>, 262_144)
    assert {:ok, ^bytes, "\r\n--ab"} = compare(bytes <> "\r\n--ab", "abc")
  end
end
