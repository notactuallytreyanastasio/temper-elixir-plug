use GenServer

defstruct [:path, :content_type, :filename]
@type t :: %__MODULE__{path: Path.t(), filename: binary(), content_type: binary() | nil}

def start_link(_), do: GenServer.start_link(__MODULE__, :ok, name: __MODULE__)

@spec random_file(binary()) :: {:ok, binary()} | {:too_many_attempts, binary(), pos_integer()} | {:no_tmp, [binary()]}
def random_file(prefix) when is_binary(prefix) do
  if :binary.match(prefix, ["/", "\\", "\0"]) != :nomatch do
    raise ArgumentError, "upload prefix must be a filename component"
  end

  GenServer.call(__MODULE__, {:create, prefix})
end

@spec random_file!(binary()) :: binary() | no_return()
def random_file!(prefix) do
  case random_file(prefix) do
    {:ok, path} ->
      path

    {:too_many_attempts, dir, count} ->
      raise :temper_upload_error,
            "tried #{count} times to create an uploaded file at #{dir} but failed. " <>
              "Set PLUG_TMPDIR to a directory with write permission"

    {:no_tmp, _} ->
      raise :temper_upload_error,
            "could not create a tmp directory to store uploads. " <>
              "Set PLUG_TMPDIR to a directory with write permission"

    {:error, reason} ->
      raise :temper_upload_error, "could not create upload: #{:file.format_error(reason)}"
  end
end

@spec give_away(t() | binary(), pid(), pid()) :: :ok | {:error, :unknown_path}
def give_away(upload, to, from \\ self())
def give_away(%__MODULE__{path: path}, to, from), do: give_away(path, to, from)
def give_away(%{__struct__: Plug.Upload, path: path}, to, from), do: give_away(path, to, from)

def give_away(path, to, from) when is_binary(path) and is_pid(to) and is_pid(from),
  do: GenServer.call(__MODULE__, {:transfer, path, from, to})

@impl true
def init(:ok) do
  Process.flag(:trap_exit, true)
  tmp = Enum.find_value(~w(PLUG_TMPDIR TMPDIR TMP TEMP), "/tmp", &System.get_env/1)
  roots = [Path.expand(tmp), Path.join(File.cwd!(), "tmp")]
  {:ok, %{roots: roots, dir: nil, files: %{}, watchers: %{}}}
end

@impl true
def handle_call({:create, prefix}, {owner, _}, state) do
  case state.dir || directory(state.roots) do
    nil ->
      {:reply, {:no_tmp, state.roots}, state}

    dir ->
      state = %{state | dir: dir}

      result =
        Temper.Portable.reserve_upload(
          fn _ -> create(dir, prefix) end,
          fn count -> {:too_many_attempts, dir, count} end
        )

      case result do
        {:ok, path} -> {:reply, result, register(state, owner, path)}
        {:error, :enoent} -> {:reply, result, %{state | dir: nil}}
        error -> {:reply, error, state}
      end
  end
end

def handle_call({:transfer, path, from, to}, _, state) do
  # The monitor and ownership change are one serialized operation.
  result =
    Temper.Portable.transfer_upload(
      state.files[path],
      from,
      to,
      &Kernel.===/2,
      {:error, :unknown_path},
      :unchanged,
      fn old, new -> {:moved, state |> unregister(old, path) |> register(new, path)} end
    )

  case result do
    {:moved, next} -> {:reply, :ok, next}
    :unchanged -> {:reply, :ok, state}
    error -> {:reply, error, state}
  end
end

def handle_call(:cleanup, _, state) do
  cleanup(state)
  {:reply, :ok, %{state | files: %{}, watchers: %{}, dir: nil}}
end

@impl true
def handle_info({:DOWN, ref, :process, owner, _}, state) do
  case state.watchers[owner] do
    {^ref, paths} ->
      files =
        Enum.reduce(paths, state.files, fn path, files ->
          File.rm(path)
          Map.delete(files, path)
        end)

      {:noreply, %{state | files: files, watchers: Map.delete(state.watchers, owner)}}

    _ ->
      {:noreply, state}
  end
end

def handle_info(_, state), do: {:noreply, state}

@impl true
def terminate(_, []), do: GenServer.call(__MODULE__, :cleanup)
def terminate(_, state), do: cleanup(state)

defp register(state, owner, path) do
  {ref, paths} =
    Map.get_lazy(state.watchers, owner, fn -> {Process.monitor(owner), MapSet.new()} end)

  watchers = Map.put(state.watchers, owner, {ref, MapSet.put(paths, path)})
  %{state | watchers: watchers, files: Map.put(state.files, path, owner)}
end

defp unregister(state, owner, path) do
  {ref, paths} = Map.fetch!(state.watchers, owner)
  paths = MapSet.delete(paths, path)

  watchers =
    if MapSet.size(paths) == 0 do
      Process.demonitor(ref, [:flush])
      Map.delete(state.watchers, owner)
    else
      Map.put(state.watchers, owner, {ref, paths})
    end

  %{state | watchers: watchers, files: Map.delete(state.files, path)}
end

defp cleanup(state) do
  for {_, {ref, _}} <- state.watchers, do: Process.demonitor(ref, [:flush])
  for {path, _} <- state.files, do: File.rm(path)
  if state.dir, do: File.rmdir(state.dir)
  :ok
end

defp directory(roots) do
  Enum.find_value(roots, fn root ->
    dir = Path.join(root, "plug-" <> token())

    with :ok <- File.mkdir_p(root), :ok <- File.mkdir(dir) do
      case File.chmod(dir, 0o700) do
        :ok -> dir
        {:error, _} ->
          File.rmdir(dir)
          nil
      end
    else
      _ -> nil
    end
  end)
end

defp create(dir, prefix) do
  path = Path.join(dir, prefix <> "-" <> token())

  case :file.write_file(path, "", [:write, :raw, :exclusive, :binary]) do
    :ok -> {:ok, path}
    {:error, reason} when reason in [:eexist, :eacces] -> nil
    error -> error
  end
end

defp token, do: Base.url_encode64(:crypto.strong_rand_bytes(16), padding: false)
