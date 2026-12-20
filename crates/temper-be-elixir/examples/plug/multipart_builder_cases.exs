defmodule Consumer.MultipartBuilderTest do
  use ExUnit.Case, async: true
  alias Temper.Plug.Multipart

  defp compare(actual, expected) do
    assert actual === expected
    assert IO.iodata_to_binary(actual) === IO.iodata_to_binary(expected)
  end

  test "multipart builders preserve nested iodata and arbitrary bytes" do
    bytes = for byte <- 0..255, into: "", do: <<byte>>

    for boundary <- ["", "b", bytes, :binary.copy("a", 70)] do
      compare(Multipart.close(boundary), :plug_multipart.close(boundary))

      for headers <- [
            [],
            [{"", ""}],
            [{["x-", [65]], ["v", [0, 255]]}],
            [{"X", bytes}, {"X", "two"}, {bytes, bytes}],
            List.duplicate({"key", "value"}, 4096)
          ] do
        compare(Multipart.first_part(boundary, headers), :plug_multipart.first_part(boundary, headers))
        compare(Multipart.part(boundary, headers), :plug_multipart.part(boundary, headers))
      end
    end
  end

  test "random boundaries use canonical Base64 of 48 bytes" do
    for module <- [Multipart, :plug_multipart], _ <- 1..32 do
      boundary = module.boundary()
      assert byte_size(boundary) == 64
      assert {:ok, <<_::384>> = bytes} = Base.decode64(boundary)
      assert Base.encode64(bytes) == boundary
    end
  end

  test "both parsers can read a generated multipart message" do
    boundary = Multipart.boundary()
    data = <<0, 255, 128>>

    wire =
      IO.iodata_to_binary([
        Multipart.first_part(boundary, [{"X", "a"}, {"X", "b"}]),
        data,
        Multipart.part(boundary, []),
        "text",
        Multipart.close(boundary)
      ])

    for module <- [Multipart, :plug_multipart] do
      assert {:ok, [{"x", "b"}, {"x", "a"}], body} = module.parse_headers(wire, boundary)
      assert {:done, ^data, rest} = module.parse_body(body, boundary)
      assert {:ok, [], body} = module.parse_headers(rest, boundary)
      assert {:done, "text", rest} = module.parse_body(body, boundary)
      assert {:done, ""} = module.parse_headers(rest, boundary)
    end
  end
end
