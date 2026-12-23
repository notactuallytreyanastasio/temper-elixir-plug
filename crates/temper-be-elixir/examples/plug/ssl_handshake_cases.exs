defmodule Consumer.SSLHandshakeTest do
  use ExUnit.Case, async: false

  @loopback {127, 0, 0, 1}
  @timeout 5_000
  @payload <<0, 255, "order">>

  setup_all do
    {:ok, _} = Application.ensure_all_started(:ssl)
    names = {:Extension, {2, 5, 29, 17}, false, [dNSName: ~c"localhost"]}
    key = [key: {:rsa, 2048, 65537}, digest: :sha256]

    certs =
      :public_key.pkix_test_data(%{
        root: key,
        intermediates: [],
        peer: key ++ [extensions: [names]]
      })

    client = [
      verify: :verify_peer,
      cacerts: certs[:cacerts],
      server_name_indication: ~c"localhost"
    ]

    %{credentials: Keyword.take(certs, [:cert, :key]), client: client}
  end

  test "managed TLS profiles negotiate the same TLS 1.2 cipher and exchange binary data",
       %{credentials: credentials, client: client} do
    for profile <- [:strong, :compatible] do
      opts = [cipher_suite: profile] ++ credentials
      expected = listen(Plug.SSL, opts, client, :"tlsv1.2")
      assert listen(Temper.Plug.SSL, opts, client, :"tlsv1.2") === expected
    end
  end

  @tag capture_log: true
  test "a TLS 1.3 listener rejects TLS 1.2 and serves the next connection",
       %{credentials: credentials, client: client} do
    opts = [
      certs_keys: [Map.new(credentials)],
      versions: [:"tlsv1.3"],
      secure_renegotiate: true,
      reuse_sessions: true
    ]

    expected = listen(Plug.SSL, opts, client, :"tlsv1.3")
    assert listen(Temper.Plug.SSL, opts, client, :"tlsv1.3") === expected
  end

  defp listen(module, opts, client, version) do
    {:ok, configured} = module.configure(opts)
    {:ok, listener} = :ssl.listen(0, [:binary, active: false, ip: @loopback] ++ configured)

    try do
      {:ok, {@loopback, port}} = :ssl.sockname(listener)

      if version == :"tlsv1.3" do
        rejected = Task.async(fn -> accept(listener) end)
        assert {:error, {:tls_alert, {:protocol_version, _}}} = connect(port, client, :"tlsv1.2")
        assert {:error, {:tls_alert, {:protocol_version, _}}} = Task.await(rejected, @timeout)
      end

      server = Task.async(fn -> serve(listener) end)
      negotiated = exchange(port, client, version)
      assert Task.await(server, @timeout) === negotiated
      negotiated
    after
      :ssl.close(listener)
    end
  end

  defp accept(listener) do
    {:ok, socket} = :ssl.transport_accept(listener, @timeout)
    :ssl.handshake(socket, @timeout)
  end

  defp serve(listener) do
    {:ok, socket} = accept(listener)

    try do
      info = negotiated(socket)
      {:ok, @payload} = :ssl.recv(socket, byte_size(@payload), @timeout)
      :ok = :ssl.send(socket, @payload)
      info
    after
      :ssl.close(socket)
    end
  end

  defp connect(port, client, version) do
    opts = [:binary, active: false, versions: [version]] ++ client
    :ssl.connect(@loopback, port, opts, @timeout)
  end

  defp exchange(port, client, version) do
    {:ok, socket} = connect(port, client, version)

    try do
      info = negotiated(socket)
      assert info.protocol == version
      :ok = :ssl.send(socket, @payload)
      assert {:ok, @payload} = :ssl.recv(socket, byte_size(@payload), @timeout)
      info
    after
      :ssl.close(socket)
    end
  end

  defp negotiated(socket) do
    {:ok, info} = :ssl.connection_information(socket, [:protocol, :selected_cipher_suite])
    assert is_map(info[:selected_cipher_suite])
    Map.new(info)
  end
end
