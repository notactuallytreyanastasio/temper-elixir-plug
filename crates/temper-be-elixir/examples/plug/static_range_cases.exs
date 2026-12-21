Code.require_file("static_range_inputs.exs", __DIR__)

defmodule Consumer.StaticRangeTest do
  use ExUnit.Case, async: true
  alias Consumer.StaticRangeInputs
  @moduletag :tmp_dir

  setup %{tmp_dir: dir} do
    StaticRangeInputs.install(dir)
    :ok
  end

  defp compare(run) do
    expected = run.(Plug.Test, Plug.Conn, Plug.Static)

    if Code.ensure_loaded?(Temper.Plug.Static) do
      assert run.(Temper.Plug.Test, Temper.Plug.Conn, Temper.Plug.Static) === expected
    end

    expected
  end

  defp fetch(dir, method, path, headers) do
    compare(fn client, api, static ->
      request = client.conn(method, path)
      request = %{request | req_headers: headers ++ request.req_headers}
      trace = make_ref()

      opts =
        static.init(
          at: "/assets",
          from: dir,
          gzip: true,
          headers: {__MODULE__, :observe, [trace]}
        )

      pending =
        api.register_before_send(request, fn conn ->
          send(
            self(),
            {trace, conn.state, conn.status, api.get_resp_header(conn, "content-range")}
          )

          conn
        end)

      result =
        try do
          sent = static.call(pending, opts)
          assert sent.halted
          assert sent.state == if(sent.status == 304, do: :sent, else: :file)
          assert_received {:plug_conn, :sent}
          client.sent_resp(request)
        rescue
          e in MatchError ->
            assert_raise RuntimeError, ~r/no sent response/, fn -> client.sent_resp(request) end
            {:error, e.term}
        end

      assert_received {^trace, state, status, range}
      assert state == if(status == 304, do: :set, else: :set_file)
      if status != 304, do: assert_received({^trace, :headers})
      refute_received {^trace, :headers}
      refute_received {^trace, _, _, _}
      refute_received {:plug_conn, :sent}
      {status, range, result}
    end)
  end

  def observe(_conn, trace) do
    send(self(), {trace, :headers})
    []
  end

  test "validators follow the selected representation before range delivery", %{tmp_dir: dir} do
    replay(dir, StaticRangeInputs.validators(:test))
  end

  test "revalidation follows file replacement and sidecar removal and restoration", %{
    tmp_dir: dir
  } do
    replay(dir, StaticRangeInputs.deployments(dir))
  end

  defp replay(dir, cases) do
    Enum.reduce(cases, %{}, fn
      {method, path, {:validator, spec}, status, _} = item, tags ->
        headers = StaticRangeInputs.headers(spec, tags)
        assert {^status, _, {^status, fields, body}} = fetch(dir, method, path, headers)
        StaticRangeInputs.check(item, fields, body, tags, :test)
    end)
  end

  def content_tag(path, trace) do
    send(self(), {trace, :tag, path})
    ~s("#{Base.encode16(File.read!(path))}")
  end

  def unavailable_tag(path, trace) do
    send(self(), {trace, :tag, path})
    raise "tag unavailable"
  end

  defp cache_request(dir, policy, method, suffix, headers, expected_file) do
    compare(fn client, api, static ->
      trace = make_ref()
      generator = {__MODULE__, :content_tag, [trace]}

      policy_opts =
        case policy do
          :default -> []
          :content -> [etag_generation: generator]
          :disabled -> [etag_generation: generator, cache_control_for_etags: false]
        end

      opts = static.init([at: "/assets", from: dir, gzip: true] ++ policy_opts)
      request = client.conn(method, "/assets/edge.bin" <> suffix)
      sent = static.call(%{request | req_headers: headers}, opts)
      assert sent.halted
      assert_received {:plug_conn, :sent}

      if expected_file do
        path = Path.join(dir, expected_file)
        assert_received {^trace, :tag, ^path}
      end

      refute_received {^trace, :tag, _}
      {status, _, bytes} = client.sent_resp(request)
      {status, api.get_resp_header(sent, "etag"), bytes}
    end)
  end

  test "If-None-Match uses whole header fields even for custom tags", %{tmp_dir: dir} do
    file = "edge.bin"
    bytes = File.read!(Path.join(dir, file))
    assert {200, [tag], ^bytes} = cache_request(dir, :content, :get, "", [], file)
    other = ~s("other")

    for {fields, status} <- [
          {[other, tag], 304},
          {[tag, other], 304},
          {[tag, tag], 304},
          {[other <> ", " <> tag], 200},
          {[tag <> ", " <> other], 200},
          {["W/" <> tag], 200},
          {["*"], 200},
          {[String.downcase(tag)], 200}
        ] do
      headers = Enum.map(fields, &{"if-none-match", &1})
      expected = if status == 304, do: "", else: bytes
      assert {^status, [^tag], ^expected} = cache_request(dir, :content, :get, "", headers, file)
    end
  end

  test "same-size edits at a fixed mtime distinguish metadata and content tags", %{tmp_dir: dir} do
    file = Path.join(dir, "edge.bin")
    stamp = 1_700_000_000
    File.touch!(file, stamp)
    old = File.read!(file)
    assert {200, [metadata], ^old} = cache_request(dir, :default, :get, "", [], nil)
    assert {200, [content], ^old} = cache_request(dir, :content, :get, "", [], "edge.bin")

    updated = <<0, 128, 255, 1, 2, 3>>
    assert byte_size(old) == byte_size(updated)
    File.write!(file, updated)
    File.touch!(file, stamp)
    current = ~s("#{Base.encode16(updated)}")
    refute current == content

    for method <- [:get, :head],
        {policy, validator, status, tags, callback} <- [
          {:default, metadata, 304, [metadata], nil},
          {:default, nil, 200, [metadata], nil},
          {:content, content, 200, [current], "edge.bin"},
          {:content, current, 304, [current], "edge.bin"},
          {:disabled, current, 200, [], nil}
        ],
        range <- [[], [{"range", "bytes=1-2"}]] do
      headers = if validator, do: [{"if-none-match", validator} | range], else: range
      expected_status = if status == 200 and range != [], do: 206, else: status

      bytes =
        cond do
          method == :head or status == 304 -> ""
          range != [] -> <<128, 255>>
          true -> updated
        end

      assert cache_request(dir, policy, method, "", headers, callback) ==
               {expected_status, tags, bytes}
    end
  end

  test "generators see the selected path and versioned requests skip generation", %{tmp_dir: dir} do
    gzip = [{"accept-encoding", "gzip"}]
    bytes = File.read!(Path.join(dir, "edge.bin.gz"))
    tag = ~s("#{Base.encode16(bytes)}")
    assert {200, [^tag], ^bytes} = cache_request(dir, :content, :get, "", gzip, "edge.bin.gz")
    conditional = [{"if-none-match", tag} | gzip]
    assert {304, [^tag], ""} = cache_request(dir, :content, :get, "", conditional, "edge.bin.gz")
    assert {200, [], ^bytes} = cache_request(dir, :content, :get, "?vsn=2", conditional, nil)

    assert {206, [_], <<255, 1>>} =
             cache_request(
               dir,
               :content,
               :get,
               "",
               [{"range", "bytes=1-2"} | conditional],
               "edge.bin"
             )
  end

  test "failed tag generation leaves the request unsent and skips callbacks", %{tmp_dir: dir} do
    for method <- [:get, :head] do
      compare(fn client, api, static ->
        trace = make_ref()

        opts =
          static.init(
            at: "/assets",
            from: dir,
            headers: {__MODULE__, :observe, [trace]},
            etag_generation: {__MODULE__, :unavailable_tag, [trace]}
          )

        request =
          api.register_before_send(client.conn(method, "/assets/edge.bin"), fn conn ->
            send(self(), {trace, :before_send})
            conn
          end)

        assert_raise RuntimeError, "tag unavailable", fn -> static.call(request, opts) end
        path = Path.join(dir, "edge.bin")
        assert_received {^trace, :tag, ^path}
        refute_received {^trace, :tag, _}
        refute_received {^trace, :headers}
        refute_received {^trace, :before_send}
        refute_received {:plug_conn, :sent}
        assert_raise RuntimeError, ~r/no sent response/, fn -> client.sent_resp(request) end
        :ok
      end)
    end
  end

  test "ranges on binary and empty files select the expected representation", %{tmp_dir: dir} do
    for {path, headers, status, range, encoding, bytes} <-
          StaticRangeInputs.cases(:test),
        method <- [:get, :head] do
      assert {^status, ^range, {^status, fields, body}} = fetch(dir, method, path, headers)
      assert for({"content-range", value} <- fields, do: value) == range
      assert for({"content-encoding", value} <- fields, do: value) == encoding
      assert {"accept-ranges", "bytes"} in fields
      assert body == if(method == :head, do: "", else: bytes)
    end
  end

  # Pin Plug 1.18.1's test adapter semantics, including invalid lengths.
  # Do not transmit these inverted Content-Range values on a live socket.
  test "reads at EOF and beyond EOF distinguish GET from HEAD", %{tmp_dir: dir} do
    for {file, header, span, at_eof} <- [
          {"edge", "bytes=6-", "6-5/6", true},
          {"edge", "bytes=7-8", "7-5/6", false},
          {"edge", "bytes=18446744073709551616-", "18446744073709551616-5/6", false},
          {"empty", "bytes=1-", "1--1/0", false}
        ],
        method <- [:get, :head] do
      range = ["bytes " <> span]

      assert {206, ^range, result} =
               fetch(dir, method, "/assets/#{file}.bin", [{"range", header}])

      if at_eof or method == :head do
        assert {206, fields, ""} = result
        assert for({"content-range", value} <- fields, do: value) == range
      else
        assert result == {:error, {:error, :badarg}}
      end
    end
  end
end
