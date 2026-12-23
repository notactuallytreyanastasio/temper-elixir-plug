defmodule Consumer.SSLHandshakeTest do
  use ExUnit.Case, async: false

  @loopback {127, 0, 0, 1}
  @timeout 5_000
  @payload <<0, 255, "order">>

  setup_all do
    {:ok, _} = Application.ensure_all_started(:ssl)
    identity(~c"localhost")
  end

  defp identity(host) do
    names = {:Extension, {2, 5, 29, 17}, false, [dNSName: host]}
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
      server_name_indication: host
    ]

    %{credentials: Keyword.take(certs, [:cert, :key]), client: client}
  end

  test "managed TLS profiles negotiate the same TLS 1.2 cipher and exchange binary data",
       %{credentials: credentials} = local do
    for profile <- [:strong, :compatible] do
      opts = [cipher_suite: profile] ++ credentials
      run = fn listener, port -> round_trip(listener, port, local, :"tlsv1.2") end
      assert listen(Temper.Plug.SSL, opts, run) === listen(Plug.SSL, opts, run)
    end
  end

  @tag capture_log: true
  test "a TLS 1.3 listener rejects TLS 1.2 and serves the next connection",
       %{credentials: credentials} = local do
    opts = [
      certs_keys: [Map.new(credentials)],
      versions: [:"tlsv1.3"],
      secure_renegotiate: true,
      reuse_sessions: true
    ]

    run = fn listener, port ->
      rejected = Task.async(fn -> accept(listener) end)

      assert {:error, {:tls_alert, {:protocol_version, _}}} =
               connect(port, local.client, :"tlsv1.2")

      assert {:error, {:tls_alert, {:protocol_version, _}}} = Task.await(rejected, @timeout)
      round_trip(listener, port, local, :"tlsv1.3")
    end

    assert listen(Temper.Plug.SSL, opts, run) === listen(Plug.SSL, opts, run)
  end

  @tag :tmp_dir
  test "file traversal stops on the first error across keys and credential pairs", %{tmp_dir: dir} do
    key = Path.join(dir, "missing.key")
    cert = Path.join(dir, "missing.pem")
    invalid = %{keyfile: key, certfile: cert}
    entries = [%{}, invalid, :never_read]

    lazy =
      Stream.map(entries, fn
        :never_read -> flunk("requested a credential after an earlier error")
        entry -> entry
      end)

    for {options, first} <- [
          {[certfile: cert, keyfile: key], key},
          {[certs_keys: entries], key},
          {[certs_keys: lazy], key},
          {[certs_keys: entries, certfile: cert], cert}
        ] do
      assert {:error, message} = Plug.SSL.configure(options)
      assert message =~ first
      assert {:error, ^message} = Temper.Plug.SSL.configure(options)
    end
  end

  @tag :tmp_dir
  test "PEM paths supply direct and nested credentials", %{tmp_dir: dir} = local do
    files = write_identity(dir, local.credentials)

    for options <- [files, [certs_keys: [Map.new(files)]]] do
      run = fn listener, port -> round_trip(listener, port, local, :"tlsv1.2") end
      assert listen(Temper.Plug.SSL, options, run) === listen(Plug.SSL, options, run)
    end

    File.rm!(files[:certfile])

    for options <- [files, [certs_keys: [Map.new(files)]]] do
      assert {:error, message} = Plug.SSL.configure(options)
      assert message =~ files[:certfile]
      assert {:error, ^message} = Temper.Plug.SSL.configure(options)
    end
  end

  @tag :tmp_dir
  @tag capture_log: true
  test "SNI selects a separate certificate and leaves the default identity intact",
       %{tmp_dir: dir} = local do
    tenant = identity(~c"orders.example.test")
    hosts = [{tenant.client[:server_name_indication], tenant.credentials}]
    options = [sni_hosts: hosts] ++ write_identity(dir, local.credentials)

    run = fn listener, port ->
      before = round_trip(listener, port, local, :"tlsv1.3")
      selected = round_trip(listener, port, tenant, :"tlsv1.3")

      wrong_ca = Keyword.put(tenant.client, :cacerts, local.client[:cacerts])
      rejected = Task.async(fn -> accept(listener) end)
      assert {:error, {:tls_alert, {:unknown_ca, _}}} = connect(port, wrong_ca, :"tlsv1.3")
      assert {:error, {:tls_alert, {:unknown_ca, _}}} = Task.await(rejected, @timeout)

      {before, selected, round_trip(listener, port, local, :"tlsv1.3")}
    end

    assert listen(Temper.Plug.SSL, options, run) === listen(Plug.SSL, options, run)
  end

  @tag :tmp_dir
  @tag capture_log: true
  test "a file-backed client CA requires a certificate and accepts a valid retry",
       %{tmp_dir: dir} = local do
    caller = identity(~c"client.example.test")
    ca = Path.join(dir, "client-ca.pem")
    on_exit(fn -> File.rm(ca) end)

    roots = for der <- caller.client[:cacerts], do: {:Certificate, der, :not_encrypted}
    File.write!(ca, :public_key.pem_encode(roots))

    opts =
      [verify: :verify_peer, fail_if_no_peer_cert: true, cacertfile: ca, versions: [:"tlsv1.2"]] ++
        local.credentials

    run = fn listener, port ->
      rejected = Task.async(fn -> accept(listener) end)

      assert {:error, {:tls_alert, {:handshake_failure, _}}} =
               connect(port, local.client, :"tlsv1.2")

      assert {:error, {:tls_alert, {:handshake_failure, _}}} = Task.await(rejected, @timeout)

      authenticated = %{local | client: caller.credentials ++ local.client}
      round_trip(listener, port, authenticated, :"tlsv1.2")
    end

    assert listen(Temper.Plug.SSL, opts, run) === listen(Plug.SSL, opts, run)
  end

  test "dynamic SNI resolves the requested name during each handshake", local do
    tenant = identity(~c"orders.example.test")
    calls = start_supervised!({Agent, fn -> [] end})

    choose = fn name ->
      Agent.update(calls, &[name | &1])
      if name == tenant.client[:server_name_indication], do: tenant.credentials, else: :undefined
    end

    opts = [sni_fun: choose] ++ local.credentials

    run = fn listener, port ->
      assert Agent.get(calls, & &1) == []

      for peer <- [tenant, local] do
        name = peer.client[:server_name_indication]
        info = round_trip(listener, port, peer, :"tlsv1.3")
        # OTP can consult the selector more than once per handshake.
        names = Agent.get_and_update(calls, &{Enum.reverse(&1), []})
        assert Enum.uniq(names) == [name]
        {info, names}
      end
    end

    assert listen(Temper.Plug.SSL, opts, run) === listen(Plug.SSL, opts, run)
  end

  @tag :tmp_dir
  @tag capture_log: true
  test "an encrypted PEM rejects a wrong password before a corrected retry",
       %{tmp_dir: dir} = local do
    password = Base.url_encode64(:crypto.strong_rand_bytes(24))
    files = write_identity(dir, local.credentials, password)
    keyfile = to_charlist(files[:keyfile])

    for module <- [Plug.SSL, Temper.Plug.SSL] do
      listen(module, [password: "incorrect"] ++ files, fn listener, port ->
        rejected = Task.async(fn -> accept(listener) end)
        assert {:error, :closed} = connect(port, local.client, :"tlsv1.3")
        assert {:error, {:options, {:keyfile, ^keyfile, _}}} = Task.await(rejected, @timeout)
      end)
    end

    opts = [password: password] ++ files
    run = fn listener, port -> round_trip(listener, port, local, :"tlsv1.3") end
    assert listen(Temper.Plug.SSL, opts, run) === listen(Plug.SSL, opts, run)
  end

  @tag capture_log: true
  test "rotating a live SNI identity changes new connections and preserves established ones",
       local do
    replacement = identity(~c"localhost")
    refute local.credentials[:cert] == replacement.credentials[:cert]
    active = start_supervised!({Agent, fn -> local.credentials end})
    choose = fn ~c"localhost" -> Agent.get(active, & &1) end
    options = [sni_fun: choose] ++ local.credentials

    run = fn listener, port ->
      Agent.update(active, fn _ -> local.credentials end)
      server = Task.async(fn -> serve(listener, nil, 2) end)
      {:ok, existing} = connect(port, local.client, :"tlsv1.3")

      try do
        original = check_peer(existing, local, :"tlsv1.3")
        Agent.update(active, fn _ -> replacement.credentials end)

        rejected = Task.async(fn -> accept(listener) end)
        assert {:error, {:tls_alert, {:unknown_ca, _}}} = connect(port, local.client, :"tlsv1.3")
        assert {:error, {:tls_alert, {:unknown_ca, _}}} = Task.await(rejected, @timeout)

        fresh = round_trip(listener, port, replacement, :"tlsv1.3")
        assert ^original = check_peer(existing, local, :"tlsv1.3")
        assert ^original = Task.await(server, @timeout)
        {original, fresh}
      after
        :ssl.close(existing)
      end
    end

    assert listen(Temper.Plug.SSL, options, run) === listen(Plug.SSL, options, run)
  end

  defp write_identity(dir, credentials, password \\ nil) do
    File.chmod!(dir, 0o700)
    cert = Path.join(dir, "server.pem")
    key = Path.join(dir, "server.key")

    on_exit(fn ->
      File.rm(key)
      File.rm(cert)
    end)

    {kind, der} = credentials[:key]

    entry =
      if password do
        cipher = {~c"AES-256-CBC", :crypto.strong_rand_bytes(16)}

        :public_key.pem_entry_encode(
          kind,
          :public_key.der_decode(kind, der),
          {cipher, to_charlist(password)}
        )
      else
        {kind, der, :not_encrypted}
      end

    File.write!(key, :public_key.pem_encode([entry]), [:exclusive])

    File.write!(
      cert,
      :public_key.pem_encode([{:Certificate, credentials[:cert], :not_encrypted}])
    )

    [keyfile: key, certfile: cert]
  end

  defp listen(module, opts, run) do
    {:ok, configured} = module.configure(opts)
    {:ok, listener} = :ssl.listen(0, [:binary, active: false, ip: @loopback] ++ configured)

    try do
      {:ok, {@loopback, port}} = :ssl.sockname(listener)
      run.(listener, port)
    after
      :ssl.close(listener)
    end
  end

  defp round_trip(listener, port, peer, version) do
    server = Task.async(fn -> serve(listener, peer.client[:cert]) end)
    negotiated = exchange(port, peer, version)
    assert Task.await(server, @timeout) === negotiated
    negotiated
  end

  defp accept(listener) do
    {:ok, socket} = :ssl.transport_accept(listener, @timeout)
    :ssl.handshake(socket, @timeout)
  end

  defp serve(listener, client_cert, exchanges \\ 1) do
    {:ok, socket} = accept(listener)

    try do
      info = negotiated(socket)
      if client_cert, do: assert(:ssl.peercert(socket) == {:ok, client_cert})

      for _ <- 1..exchanges do
        {:ok, @payload} = :ssl.recv(socket, byte_size(@payload), @timeout)
        :ok = :ssl.send(socket, @payload)
      end

      info
    after
      :ssl.close(socket)
    end
  end

  defp connect(port, client, version) do
    opts = [:binary, active: false, versions: [version]] ++ client
    :ssl.connect(@loopback, port, opts, @timeout)
  end

  defp exchange(port, peer, version) do
    {:ok, socket} = connect(port, peer.client, version)

    try do
      check_peer(socket, peer, version)
    after
      :ssl.close(socket)
    end
  end

  defp check_peer(socket, peer, version) do
    info = negotiated(socket)
    assert info.protocol == version
    assert :ssl.peercert(socket) == {:ok, peer.credentials[:cert]}
    :ok = :ssl.send(socket, @payload)
    assert {:ok, @payload} = :ssl.recv(socket, byte_size(@payload), @timeout)
    info
  end

  defp negotiated(socket) do
    {:ok, info} = :ssl.connection_information(socket, [:protocol, :selected_cipher_suite])
    assert is_map(info[:selected_cipher_suite])
    Map.new(info)
  end
end
