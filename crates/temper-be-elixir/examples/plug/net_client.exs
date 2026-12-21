# Exercise generated std/net calls against a real Plug pipeline.
for app <- [:plug, :cowboy, :cowboy_telemetry] do
  {:ok, _} = Application.ensure_all_started(app)
end

unless Application.spec(:plug_cowboy), do: {:ok, _} = Plug.Cowboy.start(:normal, [])

defmodule NetEndpoint do
  use Plug.Builder
  plug Plug.Parsers, parsers: [:urlencoded]
  plug :respond

  defp respond(%{request_path: "/binary"} = conn, _) do
    send_resp(conn, 200, <<255>>)
  end

  defp respond(%{method: "GET"} = conn, _) do
    send_resp(conn, 404, "missing")
  end

  defp respond(%{method: "POST", body_params: %{"name" => name}} = conn, _) do
    conn |> put_resp_content_type("text/plain") |> send_resp(201, name)
  end
end

alias Temper.Client
{:ok, _} = Plug.Cowboy.http(NetEndpoint, [], ip: {127, 0, 0, 1}, port: 0, ref: NetEndpoint)
base = "http://127.0.0.1:#{:ranch.get_port(NetEndpoint)}"

try do
  send(self(), :unrelated)
  {form, state} = Client.exchange(%{}, base <> "/form")
  {binary, state} = Client.exchange(state, base <> "/binary")
  {bad, state} = Client.exchange(state, "not a URL")
  {{:ok, "404 missing / 201 text/plain; charset=utf-8 José José"}, state} =
    Client.temper_poll(state, form)
  {{:ok, "200 none / 200 none none none"}, ^state} = Client.temper_poll(state, binary)
  {:broken, ^state} = Client.temper_poll(state, bad)
  receive do
    :unrelated -> :ok
  after
    0 -> raise "lost unrelated caller message"
  end
after
  Plug.Cowboy.shutdown(NetEndpoint)
end

{closed, state} = Client.exchange(%{}, base)
{:broken, _} = Client.temper_poll(state, closed)
IO.puts("Generated std/net client passed Plug request and response checks")
