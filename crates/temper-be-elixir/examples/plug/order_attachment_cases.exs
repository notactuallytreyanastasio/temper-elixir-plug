Code.require_file("order_attachment_inputs.exs", __DIR__)

defmodule Consumer.OrderAttachmentTest do
  use ExUnit.Case, async: false
  alias Temper.Orders.{Finish, JobStatus, Ready}
  alias JobStatus.Actor

  defp uploads do
    Path.wildcard(Path.join(System.fetch_env!("PLUG_TMPDIR"), "*/multipart-*"))
    |> Enum.filter(&File.regular?/1)
  end

  defp removed(paths, attempts \\ 500) do
    remaining = Enum.filter(paths, &File.exists?/1)

    cond do
      remaining == [] ->
        :ok

      attempts == 0 ->
        flunk("upload files left behind: #{inspect(remaining)}")

      true ->
        Process.sleep(10)
        removed(remaining, attempts - 1)
    end
  end

  defp run({client, api, orders}, media, body) do
    conn =
      client.conn(:post, "/attachment?file=query", body)
      |> api.put_req_header("content-type", media)

    try do
      orders.attachment(conn)
    rescue
      error ->
        assert_raise RuntimeError, ~r/no sent response/, fn -> client.sent_resp(conn) end

        {Map.fetch!(error, :plug_status), List.last(Module.split(error.__struct__)),
         Exception.message(error)}
    else
      sent ->
        {status, fields, bytes} = client.sent_resp(sent)
        assert sent.halted == (status != 200)
        {status, fields, bytes}
    end
  end

  defp observe(service, media, body, files) do
    previous = uploads()
    parent = self()

    worker =
      Task.async(fn ->
        result = run(service, media, body)
        send(parent, {:completed, self(), result})

        receive do
          :release -> :ok
        end
      end)

    pid = worker.pid
    assert_receive {:completed, ^pid, result}, 5000
    paths = uploads() -- previous
    contents = Enum.map(paths, &File.read!/1)
    send(pid, :release)
    Task.await(worker)
    removed(paths)
    assert Enum.sort(contents) == Enum.sort(files)
    result
  end

  test "order attachments preserve binary content and release every temporary file" do
    for {media, body, status, expected, name, files} <- Consumer.OrderAttachments.cases() do
      actual = observe({Temper.Plug.Test, Temper.Plug.Conn, Temper.Orders}, media, body, files)

      assert actual ===
               observe({Plug.Test, Plug.Conn, Consumer.OrderReference}, media, body, files)

      case status do
        400 ->
          assert {400, "BadEncodingError", _} = actual

        413 ->
          assert {413, "RequestTooLargeError", _} = actual

        _ ->
          assert {^status, fields, ^expected} = actual

          names =
            for {"x-upload-name", value} <- fields, do: Base.url_decode64!(value, padding: false)

          assert names == List.wrap(name)
      end
    end
  end

  defp job({client, api, orders}, {media, body, status, reply, outcome}, cancel_tracker \\ false) do
    table = Consumer.OrderQueue.new()
    observer = self()
    key = "orders/☕/#{System.unique_integer([:positive])}"
    previous = uploads()

    result =
      Task.async(fn ->
        conn = client.conn(:post, "/jobs", body) |> api.put_req_header("content-type", media)
        sent = Consumer.OrderQueue.submit(conn, table, key, orders, api, observer)
        client.sent_resp(sent)
      end)
      |> Task.await()

    assert {^status, fields, ^reply} = result

    collect = fn ->
      client.conn(:get, "/jobs")
      |> Consumer.OrderQueue.collect(table, key, api)
      |> client.sent_resp()
    end

    fetched =
      case outcome do
        :reject ->
          refute_received {:ready, ^key, _, _}
          assert {404, _, "missing"} = collect.()

        _ ->
          assert_receive {:ready, ^key, worker, path}, 5000
          assert File.regular?(path)

          tracker =
            if orders == Temper.Orders do
              {"x-upload-name", encoded} = List.keyfind(fields, "x-upload-name", 0)
              name = Base.url_decode64!(encoded, padding: false)
              actor = Actor.start(JobStatus.new(key, nil, "queued"))

              assert %JobStatus{phase: "ready", filename: ^name} =
                       Actor.await(Actor.request(actor, Ready.new(key, name)))

              if cancel_tracker do
                {pid, _} = actor
                watch = Process.monitor(pid)
                assert :cancelled = Actor.await(Actor.cancel(actor))
                assert_receive {:DOWN, ^watch, :process, ^pid, {:shutdown, :cancelled}}, 1000
                assert File.regular?(path)
                assert Process.alive?(worker)
                nil
              else
                actor
              end
            end

          monitor = Process.monitor(worker)

          {code, expected, reason} =
            case outcome do
              :kill ->
                Process.exit(worker, :kill)
                {410, "gone", :killed}

              {:read, bytes} ->
                {200, bytes, :normal}
            end

          response = collect.()
          assert {^code, _, ^expected} = response
          assert_receive {:DOWN, ^monitor, :process, ^worker, ^reason}, 5000

          if tracker do
            phase = if reason == :normal, do: "collected", else: "failed"

            assert %JobStatus{key: ^key, phase: ^phase} =
                     Actor.await(Actor.request(tracker, Finish.new(key, code == 200)))

            assert :closed = Actor.await(Actor.close(tracker))
          end

          removed([path])
          response
      end

    assert {404, _, "missing"} = collect.()
    removed(uploads() -- previous)
    {result, fetched}
  end

  test "queued attachments outlive the request and disappear after collection or worker failure" do
    for row <- Consumer.OrderAttachments.jobs() do
      assert job({Temper.Plug.Test, Temper.Plug.Conn, Temper.Orders}, row) ===
               job({Plug.Test, Plug.Conn, Consumer.OrderReference}, row)
    end
  end

  test "cancelling upload status tracking leaves the queued file available exactly once" do
    row = Enum.find(Consumer.OrderAttachments.jobs(), &match?({_, _, _, _, {:read, <<_, _::binary>>}}, &1))
    expected = job({Plug.Test, Plug.Conn, Consumer.OrderReference}, row)
    assert job({Temper.Plug.Test, Temper.Plug.Conn, Temper.Orders}, row, true) === expected
  end

  test "a previous owner cannot queue a file a second time or disclose its path" do
    for {client, api, parser, upload, orders} <- [
          {Plug.Test, Plug.Conn, Plug.Parsers, Plug.Upload, Consumer.OrderReference},
          {Temper.Plug.Test, Temper.Plug.Conn, Temper.Plug.Parsers, Temper.Plug.Upload,
           Temper.Orders}
        ] do
      {media, body, _, _, :kill} =
        Enum.find(Consumer.OrderAttachments.jobs(), &(elem(&1, 4) == :kill))

      parsed =
        client.conn(:post, "/jobs", body)
        |> api.put_req_header("content-type", media)
        |> parser.call(parser.init(parsers: [:multipart]))

      file = parsed.body_params["file"]

      owner =
        Task.async(fn ->
          receive do
            :release -> File.read!(file.path)
          end
        end)

      assert :ok = upload.give_away(file, owner.pid)
      sent = orders.queue_attachment(parsed, self())
      assert sent.halted
      assert {409, _, "ownership lost"} = client.sent_resp(sent)
      refute_received {:upload, _, _}
      send(owner.pid, :release)
      assert Task.await(owner) == <<0, 255, 13, 10, 128>> <> "order"
      removed([file.path])
    end
  end
end
