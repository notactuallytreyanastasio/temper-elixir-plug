fn conn, key, worker ->
  case conn.body_params[key] do
    %kind{path: path} = upload when kind in [Plug.Upload, Temper.Plug.Upload] ->
      case Temper.Plug.Upload.give_away(upload, worker) do
        :ok ->
          send(worker, {:upload, self(), path})
          true

        {:error, :unknown_path} -> false
      end

    _ -> false
  end
end
