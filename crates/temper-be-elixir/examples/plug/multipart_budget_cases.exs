defmodule Consumer.MultipartBudgetTest do
  use ExUnit.Case, async: true

  defp part(attrs, bytes) do
    "--xyz\r\nContent-Disposition: form-data; " <> attrs <> "\r\n\r\n" <> bytes <> "\r\n"
  end

  defp parse({test, conn, parsers}, wire, limit, chunk) do
    input =
      test.conn(:post, "/?keep=yes", wire <> "--xyz--\r\n")
      |> conn.put_req_header("content-type", "multipart/form-data; boundary=xyz")

    opts = parsers.init(parsers: [:multipart], length: limit, read_length: chunk)

    case parsers.call(input, opts).params do
      %{"file" => %{path: path, filename: name}} = params ->
        Map.put(params, "file", {name, File.read!(path)})

      params ->
        params
    end
  rescue
    error ->
      case Module.split(error.__struct__) |> List.last() do
        "BadEncodingError" -> :invalid
        "RequestTooLargeError" -> :too_large
        _ -> reraise error, __STACKTRACE__
      end
  end

  defp compare(wire, limit, chunk) do
    expected = parse({Plug.Test, Plug.Conn, Plug.Parsers}, wire, limit, chunk)
    actual = parse({Temper.Plug.Test, Temper.Plug.Conn, Temper.Plug.Parsers}, wire, limit, chunk)
    assert actual === expected
    actual
  end

  test "fields and binary uploads share one budget even beyond Int64 limits" do
    bytes = <<0, 255, 128>>
    wire = part("name=text", "π") <> part("name=file; filename=data", bytes)
    huge = Integer.pow(2, 80)

    for chunk <- [1, 8, 1024] do
      for limit <- [-huge, -1, 0, 1, 2, 4, 5] do
        assert compare(wire, limit, chunk) == :too_large
      end

      for limit <- [6, huge] do
        assert compare(wire, limit, chunk) ==
                 %{"text" => "π", "file" => {"data", bytes}, "keep" => "yes"}
      end
    end
  end

  test "an exact fit validates its body and permits the next header" do
    invalid = part("name=text", <<255>>)
    assert compare(invalid, 1, 1024) == :invalid
    assert compare(invalid, 0, 1024) == :too_large
    assert compare(part("name=first", "a") <> invalid, 1, 1024) == :too_large
    bad_name = part("name=file; filename*=utf-8''%FF", "")
    assert compare(part("name=first", "a") <> bad_name, 1, 1024) == :invalid
  end
end
