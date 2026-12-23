defmodule Consumer.JobActorTest do
  use ExUnit.Case, async: false
  alias Temper.Orders.{ActorSystem, Finish, JobStatus, Ready, Snapshot}
  alias JobStatus.Actor

  setup do
    start_supervised!(ActorSystem)
    :ok
  end

  test "invalid text and undeclared fields cannot register or advance a job" do
    key = "orders/☕"
    initial = JobStatus.new(key, nil, "queued")
    for bad <- [Map.put(initial, :extra, self()), Map.delete(initial, :filename)] do
      assert_raise FunctionClauseError, fn -> Actor.start(bad) end
      assert_raise FunctionClauseError, fn -> Actor.start_named(key, bad) end
      assert {:error, :invalid_payload} = GenServer.start(Actor, {key, make_ref(), bad})
      assert :error = Actor.lookup(key)
    end

    assert {:error, :invalid_payload} = GenServer.start(Actor, {self(), make_ref(), initial})
    malformed = JobStatus.new(key, "", <<255>>)
    bad_name = JobStatus.new(key, <<255>>, "queued")
    assert_raise ArgumentError, fn -> Actor.start_named(key, bad_name) end
    assert {:error, :invalid_utf8} = GenServer.start(Actor, {key, make_ref(), bad_name})
    assert_raise ArgumentError, fn -> Actor.start(malformed) end
    assert_raise ArgumentError, fn -> Actor.start_named(key, malformed) end
    assert {:error, :invalid_utf8} = GenServer.start(Actor, {key, make_ref(), malformed})
    assert :error = Actor.lookup(key)

    {:ok, {pid, token} = owner} = Actor.start_named(key, initial)

    for invalid <- [
          Map.put(Ready.new(key, "rejected.bin"), :extra, make_ref()),
          Map.delete(Ready.new(key, "absent.bin"), :filename),
          Map.put(Snapshot.new(), :extra, self())
        ] do
      assert_raise FunctionClauseError, fn -> Actor.request(owner, invalid) end
      assert {:error, :rejected} = GenServer.call(pid, {token, invalid})
    end

    for invalid <- [Ready.new(<<128>>, "ok"), Ready.new(key, <<195>>), Finish.new(<<255>>, true)] do
      assert_raise ArgumentError, fn -> Actor.request(owner, invalid) end
      assert {:error, :rejected} = GenServer.call(pid, {token, invalid})
      ref = :erlang.alias()
      GenServer.cast(pid, {ref, {token, invalid}})
      assert {:error, :rejected} = Actor.await(ref)
      :erlang.unalias(ref)
    end

    assert {:error, :rejected} = GenServer.call(pid, {token, Ready.new(key, :not_text)})
    assert ^initial = Actor.await(Actor.request(owner, Snapshot.new()))
    assert :closed = Actor.await(Actor.close(owner))
    assert :error = Actor.lookup(key)
  end

  test "Unicode job IDs stay distinct and only owners can close a job" do
    first = "jobs/é"
    second = "jobs/e\u0301"
    initial = JobStatus.new(first, nil, "queued")
    {:ok, owner} = Actor.start_named(first, initial)
    {:ok, other} = Actor.start_named(second, JobStatus.new(second, nil, "queued"))
    {:ok, sender} = Actor.lookup(first)
    assert ^initial = Actor.await(Actor.request(sender, Ready.new(second, "other.bin")))
    assert {:error, :rejected} = Actor.await(Actor.close(sender))
    ready = Actor.request(sender, Ready.new(first, "📦.bin"))
    finished = Actor.request(sender, Finish.new(first, false))
    assert %JobStatus{key: ^first, filename: "📦.bin", phase: "failed"} = Actor.await(finished)
    assert %JobStatus{phase: "ready"} = Actor.await(ready)

    assert %JobStatus{key: ^second, phase: "queued"} =
             Actor.await(Actor.request(other, Snapshot.new()))

    assert :closed = Actor.await(Actor.close(owner))
    assert :error = Actor.lookup(first)
    assert {:ok, _} = Actor.lookup(second)
    assert :closed = Actor.await(Actor.close(other))
  end

  test "registry loss fails pending replies and fences old handles when a job ID is reused" do
    key = "jobs/retry"
    initial = JobStatus.new(key, nil, "queued")
    local = Actor.start(initial)
    {:ok, {pid, _} = owner} = Actor.start_named(key, initial)
    {:ok, sender} = Actor.lookup(key)
    :ok = :sys.suspend(pid)
    pending = Actor.request(sender, Ready.new(key, "stale.bin"))

    # Keep the worker supervisor running while its registry is absent.
    :ok = :sys.suspend(ActorSystem)

    try do
      :ok = Supervisor.stop(ActorSystem.Names, :shutdown)
      assert {:error, :shutdown} = Actor.await(pending)
      assert {:error, :not_started} = Actor.lookup(key)
      assert {:error, :not_started} = Actor.start_named(key, initial)
    after
      :ok = :sys.resume(ActorSystem)
    end

    # Wait for the parent to finish replacing both supervised children.
    assert length(Supervisor.which_children(ActorSystem)) == 2
    assert :error = Actor.lookup(key)
    {:ok, replacement} = Actor.start_named(key, initial)
    assert {:error, :noproc} = Actor.await(Actor.close(owner))
    assert {:error, :noproc} = Actor.await(Actor.request(sender, Finish.new(key, true)))
    assert ^initial = Actor.await(Actor.request(replacement, Snapshot.new()))
    assert ^initial = Actor.await(Actor.request(local, Snapshot.new()))
    assert :closed = Actor.await(Actor.close(replacement))
    assert :closed = Actor.await(Actor.close(local))
  end

  test "a crashed registry partition rejects claims during recovery without leaking OTP errors" do
    key = "jobs/partition"
    initial = JobStatus.new(key, nil, "queued")
    local = Actor.start(initial)
    {:ok, {pid, _} = owner} = Actor.start_named(key, initial)
    {:ok, sender} = Actor.lookup(key)
    :ok = :sys.suspend(pid)
    pending = Actor.request(sender, Ready.new(key, "lost.bin"))

    [{_, partition, :worker, _}] = Supervisor.which_children(ActorSystem.Names)
    # Keep the registry alive but unable to replace the failed partition.
    :ok = :sys.suspend(ActorSystem.Names)

    try do
      Process.exit(partition, :kill)
      assert {:error, :killed} = Actor.await(pending)
      assert :error = Actor.lookup(key)
      assert {:error, :not_started} = Actor.start_named(key, initial)
      assert ^initial = Actor.await(Actor.request(local, Snapshot.new()))
    after
      :ok = :sys.resume(ActorSystem.Names)
    end

    [{_, new_partition, :worker, _}] = Supervisor.which_children(ActorSystem.Names)
    refute new_partition == partition
    {:ok, replacement} = Actor.start_named(key, initial)
    assert {:error, :noproc} = Actor.await(Actor.cancel(owner))
    assert {:error, :noproc} = Actor.await(Actor.request(sender, Snapshot.new()))
    assert ^initial = Actor.await(Actor.request(replacement, Snapshot.new()))
    assert :closed = Actor.await(Actor.close(replacement))
    assert :closed = Actor.await(Actor.close(local))
  end

  test "a timeout abandons the reply but the queued upload still runs" do
    key = "jobs/timeout"
    {:ok, {pid, _} = owner} = Actor.start_named(key, JobStatus.new(key, nil, "queued"))
    {:ok, sender} = Actor.lookup(key)
    :ok = :sys.suspend(pid)
    late = Actor.request(sender, Ready.new(key, "original.bin"))
    assert {:error, :timeout} = Actor.await(late, 0)

    # The retry must not overwrite the first filename. A later reply from
    # the same worker is a barrier for delivery to this process.
    retry = Actor.request(sender, Ready.new(key, "retry.bin"))
    :ok = :sys.resume(pid)
    assert %JobStatus{phase: "ready", filename: "original.bin"} = Actor.await(retry)
    refute_received {^late, _}
    refute_received {:DOWN, ^late, :process, _, _}
    assert :closed = Actor.await(Actor.close(owner))
    refute_received {:DOWN, ^late, :process, _, _}
  end

  test "close drains earlier events and fails later requests on the original worker" do
    key = "jobs/closing"
    initial = JobStatus.new(key, nil, "queued")
    {:ok, {pid, _} = owner} = Actor.start_named(key, initial)
    {:ok, sender} = Actor.lookup(key)
    :ok = :sys.suspend(pid)
    ready = Actor.request(sender, Ready.new(key, "report.csv"))
    finish = Actor.request(sender, Finish.new(key, true))
    closing = Actor.close(owner)
    after_close = Actor.request(sender, Snapshot.new())
    :ok = :sys.resume(pid)

    assert :closed = Actor.await(closing)
    assert :error = Actor.lookup(key)
    {:ok, replacement} = Actor.start_named(key, initial)
    assert {:error, :normal} = Actor.await(after_close)
    assert %JobStatus{phase: "collected", filename: "report.csv"} = Actor.await(finish)
    assert %JobStatus{phase: "ready", filename: "report.csv"} = Actor.await(ready)
    assert ^initial = Actor.await(Actor.request(replacement, Snapshot.new()))
    assert :closed = Actor.await(Actor.close(replacement))
  end

  test "only the owner can cancel and queued requests observe the cancellation" do
    key = "jobs/cancel"
    initial = JobStatus.new(key, nil, "queued")
    {:ok, {pid, _} = owner} = Actor.start_named(key, initial)
    {:ok, {^pid, sender_token} = sender} = Actor.lookup(key)
    assert {:error, :rejected} = Actor.await(Actor.cancel(sender))
    assert {:error, :rejected} = GenServer.call(pid, {sender_token, :cancel})

    monitor = Process.monitor(pid)
    :ok = :sys.suspend(pid)
    ready = Actor.request(sender, Ready.new(key, "kept.bin"))
    cancelling = Actor.cancel(owner)
    late = Actor.request(sender, Finish.new(key, true))
    duplicate = Actor.cancel(owner)
    :ok = :sys.resume(pid)

    assert :cancelled = Actor.await(cancelling)
    assert :error = Actor.lookup(key)
    assert {:ok, replacement} = Actor.start_named(key, initial)
    assert_receive {:DOWN, ^monitor, :process, ^pid, {:shutdown, :cancelled}}, 1000
    assert {:error, {:shutdown, :cancelled}} = Actor.await(duplicate)
    assert {:error, {:shutdown, :cancelled}} = Actor.await(late)
    assert %JobStatus{phase: "ready", filename: "kept.bin"} = Actor.await(ready)
    assert {:error, :noproc} = Actor.await(Actor.cancel(owner))
    assert ^initial = Actor.await(Actor.request(replacement, Snapshot.new()))
    assert :closed = Actor.await(Actor.close(replacement))
  end

  test "worker loss fails every waiting caller without interrupting another upload" do
    key = "jobs/crash"
    initial = JobStatus.new(key, nil, "queued")
    {:ok, {pid, _} = owner} = Actor.start_named(key, initial)
    {:ok, sender} = Actor.lookup(key)
    other_key = "jobs/independent"
    {:ok, other} = Actor.start_named(other_key, JobStatus.new(other_key, nil, "queued"))
    :ok = :sys.suspend(pid)
    parent = self()

    callers =
      for index <- 1..8 do
        Task.async(fn ->
          pending = Actor.request(sender, Ready.new(key, "file-#{index}"))
          send(parent, {:waiting, self()})
          Actor.await(pending)
        end)
      end

    for %{pid: caller} <- callers, do: assert_receive({:waiting, ^caller}, 1000)
    assert %JobStatus{phase: "ready"} =
             Actor.await(Actor.request(other, Ready.new(other_key, "live.bin")))

    Process.exit(pid, :kill)
    assert Task.await_many(callers) == List.duplicate({:error, :killed}, 8)
    assert :error = Actor.lookup(key)
    {:ok, replacement} = Actor.start_named(key, initial)
    assert {:error, :noproc} = Actor.await(Actor.close(owner))
    assert {:error, :noproc} = Actor.await(Actor.request(sender, Finish.new(key, true)))
    assert ^initial = Actor.await(Actor.request(replacement, Snapshot.new()))

    assert %JobStatus{phase: "collected", filename: "live.bin"} =
             Actor.await(Actor.request(other, Finish.new(other_key, true)))

    assert :closed = Actor.await(Actor.close(other))
    assert :closed = Actor.await(Actor.close(replacement))
  end

  test "concurrent claims publish a single job and preserve its winning state" do
    key = "jobs/shared"

    claims =
      for id <- 1..16 do
        initial = JobStatus.new(key, "upload-#{id}.bin", "ready")
        Task.async(fn -> {initial, Actor.start_named(key, initial)} end)
      end
      |> Task.await_many()

    assert [{initial, owner}] = for({job, {:ok, handle}} <- claims, do: {job, handle})
    assert Enum.count(claims, &match?({_, {:error, :already_registered}}, &1)) == 15
    assert {:ok, sender} = Actor.lookup(key)
    assert ^initial = Actor.await(Actor.request(sender, Snapshot.new()))
    assert :closed = Actor.await(Actor.close(owner))
  end
end
