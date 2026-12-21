# Exercise generated std/net calls against a real Plug pipeline.
for app <- [:plug, :cowboy, :cowboy_telemetry] do
  {:ok, _} = Application.ensure_all_started(app)
end

unless Application.spec(:plug_cowboy), do: {:ok, _} = Plug.Cowboy.start(:normal, [])

defmodule NetEndpoint do
  use Plug.Builder
  plug(Plug.Parsers, parsers: [:urlencoded])
  plug(:record)
  plug(:respond)

  defp record(conn, _) do
    entry =
      {conn.method, conn.request_path, conn.query_string, get_req_header(conn, "content-type"),
       conn.body_params}

    Agent.update(__MODULE__, &[entry | &1])
    conn
  end

  defp respond(%{path_info: ["redirect", code]} = conn, _) do
    conn
    |> put_resp_header("location", "../result?via=" <> code)
    |> send_resp(String.to_integer(code), "redirect")
  end

  defp respond(%{path_info: ["empty", code]} = conn, _) do
    send_resp(conn, String.to_integer(code), "")
  end

  defp respond(%{request_path: "/chunked"} = conn, _) do
    conn = conn |> put_resp_content_type("text/plain") |> send_chunked(200)
    {:ok, conn} = chunk(conn, <<"Jos", 0xC3>>)
    {:ok, conn} = chunk(conn, <<0xA9>>)
    conn
  end

  defp respond(%{request_path: "/result"} = conn, _), do: send_resp(conn, 200, "none")
  defp respond(%{request_path: "/missing"} = conn, _), do: send_resp(conn, 302, "missing")
  defp respond(%{request_path: "/binary"} = conn, _), do: send_resp(conn, 200, <<255>>)

  defp respond(%{request_path: "/loop"} = conn, _) do
    conn |> put_resp_header("location", "/loop") |> send_resp(302, "")
  end

  defp respond(%{method: "GET"} = conn, _), do: send_resp(conn, 404, "missing")

  defp respond(%{method: "POST", body_params: %{"name" => name}} = conn, _) do
    conn |> put_resp_content_type("text/plain") |> send_resp(201, name)
  end
end

ExUnit.start()

defmodule NetClientTest do
  use ExUnit.Case
  alias Temper.Client
  alias Temper.Client.Exchange

  setup do
    start_supervised!({Agent, fn -> [] end}, id: :requests)
    |> then(&Process.register(&1, NetEndpoint))

    {:ok, _} = Plug.Cowboy.http(NetEndpoint, [], ip: {127, 0, 0, 1}, port: 0, ref: NetEndpoint)
    on_exit(fn -> Plug.Cowboy.shutdown(NetEndpoint) end)
    %{base: "http://127.0.0.1:#{:ranch.get_port(NetEndpoint)}"}
  end

  defp requests do
    Agent.get_and_update(NetEndpoint, &{Enum.reverse(&1), []})
  end

  defp poll(url) do
    {promise, state} = Client.exchange(%{}, url)
    {result, _} = Client.temper_poll(state, promise)
    result
  end

  defp get(path, query \\ ""), do: {"GET", path, query, [], %{}}

  defp post(path),
    do: {"POST", path, "", ["application/x-www-form-urlencoded"], %{"name" => "José"}}

  test "requests snapshot aliases and preserve nil and repeated body reads", %{base: base} do
    send(self(), :unrelated)
    {form, state} = Client.exchange(%{}, base <> "/form")
    {binary, state} = Client.exchange(state, base <> "/binary")

    assert {{:ok,
             %Exchange{
               get_status: 404,
               get_body: "missing",
               post_status: 201,
               post_type: "text/plain; charset=utf-8",
               post_body: "José",
               repeated_body: "José"
             }},
            state} =
             Client.temper_poll(state, form)

    assert {{:ok,
             %Exchange{
               get_status: 200,
               get_body: nil,
               post_status: 200,
               post_type: nil,
               post_body: nil,
               repeated_body: nil
             }}, ^state} = Client.temper_poll(state, binary)

    assert requests() == [get("/form"), post("/form"), get("/binary"), post("/binary")]
    assert_received :unrelated
  end

  defp check_chunks(base) do
    assert {:ok, %Exchange{get_body: "José", post_body: "José", repeated_body: "José"}} =
             poll(base <> "/chunked")

    assert requests() == [get("/chunked"), post("/chunked")]
  end

  test("UTF-8 can span HTTP chunks", %{base: base}, do: check_chunks(base))

  test "204 and 304 return empty text without a redirect", %{base: base} do
    for status <- [204, 304] do
      path = "/empty/#{status}"

      assert {:ok,
              %Exchange{
                get_status: ^status,
                post_status: ^status,
                get_body: "",
                post_body: "",
                repeated_body: ""
              }} = poll(base <> path)

      assert requests() == [get(path), post(path)]
    end
  end

  test "301, 302 and 303 follow with GET without forwarding the form", %{base: base} do
    for code <- ["301", "302", "303"] do
      path = "/redirect/" <> code
      follow = get("/result", "via=" <> code)

      assert {:ok,
              %Exchange{
                get_status: 200,
                get_body: "none",
                post_status: 200,
                post_body: "none",
                repeated_body: "none"
              }} = poll(base <> path)

      assert requests() == [get(path), follow, post(path), follow]
    end
  end

  test "307 and 308 follow GET and never replay POST", %{base: base} do
    for code <- ["307", "308"] do
      path = "/redirect/" <> code
      assert :broken = poll(base <> path)
      assert requests() == [get(path), get("/result", "via=" <> code), post(path)]
    end
  end

  test "missing locations and excess redirects break the promise", %{base: base} do
    assert :broken = poll(base <> "/missing")
    assert requests() == [get("/missing"), post("/missing")]
    assert :broken = poll(base <> "/loop")

    assert requests() ==
             List.duplicate(get("/loop"), 11) ++
               [post("/loop")] ++ List.duplicate(get("/loop"), 10)
  end

  test "invalid URLs and closed connections fail", %{base: base} do
    assert :broken = poll("not a URL")
    assert :ok = Plug.Cowboy.shutdown(NetEndpoint)
    assert :broken = poll(base)
    assert requests() == []
  end

  @tag :tmp_dir
  @tag capture_log: true
  test "HTTPS checks the issuer and the requested hostname", %{tmp_dir: dir} do
    names = {:Extension, {2, 5, 29, 17}, false, [dNSName: ~c"localhost"]}

    certs =
      :public_key.pkix_test_data(%{
        root: [key: {:rsa, 2048, 65537}, digest: :sha256],
        intermediates: [],
        peer: [key: {:rsa, 2048, 65537}, digest: :sha256, extensions: [names]]
      })

    ref = make_ref()
    opts = [ref: ref, ip: {127, 0, 0, 1}, port: 0] ++ Keyword.take(certs, [:cert, :key])
    {:ok, _} = Plug.Cowboy.https(NetEndpoint, [], opts)

    on_exit(fn ->
      Plug.Cowboy.shutdown(ref)
      :public_key.cacerts_clear()
    end)

    port = :ranch.get_port(ref)
    url = "https://localhost:#{port}/form"
    assert :broken = poll(url)
    assert requests() == []

    # Only this isolated test VM trusts the temporary CA.
    pem =
      :public_key.pem_encode(for der <- certs[:cacerts], do: {:Certificate, der, :not_encrypted})

    file = Path.join(dir, "root.pem")
    File.write!(file, pem)
    :public_key.cacerts_clear()
    :ok = :public_key.cacerts_load(String.to_charlist(file))
    assert :broken = poll("https://127.0.0.1:#{port}/form")
    assert requests() == []
    assert {:ok, %Exchange{get_status: 404, post_status: 201, post_body: "José"}} = poll(url)
    assert requests() == [get("/form"), post("/form")]
    check_chunks("https://localhost:#{port}")
  end
end
Code.require_file("net_orders.exs", __DIR__)
