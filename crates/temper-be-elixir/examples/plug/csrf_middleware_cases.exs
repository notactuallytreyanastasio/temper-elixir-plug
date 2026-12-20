defmodule Consumer.CSRFMiddlewareTest do
  use ExUnit.Case, async: true
  alias Temper.Plug.{Conn, CSRFProtection, Test}

  @fixture String.duplicate("test-fixture", 8)
  @target "https://one.example/submit"

  defp request(method, session) do
    Test.conn(method, @target)
    |> Map.replace!(:secret_key_base, @fixture)
    |> Test.init_test_session(session)
  end

  test "generated before-send commits a host token's state for another request" do
    opts = CSRFProtection.init(session_key: "custom")

    {session, token} =
      Task.async(fn ->
        conn = request(:get, %{}) |> CSRFProtection.call(opts)
        token = CSRFProtection.get_csrf_token_for(@target)
        sent = Conn.send_resp(conn, 200, token)
        assert {200, _, ^token} = Test.sent_resp(sent)
        assert Process.get(:plug_unmasked_csrf_token) == nil
        {Conn.get_session(sent), token}
      end)
      |> Task.await()

    assert %{"custom" => <<_::192>>} = session

    sent =
      request(:post, session)
      |> Conn.put_req_header("x-csrf-token", token)
      |> CSRFProtection.call(opts)
      |> Conn.send_resp(200, "accepted")

    assert {200, _, "accepted"} = Test.sent_resp(sent)
    assert Conn.get_session(sent) == session
    assert Process.get(:plug_unmasked_csrf_token) == nil
  end

  test "both failure modes use generated exceptions or session helpers" do
    conn = request(:post, %{"field" => "value"})

    assert_raise CSRFProtection.InvalidCSRFTokenError, fn ->
      CSRFProtection.call(conn, CSRFProtection.init([]))
    end

    cleared = CSRFProtection.call(conn, CSRFProtection.init(with: :clear_session))
    assert Conn.get_session(cleared) == %{}
    assert cleared.private.plug_session_info == :ignore
    assert Conn.get_session(conn) == %{"field" => "value"}
  end

  test "origin checks run before sending a JavaScript response" do
    conn = request(:get, %{}) |> CSRFProtection.call(CSRFProtection.init([]))

    assert_raise CSRFProtection.InvalidCrossOriginRequestError, fn ->
      conn |> Conn.put_resp_content_type("application/javascript") |> Conn.send_resp(200, "")
    end
  end
end
