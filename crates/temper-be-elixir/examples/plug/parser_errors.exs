# Run once per profile in a fresh VM. The builds use the same module names.
[_profile, lib] = System.argv()
{:ok, _} = Application.ensure_all_started(:telemetry)
Application.put_env(:plug, :validate_header_keys_during_test, true)
Code.require_file("main.ex", lib)
Code.require_file("bindings.ex", lib)

defmodule ParserReader do
  def read(conn, opts) do
    send(self(), {:read, conn.request_path, opts[:read_timeout]})

    case conn.request_path do
      "/timeout" -> {:error, :timeout}
      "/closed" -> {:error, :closed}
      "/large" -> {:more, "prefix", conn}
      "/invalid" -> {:ok, "{", conn}
      "/ok" -> {:ok, conn.private.body, conn}
    end
  end
end

defmodule ParserPipeline do
  use Temper.Plug.Builder
  use Temper.Plug.ErrorHandler

  plug(Temper.Plug.Parsers,
    parsers: [:urlencoded, :json, :multipart],
    json_decoder: JSON,
    read_timeout: 4321,
    body_reader: {ParserReader, :read, []}
  )
end

defmodule UnfetchedRouter do
  use Temper.Plug.Router
  plug(:match)
  plug(:dispatch)
  get("/items/:id", do: conn)
end

ExUnit.start()

defmodule ParserErrorsTest do
  use ExUnit.Case

  # Exercise both marker identities even when the outer struct is native.
  defp with_host_markers(method, path) do
    conn = Plug.Test.conn(method, path)

    if function_exported?(Temper.Plug.Conn, :__struct__, 0) do
      struct!(Temper.Plug.Conn, Map.from_struct(conn))
    else
      conn
    end
  end

  @marker if hd(System.argv()) == "native",
            do: Temper.Plug.Conn.Unfetched,
            else: Plug.Conn.Unfetched

  test "the selected marker survives until the matching fetch" do
    input = Temper.Plug.Test.conn(:get, "/?q=one")

    for {field, aspect} <- [
          params: :params,
          query_params: :query_params,
          body_params: :body_params,
          cookies: :cookies,
          req_cookies: :cookies
        ] do
      assert Map.fetch!(input, field) === struct!(@marker, aspect: aspect)
    end

    assert_raise ArgumentError, ~r/fetch_query_params/, fn -> input.query_params["q"] end

    for source <- [input, with_host_markers(:get, "/?q=one")] do
      fetched = Temper.Plug.Conn.fetch_query_params(source)
      assert fetched.query_params === %{"q" => "one"}
      assert fetched.params === fetched.query_params
      assert fetched.body_params === source.body_params
      assert Temper.Plug.Conn.fetch_query_params(fetched) === fetched
    end
  end

  test "request and response cookies can be set before fetching either marker" do
    for client <- [&with_host_markers/2, &Temper.Plug.Test.conn/2] do
      input =
        client.(:get, "/")
        |> Temper.Plug.Test.put_req_cookie("token", "old")
        |> Temper.Plug.Conn.put_resp_cookie("token", "new")

      assert_raise ArgumentError, ~r/cookies not fetched/, fn ->
        Temper.Plug.Conn.get_cookies(input)
      end

      fetched = Temper.Plug.Conn.fetch_cookies(input)
      assert fetched.req_cookies === %{"token" => "old"}
      assert Temper.Plug.Conn.get_cookies(fetched) === %{"token" => "new"}
      assert_raise ArgumentError, fn -> Temper.Plug.Test.delete_req_cookie(fetched, "token") end
    end
  end

  test "routing replaces an unfetched marker without leaking the aspect field" do
    for client <- [&with_host_markers/2, &Temper.Plug.Test.conn/2] do
      output = UnfetchedRouter.call(client.(:get, "/items/123"), [])
      assert output.params === %{"id" => "123"}
      assert output.path_params === output.params
    end
  end

  @errors (case hd(System.argv()) do
             "host" ->
               [
                 {"/timeout", Plug.TimeoutError, 408},
                 {"/closed", Plug.BadRequestError, 400},
                 {"/large", Plug.Parsers.RequestTooLargeError, 413}
               ]

             "native" ->
               [
                 {"/timeout", Temper.Plug.TimeoutError, 408},
                 {"/closed", Temper.Plug.BadRequestError, 400},
                 {"/large", Temper.Plug.Parsers.RequestTooLargeError, 413}
               ]
           end)

  defp request(path, type) do
    Temper.Plug.Test.conn(:post, path)
    |> Temper.Plug.Conn.put_req_header("content-type", "application/" <> type)
  end

  for type <- ["json", "x-www-form-urlencoded"] do
    test "#{type} propagates the configured failure exactly once" do
      for {path, exception, status} <- @errors do
        input = request(path, unquote(type))
        error = assert_raise exception, fn -> ParserPipeline.call(input, []) end
        assert error.plug_status == status
        assert_received {:read, ^path, 4321}
        refute_received {:read, _, _}
        assert {^status, _, "Something went wrong"} = Temper.Plug.Test.sent_resp(input)
        assert_received {:plug_conn, :sent}
        refute_received {:plug_conn, :sent}
      end
    end

    test "#{type} still parses successful reads" do
      body = if unquote(type) == "json", do: ~s({"id":"42"}), else: "id=42"
      input = request("/ok", unquote(type)) |> Temper.Plug.Conn.put_private(:body, body)
      assert ParserPipeline.call(input, []).body_params == %{"id" => "42"}
      assert_received {:read, "/ok", 4321}
      refute_received {:read, _, _}
    end
  end

  @encoding if hd(System.argv()) == "native",
              do: Temper.Plug.Parsers.BadEncodingError,
              else: Plug.Parsers.BadEncodingError
  @upload if hd(System.argv()) == "native", do: Temper.Plug.UploadError, else: Plug.UploadError

  @upload_value if hd(System.argv()) == "native", do: Temper.Plug.Upload, else: Plug.Upload

  defp multipart(disposition, bytes, extra \\ "") do
    body =
      "--testboundary\r\nContent-Disposition: form-data; " <>
        disposition <>
        extra <>
        "\r\n\r\n" <> bytes <> "\r\n--testboundary--\r\n"

    Temper.Plug.Test.conn(:post, "/", body)
    |> Temper.Plug.Conn.put_req_header(
      "content-type",
      "multipart/form-data; boundary=testboundary"
    )
  end

  test "multipart files follow their new owner across request exit" do
    start_supervised!(Temper.Plug.Upload)
    parent = self()
    bytes = <<0, 255, 1>>

    for type <- [nil, "application/octet-stream"] do
      request =
        Task.async(fn ->
          header = if type, do: "\r\nContent-Type: " <> type, else: ""
          input = multipart("name=file; filename=image.bin", bytes, header)
          upload = ParserPipeline.call(input, []).params["file"]
          :ok = Temper.Plug.Upload.give_away(upload, parent)
          upload
        end)

      upload = Task.await(request)
      assert is_struct(upload, @upload_value)
      assert upload.filename == "image.bin"
      assert upload.content_type == type
      assert File.read!(upload.path) == bytes
      assert {:error, :unknown_path} = Temper.Plug.Upload.give_away(upload, parent, request.pid)

      recipient =
        Task.async(fn ->
          receive do
            :done -> :ok
          end
        end)

      assert :ok = Temper.Plug.Upload.give_away(upload, recipient.pid)
      send(recipient.pid, :done)
      Task.await(recipient)

      assert Enum.any?(1..100, fn _ ->
               Process.sleep(10)
               not File.exists?(upload.path)
             end)
    end
  end

  test "invalid form fields, multipart bodies and filenames preserve the selected encoding error" do
    for input <- [
          request("/ok", "x-www-form-urlencoded") |> Temper.Plug.Conn.put_private(:body, "a=%FF"),
          multipart("name=a", <<255>>),
          multipart("name=a; filename*=utf-8''%FF", "body")
        ] do
      error = assert_raise @encoding, fn -> ParserPipeline.call(input, []) end
      assert is_binary(error.message)
      assert_received {:plug_conn, :sent}
      refute_received {:plug_conn, :sent}
      assert {400, _, _} = Temper.Plug.Test.sent_resp(input)
    end
  end

  test "upload allocation failure crosses the multipart rescue without a parse wrapper" do
    pid = start_supervised!(Temper.Plug.Upload)
    :sys.replace_state(pid, &%{&1 | roots: []})
    input = multipart("name=file; filename=sample.txt", "body")
    error = assert_raise @upload, fn -> ParserPipeline.call(input, []) end
    assert error.message =~ "could not create a tmp directory"
    assert {500, _, _} = Temper.Plug.Test.sent_resp(input)
  end

  def fail_conversion(_parts, _conn, error), do: raise(error)

  test "multipart callbacks can still raise the original host exceptions" do
    for error <- [
          Plug.UploadError.exception("upload"),
          Plug.Parsers.BadEncodingError.exception("encoding")
        ] do
      opts =
        Temper.Plug.Parsers.init(
          parsers: [:multipart],
          multipart_to_params: {__MODULE__, :fail_conversion, [error]}
        )

      input = multipart("name=a", "ok")

      assert assert_raise(error.__struct__, fn -> Temper.Plug.Parsers.call(input, opts) end) ===
               error
    end
  end

  @parse if hd(System.argv()) == "native",
           do: Temper.Plug.Parsers.ParseError,
           else: Plug.Parsers.ParseError
  @unsupported if hd(System.argv()) == "native",
                 do: Temper.Plug.Parsers.UnsupportedMediaTypeError,
                 else: Plug.Parsers.UnsupportedMediaTypeError

  test "unsupported media sends 415 without reading the body" do
    input = request("/ok", "unknown; charset=utf-8")
    error = assert_raise @unsupported, fn -> ParserPipeline.call(input, []) end
    assert error.media_type == "application/unknown"
    assert Exception.message(error) == "unsupported media type application/unknown"
    refute_received {:read, _, _}
    assert {415, _, _} = Temper.Plug.Test.sent_resp(input)
  end

  test "multipart wraps a converter error without discarding its stack or cause" do
    cause = ArgumentError.exception("invalid field")

    opts =
      Temper.Plug.Parsers.init(
        parsers: [:multipart],
        multipart_to_params: {__MODULE__, :fail_conversion, [cause]}
      )

    input = multipart("name=a", "body")

    try do
      Temper.Plug.Parsers.call(input, opts)
      flunk("conversion should fail")
    rescue
      error in [@parse] ->
        assert [{__MODULE__, :fail_conversion, 3, _} | _] = __STACKTRACE__
        assert error.exception === cause

        assert Exception.message(error) ==
                 Exception.message(Plug.Parsers.ParseError.exception(exception: cause))
    end
  end

  test "JSON decoder errors retain their wrapper and original exception" do
    input = request("/invalid", "json")
    error = assert_raise @parse, fn -> ParserPipeline.call(input, []) end
    assert is_exception(error.exception)

    assert Exception.message(error) ==
             Exception.message(Plug.Parsers.ParseError.exception(exception: error.exception))

    assert {400, _, _} = Temper.Plug.Test.sent_resp(input)
  end
end
