# Keep dispatch identical while switching the router and connection implementation.
for {name, router} <- [
      {Consumer.ReferenceSubmissions, Plug.Router},
      {Consumer.GeneratedSubmissions, Temper.Plug.Router}
    ] do
  routes =
    quote do
      use unquote(router)
      plug(:match)
      plug(:dispatch)

      post "/submit/:_source/:_label/:id" do
        var!(conn)
        |> put_resp_header("location", "/orders/" <> var!(id))
        |> send_resp(201, "created " <> var!(id))
      end

      put "/submit/:_source/:_label/:id" do
        send_resp(var!(conn), 200, "replaced " <> var!(id))
      end

      patch "/submit/:_source/:_label/:id" do
        send_resp(var!(conn), 200, "amended " <> var!(id))
      end

      delete "/submit/:_source/:_label/:id" do
        send_resp(var!(conn), 200, "cancelled " <> var!(id))
      end

      match _ do
        var!(conn)
        |> put_resp_header("allow", "POST, PUT, PATCH, DELETE")
        |> send_resp(405, "unsupported")
      end
    end

  Module.create(name, routes, Macro.Env.location(__ENV__))
end
