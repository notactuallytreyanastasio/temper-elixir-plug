defmodule ActorSystem do
  alias Elixir.{DynamicSupervisor, Process, Registry, Supervisor}
  use Supervisor

  @names __MODULE__.Names
  @workers __MODULE__.Workers

  def start_link(_opts \\ []), do: Supervisor.start_link(__MODULE__, :ok, name: __MODULE__)

  @impl true
  def init(:ok) do
    children = [
      {Registry, keys: :unique, name: @names},
      {DynamicSupervisor, strategy: :one_for_one, name: @workers}
    ]

    # Losing the registry also retires the actors whose names it owned.
    Supervisor.init(children, strategy: :rest_for_one)
  end

  @doc false
  def start_child(actor, key, initial) do
    owner = make_ref()

    case DynamicSupervisor.start_child(@workers, {actor, {key, owner, initial}}) do
      {:ok, pid} -> {:ok, {pid, owner}}
      {:error, reason} -> {:error, reason}
    end
  catch
    :exit, {:noproc, _} -> {:error, :not_started}
  end

  @doc false
  def register(actor, key, sender) do
    case Registry.register(@names, {actor, key}, sender) do
      {:ok, _} -> :ok
      {:error, {:already_registered, _}} -> {:stop, :already_registered}
    end
  rescue
    # The registry or its tables can disappear while the worker starts.
    Elixir.ArgumentError -> {:stop, :not_started}
  catch
    # Registry.register/3 links the worker to its partition.
    :error, :noproc -> {:stop, :not_started}
  end

  @doc false
  def unregister(actor, key), do: Registry.unregister(@names, {actor, key})

  @doc false
  def lookup(actor, key) do
    case Registry.lookup(@names, {actor, key}) do
      # Registry cleanup can lag a monitor notification.
      [{pid, sender}] -> if Process.alive?(pid), do: {:ok, {pid, sender}}, else: :error
      [] -> :error
    end
  rescue
    Elixir.ArgumentError -> {:error, :not_started}
  end
end
