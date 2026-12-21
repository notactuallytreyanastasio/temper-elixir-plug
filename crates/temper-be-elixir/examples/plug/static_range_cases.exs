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
    replay(dir, StaticRangeInputs.validators())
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
