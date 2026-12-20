# Registering before fetch puts a callback *after* the store commit because
# before-send callbacks run in reverse order. Both builders compile this code.
for {name, builder, session} <- [
      {Consumer.ReferenceSessionPipeline, Plug.Builder, Plug.Session},
      {Consumer.GeneratedSessionPipeline, Temper.Plug.Builder, Temper.Plug.Session}
    ] do
  pipeline =
    quote do
      use unquote(builder), copy_opts_to_assign: :request

      plug(:load)
      plug(:edit)
      plug(:gate)
      plug(:finish)

      defp load(conn, _) do
        %{config: config, phase: phase} = conn.assigns.request
        conn = unquote(session).call(conn, config)
        conn = if phase == :after_commit, do: register_before_send(conn, &change/1), else: conn
        fetch_session(conn)
      end

      defp edit(conn, _) do
        case conn.assigns.request.phase do
          :immediate -> change(conn)
          :before_commit -> register_before_send(conn, &change/1)
          _ -> conn
        end
      end

      defp gate(conn, _) do
        if conn.assigns.request.stop, do: halt(conn), else: conn
      end

      defp finish(conn, _), do: put_resp_header(conn, "x-finished", "yes")

      def change(conn) do
        case conn.assigns.request.edit do
          :nil_value -> put_session(conn, :theme, nil)
          :false_value -> put_session(conn, "theme", false)
          :overwrite -> conn |> put_session(:theme, "dark") |> put_session("theme", "light")
          :delete -> delete_session(conn, :theme)
          :missing -> delete_session(conn, "unknown")
          :clear -> clear_session(conn)
          :ignore -> conn |> configure_session(ignore: true) |> put_session(:theme, "preview")
        end
      end

      def view(conn) do
        [get_session(conn, :theme, "unset"), get_session(conn, "locale", "unset")]
      end
    end

  Module.create(name, pipeline, Macro.Env.location(__ENV__))
end

defmodule Consumer.SessionPipelineTest do
  use ExUnit.Case, async: true
  @reference {Plug.Test, Plug.Conn, Plug.Session, Consumer.ReferenceSessionPipeline}
  @generated {Temper.Plug.Test, Temper.Plug.Conn, Temper.Plug.Session,
              Consumer.GeneratedSessionPipeline}

  @stored %{"theme" => "blue", "locale" => "fr"}
  @edits [
    nil_value: %{@stored | "theme" => nil},
    false_value: %{@stored | "theme" => false},
    overwrite: %{@stored | "theme" => "light"},
    delete: %{"locale" => "fr"},
    missing: @stored,
    clear: %{},
    ignore: %{@stored | "theme" => "preview"}
  ]

  defp deliver(api, ready, status, body, :sent), do: api.send_resp(ready, status, body)

  defp deliver(api, ready, status, body, :chunked) do
    started = api.send_chunked(ready, status)
    {:ok, sent} = api.chunk(started, body)
    sent
  end

  defp deliver(api, ready, status, body, {:file, path}) do
    File.write!(path, body)
    api.send_file(ready, status, path)
  end

  defp run({client, api, session, pipeline}, phase, edit, stop, delivery) do
    table = :ets.new(:shop, [:private])
    :ets.insert(table, {"existing", @stored, :os.timestamp()})

    try do
      config = session.init(key: "shop", store: :ets, table: table)
      opts = pipeline.init(%{config: config, phase: phase, edit: edit, stop: stop})
      input = client.conn(:post, "/settings") |> client.put_req_cookie("shop", "existing")
      ready = pipeline.call(input, opts)
      assert ready.halted == stop
      assert api.get_resp_header(ready, "x-finished") == if(stop, do: [], else: ["yes"])

      sent =
        deliver(
          api,
          ready,
          if(stop, do: 403, else: 200),
          JSON.encode!(pipeline.view(ready)),
          delivery
        )

      # Plug.Test accumulates chunks on the connection without sending
      # the response tuple used for whole bodies and files.
      response =
        case delivery do
          :chunked ->
            assert sent.state == :chunked
            {sent.status, sent.resp_headers, sent.resp_body}

          _ ->
            assert sent.state == if(delivery == :sent, do: :sent, else: :file)
            client.sent_resp(sent)
        end

      local =
        if phase == :after_send do
          try do
            api.get_session(pipeline.change(sent))
          rescue
            error -> {List.last(Module.split(error.__struct__)), Exception.message(error)}
          end
        else
          api.get_session(sent)
        end

      next =
        client.conn(:get, "/settings")
        |> client.recycle_cookies(sent)
        |> session.call(config)
        |> api.fetch_session()

      {response, local, :ets.lookup_element(table, "existing", 2), api.get_session(next)}
    after
      :ets.delete(table)
    end
  end

  @tag :tmp_dir
  test "halting skips later plugs while callback order determines what survives the send", %{
    tmp_dir: dir
  } do
    for {edit, changed} <- @edits,
        stop <- [true, false],
        phase <- [:immediate, :before_commit, :after_commit, :after_send],
        delivery <- [:sent, :chunked, {:file, Path.join(dir, "settings.json")}] do
      expected = run(@reference, phase, edit, stop, delivery)
      actual = run(@generated, phase, edit, stop, delivery)
      assert actual === expected
      {{status, headers, body}, local, stored, next} = actual
      assert status == if(stop, do: 403, else: 200)
      visible = if phase == :immediate, do: changed, else: @stored

      assert JSON.decode!(body) === [
               Map.get(visible, "theme", "unset"),
               Map.get(visible, "locale", "unset")
             ]

      if phase == :after_send and edit != :clear do
        assert {"AlreadySentError", _} = local
      else
        assert local === changed
      end

      write = phase in [:immediate, :before_commit] and edit != :ignore
      assert List.keymember?(headers, "set-cookie", 0) == write
      assert stored === if(write, do: changed, else: @stored)
      assert next === stored
    end
  end
end
