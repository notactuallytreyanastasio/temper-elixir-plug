defmodule Consumer.StaticRangeInputs do
  @body <<0, 255, 1, 128, 2, 3>>
  @gzip :zlib.gzip(@body)

  def install(dir) do
    File.write!(Path.join(dir, "edge.bin"), @body)
    File.write!(Path.join(dir, "edge.bin.gz"), @gzip)
    File.write!(Path.join(dir, "empty.bin"), "")
  end

  # A single Range field bypasses the gzip sidecar, even when parsing fails.
  # Cowboy combines repeated fields before Plug sees them. Plug.Test keeps
  # them separate, so the same two headers can select the sidecar there.
  def cases(transport) do
    duplicate = if transport == :wire, do: @body, else: @gzip

    for {file, ranges, span, bytes} <- [
          {"edge", [], nil, @gzip},
          {"edge", ["bytes=0-"], nil, @body},
          {"edge", ["bytes=5-"], "5-5/6", <<3>>},
          {"edge", ["bytes=-1"], "5-5/6", <<3>>},
          {"edge", ["bytes=-6"], nil, @body},
          {"edge", ["bytes=-7"], nil, @body},
          {"edge", ["bytes=4-999999999999999999999"], "4-5/6", <<2, 3>>},
          {"edge", ["bytes=5-2"], nil, @body},
          {"edge", ["bytes=1-2,4-5"], nil, @body},
          {"edge", ["bytes=1-2", "bytes=4-5"], nil, duplicate},
          {"empty", ["bytes=0-0"], nil, ""},
          {"empty", ["bytes=-1"], nil, ""},
          {"edge", ["bytes=1-2"], "1-2/6", <<255, 1>>}
        ] do
      headers = Enum.map(ranges, &{"range", &1}) ++ [{"accept-encoding", "gzip"}]
      range = if span, do: ["bytes " <> span], else: []
      encoding = if bytes == @gzip, do: ["gzip"], else: []
      {"/assets/#{file}.bin", headers, if(span, do: 206, else: 200), range, encoding, bytes}
    end
  end
end
