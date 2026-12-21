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
end
