defmodule Consumer.StaticPipelineTest do
  use ExUnit.Case, async: true
  @moduletag :tmp_dir
  @reference {Plug, Plug.Test, Plug.Conn, Plug.Static}
  @generated {Temper.Plug, Temper.Plug.Test, Temper.Plug.Conn, Temper.Plug.Static}
  @body <<0, 255, 1, 128, 2, 127, 3, 4, 5, 6>>
  @gzip :zlib.gzip(@body)

  setup %{tmp_dir: dir} do
    File.mkdir_p!(Path.join(dir, "icons"))

    for {file, data} <- [
          {"raw.bin", @body},
          {"raw.bin.gz", @gzip},
          {"icons/π +.txt", "ok"},
          {"plain.txt", "plain"}
        ] do
      File.write!(Path.join(dir, file), data)
    end

    :ok
  end

  defp run({plug, test, conn, static}, dir, method, path, headers, opts) do
    input = test.conn(method, path)
    input = %{input | req_headers: headers ++ input.req_headers}
    fallback = fn c -> conn.send_resp(c, 404, "fallback") end
    output = plug.run(input, [{static, opts ++ [at: "/files", from: dir, gzip: true]}, fallback])
    {output.halted, test.sent_resp(output)}
  end

  defp compare(dir, method, path, headers, opts \\ []) do
    expected = run(@reference, dir, method, path, headers, opts)
    actual = run(@generated, dir, method, path, headers, opts)
    assert actual === expected
    actual
  end

  test "range selection bypasses precompressed files and retains binary bytes", %{tmp_dir: dir} do
    for method <- [:get, :head],
        coding <- ["identity", "gzip"],
        {range, expected} <- [
          {"bytes=0-0", <<0>>},
          {"bytes=1-3", <<255, 1, 128>>},
          {"bytes=8-", <<5, 6>>},
          {"bytes=8-999999999999999999999", <<5, 6>>},
          {"bytes=-3", <<4, 5, 6>>},
          {"bytes=0-9", @body},
          {"bytes=-10", @body},
          {"bytes=3-2", @body},
          {"bytes=-0", @body},
          {"bytes=1-2,4-5", @body},
          {"items=1-3", @body}
        ] do
      assert {true, {status, headers, bytes}} =
               compare(dir, method, "/files/raw.bin", [
                 {"range", range},
                 {"accept-encoding", coding}
               ])

      assert status == if(expected == @body, do: 200, else: 206)
      refute List.keymember?(headers, "content-encoding", 0)
      assert bytes == if(method == :head, do: "", else: expected)
    end
  end

  test "configured sidecars follow server order and Plug token matching", %{tmp_dir: dir} do
    File.write!(Path.join(dir, "raw.bin.alt"), "alternative")
    opts = [encodings: [{"missing", ".missing"}, {"custom", ".alt"}]]

    for method <- [:get, :head],
        {values, encoding, data} <- [
          {["gzip, custom"], "custom", "alternative"},
          {["gzip", "custom"], "custom", "alternative"},
          {["*"], "custom", "alternative"},
          {["missing, gzip"], "gzip", @gzip},
          {["missing"], nil, @body},
          {["gzip;q=0"], "gzip", @gzip},
          {["x-gzip"], "gzip", @gzip},
          {["GZIP"], nil, @body},
          {["CUSTOM, gzip"], "gzip", @gzip},
          {[], nil, @body}
        ] do
      request = Enum.map(values, &{"accept-encoding", &1})
      assert {true, {200, headers, body}} = compare(dir, method, "/files/raw.bin", request, opts)

      assert List.keyfind(headers, "content-encoding", 0) ==
               if(encoding, do: {"content-encoding", encoding})

      assert body == if(method == :head, do: "", else: data)
    end
  end

  test "gzip, wildcard, missing sidecar and conditional requests", %{tmp_dir: dir} do
    for method <- [:get, :head],
        accept <- ["gzip", "br, gzip", "*", "identity", "br"],
        {name, data} <- [{"raw.bin", @body}, {"plain.txt", "plain"}] do
      path = "/files/" <> name
      request = [{"accept-encoding", accept}]
      assert {true, {200, headers, body}} = compare(dir, method, path, request)
      assert {"vary", "Accept-Encoding"} in headers
      compressed = name == "raw.bin" and accept in ["gzip", "br, gzip", "*"]
      assert {"content-encoding", "gzip"} in headers == compressed
      expected = if compressed, do: @gzip, else: data
      assert body == if(method == :head, do: "", else: expected)
      {"etag", tag} = List.keyfind(headers, "etag", 0)
      conditional = [{"if-none-match", tag} | request]
      assert {true, {304, _, ""}} = compare(dir, method, path, conditional)
      assert {true, {304, _, ""}} = compare(dir, method, path <> "?x=1&vsn=2", conditional)
      assert {true, {200, versioned, ^body}} = compare(dir, method, path <> "?vsn=2", conditional)
      refute List.keymember?(versioned, "etag", 0)
      assert {"cache-control", "public, max-age=31536000, immutable"} in versioned
    end
  end

  test "filter raw names before decoding and continue to the fallback when skipped", %{
    tmp_dir: dir
  } do
    for {path, opts, status} <- [
          {"/files", [], 404},
          {"/files/icons", [], 404},
          {"/files/missing", [], 404},
          {"/other/plain.txt", [], 404},
          {"/files/raw.bin", [only: ["icons"]], 404},
          {"/files/icons/%CF%80%20+.txt", [only: ["icons"]], 200},
          {"/files/icons/%CF%80%20%2B.txt", [only_matching: ["ico"]], 200},
          {"/files/%69cons/%CF%80%20+.txt", [only_matching: ["ico"]], 404},
          {"/files/%69cons/%CF%80%20+.txt", [], 200}
        ],
        method <- [:get, :head, :post] do
      expected = if method == :post, do: 404, else: status
      assert {halted, {^expected, _, body}} = compare(dir, method, path, [], opts)
      assert halted == (expected == 200)

      expected_body =
        cond do
          method == :head -> ""
          halted -> "ok"
          true -> "fallback"
        end

      assert body == expected_body
    end
  end

  test "validators follow file replacement, cache policy and removal", %{tmp_dir: dir} do
    path = "/files/plain.txt"
    file = Path.join(dir, "plain.txt")
    assert {true, {200, first, "plain"}} = compare(dir, :get, path, [])
    {"etag", original} = List.keyfind(first, "etag", 0)
    # Different sizes ensure the ETag input changes even on a coarse clock.
    File.write!(file, "changed")

    assert {true, {200, updated, "changed"}} =
             compare(dir, :get, path, [{"if-none-match", original}])

    {"etag", current} = List.keyfind(updated, "etag", 0)
    refute current == original
    conditional = [{"if-none-match", current}]

    assert {true, {304, _, ""}} =
             compare(dir, :get, path <> "?vsn=1", conditional,
               cache_control_for_vsn_requests: false
             )

    assert {true, {200, uncached, "changed"}} =
             compare(dir, :get, path, conditional,
               cache_control_for_etags: false,
               content_types: false
             )

    assert {"cache-control", "max-age=0, private, must-revalidate"} in uncached

    for key <- ["content-type", "etag"] do
      refute List.keymember?(uncached, key, 0)
    end

    File.rm!(file)
    assert {false, {404, _, "fallback"}} = compare(dir, :get, path, conditional)
  end

  def next_headers(conn, marker) do
    send(self(), :header_start)
    {__MODULE__, :asset_headers, [marker, conn.method]}
  end

  def asset_headers(conn, marker, method) do
    send(self(), :header_finish)
    [{"x-asset", marker <> "-" <> method}, {"x-path", conn.request_path}]
  end

  test "header callbacks can delegate and only run when serving a file", %{tmp_dir: dir} do
    opts = [
      headers: {__MODULE__, :next_headers, ["asset"]},
      content_types: %{"raw.bin" => "application/x-test"}
    ]

    for method <- [:get, :head] do
      assert {true, {200, headers, _}} = compare(dir, method, "/files/raw.bin", [], opts)
      # One pair each for the reference and generated requests.
      for _ <- 1..2 do
        assert_received :header_start
        assert_received :header_finish
      end

      assert {"x-asset", "asset-" <> String.upcase(to_string(method))} in headers
      assert {"content-type", "application/x-test"} in headers
      {"etag", tag} = List.keyfind(headers, "etag", 0)

      assert {true, {304, fresh, ""}} =
               compare(dir, method, "/files/raw.bin", [{"if-none-match", tag}], opts)

      refute List.keymember?(fresh, "x-asset", 0)
      refute_received :header_start
      refute_received :header_finish
    end
  end
end
