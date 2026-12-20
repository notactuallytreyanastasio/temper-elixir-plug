defmodule NativeRoutes do
  use Temper.Plug.Router
  plug(:match)
  plug(:dispatch)

  get "/items/:id" do
    conn = conn |> fetch_query_params() |> fetch_cookies()

    conn
    |> assign(:item, id)
    |> register_before_send(fn ready -> put_resp_header(ready, "x-item", ready.assigns.item) end)
    |> send_resp(:ok, [id, "/", conn.params["page"], "/", conn.cookies["user"]])
  end
end

defmodule NativeConnectionTest do
  use ExUnit.Case
  alias Temper.Plug.{Conn, Test}

  defp fields(conn) do
    Map.new(Map.from_struct(conn), fn
      {key, %Conn.Unfetched{aspect: aspect}} -> {key, %Plug.Conn.Unfetched{aspect: aspect}}
      field -> field
    end)
  end

  test "both constructors preserve all 27 defaults and the five lazy fields" do
    assert map_size(Map.from_struct(%Conn{})) == 27
    assert fields(%Conn{}) == Map.from_struct(%Plug.Conn{})

    for field <- [:body_params, :cookies, :params, :query_params, :req_cookies] do
      assert %Conn.Unfetched{} = Map.fetch!(%Conn{}, field)
    end

    opts = [method: "POST", port: 8443]
    assert fields(struct!(Conn, opts)) == Map.from_struct(struct!(Plug.Conn, opts))
    assert Conn.__info__(:functions) == Plug.Conn.__info__(:functions)
  end

  test "inspection always hides the secret and hides adapter data at finite limits" do
    opts = [secret_key_base: "sensitive-key", adapter: {Plug.MissingAdapter, "private-data"}]

    for limit <- [50, :infinity] do
      rendered = inspect(struct!(Conn, opts), limit: limit)
      refute rendered =~ "sensitive-key"
      assert rendered =~ "private-data" == (limit == :infinity)

      assert String.replace(rendered, "Temper.Plug.", "Plug.") ==
               inspect(struct!(Plug.Conn, opts), limit: limit)
    end
  end

  test "server adapter initializes a native request" do
    args = [
      {Plug.MissingAdapter, nil},
      "GET",
      URI.parse("https://example.org/x/y?q=1"),
      {127, 0, 0, 1},
      [{"accept", "text/plain"}]
    ]

    assert %Conn{} = conn = apply(Conn.Adapter, :conn, args)
    assert fields(conn) == Map.from_struct(apply(Plug.Conn.Adapter, :conn, args))
  end

  test "an explicit struct conversion preserves a live upstream adapter" do
    host = Plug.Test.conn(:get, "/items/17?page=2") |> Plug.Test.put_req_cookie("user", "lee")
    native = struct!(Conn, Map.from_struct(host))
    sent = NativeRoutes.call(native, [])
    restored = struct!(Plug.Conn, fields(sent))
    assert restored.adapter == sent.adapter
    assert restored.owner == host.owner
    assert {200, headers, "17/2/lee"} = Plug.Test.sent_resp(restored)
    assert {"x-item", "17"} in headers
  end

  test "native exceptions prefer generated protocols and retain host extensions" do
    alias Temper.Plug.Exception, as: Generated
    assert Protocol.consolidated?(Generated)
    assert Protocol.consolidated?(Plug.Exception)
    legacy = %Consumer.LegacyError{}
    custom = %Consumer.CustomError{}
    assert Generated.status(legacy) == 409
    assert Generated.actions(legacy) == Plug.Exception.actions(legacy)
    assert Plug.Exception.status(custom) == 409
    assert Generated.status(custom) == 422
    assert Generated.actions(custom) == []
  end

  test "query errors preserve the default, length override and caller's exception" do
    error = assert_raise Conn.InvalidQueryError, fn -> Conn.Query.decode("x=%FF") end
    assert Temper.Plug.Exception.status(error) == 400
    assert_raise ArgumentError, fn -> Conn.Query.decode("x=%FF", [], ArgumentError) end

    conn = Test.conn(:get, "/?x=1")
    too_long =
      assert_raise Conn.InvalidQueryError, fn -> Conn.fetch_query_params(conn, length: 2) end
    assert Temper.Plug.Exception.status(too_long) == 414
  end

  test "router, lazy fetches, callbacks and test transport share the native struct" do
    initial = Test.conn(:get, "/items/42?page=3") |> Test.put_req_cookie("user", "sam")
    assert %Conn{state: :unset} = initial
    assert %Conn{state: :sent, assigns: %{item: "42"}} = sent = NativeRoutes.call(initial, [])
    assert {200, headers, "42/3/sam"} = Test.sent_resp(sent)
    assert {"x-item", "42"} in headers
    assert_raise Conn.AlreadySentError, fn -> Conn.send_resp(sent) end
  end
end
