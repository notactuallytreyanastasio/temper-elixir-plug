@type body :: iodata()
@type int_status :: non_neg_integer() | nil
@type status :: atom() | int_status()

@type adapter :: {module(), term()}
@type method :: binary()
@type headers :: [{binary(), binary()}]
@type state :: :unset | :set | :set_chunked | :set_file | :file | :chunked | :sent | :upgraded
@type params :: %{optional(binary()) => term()}
@type assigns :: %{optional(atom()) => term()}

defstruct adapter: {Plug.MissingAdapter, nil},
          assigns: %{},
          body_params: %Temper.Marker{aspect: :body_params},
          cookies: %Temper.Marker{aspect: :cookies},
          halted: false,
          host: "www.example.com",
          method: "GET",
          owner: nil,
          params: %Temper.Marker{aspect: :params},
          path_info: [],
          path_params: %{},
          port: 0,
          private: %{},
          query_params: %Temper.Marker{aspect: :query_params},
          query_string: "",
          remote_ip: nil,
          req_cookies: %Temper.Marker{aspect: :cookies},
          req_headers: [],
          request_path: "",
          resp_body: nil,
          resp_cookies: %{},
          resp_headers: [{"cache-control", "max-age=0, private, must-revalidate"}],
          scheme: :http,
          script_name: [],
          secret_key_base: nil,
          state: :unset,
          status: nil

@type t :: %__MODULE__{
        adapter: adapter(),
        assigns: assigns(),
        body_params: params() | Temper.Marker.t(),
        cookies: params() | Temper.Marker.t(),
        halted: boolean(),
        host: binary(),
        method: method(),
        owner: pid() | nil,
        params: params() | Temper.Marker.t(),
        path_info: [binary()],
        path_params: params(),
        port: :inet.port_number(),
        private: assigns(),
        query_params: params() | Temper.Marker.t(),
        query_string: binary(),
        remote_ip: :inet.ip_address() | nil,
        req_cookies: %{optional(binary()) => binary()} | Temper.Marker.t(),
        req_headers: headers(),
        request_path: binary(),
        resp_body: iodata() | nil,
        resp_cookies: %{optional(binary()) => map()},
        resp_headers: headers(),
        scheme: :http | :https,
        script_name: [binary()],
        secret_key_base: binary() | nil,
        state: state(),
        status: non_neg_integer() | nil
      }

defimpl Inspect do
  def inspect(conn, opts) do
    {adapter, payload} = conn.adapter
    visible = if opts.limit == :infinity, do: payload, else: :...
    key = if is_nil(conn.secret_key_base), do: nil, else: :...
    Inspect.Any.inspect(%{conn | adapter: {adapter, visible}, secret_key_base: key}, opts)
  end
end
