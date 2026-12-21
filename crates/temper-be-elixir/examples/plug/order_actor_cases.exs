defmodule Consumer.JobActorTest do
  use ExUnit.Case, async: false
  alias Temper.Orders.{ActorSystem, Finish, JobStatus, Ready, Snapshot}
  alias JobStatus.Actor

  setup do
    start_supervised!(ActorSystem)
    :ok
  end

  test "invalid text cannot register an actor or change its state through OTP" do
    key = "orders/☕"
    initial = JobStatus.new(key, "", "queued")
    malformed = JobStatus.new(key, "", <<255>>)
    assert_raise ArgumentError, fn -> Actor.start(malformed) end
    assert_raise ArgumentError, fn -> Actor.start_named(key, malformed) end
    assert {:error, :invalid_utf8} = GenServer.start(Actor, {key, make_ref(), malformed})
    assert :error = Actor.lookup(key)

    {:ok, {pid, token} = owner} = Actor.start_named(key, initial)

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
    initial = JobStatus.new(first, "", "queued")
    {:ok, owner} = Actor.start_named(first, initial)
    {:ok, other} = Actor.start_named(second, JobStatus.new(second, "", "queued"))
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
    initial = JobStatus.new(key, "", "queued")
    local = Actor.start(initial)
    {:ok, {pid, _} = owner} = Actor.start_named(key, initial)
    {:ok, sender} = Actor.lookup(key)
    :ok = :sys.suspend(pid)
    pending = Actor.request(sender, Ready.new(key, "stale.bin"))

    :ok = Supervisor.stop(ActorSystem.Names, :shutdown)
    assert {:error, :shutdown} = Actor.await(pending)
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
