defmodule Consumer.CorrelationPipelineTest do
  use ExUnit.Case, async: true

  @reference {Plug, Plug.Test, Plug.Conn, Plug.RequestId, Plug.Telemetry}
  @generated {Temper.Plug, Temper.Plug.Test, Temper.Plug.Conn, Temper.Plug.RequestId,
              Temper.Plug.Telemetry}
  @prefix [:consumer, :correlation]
  @header "x-correlation-id"

  setup_all do
    handler = make_ref()
    events = for kind <- [:start, :stop], do: @prefix ++ [kind]
    :ok = :telemetry.attach_many(handler, events, &__MODULE__.observe/4, nil)
    on_exit(fn -> :telemetry.detach(handler) end)
  end

  # Telemetry invokes this function in the request process.
  def observe([:consumer, :correlation, kind], measurements, %{conn: c, options: opts}, _) do
    headers = for {@header, value} <- c.resp_headers, do: value

    send(
      self(),
      {:observed, kind, measurements, opts, c.status, c.assigns[:trace],
       Logger.metadata()[:trace_id], headers}
    )
  end

  defp interrupt(conn, api) do
    api.register_before_send(conn, fn _ ->
      send(self(), :interrupted)
      raise "delivery interrupted"
    end)
  end

  # Select all relevant messages together so a later matching event
  # cannot hide an out-of-order notification. Leave adapter data intact.
  defp events do
    receive do
      {:observed, kind, measurements, opts, status, assigned, logged, headers} ->
        [{kind, measurements, opts, status, assigned, logged, headers} | events()]

      :interrupted ->
        [:interrupted | events()]

      {:plug_conn, :sent} ->
        [:sent | events()]
    after
      0 -> []
    end
  end

  defp endpoint(api, c, mode) do
    case mode do
      :halt -> api.halt(c)
      :reject -> c |> api.send_resp(422, "invalid") |> api.halt()
      :before_stop -> c |> interrupt(api) |> api.send_resp(200, "ok")
      _ -> api.send_resp(c, 200, "ok")
    end
  end

  defp exchange({plug, test, api, request_id, telemetry}, order, mode, values) do
    Logger.metadata(trace_id: nil, request_id: "unchanged")
    input = test.conn(if(mode == :head, do: :head, else: :get), "/report")
    input = %{input | req_headers: Enum.map(values, &{@header, &1})}
    input = if mode == :after_stop, do: interrupt(input, api), else: input

    identify =
      {request_id, [http_header: @header, assign_as: :trace, logger_metadata_key: :trace_id]}

    measure = {telemetry, [event_prefix: @prefix, report: true]}
    stages = if order == :id_first, do: [identify, measure], else: [measure, identify]
    finish = fn c -> endpoint(api, c, mode) end
    run = fn -> plug.run(input, stages ++ [finish]) end

    if mode in [:before_stop, :after_stop] do
      assert_raise RuntimeError, "delivery interrupted", run
    else
      conn = run.()
      assert conn.halted == mode in [:halt, :reject]
      assert conn.assigns.trace == Logger.metadata()[:trace_id]
    end

    assert Logger.metadata()[:request_id] == "unchanged"
    id = Logger.metadata()[:trace_id]

    if byte_size(List.first(values, "")) in 20..200 do
      assert id == hd(values)
    else
      refute id in values
      assert <<_::120>> = Base.url_decode64!(id)
    end

    {initial, headers} = if order == :id_first, do: {id, [id]}, else: {nil, []}

    assert [
             {:start, %{system_time: time}, [report: true], nil, ^initial, ^initial, ^headers}
             | rest
           ] = events()

    assert is_integer(time)

    case mode do
      :halt ->
        assert rest == []

      :before_stop ->
        assert rest == [:interrupted]

      _ ->
        status = if mode == :reject, do: 422, else: 200
        final = if mode == :after_stop, do: :interrupted, else: :sent

        assert [{:stop, %{duration: duration}, [report: true], ^status, ^id, ^id, [^id]}, ^final] =
                 rest

        assert is_integer(duration) and duration >= 0
    end

    if mode in [:halt, :before_stop, :after_stop] do
      assert_raise RuntimeError, ~r/^no sent response/, fn -> test.sent_resp(input) end
      :unsent
    else
      {code, fields, body} = test.sent_resp(input)
      assert [id] == for({@header, value} <- fields, do: value)

      expected =
        case mode do
          :reject -> {422, "invalid"}
          :head -> {200, ""}
          :ok -> {200, "ok"}
        end

      assert {code, body} == expected
      {code, List.keyreplace(fields, @header, 0, {@header, :checked}), body}
    end
  end

  defp identify({_, test, _, request_id, _}, key, state, id) do
    Logger.metadata(trace_id: nil)
    options = [http_header: @header, assign_as: key, logger_metadata_key: :trace_id]
    input = test.conn(:get, "/report")
    conn = %{input | state: state, req_headers: [{@header, id}], assigns: %{trace: :previous}}

    outcome =
      try do
        result = request_id.call(conn, request_id.init(options))
        {:ok, result.assigns, result.resp_headers}
      rescue
        error -> {:error, error.__struct__ |> Module.split() |> List.last()}
      end

    {outcome, Logger.metadata()[:trace_id]}
  end

  test "logging survives assignment and response failures in upstream order" do
    id = String.duplicate("r", 20)

    for key <- [nil, false, true, :trace, "invalid", 0], state <- [:unset, :sent] do
      expected = identify(@reference, key, state, id)
      assert identify(@generated, key, state, id) === expected
      assert {outcome, ^id} = expected

      cond do
        not is_atom(key) ->
          assert outcome == {:error, "FunctionClauseError"}

        state == :sent ->
          assert outcome == {:error, "AlreadySentError"}

        true ->
          assert {:ok, assigns, headers} = outcome
          assert assigns == if(key, do: Map.put(%{trace: :previous}, key, id), else: %{trace: :previous})
          assert {@header, id} in headers
      end
    end
  end

  for order <- [:id_first, :telemetry_first] do
    test "correlation with #{order} across delivery, halt and failed callbacks" do
      for mode <- [:ok, :head, :halt, :reject, :before_stop, :after_stop],
          values <- [
            [],
            [String.duplicate("π", 10)],
            ["short", String.duplicate("b", 20)],
            [String.duplicate("x", 200), String.duplicate("y", 20)]
          ] do
        run = fn modules ->
          Task.async(fn -> exchange(modules, unquote(order), mode, values) end) |> Task.await()
        end

        expected = run.(@reference)
        assert run.(@generated) === expected
      end
    end
  end
end
