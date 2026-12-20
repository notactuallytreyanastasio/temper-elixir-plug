# Run once per profile in a fresh VM. The two builds use the same module names.
[_profile, lib] = System.argv()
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
    parsers: [:urlencoded, :json],
    json_decoder: JSON,
    read_timeout: 4321,
    body_reader: {ParserReader, :read, []}
  )
end

ExUnit.start()

defmodule ParserErrorsTest do
  use ExUnit.Case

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

  test "JSON decoder errors retain their wrapper and original exception" do
    input = request("/invalid", "json")
    error = assert_raise Plug.Parsers.ParseError, fn -> ParserPipeline.call(input, []) end
    assert is_exception(error.exception)
    assert {400, _, _} = Temper.Plug.Test.sent_resp(input)
  end
end
