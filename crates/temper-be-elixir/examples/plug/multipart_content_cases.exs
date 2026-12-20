defmodule Consumer.MultipartContentTest do
  use ExUnit.Case, async: true
  alias Temper.Plug.Multipart

  defp result(mod, fun, input) do
    apply(mod, fun, [input])
  rescue
    FunctionClauseError -> {:error, FunctionClauseError}
    e in MatchError -> {:error, MatchError, e.term}
  end

  defp compare(fun, input) do
    expected = result(:plug_multipart, fun, input)
    actual = result(Multipart, fun, input)
    if actual !== expected, do: flunk(inspect({fun, input, expected, actual}))
    actual
  end

  test "all byte values in tokens, names, bare and quoted parameters" do
    for byte <- 0..255 do
      compare(:parse_content_transfer_encoding, <<byte>>)
      compare(:parse_content_type, <<byte, "/", byte, "; ", byte, "=", byte>>)
      compare(:parse_content_disposition, <<byte, ";K=\"", byte, "\"">>)
      compare(:parse_content_disposition, <<"A;X=\"\\", byte, "\"">>)
    end
  end

  test "quoted escapes, duplicates, missing values and malformed tokens" do
    assert {"text", "plain", [{"x", "A;\"B"}, {"x", "C"}, {"flag", ""}]} =
             compare(:parse_content_type, "TEXT/Plain; X=\"A;\\\"B\"; x=C\tFlag")

    for token <- ["", "/", "x/", "x/;", "x/y", "A/B/C", "form-DATA"],
        tail <- [
          "",
          ";",
          ";x=",
          ";==y",
          " \tk=x;a",
          ";x=\"",
          ";x=\"a\\",
          ";x=\"\r\"",
          ";a =x;y= z"
        ] do
      compare(:parse_content_type, token <> tail)
      compare(:parse_content_disposition, token <> tail)
    end
  end

  test "form fields, file defaults and missing or repeated keys" do
    disposition = "content-disposition"
    file = {disposition, "form-data; NAME=x; name=b; filename=\"\"; filename=y"}
    assert {:file, "x", "", "text/plain", "7bit"} = compare(:form_data, [file])

    assert {:file, "x", "", "A/B", "8BIT"} =
             compare(:form_data, [
               file,
               {"content-type", "A/B"},
               {"content-type", "c/d"},
               {"content-transfer-encoding", "8BIT"}
             ])

    assert {:data, "x"} = compare(:form_data, [{disposition, "form-data;name=x"}, file])

    for headers <- [
          [],
          [{disposition, "attachment;name=x"}],
          [{disposition, "form-data"}],
          [{disposition, "form-data;name=\""}]
        ] do
      assert elem(compare(:form_data, headers), 0) == :error
    end
  end

  test "long lists and escaped binary values stay in wire order" do
    raw = :binary.copy(<<92, 255, 0>>, 16384)
    value = "a;x=\"" <> raw <> "\"" <> :binary.copy(";b=2", 4096)
    assert {"a", [{"x", decoded} | rest]} = compare(:parse_content_disposition, value)
    assert decoded == :binary.copy(<<255, 0>>, 16384)
    assert length(rest) == 4096
  end
end
