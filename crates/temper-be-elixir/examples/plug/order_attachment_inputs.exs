defmodule Consumer.OrderAttachments do
  @binary "application/octet-stream"
  @multipart "multipart/form-data; boundary=order"

  defp file(name, bytes, media \\ @binary, field \\ "file") do
    filename = if name == "π.bin", do: "filename*=utf-8''%CF%80.bin", else: ~s(filename="#{name}")
    type = if media, do: "Content-Type: #{media}\r\n", else: ""

    "--order\r\nContent-Disposition: form-data; name=\"#{field}\"; #{filename}\r\n" <>
      type <> "\r\n" <> bytes <> "\r\n"
  end

  defp text(name, value) do
    "--order\r\nContent-Disposition: form-data; name=\"#{name}\"\r\n\r\n" <> value <> "\r\n"
  end

  def jobs do
    bytes = <<0, 255, 13, 10, 128>> <> "order"

    for {parts, status, reply, outcome} <- [
          {file("first", "discard") <> file("π.bin", bytes), 202, "queued", {:read, bytes}},
          {file("fail", bytes), 202, "queued", :kill},
          {file("wrong", "text", "text/plain"), 415, "expected binary", :reject},
          {text("file", "ignored"), 422, "expected file", :reject},
          {file("retry", ""), 202, "queued", {:read, ""}}
        ] do
      {@multipart, parts <> "--order--\r\n", status, reply, outcome}
    end
  end

  def cases do
    small = <<0, 255, 128, 13, 10>> <> "--ordeX"
    large = :binary.copy(:erlang.list_to_binary(Enum.to_list(0..255)), 96)
    edge = :binary.copy(<<255>>, 32767)
    limit = edge <> "x"

    for {parts, status, reply, name, files} <- [
          {text("note", "no file"), 422, "expected file", nil, []},
          {text("file", "/tmp/ignored"), 422, "expected file", nil, []},
          {file("", ""), 422, "expected file", nil, []},
          {file("empty.bin", ""), 200, "", "empty.bin", [""]},
          {file("data.bin", small), 200, small, "data.bin", [small]},
          {file("raw", small, nil), 200, small, "raw", [small]},
          {file("other.txt", "text", "text/plain"), 415, "expected binary", nil, ["text"]},
          {file("π.bin", large), 200, large, "π.bin", [large]},
          {file("a", "first") <> file("b", small), 200, small, "b", ["first", small]},
          {file("a", small) <> text("file", "shadow"), 422, "expected file", nil, [small]},
          {file("array", small, @binary, "file[]"), 422, "expected file", nil, [small]},
          {file("invalid", small) <> text("note", <<255>>), 400, "invalid form", nil, [small]},
          {file("edge", edge), 200, edge, "edge", [edge]},
          {file("limit", limit), 413, "form too large", nil, [limit]},
          {file("retry", small), 200, small, "retry", [small]}
        ] do
      {@multipart, parts <> "--order--\r\n", status, reply, name, files}
    end
  end
end
