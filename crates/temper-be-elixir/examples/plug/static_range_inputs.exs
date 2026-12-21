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

  import ExUnit.Assertions

  def validators(transport) do
    # Cowboy joins repeated If-None-Match fields before Plug.Static compares
    # them. Plug.Test exposes the individual values to the exact matcher.
    repeated = if transport == :test, do: 304, else: 200
    repeated_slice = if transport == :test, do: 304, else: 206
    gzip = [{"accept-encoding", "gzip"}]
    slice = [{"range", "bytes=1-2"} | gzip]
    identity_tag = {"if-none-match", :identity}
    gzip_tag = {"if-none-match", :gzip}

    for {suffix, headers, status, variant} <- [
          {"", [], 200, :identity},
          {"", gzip, 200, :gzip},
          {"", [identity_tag | gzip], 200, :gzip},
          {"", [gzip_tag], 200, :identity},
          {"", [gzip_tag | gzip], 304, :gzip},
          {"", [identity_tag, gzip_tag], repeated, :identity},
          {"", [gzip_tag, identity_tag], repeated, :identity},
          {"", [identity_tag, identity_tag], repeated, :identity},
          {"", [identity_tag, gzip_tag | gzip], repeated, :gzip},
          {"", [gzip_tag, identity_tag | gzip], repeated, :gzip},
          {"", [gzip_tag, gzip_tag | gzip], repeated, :gzip},
          {"", [gzip_tag, identity_tag | slice], repeated_slice, :identity},
          {"", [{"if-none-match", [:identity, :gzip]}], 200, :identity},
          {"", [{"if-none-match", [:identity, :gzip]} | gzip], 200, :gzip},
          {"", [{"if-none-match", [:gzip, :identity]} | slice], 206, :identity},
          {"", [gzip_tag | slice], 206, :identity},
          {"", [identity_tag | slice], 304, :identity},
          {"", [{"if-range", :gzip} | slice], 206, :identity},
          {"", [{"if-range", :identity} | slice], 206, :identity},
          {"", [{"if-none-match", :weak} | slice], 206, :identity},
          {"", [{"if-none-match", "*"} | slice], 206, :identity},
          {"", [identity_tag, {"range", "invalid"} | gzip], 304, :identity},
          {"?vsn=2", [identity_tag | slice], 206, :identity},
          {"?vsn=2", [gzip_tag | gzip], 200, :gzip},
          {"?x=1&vsn=2", [identity_tag | slice], 304, :identity},
          {"", slice, 206, :identity}
        ],
        method <- ["HEAD", "GET"] do
      {method, "/assets/edge.bin" <> suffix, {:validator, headers}, status, variant}
    end
  end

  # Different sizes invalidate default validators even within one clock tick.
  @updated <<9, 128, 0, 3, 255, 6, 7, 8>>
  @updated_gzip :zlib.gzip(@updated)

  # Mutate only between completed exchanges. Each enumeration (one connection)
  # starts from the original deployment and learns its own response tags.
  def deployments(dir) do
    file = Path.join(dir, "release.bin")
    sidecar = file <> ".gz"
    gzip = [{"accept-encoding", "gzip"}]
    slice = [{"range", "bytes=1-2"} | gzip]
    identity_tag = {"if-none-match", :identity}
    gzip_tag = {"if-none-match", :gzip}
    updated_tag = {"if-none-match", :updated}
    restored_tag = {"if-none-match", :restored}

    [
      {:install, [], 200, :identity},
      {:read, gzip, 200, :gzip},
      {:replace, [identity_tag], 200, :updated},
      {:read, [gzip_tag | gzip], 304, :gzip},
      {:read, gzip, 200, :gzip},
      {:read, [identity_tag | slice], 206, :updated},
      {:remove, [gzip_tag | gzip], 200, :updated},
      {:read, [updated_tag | gzip], 304, :updated},
      {:read, slice, 206, :updated},
      {:restore, [gzip_tag | gzip], 200, :restored},
      {:read, [restored_tag | gzip], 304, :restored},
      {:read, [restored_tag | slice], 206, :updated},
      {:read, [updated_tag | slice], 304, :updated},
      {:read, gzip, 200, :restored}
    ]
    |> Stream.flat_map(fn {action, headers, status, variant} ->
      case action do
        :install ->
          File.write!(file, @body)
          File.write!(sidecar, @gzip)

        :replace ->
          File.write!(file, @updated)

        :remove ->
          File.rm!(sidecar)

        :restore ->
          File.write!(sidecar, @updated_gzip)

        :read ->
          :ok
      end

      for method <- ["HEAD", "GET"] do
        {method, "/assets/release.bin", {:validator, headers}, status, variant}
      end
    end)
  end

  def headers(headers, tags) do
    Enum.map(headers, fn
      {key, variants} when is_list(variants) ->
        {key, Enum.map_join(variants, ", ", &Map.fetch!(tags, &1))}

      {key, :weak} -> {key, "W/" <> tags.identity}
      {key, variant} when is_atom(variant) -> {key, Map.fetch!(tags, variant)}
      field -> field
    end)
  end

  def check({method, path, _, status, variant}, fields, body, tags, transport) do
    values = fn key -> for {^key, value} <- fields, do: value end

    bytes =
      case {status, variant} do
        {304, _} -> ""
        {206, :identity} -> <<255, 1>>
        {206, :updated} -> <<128, 0>>
        {200, :updated} -> @updated
        {200, :restored} -> @updated_gzip
        {200, :gzip} -> @gzip
        {200, :identity} -> @body
      end

    assert body == if(method == "HEAD", do: "", else: bytes)
    size = if variant == :updated, do: byte_size(@updated), else: byte_size(@body)
    assert values.("content-range") == if(status == 206, do: ["bytes 1-2/#{size}"], else: [])

    assert values.("content-encoding") ==
             if(status == 200 and variant in [:gzip, :restored], do: ["gzip"], else: [])

    assert values.("accept-ranges") == if(status == 304, do: [], else: ["bytes"])
    assert values.("vary") == if(status == 206, do: [], else: ["Accept-Encoding"])

    if transport == :wire do
      assert values.("transfer-encoding") == []

      assert values.("content-length") ==
               if(status == 304, do: [], else: [Integer.to_string(byte_size(bytes))])
    end

    if String.ends_with?(path, "?vsn=2") do
      assert values.("cache-control") == ["public, max-age=31536000, immutable"]
      assert values.("etag") == []
      tags
    else
      assert values.("cache-control") == ["public"]
      assert [tag] = values.("etag")
      tags = Map.put_new(tags || %{}, variant, tag)
      assert Map.fetch!(tags, variant) == tag
      assert length(Enum.uniq(Map.values(tags))) == map_size(tags)
      tags
    end
  end
end
