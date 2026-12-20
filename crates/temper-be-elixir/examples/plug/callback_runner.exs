ExUnit.start()

defmodule CallbackRunnerTest do
  use ExUnit.Case
  import Plug.Test, only: [conn: 2]

  test "the runner prepares a connection even without callbacks" do
    for state <- [:set, :set_file, :set_chunked] do
      assert Temper.CallbackProbe.run_callbacks(conn(:get, "/"), state).state == state
    end
  end

  test "generated runner rejects unprepared states before invoking callbacks" do
    input =
      Plug.Conn.register_before_send(conn(:get, "/"), fn conn ->
        send(self(), :unexpected_callback)
        conn
      end)

    for state <- [:unset, :sent, :file, :chunked, :upgraded, :unknown, "set"] do
      assert_raise FunctionClauseError, fn -> Temper.CallbackProbe.run_callbacks(input, state) end
    end

    refute_received :unexpected_callback
  end

  test "generated runner enforces the final state independently of Plug delivery" do
    for state <- [:set, :set_file, :set_chunked] do
      input = conn(:get, "/") |> Plug.Conn.put_private(:opaque, make_ref())
      change = fn %{state: ^state} = c -> %{c | state: :unset} end
      invalid = Plug.Conn.register_before_send(input, change)

      assert_raise ArgumentError,
                   "cannot send/change response from run_before_send callback",
                   fn ->
                     Temper.CallbackProbe.run_callbacks(invalid, state)
                   end

      restore = fn %{state: :unset} = c -> %{c | state: state} end

      valid =
        input
        |> Plug.Conn.register_before_send(restore)
        |> Plug.Conn.register_before_send(change)

      assert Temper.CallbackProbe.run_callbacks(valid, state) === %{valid | state: state}
    end
  end
end
