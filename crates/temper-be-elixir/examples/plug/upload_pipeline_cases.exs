defmodule Consumer.BrokenUpload do
  def read_req_body({[bytes | rest], failure}, opts) do
    send(self(), {:upload_event, {:read, byte_size(bytes), opts[:read_timeout]}})
    {:more, bytes, {rest, failure}}
  end

  def read_req_body({[], {:pause, parent, _}} = state, _) do
    send(parent, {:waiting, self()})

    receive do
      :resume -> {:ok, "\r\n--xyz--\r\n", state}
    after
      10_000 -> raise "upload never resumed"
    end
  end

  def read_req_body({[], failure} = state, opts) do
    send(self(), {:upload_event, {:failed, failure, opts[:read_timeout]}})
    if failure == :eof, do: {:ok, "", state}, else: {:error, failure}
  end

  def send_resp({[], {:pause, _, {adapter, payload}}}, status, headers, body) do
    adapter.send_resp(payload, status, headers, body)
  end
end

for {name, handler, parsers} <- [
      {Consumer.ReferenceUpload, Plug.ErrorHandler, Plug.Parsers},
      {Consumer.GeneratedUpload, Temper.Plug.ErrorHandler, Temper.Plug.Parsers}
    ] do
  pipeline =
    quote do
      use unquote(handler)

      def call(conn, script) do
        opts =
          unquote(parsers).init(
            parsers: [:multipart],
            headers: [read_timeout: 4321],
            read_timeout: 1234,
            read_length: 65_536
          )

        unquote(parsers).call(%{conn | adapter: {Consumer.BrokenUpload, script}}, opts)
      end
    end

  Module.create(name, pipeline, Macro.Env.location(__ENV__))
end

defmodule Consumer.UploadPipelineTest do
  use ExUnit.Case, async: false

  @reference {Plug.Test, Plug.Conn, Plug.Parsers, Plug.Upload, Plug.Exception}
  @generated {Temper.Plug.Test, Temper.Plug.Conn, Temper.Plug.Parsers, Temper.Plug.Upload,
              Temper.Plug.Exception}

  @files [{"keep", <<0, 255, 13, 10>>}, {"extra", "αβ"}, {"discard", "temporary"}]

  defp request({test, conn, parsers, upload, _}, worker, parent) do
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

  defp run(order, request_exit, worker_exit, expected_bytes, start_request) do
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

    request = Task.async(fn -> start_request.(worker.pid, parent) end)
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
      assert_receive {:contents, ^worker_pid, ^expected_bytes}, 5000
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
      check = fn profile ->
        run(order, request, worker, [<<0, 255, 13, 10>>, "αβ"], &request(profile, &1, &2))
      end

      {response, result} = expected = check.(@reference)
      if request == :normal, do: assert({202, _, "queued"} = response)
      assert result == if(worker == :normal, do: :processed, else: :killed)
      assert check.(@generated) == expected
    end
  end

  # Each Mix consumer gets its own upload root. Run synchronously so that new
  # files belong to this request, even when parsing fails before params exist.
  defp uploads do
    root = System.fetch_env!("PLUG_TMPDIR")
    File.mkdir_p!(root)
    Path.wildcard(Path.join(root, "*/*")) |> Enum.filter(&File.regular?/1)
  end

  @payload <<0, 255, 13, 10>>
  defp parse_job({test, conn, parsers, _, exception}, tail, limit, chunk) do
    body =
      "--xyz\r\nContent-Disposition: form-data; name=file; filename=job.bin\r\n\r\n" <>
        @payload <> "\r\n--xyz\r\nContent-Disposition: form-data; " <> tail <> "\r\n--xyz--\r\n"

    input =
      test.conn(:post, "/jobs", body)
      |> conn.put_req_header("content-type", "multipart/form-data; boundary=xyz")

    config = parsers.init(parsers: [:multipart], length: limit, read_length: chunk)

    try do
      parsed = parsers.call(input, config)
      %{"file" => %{path: path}, "label" => "ok"} = parsed.params
      conn.send_resp(parsed, 201, File.read!(path)) |> test.sent_resp()
    rescue
      error ->
        assert_raise RuntimeError, ~r/no sent response/, fn -> test.sent_resp(input) end

        {exception.status(error), Module.split(error.__struct__) |> List.last(),
         Exception.message(error)}
    end
  end

  defp lifecycle(profile, tail, limit, chunk, exit_mode) do
    observe_files(exit_mode, fn -> parse_job(profile, tail, limit, chunk) end)
  end

  defp observe_files(exit_mode, run) do
    {result, contents} = observe_all_files(exit_mode, run)
    assert @payload in contents
    {result, List.delete(contents, @payload)}
  end

  defp observe_all_files(exit_mode, run) do
    parent = self()
    previous = uploads()

    request =
      Task.async(fn ->
        result = run.()
        send(parent, {:parsed, self(), result})

        receive do
          :respond -> :done
        end
      end)

    pid = request.pid
    assert_receive {:parsed, ^pid, result}, 5000
    paths = uploads() -- previous
    contents = Enum.map(paths, &File.read!/1)
    finish(request, exit_mode)
    Enum.each(paths, &removed/1)
    {result, contents}
  end

  defp upload_events do
    receive do
      {:upload_event, event} -> [event | upload_events()]
      {:plug_conn, :sent} -> [:sent | upload_events()]
    after
      0 -> []
    end
  end

  defp broken_request({test, conn, _, _, _}, pipeline, script) do
    input =
      test.conn(:post, "/jobs")
      |> conn.put_req_header("content-type", "multipart/form-data; boundary=xyz")
      |> conn.register_before_send(fn current ->
        send(self(), {:upload_event, {:sending, current.status, is_struct(current.body_params)}})
        conn.put_resp_header(current, "x-upload", "failed")
      end)

    try do
      pipeline.call(input, script)
      flunk("incomplete upload accepted")
    rescue
      error in [Plug.Parsers.ParseError, Temper.Plug.Parsers.ParseError] ->
        {error.exception, Exception.message(error), test.sent_resp(input), upload_events()}
    end
  end

  test "multipart adapter failures release complete and partial uploads before retry" do
    first =
      "--xyz\r\nContent-Disposition: form-data; name=file; filename=job.bin\r\n\r\n" <>
        @payload <> "\r\n--xyz\r\nContent-Disposition: form-data; "

    second = first <> "name=other; filename=other.bin\r\n\r\n"
    block = :binary.copy(<<0, 255, 128, 1>>, 16_384)

    for {chunks, files, timeout} <- [
          {["--xy"], [], 4321},
          {[first], [@payload], 4321},
          {[second <> "prefix"], [@payload, ""], 1234},
          {[second, block, block, "tail"], [@payload, block <> block], 1234}
        ],
        failure <- [:timeout, :closed, :eof],
        mode <- [:normal, :kill] do
      run = fn profile, pipeline ->
        {result, contents} =
          observe_all_files(mode, fn ->
            broken_request(profile, pipeline, {chunks, failure})
          end)

        assert Enum.sort(contents) == Enum.sort(files)
        {retry, []} = lifecycle(profile, "name=label\r\n\r\nok", 7, 1024, :normal)
        {result, retry}
      end

      expected = run.(@reference, Consumer.ReferenceUpload)
      assert run.(@generated, Consumer.GeneratedUpload) === expected
      {{cause, _, {400, headers, "Something went wrong"}, events}, {201, _, @payload}} = expected
      assert {"x-upload", "failed"} in headers

      if failure == :eof do
        assert %RuntimeError{message: "invalid multipart, body terminated too soon"} = cause
      else
        assert %MatchError{term: {:error, ^failure}} = cause
      end

      reads =
        for {chunk, i} <- Enum.with_index(chunks) do
          {:read, byte_size(chunk), if(i == 0, do: 4321, else: 1234)}
        end

      assert events == reads ++ [{:failed, failure, timeout}, {:sending, 400, true}, :sent]
    end
  end

  defp pause_upload({test, conn, parsers, _, _}, bytes) do
    parent = self()
    previous = uploads()

    request =
      Task.async(fn ->
        input =
          test.conn(:post, "/jobs")
          |> conn.put_req_header("content-type", "multipart/form-data; boundary=xyz")
          |> conn.register_before_send(fn current ->
            send(parent, {:delivered, self(), current.status})
            current
          end)

        header = "--xyz\r\nContent-Disposition: form-data; name=file; filename=job.bin\r\n\r\n"
        chunks = [header | bytes] ++ ["tail"]
        state = {chunks, {:pause, parent, input.adapter}}
        opts = parsers.init(parsers: [:multipart], read_length: 65_536)
        parsed = parsers.call(%{input | adapter: {Consumer.BrokenUpload, state}}, opts)
        file = parsed.params["file"]
        conn.send_resp(parsed, 201, File.read!(file.path))
        result = test.sent_resp(input)
        {file.filename, file.path, result}
      end)

    pid = request.pid
    assert_receive {:waiting, ^pid}, 5000
    [path] = uploads() -- previous
    assert File.read!(path) == IO.iodata_to_binary(bytes)
    {request, path}
  end

  defp cancel_one(profile, first, second, order) do
    one = pause_upload(profile, first)
    two = pause_upload(profile, second)

    {{cancelled, discarded}, {survivor, kept}, bytes} =
      if order == :first, do: {one, two, second}, else: {two, one, first}

    assert finish(cancelled, :kill) == :killed
    removed(discarded)
    assert File.read!(kept) == IO.iodata_to_binary(bytes)
    send(survivor.pid, :resume)
    assert {"job.bin", ^kept, {201, _, body} = response} = Task.await(survivor)
    assert body == IO.iodata_to_binary([bytes, "tail"])
    removed(kept)
    pid = survivor.pid
    assert_received {:delivered, ^pid, 201}
    refute_received {:delivered, _, _}
    response
  end

  test "killing one open multipart writer leaves the other request intact" do
    block = :binary.copy(<<0, 255, 128, 1>>, 16_384)

    for order <- [:first, :second], first <- [[], [block, block]] do
      second = [block, :binary.copy(<<1, 2>>, 32_768)]
      expected = cancel_one(@reference, first, second, order)
      assert cancel_one(@generated, first, second, order) === expected
    end
  end

  test "rejected multipart jobs release earlier files and the next request succeeds" do
    valid = "name=label\r\n\r\nok"

    for {tail, limit, status} <- [
          {"name=label\r\n\r\n" <> <<255>>, 32, 400},
          {"name=other; filename*=utf-8''%FF\r\n\r\n", 32, 400},
          {valid, 6, 413},
          {valid, 5, 413}
        ],
        chunk <- [1, 1024],
        mode <- [:normal, :kill] do
      run = fn profile ->
        {rejected, []} = lifecycle(profile, tail, limit, chunk, mode)
        {retry, []} = lifecycle(profile, valid, 7, chunk, :normal)
        {rejected, retry}
      end

      expected = run.(@reference)
      assert {{^status, _, _}, {201, _, @payload}} = expected
      assert run.(@generated) == expected
    end
  end

  test "an oversized second file retains only chunks that fit until request exit" do
    bytes = :binary.copy(<<0, 255, 128, 1>>, 32_768)
    tail = "name=other; filename=other.bin\r\n\r\n" <> bytes

    for chunk <- [1024, 131_072], mode <- [:normal, :kill] do
      expected = lifecycle(@reference, tail, 70_000, chunk, mode)
      assert {{413, "RequestTooLargeError", _}, [prefix]} = expected

      if chunk == 1024 do
        assert byte_size(prefix) in 1..69_996
        assert binary_part(bytes, 0, byte_size(prefix)) == prefix
      else
        assert prefix == ""
      end

      assert lifecycle(@generated, tail, 70_000, chunk, mode) == expected
    end
  end

  defp field(nil, data), do: "--xyz\r\nContent-Type: text/plain\r\n\r\n#{data}\r\n"

  defp field(name, value) do
    {attrs, data} =
      case value do
        {:file, bytes} -> {"; filename=\"job.bin\"", bytes}
        text -> {"", text}
      end

    "--xyz\r\nContent-Disposition: form-data; name=\"#{name}\"#{attrs}\r\n\r\n#{data}\r\n"
  end

  defp normalize(%{filename: filename, path: path}), do: {filename, File.read!(path)}

  defp normalize(map) when is_map(map),
    do: Map.new(map, fn {key, value} -> {key, normalize(value)} end)

  defp normalize(list) when is_list(list), do: Enum.map(list, &normalize/1)
  defp normalize(text), do: text

  defp convert({test, conn, parsers, _, _}, fields, subtype) do
    wire = Enum.map_join(fields, "", fn {name, data} -> field(name, data) end) <> "--xyz--\r\n"

    parsed =
      test.conn(:post, "/jobs?source=query", wire)
      |> conn.put_req_header("content-type", "multipart/#{subtype}; boundary=xyz")
      |> parsers.call(parsers.init(parsers: [:multipart]))

    {normalize(parsed.body_params), normalize(parsed.params)}
  end

  test "default conversion restores wire order across fields, nested values and uploads" do
    file = {:file, @payload}

    for fields <- [
          [{nil, "ignored"}],
          [{"", "empty"}, {nil, "ignored"}],
          [{"source", "first"}, {"source", "last"}],
          [{"tags[]", "a"}, {nil, "ignored"}, {"tags[]", "b"}],
          [{"job[id]", "1"}, {"job[id]", "2"}, {"job[file]", file}],
          [{"rows[][id]", "1"}, {"rows[][id]", "2"}],
          [{"item", file}, {"item", "text"}],
          [{"item", "text"}, {"item", file}],
          [{"items[]", file}, {"items[]", "middle"}, {"items[]", {:file, "last"}}]
        ],
        subtype <- ["form-data", "mixed"] do
      expected = convert(@reference, fields, subtype)
      assert convert(@generated, fields, subtype) == expected
    end
  end

  test "overwritten multipart files remain request-owned until exit" do
    first = {:file, @payload}
    last = {:file, "replacement"}

    for {fields, visible} <- [
          {[{"job[file]", first}, {"job[file]", last}],
           %{"job" => %{"file" => {"job.bin", "replacement"}}}},
          {[{"job[files][]", first}, {"job[files][]", last}, {"job", "cancelled"}],
           %{"job" => "cancelled"}},
          {[{"job", first}, {"job[file]", last}, {"job[file]", "cancelled"}],
           %{"job" => %{"file" => "cancelled"}}}
        ],
        subtype <- ["form-data", "mixed"],
        mode <- [:normal, :kill],
        profile <- [@reference, @generated] do
      {params, contents} = observe_all_files(mode, fn -> convert(profile, fields, subtype) end)
      assert params == {visible, Map.put(visible, "source", "query")}
      assert Enum.sort(contents) == Enum.sort([@payload, "replacement"])
    end
  end

  defp transfer_replacement({test, conn, parsers, upload, _}, subtype, worker, parent) do
    previous = uploads()
    body =
      field("job[file]", {:file, "temporary"}) <>
        field("job[file]", {:file, @payload}) <> "--xyz--\r\n"

    parsed =
      test.conn(:post, "/jobs", body)
      |> conn.put_req_header("content-type", "multipart/#{subtype}; boundary=xyz")
      |> parsers.call(parsers.init(parsers: [:multipart]))

    %{"job" => %{"file" => visible}} = parsed.params
    assert File.read!(visible.path) == @payload
    [hidden] = (uploads() -- previous) -- [visible.path]
    assert File.read!(hidden) == "temporary"
    assert :ok = upload.give_away(visible, worker)
    assert {:error, :unknown_path} = upload.give_away(visible.path, parent)
    send(parent, {:handed_off, self(), [visible.path], hidden})

    receive do
      :respond -> conn.send_resp(parsed, 202, "queued") |> test.sent_resp()
    end
  end

  test "only the winning nested upload moves to the worker" do
    for subtype <- ["form-data", "mixed"],
        order <- [:request_first, :worker_first],
        request <- [:normal, :kill],
        worker <- [:normal, :kill] do
      check = fn profile ->
        run(order, request, worker, [@payload], &transfer_replacement(profile, subtype, &1, &2))
      end

      {response, result} = expected = check.(@reference)
      if request == :normal, do: assert({202, _, "queued"} = response)
      assert result == if(worker == :normal, do: :processed, else: :killed)
      assert check.(@generated) == expected
    end
  end

  def convert_parts(parts, conn, api, action, marker) do
    values = Enum.map(parts, fn {name, headers, body} -> {name, headers, normalize(body)} end)
    send(self(), {:converted, marker, values})

    case action do
      :accept ->
        updated = conn |> api.assign(:batch, marker) |> api.put_resp_header("x-batch", marker)
        {:ok, %{"source" => "body", "count" => length(parts)}, updated}

      :too_large ->
        {:error, :too_large, conn}

      :invalid ->
        raise ArgumentError, "invalid batch"

      :encoding ->
        raise Plug.Parsers.BadEncodingError, message: "bad batch encoding"

      :storage ->
        raise Plug.UploadError, message: "storage unavailable"

      :throw ->
        throw({:retry, marker})

      :exit ->
        exit({:shutdown, marker})
    end
  end

  defp custom({test, api, parsers, _, exception}, subtype, action) do
    last = if action == :bad_field, do: <<255>>, else: "late"

    wire =
      field("tag", "early") <>
        field(nil, "unnamed") <>
        field("file", {:file, @payload}) <>
        "--xyz\r\nContent-Disposition: form-data; name=skip; filename=\"\"\r\n\r\n\r\n" <>
        field("tag", last) <> "--xyz--\r\n"

    input =
      test.conn(:post, "/jobs?source=query&keep=yes", wire)
      |> api.put_req_header("content-type", "multipart/#{subtype}; boundary=xyz")

    config =
      parsers.init(
        parsers: [:multipart],
        # Four values consume 5 + 7 + 4 + 4 bytes including the unnamed field.
        length: if(action == :exact_fit, do: 20, else: 21),
        multipart_to_params: {__MODULE__, :convert_parts, [api, action, "batch-7"]}
      )

    outcome =
      try do
        parsed = parsers.call(input, config)
        assert parsed.assigns.batch == "batch-7"
        assert parsed.params == %{"keep" => "yes", "source" => "body", "count" => 4}
        sent = api.send_resp(parsed, 201, Integer.to_string(parsed.body_params["count"]))
        {201, headers, "4"} = response = test.sent_resp(sent)
        assert {"x-batch", "batch-7"} in headers
        response
      rescue
        error ->
          {exception.status(error), Module.split(error.__struct__) |> List.last(),
           Exception.message(error), Map.get(error, :exception)}
      catch
        kind, reason -> {kind, reason}
      end

    if action != :accept do
      assert_raise RuntimeError, ~r/no sent response/, fn -> test.sent_resp(input) end
    end

    if action in [:bad_field, :exact_fit] do
      refute_received {:converted, _, _}
      {outcome, :skipped}
    else
      assert_received {:converted, "batch-7", values}
      refute_received {:converted, _, _}

      assert [
               {"tag", _, "late"},
               {"file", _, {"job.bin", @payload}},
               {nil, _, "unnamed"},
               {"tag", _, "early"}
             ] = values

      {outcome, values}
    end
  end

  test "custom conversion runs exactly once only after successful parsing" do
    for action <- [
          :accept,
          :too_large,
          :invalid,
          :encoding,
          :storage,
          :throw,
          :exit,
          :exact_fit,
          :bad_field
        ],
        subtype <- ["form-data", "mixed"],
        mode <- [:normal, :kill] do
      run = fn profile -> observe_files(mode, fn -> custom(profile, subtype, action) end) end
      {{result, _}, []} = expected = run.(@reference)

      case action do
        :accept ->
          assert {201, _, "4"} = result

        :bad_field ->
          assert {400, "BadEncodingError", _, nil} = result

        rejection when rejection in [:too_large, :exact_fit] ->
          assert {413, "RequestTooLargeError", _, nil} = result

        :invalid ->
          assert {400, "ParseError", _, %ArgumentError{message: "invalid batch"}} = result

        :encoding ->
          assert {400, "BadEncodingError", "bad batch encoding", nil} = result

        :storage ->
          assert {500, "UploadError", "storage unavailable", nil} = result

        :throw ->
          assert {:throw, {:retry, "batch-7"}} = result

        :exit ->
          assert {:exit, {:shutdown, "batch-7"}} = result
      end

      assert run.(@generated) == expected
    end
  end
end
