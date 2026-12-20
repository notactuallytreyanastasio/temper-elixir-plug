defmodule Consumer.UploadPipelineTest do
  use ExUnit.Case, async: true

  @reference {Plug.Test, Plug.Conn, Plug.Parsers, Plug.Upload}
  @generated {Temper.Plug.Test, Temper.Plug.Conn, Temper.Plug.Parsers, Temper.Plug.Upload}

  @files [{"keep", <<0, 255, 13, 10>>}, {"extra", "αβ"}, {"discard", "temporary"}]

  defp request({test, conn, parsers, upload}, worker, parent) do
    parts =
      for {name, bytes} <- @files do
        [
          "--xyz\r\nContent-Disposition: form-data; name=\"",
          name,
          "\"; filename=\"",
          name,
          ".bin\"\r\nContent-Type: application/octet-stream\r\n\r\n",
          bytes,
          "\r\n"
        ]
      end

    body = IO.iodata_to_binary([parts, "--xyz--\r\n"])

    parsed =
      test.conn(:post, "/jobs", body)
      |> conn.put_req_header("content-type", "multipart/form-data; boundary=xyz")
      |> parsers.call(parsers.init(parsers: [:multipart]))

    for {name, bytes} <- @files do
      file = Map.fetch!(parsed.params, name)
      assert file.filename == name <> ".bin"
      assert file.content_type == "application/octet-stream"
      assert File.read!(file.path) == bytes
    end

    %{"keep" => keep, "extra" => extra, "discard" => discard} = parsed.params
    assert :ok = upload.give_away(keep, worker)
    assert :ok = upload.give_away(extra.path, worker)
    assert {:error, :unknown_path} = upload.give_away(keep.path, parent)
    send(parent, {:handed_off, self(), [keep.path, extra.path], discard.path})

    receive do
      :respond -> conn.send_resp(parsed, 202, "queued") |> test.sent_resp()
    end
  end

  # The upload service receives its own DOWN signal independently of the client.
  defp removed(path, attempts \\ 500) do
    case File.stat(path) do
      {:error, :enoent} ->
        :ok

      {:ok, _} when attempts > 0 ->
        Process.sleep(10)
        removed(path, attempts - 1)

      other ->
        flunk("expected upload removal for #{path}, got #{inspect(other)}")
    end
  end

  defp finish(task, :kill) do
    assert Task.shutdown(task, :brutal_kill) == nil
    :killed
  end

  defp finish(task, :normal) do
    send(task.pid, :respond)
    Task.await(task)
  end

  defp run(profile, order, request_exit, worker_exit) do
    parent = self()

    worker =
      Task.async(fn ->
        receive do
          {:read, paths} -> send(parent, {:contents, self(), Enum.map(paths, &File.read!/1)})
        end

        receive do
          :respond -> :processed
        end
      end)

    request = Task.async(fn -> request(profile, worker.pid, parent) end)
    request_pid = request.pid
    worker_pid = worker.pid
    assert_receive {:handed_off, ^request_pid, paths, discard}, 5000

    finish_request = fn ->
      response = finish(request, request_exit)
      removed(discard)
      response
    end

    finish_worker = fn ->
      send(worker_pid, {:read, paths})
      assert_receive {:contents, ^worker_pid, [<<0, 255, 13, 10>>, "αβ"]}, 5000
      result = finish(worker, worker_exit)
      Enum.each(paths, &removed/1)
      result
    end

    case order do
      :request_first ->
        response = finish_request.()
        {response, finish_worker.()}

      :worker_first ->
        result = finish_worker.()
        assert File.read!(discard) == "temporary"
        {finish_request.(), result}
    end
  end

  test "multipart handoff keeps each file until its own process exits" do
    for order <- [:request_first, :worker_first],
        request <- [:normal, :kill],
        worker <- [:normal, :kill] do
      {response, result} = expected = run(@reference, order, request, worker)
      if request == :normal, do: assert({202, _, "queued"} = response)
      assert result == if(worker == :normal, do: :processed, else: :killed)
      assert run(@generated, order, request, worker) == expected
    end
  end
end
