# Invoke via upstream.sh with a Plug 1.18.1 source checkout.
# Keep upstream assertions intact. Redirect imports and aliases.
if Enum.at(System.argv(), 1) == "replacement" do
  true = Code.ensure_loaded?(Plug.Conn)
  false = Code.ensure_loaded?(Temper.Plug.Conn)
else
  unless Code.ensure_loaded?(Plug.Conn), do: Mix.install([{:plug, "1.18.1"}])
end
{:ok, _} = Application.ensure_all_started(:telemetry)
# ERL_LIBS makes the BEAMs available without loading the application metadata.
# Debugger documentation links use the owning application and its version.
case Application.load(:plug) do
  :ok -> :ok
  {:error, {:already_loaded, :plug}} -> :ok
end
:plug = Application.get_application(Plug.Conn)
Application.put_env(:plug, :validate_header_keys_during_test, true)

defmodule Upstream do
  @files %{
    "plug/basic_auth_test" => "d94b9978f79fadec336c3620c06fb88bd07b3e2316c77e8eb77063be5519956d",
    "plug/static_test" => "2cc546aceffde58c9cfb66533d98d56027c5593503af4cbd6e33cccfd1f88fdf",
    "plug/builder_test" => "cbd0db8be6307729f9991c641b6ff2314caac542597334bb55c699e06a346354",
    "plug/router_test" => "ca975146c74fd6579741b6cee4757d49d5a298aa6edb66417e5510c14402c48f",
    "plug/router/utils_test" => "ed48e47b592f961a55c1fb9b02ba7ba71e228c439231c5dea4969f1edacc492e",
    "lib/plug/router/utils.ex" => "e507d7e2d388dfadda3fab05da540c90e1356d276887fc65fb7d07127688b80f",
    "plug/upload_test" => "90251dc6626deaece9b5709ec108293c96c2334ae45486964855b91119c92a98",
    "plug/parsers/json_test" =>
      "76800492755f0ac391e7f1a5f05e156e29ad03bdbe8da0669322f67ff0451c06",
    "plug/conn/utils_test" => "27e477015cf6b1ff71ee1f75221230e39c05706fa38e538be59a736c2e947344",
    "lib/plug/conn/utils.ex" =>
      "c8941f164a0b48895cd81bae73f186d6a27538c6a656d10771695eb4ebd8fe29",
    "plug/parsers_test" => "a2997d718d8173c5d558079c1ee40667dfc29c456bd0abcaaa8c676e1789f6fd",
    "lib/plug/conn/query.ex" =>
      "02c1e1ae7bc556f4002289e80d3eeadd88272eb83b9590d95b6d0b6491f85115",
    "plug/conn/query_test" => "7cf8bdff3e4fc49a44d8d05d91b473eed3a5d1640740a653b05041946fa9718e",
    "lib/plug/session/store.ex" => "1fe6b7f64d6be91f2993779f57bef3b0e741b8c249c2965f7ebdd35069eb2eb0",
    "plug/session/cookie_test" => "54474bd287d2e2c6776b3f7adee1173290e6b412f36ef05e9545a66ea8638bb2",
    "plug/session/ets_test" => "5bc6ea3766841475fdc22695a03c1d50bcec0d44b21eaf04379928e383cac6f4",
    "lib/plug/conn.ex" => "07d3c8aae81603b571a22a4beff14948856f57ba141bd339b8e55383556f8783",
    "plug/debugger_test" => "58b3d5c56a6fcde5e69c6c3b18581396df064d12a7893dd845b6da9e85a134de",
    "plug/csrf_protection_test" => "58ad107b1177b4d7b818ed047c4554520ec97d38db4048eaab6948164fac7959",
    "plug/session_test" => "37d67da0a03702847979da2ffe29843e1e92fd956b77c2fd6fced200d16d146c",
    "lib/plug/conn/cookies.ex" =>
      "02d9b0307623738ad2a14217d9b1577e225e00dcfb14a4d964e51c22821f8987",
    "plug/conn/cookies_test" =>
      "ac76507babb4cda5d97db64eefd8c7451c928cc65c8ce9042ed6985bbb779cf1",
    "plug_test" => "36e179fa24f3558184508d7948e14afe672fd10f5d96e64bb298626a1505428d",
    "lib/plug/html.ex" => "46c4d3b8833c599cd2ebbdb80585ab4e8b0a332322719fb9258651a0e87e3c00",
    "lib/plug/conn/status.ex" =>
      "7ebed88099e92863f05d091f3e0e71af1362c3cc9ea6e322383456c9e022eef8",
    "plug/adapters/test/conn_test" => "5a78e98528e0570642b38ca92fecf7f08d6795807df4717464589043e6d54e91",
    "plug/conn/adapter_test" => "9b1ddacbe93db91a188bcb4f6cd50b9867c9d1ad169af90d101a1fa15a37f150",
    "plug/conn/wrapper_error_test" => "c5d9a446bb0c2eda6733349da33498c91bc6acb5a5675ee00156ece63a3ce300",
    "plug/conn/status_test" => "80eb12c58da6630726de98bd9eaba952299a49597e0d38923014436c675bb81c",
    "test_helper" => "7046880f44549672b71b623e7858145ad238529d38b36d45a45fd9dfa60e38b5",
    "plug/head_test" => "b7baaecd4724eeed388c707da251244165ba26d5145abc3131c5778c81c1a5c1",
    "plug/error_handler_test" => "5c90cf0a23d79b137fc9b293f4657116b7a16fa42cfbb99dbf2111937ad5eb6b",
    "plug/logger_test" => "a5298ef40ce205804db1ad4aea3a4112b691e84385d1500f2109f5df1a563a80",
    "plug/telemetry_test" => "39a3ce076fdb84256d425ef12ac0bbe894a7511b0614ebea229c2b1d3eaab4f6",
    "plug/ssl_test" => "bb37b0b7c7796a837270f3244f14f367c0b3e41c1d2f78391d0fb89806e684ec",
    "plug/rewrite_on_test" => "a582880d09ff5023e1eeeb68a0143442ba5e4d6725ab1c52277e953d6fe7b644",
    "plug/request_id_test" => "8f8b3ad371b2ff8a15a1467639c6caa837ddf46f0c7db390a0615d8c329e4132",
    "plug/method_override_test" =>
      "fc45bf7ff32c670072df9af2b34824769662923885581887945c7d93a6990bf0",
    "plug/conn_test" => "b8fa44343361937362712c9208b8ff28abc9e4f71287402936fdee702347a799",
    "plug/html_test" => "6e0494afea4dfca41e5609c9d118f09e873a5600c67bb2bd39034a0ffe8f01b0"
  }
  @conn [
    fetch_query_params: 1,
    fetch_query_params: 2,
    inform: 3,
    inform!: 3,
    upgrade_adapter: 3,
    get_peer_data: 1,
    get_sock_data: 1,
    get_ssl_data: 1,
    get_http_protocol: 1,
    read_body: 1,
    read_body: 2,
    fetch_session: 1,
    fetch_session: 2,
    get_session: 2,
    get_session: 3,
    put_session: 3,
    delete_session: 2,
    clear_session: 1,
    configure_session: 2,
    put_resp_cookie: 3,
    put_resp_cookie: 4,
    delete_resp_cookie: 2,
    delete_resp_cookie: 3,
    fetch_cookies: 1,
    fetch_cookies: 2,
    get_cookies: 1,
    get_resp_cookies: 1,
    assign: 3,
    merge_assigns: 2,
    put_private: 3,
    merge_private: 2,
    update_req_header: 4,
    update_resp_header: 4,
    put_req_header: 3,
    put_resp_header: 3,
    put_resp_content_type: 2,
    put_resp_content_type: 3,
    merge_req_headers: 2,
    merge_resp_headers: 2,
    prepend_req_headers: 2,
    prepend_resp_headers: 2,
    delete_req_header: 2,
    delete_resp_header: 2,
    get_req_header: 2,
    get_resp_header: 2,
    halt: 1,
    register_before_send: 2,
    request_url: 1,
    put_status: 2,
    resp: 3,
    send_file: 3,
    send_file: 4,
    send_file: 5,
    send_chunked: 2,
    chunk: 2,
    send_resp: 1,
    send_resp: 3
  ]

  defp read!(root, name, stage \\ nil) do
    path =
      Path.expand(if(String.ends_with?(name, ".ex"), do: name, else: "test/#{name}.exs"), root)

    text = File.read!(path)

    unless Base.encode16(:crypto.hash(:sha256, text), case: :lower) == Map.fetch!(@files, name),
      do: raise("unexpected source for #{path}, expected Plug v1.18.1")

    path =
      if stage do
        copy = Path.join(stage, Path.relative_to(path, Path.expand(root)))
        File.mkdir_p!(Path.dirname(copy))
        File.write!(copy, text)
        copy
      else
        path
      end

    {path, Code.string_to_quoted!(text, file: path)}
  end

  defp store_examples(root, mode, work) do
    {_, {:defmodule, _, [_, [do: {:__block__, _, forms}]]}} =
      read!(root, "lib/plug/session/store.ex")

    [doc] = for {:@, _, [{:doc, _, [doc]}]} <- forms, String.contains?(doc, "iex> Plug.Session.Store.get"), do: doc
    path = Path.expand("store.md", work)
    target = if mode == "generated", do: "Temper.Plug.Session.Store.get", else: "Plug.Session.Store.get"
    File.write!(path, String.replace(doc, "Plug.Session.Store.get", target))
    path
  end

  defp utils_examples(root, work) do
    {_, {:defmodule, _, [_, [do: {:__block__, _, forms}]]}} =
      read!(root, "lib/plug/conn/utils.ex")

    write_utils_examples(forms, work, "utils.md", "reference")
  end

  defp router_examples(root, mode, work) do
    {_, {:__block__, _, modules}} = read!(root, "lib/plug/router/utils.ex")
    {:defmodule, _, [_, [do: {:__block__, _, forms}]]} = List.last(modules)
    write_utils_examples(forms, work, "router.md", mode)
  end

  defp write_utils_examples(forms, work, file, mode) do
    docs =
      for {:@, _, [{:doc, _, [doc]}]} <- forms do
        case doc do
          {:sigil_S, _, [{:<<>>, _, [text]}, []]} -> text
          text when is_binary(text) -> text
        end
      end

    path = Path.expand(file, work)
    text = Enum.join(docs, "\n\n")
    # Keep Plug.Router.Utils in expected hygiene metadata.
    File.write!(path, if(mode == "generated",
      do: String.replace(text, "Plug.Router.Utils.", "Temper.Plug.Router.Utils."), else: text))
    path
  end

  defp query_examples(root, mode, work) do
    {_, {:defmodule, _, [_, [do: {:__block__, _, forms}]]}} =
      read!(root, "lib/plug/conn/query.ex")

    [overview] = for {:@, _, [{:moduledoc, _, [doc]}]} <- forms, do: doc

    streaming =
      for {:@, _, [{:doc, _, [doc]}]} <- forms,
          is_binary(doc),
          String.contains?(doc, "iex> decoder = Plug.Conn.Query.decode_init()"),
          do: doc

    [_, _] = streaming
    text = Enum.join([overview | streaming], "\n\n")
    path = Path.expand("query.md", work)

    File.write!(
      path,
      if(mode == "generated",
        do: String.replace(text, "Plug.Conn.Query.", "Temper.Plug.Conn.Query."),
        else: text
      )
    )

    path
  end

  defp cookie_examples(root, work) do
    {_, {:defmodule, _, [_, [do: {:__block__, _, forms}]]}} =
      read!(root, "lib/plug/conn/cookies.ex")

    docs = for {:@, _, [{:doc, _, [text]}]} <- forms, is_binary(text), do: text
    [_, _] = docs
    doc = Enum.join(docs, "\n\n")
    path = Path.expand("cookies.md", work)
    File.write!(path, doc)
    path
  end

  # Use the same six examples for both targets. Generated modules do not
  # contain upstream documentation, so extract the pinned raw doc strings.
  defp html_examples(root, mode, work) do
    {_, {:defmodule, _, [_, [do: {:__block__, _, forms}]]}} = read!(root, "lib/plug/html.ex")
    docs = for {:@, _, [{:doc, _, [{:sigil_S, _, [{:<<>>, _, [text]}, []]}]}]} <- forms, do: text
    [_, _] = docs
    text = Enum.join(docs, "\n\n")
    path = Path.expand("html.md", work)

    File.write!(
      path,
      if(mode == "generated",
        do: String.replace(text, "Plug.HTML.", "Temper.Plug.HTML."),
        else: text
      )
    )

    path
  end

  defp redirect({:import, _, [{:__aliases__, _, [:Plug, :Conn, :Utils]}]}, "conn/utils") do
    quote do
      import Temper.Plug.Conn.Utils
    end
  end

  defp redirect({:import, _, [{:__aliases__, _, [:Plug, :Conn, :Query]}, _]}, "conn/query") do
    quote do
      import Temper.Plug.Conn.Query, only: [decode: 1, encode: 1, encode: 2]
    end
  end

  defp redirect({:import, _, [{:__aliases__, _, [:Plug, :Conn, :Cookies]}]}, "conn/cookies") do
    quote do
      import Temper.Plug.Conn.Cookies, only: [decode: 1, encode: 1, encode: 2]
    end
  end

  # Logger's nested Builder imports halt/1 itself. Redirect only its
  # qualified send calls, retaining the original halt import.
  defp redirect({:import, _, [{:__aliases__, _, [:Plug, :Conn]}]}, name) when name not in ["logger", "error_handler"] do
    # Plug.Router imports resp/3 in PlugTest.Response. Only the parent
    # module's direct send_resp/3 call needs a different import here.
    calls = if name == "plug", do: [send_resp: 3], else: @conn

    quote do
      import Plug.Conn, except: unquote(calls)
      import Temper.Plug.Conn, only: unquote(calls), warn: false
    end
  end

  defp redirect({:require, meta, [{:__aliases__, m, [:Plug, :Router, :Utils]}, opts]}, "router/utils") do
    {:require, meta, [{:__aliases__, m, [:Temper, :Plug, :Router, :Utils]}, opts]}
  end

  defp redirect(form, suite) do
    Macro.prewalk(form, fn
      {:__aliases__, meta, [:Plug, :BasicAuth]} when suite == "basic_auth" ->
        {:__aliases__, meta, [:Temper, :Plug, :BasicAuth]}

      {:__aliases__, meta, [:Plug, :SSL]} when suite == "ssl" ->
        {:__aliases__, meta, [:Temper, :Plug, :SSL]}

      {:__aliases__, meta, [:Plug, :Static]} when suite == "static" ->
        {:__aliases__, meta, [:Temper, :Plug, :Static]}

      {:__aliases__, meta, [:Plug, :Builder]} when suite in ["builder", "logger", "telemetry", "static"] ->
        {:__aliases__, meta, [:Temper, :Plug, :Builder]}

      # The nested router also imports the host connection in the host profile.
      {:send_resp, meta, [_, _, _] = args} when suite == "debugger" ->
        {{:., meta, [Temper.Plug.Conn, :send_resp]}, meta, args}

      {:__aliases__, meta, [:Plug, module]} when suite == "debugger" and module in [:Debugger, :Parsers, :Test, :Router] ->
        {:__aliases__, meta, [:Temper, :Plug, module]}

      {:__aliases__, meta, [:Plug, :Router]} when suite == "router" ->
        {:__aliases__, meta, [:Temper, :Plug, :Router]}

      {:__aliases__, meta, [:Plug, :Test]} when suite in ["conn", "csrf_protection", "session", "session/cookie", "adapters/test/conn", "router", "builder", "static"] ->
        {:__aliases__, meta, [:Temper, :Plug, :Test]}

      # The inspection and upgrade error assertions include the adapter module name.
      text when suite == "conn" and is_binary(text) ->
        String.replace(text, "Plug.Adapters.Test.Conn", "Temper.Plug.Adapters.Test.Conn")

      {:__aliases__, meta, [:Plug, :Adapters, :Test, :Conn]} when suite in ["conn", "adapters/test/conn"] ->
        {:__aliases__, meta, [:Temper, :Plug, :Adapters, :Test, :Conn]}

      {{:., dot, [{:__aliases__, meta, [:Plug, :Conn]}, name]}, call, args}
      when suite == "adapters/test/conn" and name in [:put_req_header, :inform, :upgrade_adapter, :get_peer_data, :get_sock_data, :get_ssl_data] ->
        {{:., dot, [{:__aliases__, meta, [:Temper, :Plug, :Conn]}, name]}, call, args}

      {:__aliases__, meta, [:Plug, :ErrorHandler]} when suite in ["error_handler", "router"] ->
        {:__aliases__, meta, [:Temper, :Plug, :ErrorHandler]}

      # The behaviour diagnostic test compiles a second router from a
      # string. Rename the behaviour in the source and expected warning.
      text when suite == "error_handler" and is_binary(text) ->
        text
        |> String.replace("use Plug.ErrorHandler", "use Temper.Plug.ErrorHandler")
        |> String.replace("@impl Plug.ErrorHandler", "@impl Temper.Plug.ErrorHandler")

      {{:., dot, [{:__aliases__, meta, parts}, name]}, call, args}
      when suite in ["conn", "parsers", "parsers/json", "logger", "static"] and parts in [[:Plug, :Conn], [:Conn]] and
             is_list(args) and
             {name, length(args)} in @conn ->
        {{:., dot, [{:__aliases__, meta, [:Temper, :Plug, :Conn]}, name]}, call, args}

      {:., dot, [{:__aliases__, meta, [:Plug]}, op]} when op in [:run, :forward] ->
        {:., dot, [{:__aliases__, meta, [:Temper, :Plug]}, op]}

      {:__aliases__, meta, [:Plug, :Upload]} when suite == "upload" ->
        {:__aliases__, meta, [:Temper, :Plug, :Upload]}

      {:__aliases__, meta, [:Plug, :CSRFProtection | rest]} when suite == "csrf_protection" ->
        {:__aliases__, meta, [:Temper, :Plug, :CSRFProtection | rest]}

      {:__aliases__, meta, [:Plug, :Session, :COOKIE]} when suite == "session/cookie" ->
        {:__aliases__, meta, [:Temper, :Plug, :Session, :COOKIE]}

      {:__aliases__, meta, [:Plug, :Session, :ETS]} when suite in ["session", "session/ets"] ->
        {:__aliases__, meta, [:Temper, :Plug, :Session, :ETS]}

      {:__aliases__, meta, [:Plug, module]} when module in [:Head, :MethodOverride, :RequestId, :RewriteOn, :Session, :Telemetry, :Logger] ->
        {:__aliases__, meta, [:Temper, :Plug, module]}

      {:__aliases__, meta, [:Plug, :Parsers]} when suite in ["parsers", "parsers/json"] ->
        {:__aliases__, meta, [:Temper, :Plug, :Parsers]}

      {:__aliases__, meta, [:Plug, :Conn, :Query]} when suite in ["conn/query", "parsers"] ->
        {:__aliases__, meta, [:Temper, :Plug, :Conn, :Query]}

      {:__aliases__, meta, [:Plug, :Conn, :Adapter]} when suite == "conn/adapter" ->
        {:__aliases__, meta, [:Temper, :Plug, :Conn, :Adapter]}

      {:__aliases__, meta, [:Plug, :Conn, :WrapperError]} when suite in ["conn/wrapper_error", "router"] ->
        {:__aliases__, meta, [:Temper, :Plug, :Conn, :WrapperError]}

      {:__aliases__, meta, [:Plug, :Conn, :Status]} ->
        {:__aliases__, meta, [:Temper, :Plug, :Conn, :Status]}

      {:__aliases__, meta, [:Plug, :HTML]} ->
        {:__aliases__, meta, [:Temper, :Plug, :HTML]}

      node ->
        node
    end)
  end

  defp verify_imports!(name, mode, beam) do
    {:ok, {_, [imports: imports]}} = :beam_lib.chunks(beam, [:imports])

    {reference, generated, calls} =
      case name do
        "forward" ->
          {Plug, Temper.Plug, [forward: 4]}

        "plug" ->
          {Plug, Temper.Plug, [run: 2, run: 3]}

        "head" ->
          {Plug.Head, Temper.Plug.Head, [call: 2]}

        "debugger" ->
          {Plug.Debugger, Temper.Plug.Debugger, [render: 6, encoded_actions_for_exception: 2]}

        "debugger_router" ->
          {Plug.Debugger, Temper.Plug.Debugger, [__catch__: 5, run_action: 1]}

        "csrf_protection" ->
          {Plug.CSRFProtection, Temper.Plug.CSRFProtection,
           [init: 1, call: 2, dump_state: 0, load_state: 2, dump_state_from_session: 1,
            get_csrf_token: 0, get_csrf_token_for: 1, delete_csrf_token: 0, valid_state_and_csrf_token?: 2]}

        "logging_send" ->
          {Plug.Conn, Temper.Plug.Conn, [send_resp: 3]}

        "logging_chunked" ->
          {Plug.Conn, Temper.Plug.Conn, [send_chunked: 2]}

        "error_handler" ->
          {Plug.ErrorHandler, Temper.Plug.ErrorHandler, [__catch__: 6]}

        "logging_pipeline" ->
          {Plug.Logger, Temper.Plug.Logger, [call: 2]}

        "telemetry" ->
          {Plug.Telemetry, Temper.Plug.Telemetry, [init: 1]}

        "instrumented_pipeline" ->
          {Plug.Telemetry, Temper.Plug.Telemetry, [call: 2]}

        "basic_auth" ->
          {Plug.BasicAuth, Temper.Plug.BasicAuth,
           [basic_auth: 1, basic_auth: 2, parse_basic_auth: 1, encode_basic_auth: 2,
            request_basic_auth: 1, request_basic_auth: 2]}

        "ssl" ->
          {Plug.SSL, Temper.Plug.SSL, [init: 1, call: 2, configure: 1]}

        "rewrite_on" ->
          {Plug.RewriteOn, Temper.Plug.RewriteOn, [init: 1, call: 2]}

        "request_id" ->
          {Plug.RequestId, Temper.Plug.RequestId, [init: 1, call: 2]}

        "method_override" ->
          {Plug.MethodOverride, Temper.Plug.MethodOverride, [call: 2]}

        "html" ->
          {Plug.HTML, Temper.Plug.HTML, [html_escape: 1, html_escape_to_iodata: 1]}

        suite when suite in ["parsers", "parsers/json"] ->
          {Plug.Conn, Temper.Plug.Conn, [put_req_header: 3]}

        "dispatcher" ->
          {Plug.Parsers, Temper.Plug.Parsers, [init: 1, call: 2]}

        "parser_reader" ->
          {Plug.Conn, Temper.Plug.Conn, [read_body: 2]}

        "conn" ->
          {Plug.Conn, Temper.Plug.Conn, @conn}

        "session/store" ->
          {Plug.Session.Store, Temper.Plug.Session.Store, [get: 1]}

        "static" ->
          {Plug.Static, Temper.Plug.Static, [init: 1, call: 2]}

        "static_filter" ->
          {Plug.Static, Temper.Plug.Static, [call: 2]}

        "router" ->
          {Plug.Router, Temper.Plug.Router, [match_path: 1]}

        "router_match" ->
          {Plug.Router.Utils, Temper.Plug.Router.Utils, [decode_path_info!: 1]}

        "router/utils" ->
          {Plug.Router.Utils, Temper.Plug.Router.Utils, [split: 1, build_path_match: 2,
            normalize_method: 1, build_host_match: 1, build_path_params_match: 1]}

        "upload" ->
          {Plug.Upload, Temper.Plug.Upload, [random_file: 1, give_away: 2, terminate: 2]}

        "session/cookie" ->
          {Plug.Session.COOKIE, Temper.Plug.Session.COOKIE, [init: 1, get: 3, put: 4]}

        "cookie_pipeline" ->
          {Plug.Conn, Temper.Plug.Conn, [fetch_session: 1, put_session: 3, get_session: 2,
             configure_session: 2, send_resp: 3]}

        "cookie_helpers" ->
          {Plug.Test, Temper.Plug.Test, [conn: 2, recycle_cookies: 2]}

        "session/ets" ->
          {Plug.Session.ETS, Temper.Plug.Session.ETS, [init: 1, get: 3, put: 4, delete: 3]}

        "session" ->
          {Plug.Conn, Temper.Plug.Conn,
           [
             fetch_session: 1,
             get_session: 2,
             put_session: 3,
             delete_session: 2,
             clear_session: 1,
             configure_session: 2,
             fetch_cookies: 1,
             get_resp_cookies: 1,
             send_resp: 3
           ]}

        "conn/cookies" ->
          {Plug.Conn.Cookies, Temper.Plug.Conn.Cookies, [decode: 1, encode: 1, encode: 2]}

        "conn/utils" ->
          {Plug.Conn.Utils, Temper.Plug.Conn.Utils,
           [token: 1, list: 1, params: 1, media_type: 1, content_type: 1]}

        "conn/query" ->
          {Plug.Conn.Query, Temper.Plug.Conn.Query,
           [
             encode: 1,
             encode: 2,
             decode: 1,
             decode_init: 0,
             decode_each: 2,
             decode_done: 1,
             decode_done: 2
           ]}

        "adapters/test/conn" ->
          {Plug.Adapters.Test.Conn, Temper.Plug.Adapters.Test.Conn, [conn: 4, push: 3]}

        "conn_helpers" ->
          {Plug.Test, Temper.Plug.Test, [conn: 2, conn: 3, sent_resp: 1, sent_informs: 1,
            sent_upgrades: 1, put_http_protocol: 2, put_req_cookie: 3, delete_req_cookie: 2, recycle_cookies: 2]}

        "session_helpers" ->
          {Plug.Test, Temper.Plug.Test, [conn: 2, init_test_session: 2, recycle_cookies: 2]}

        "conn_setup" ->
          {Plug.Adapters.Test.Conn, Temper.Plug.Adapters.Test.Conn, [conn: 4]}

        "test_helpers" ->
          {Plug.Test, Temper.Plug.Test, [conn: 2, conn: 3, sent_informs: 1, sent_upgrades: 1,
            put_peer_data: 2, put_sock_data: 2, put_ssl_data: 2]}

        "test_metadata" ->
          {Plug.Conn, Temper.Plug.Conn, [put_req_header: 3, inform: 3, upgrade_adapter: 3,
            get_peer_data: 1, get_sock_data: 1, get_ssl_data: 1]}

        "conn/adapter" ->
          {Plug.Conn.Adapter, Temper.Plug.Conn.Adapter, [conn: 5]}

        "conn/wrapper_error" ->
          {Plug.Conn.WrapperError, Temper.Plug.Conn.WrapperError, [reraise: 4]}

        "conn/status" ->
          {Plug.Conn.Status, Temper.Plug.Conn.Status, [code: 1, reason_atom: 1, reason_phrase: 1]}
      end

    if name == "csrf_protection" do
      for {reference, generated, calls} <- [
            {Plug.Session, Temper.Plug.Session, [call: 2]},
            {Plug.Conn, Temper.Plug.Conn, [fetch_session: 1, put_session: 3, get_session: 2, send_resp: 3]},
            {Plug.Test, Temper.Plug.Test, [conn: 2, recycle_cookies: 2]}
          ] do
        target = if mode == "generated", do: generated, else: reference
        other = if mode == "generated", do: reference, else: generated
        for {fun, arity} <- calls do
          true = {target, fun, arity} in imports
          false = {other, fun, arity} in imports
        end
      end
    end

    if name in ["conn", "session", "session/cookie"] do
      {session, other} =
        if mode == "generated",
          do: {Temper.Plug.Session, Plug.Session},
          else: {Plug.Session, Temper.Plug.Session}

      true = {session, :init, 1} in imports
      true = {session, :call, 2} in imports
      false = Enum.any?(imports, &match?({^other, _, _}, &1))
    end

    {target, other} =
      if mode == "generated", do: {generated, reference}, else: {reference, generated}

    for {function, arity} <- calls do
      unless {target, function, arity} in imports and {other, function, arity} not in imports do
        raise "unexpected call target for #{target}.#{function}/#{arity}"
      end
    end
  end

  # A direct call to these host APIs could bypass the native pipeline or
  # send our struct to a function that only matches the upstream identity.
  defp verify_native_imports!(module, beam) do
    {:ok, {^module, [imports: imports]}} = :beam_lib.chunks(beam, [:imports])

    for {target, name, arity} <- imports,
        target in [
          Plug.Conn, Plug.Test, Plug.Router, Plug.Builder, Plug.Parsers, Plug.Upload, Plug.Session,
          Plug.Conn.AlreadySentError, Plug.Conn.CookieOverflowError, Plug.Conn.InvalidHeaderError,
          Plug.Conn.InvalidQueryError, Plug.Router.InvalidSpecError, Plug.Static.InvalidPathError
        ] do
      raise "#{inspect(module)} calls host #{inspect(target)}.#{name}/#{arity}"
    end
  end

  # Select the native struct in constructors, aliases and imported calls.
  # Redirect only exceptions enabled by the profile. Header diagnostics include the literal type.
  defp native_connection(form) do
    Macro.prewalk(form, fn
      # This is a frame describing the pinned Plug source, not a constructor.
      {:{}, meta, [{:__aliases__, _, [:Plug, :Conn]}, :unknown, 1, location]} ->
        {:{}, meta, [Plug.Conn, :unknown, 1, location]}

      {:__aliases__, meta, parts} when parts in [
        [:Plug, :Conn, :AlreadySentError],
        [:Plug, :Conn, :CookieOverflowError],
        [:Plug, :Conn, :InvalidHeaderError],
        [:Plug, :Conn, :InvalidQueryError],
        [:Plug, :Router, :InvalidSpecError],
        [:Plug, :Static, :InvalidPathError],
        [:Plug, :Conn], [:Plug, :Conn, :Unfetched], [:Plug, :Test], [:Plug, :Parsers],
        [:Plug, :Router], [:Plug, :Conn, :WrapperError], [:Plug, :Upload],
        [:Plug, :Parsers, :BadEncodingError], [:Plug, :Parsers, :ParseError],
        [:Plug, :Parsers, :RequestTooLargeError], [:Plug, :Parsers, :UnsupportedMediaTypeError]
      ] ->
        {:__aliases__, meta, [:Temper | parts]}

      "# Plug.Parsers.UnsupportedMediaTypeError at GET /" ->
        "# Temper.Plug.Parsers.UnsupportedMediaTypeError at GET /"

      "set the host header with %Plug.Conn{" <> rest ->
        "set the host header with %Temper.Plug.Conn{" <> rest

      node ->
        node
    end)
  end

  # Remote captures are BEAM literals, absent from the direct import table.
  defp check_conn_capture(beam, name, arity) do
    {:beam_file, _, _, _, _, functions} = :beam_disasm.file(beam)
    captures =
      for {:function, :call, 2, _, code} <- functions,
          {:move, {:literal, fun}, _} <- code,
          is_function(fun, arity),
          {:name, name} == Function.info(fun, :name),
          do: Function.info(fun, :module)

    true = {:module, Temper.Plug.Conn} in captures
    false = {:module, Plug.Conn} in captures
  end

  def run(root, profile, work) when profile in ["reference", "generated", "connection", "replacement"] do
    native = profile == "connection"
    mode = if native, do: "generated", else: profile
    # SSLTest creates files at relative Mix paths and StaticTest writes
    # inside Application.app_dir(:plug). Both must see the same scratch app.
    sandbox = Path.expand("fixtures-#{profile}", work)
    fixture = Path.join(sandbox, "_build/test/lib/plug")
    ebin = Path.join(fixture, "ebin")
    File.mkdir_p!(ebin)
    true = Code.prepend_path(ebin)
    ^fixture = Application.app_dir(:plug)
    # The Debugger reads these pinned source lines relative to the test cwd.
    read!(root, "lib/plug/conn.ex", sandbox)

    # Plug's test config overrides 418 and adds 998. Recompile the pinned
    # reference in this isolated VM because Hex ships the default config.
    Application.put_env(:plug, :statuses, %{
      418 => "Totally not a teapot",
      998 => "Not An RFC Status Code"
    })

    if profile == "replacement" do
      # Leave the generated status module in place. The consumer compiled
      # it with the upstream test overrides. No reference BEAM may supply it.
      modules = Application.spec(:plug, :modules)
      true = Temper.Middleware in modules
      true = Plug.Conn.Status in modules
      true = Plug.Conn in modules
      {Plug.Conn, beam, _} = :code.get_object_code(Plug.Conn)
      {:ok, {Plug.Conn, [imports: calls]}} = :beam_lib.chunks(beam, [:imports])
      true = {Temper.Middleware, :query_length_error, 4} in calls
      {Plug.Parsers, parsers, _} = :code.get_object_code(Plug.Parsers)
      {:ok, {Plug.Parsers, [imports: parser_calls]}} = :beam_lib.chunks(parsers, [:imports])
      true = {Temper.Middleware, :resolve_parser, 7} in parser_calls
      root_dir = Path.dirname(:code.which(Temper.Middleware))
      for module <- modules do
        ^root_dir = Path.dirname(:code.which(module))
      end
      "Totally not a teapot" = Plug.Conn.Status.reason_phrase(418)
      "Not An RFC Status Code" = Plug.Conn.Status.reason_phrase(998)
    else
      {path, status} = read!(root, "lib/plug/conn/status.ex")
      previous = Code.get_compiler_option(:ignore_module_conflict)

      try do
        Code.put_compiler_option(:ignore_module_conflict, true)
        [{Plug.Conn.Status, beam}] = Code.compile_quoted(status, path)
        # The Elixir type checker reads BEAM exports from disk. Give it
        # the same custom return types as the module in this VM.
        File.write!(Path.join(work, "Elixir.Plug.Conn.Status.beam"), beam)
        true = Code.prepend_path(work)
      after
        Code.put_compiler_option(:ignore_module_conflict, previous)
      end
    end

    if mode == "generated" do
      modules =
        if native do
          :ok = Application.load(:temper_middleware)
          for module <- Application.spec(:temper_middleware, :modules) do
            {:module, ^module} = Code.ensure_loaded(module)
            {^module, beam, _} = :code.get_object_code(module)
            verify_native_imports!(module, beam)
            {module, beam}
          end
        else
          Code.require_file("temper.out/elixir/middleware/lib/main.ex", __DIR__)
          Code.require_file("temper.out/elixir/middleware/lib/bindings.ex", __DIR__)
        end

      for target <- [Temper.Plug.Telemetry, Temper.Plug.Logger] do
        {_, beam} = List.keyfind(modules, target, 0)
        {:ok, {_, [imports: calls]}} = :beam_lib.chunks(beam, [:imports])
        true = {Temper.Middleware, :instrument, 4} in calls
        check_conn_capture(beam, :register_before_send, 2)
        false = Enum.any?(calls, fn {mod, _, _} -> mod in [Plug.Telemetry, Plug.Logger, Plug.Conn] end)

        if target == Temper.Plug.Logger do
          true = {Temper.Middleware, :log_response, 3} in calls
        else
          true = {:telemetry, :execute, 3} in calls
        end
      end

      {_, handler} = List.keyfind(modules, Temper.Plug.ErrorHandler, 0)
      {:ok, {_, [imports: handler_calls]}} = :beam_lib.chunks(handler, [:imports])
      true = {Temper.Middleware, :error_response, 6} in handler_calls
      true = {Temper.Plug.Conn, :put_status, 2} in handler_calls
      true = {:erlang, :raise, 3} in handler_calls
      false = Enum.any?(handler_calls, &match?({Plug.ErrorHandler, _, _}, &1))

      {_, wrapper} = List.keyfind(modules, Temper.Plug.Conn.WrapperError, 0)
      {:ok, {_, [imports: wrapper_calls]}} = :beam_lib.chunks(wrapper, [:imports])
      true = {Temper.Middleware, :exception_for_reraise, 6} in wrapper_calls
      true = {:erlang, :raise, 3} in wrapper_calls
      false = Enum.any?(wrapper_calls, &match?({Plug.Conn.WrapperError, _, _}, &1))

      {_, auth} = List.keyfind(modules, Temper.Plug.BasicAuth, 0)
      {:ok, {_, [imports: auth_calls]}} = :beam_lib.chunks(auth, [:imports])
      for {mod, functions} <- [
            {Temper.Middleware, [basic_access: 7, basic_challenge: 1, basic_credentials: 2, basic_header: 3]},
            {Plug.Crypto, [secure_compare: 2]},
            {Temper.Plug.Conn, [get_req_header: 2, put_resp_header: 3, resp: 3, halt: 1]}
          ], {fun, arity} <- functions do
        true = {mod, fun, arity} in auth_calls
      end
      false = Enum.any?(auth_calls, fn {mod, _, _} -> mod in [Plug.BasicAuth, Plug.Conn] end)

      {_, ssl} = List.keyfind(modules, Temper.Plug.SSL, 0)
      {:ok, {_, [imports: ssl_calls]}} = :beam_lib.chunks(ssl, [:imports])
      for {mod, functions} <- [
            {Temper.Middleware, [secure_request: 6, hsts_header: 3, redirect_location: 3,
              ssl_missing_option: 4, ssl_session_defaults: 1, ssl_ciphers: 1]},
            {Temper.Plug.RewriteOn, [init: 1, call: 2]},
            {Temper.Plug.Conn, [put_resp_header: 3, send_resp: 3, halt: 1]}
          ], {fun, arity} <- functions do
        true = {mod, fun, arity} in ssl_calls
      end
      false = Enum.any?(ssl_calls, fn {mod, _, _} -> mod in [Plug.SSL, Plug.RewriteOn, Plug.Conn] end)

      {_, override} = List.keyfind(modules, Temper.Plug.MethodOverride, 0)
      {:ok, {_, [imports: override_calls]}} = :beam_lib.chunks(override, [:imports])
      true = {Temper.Middleware, :method_override, 2} in override_calls
      false = Enum.any?(override_calls, &match?({Plug.MethodOverride, _, _}, &1))

      {_, rewrite} = List.keyfind(modules, Temper.Plug.RewriteOn, 0)
      {:ok, {_, [imports: rewrite_calls]}} = :beam_lib.chunks(rewrite, [:imports])
      true = {Temper.Plug.Conn, :get_req_header, 2} in rewrite_calls

      for {fun, arity} <- [rewrite_on: 3, rewrite_header: 4, rewrite_scheme: 6] do
        true = {Temper.Middleware, fun, arity} in rewrite_calls
      end

      false = Enum.any?(rewrite_calls, fn {mod, _, _} -> mod in [Plug.RewriteOn, Plug.Conn] end)
      {_, request_id} = List.keyfind(modules, Temper.Plug.RequestId, 0)
      {:ok, {_, [imports: id_calls]}} = :beam_lib.chunks(request_id, [:imports])
      true = {Temper.Middleware, :trace_request, 8} in id_calls

      check_conn_capture(request_id, :assign, 3)
      for {fun, arity} <- [get_req_header: 2, put_resp_header: 3] do
        true = {Temper.Plug.Conn, fun, arity} in id_calls
      end

      false = Enum.any?(id_calls, fn {mod, _, _} -> mod in [Plug.RequestId, Plug.Conn] end)
      {_, runner} = List.keyfind(modules, Temper.Plug, 0)
      {:ok, {_, [imports: calls]}} = :beam_lib.chunks(runner, [:imports])
      # The callback fold is specialized inside the host module. Check the
      # local recursive function as well as the absence of upstream calls.
      {:ok, {_, [locals: locals]}} = :beam_lib.chunks(runner, [:locals])
      true = {:run_steps, 3} in locals
      false = {Temper.Middleware, :run_steps, 4} in calls
      true = {Temper.Middleware, :forward_path, 3} in calls
      false = Enum.any?(calls, &match?({Plug, name, _} when name in [:run, :forward], &1))
      {dispatcher_module, dispatcher} = List.keyfind(modules, Temper.Plug.Parsers, 0)
      {:ok, {_, [imports: dispatch]}} = :beam_lib.chunks(dispatcher, [:imports])
      true = {Temper.Plug.Conn.Utils, :content_type, 1} in dispatch
      false = {Plug.Conn.Utils, :content_type, 1} in dispatch
      {_, utils} = List.keyfind(modules, Temper.Plug.Conn.Utils, 0)
      {:ok, {_, [imports: utils_calls]}} = :beam_lib.chunks(utils, [:imports])
      true = {Temper.Middleware, :media_type, 4} in utils_calls
      true = {Temper.Middleware, :invalid_utf8_message, 2} in utils_calls
      false = Enum.any?(utils_calls, &match?({Plug.Conn.Utils, _, _}, &1))
      true = {Temper.Plug.Conn, :fetch_query_params, 2} in dispatch

      for {function, arity} <- [parses_body: 1, accepts_media: 3, parser_params: 4, resolve_parser: 7] do
        true = {Temper.Middleware, function, arity} in dispatch
      end

      false = Enum.any?(dispatch, fn {mod, _, _} -> mod in [Plug.Conn, Plug.Parsers] end)

      for name <- [:urlencoded, Plug.Parsers.URLENCODED] do
        {[{Temper.Plug.Parsers.URLENCODED, _}], [], 1_000_000, true} =
          dispatcher_module.init(parsers: [name])
      end

      for name <- [:json, Plug.Parsers.JSON] do
        {[
           {Temper.Plug.Parsers.JSON,
            {{Temper.Plug.Conn, :read_body, []}, {String, :upcase, []}, []}}
         ], [], 1_000_000,
         true} =
          dispatcher_module.init(parsers: [name], json_decoder: {String, :upcase, []})
      end

      {_, json} = List.keyfind(modules, Temper.Plug.Parsers.JSON, 0)
      {:ok, {_, [imports: json_calls]}} = :beam_lib.chunks(json, [:imports])
      true = {Temper.Middleware, :accepts_json, 2} in json_calls
      true = {Temper.Middleware, :json_params, 4} in json_calls
      false = Enum.any?(json_calls, fn {mod, _, _} -> mod in [Plug.Conn, Plug.Parsers.JSON] end)

      for name <- [:multipart, Plug.Parsers.MULTIPART] do
        {[
           {Temper.Plug.Parsers.MULTIPART,
            {{Temper.Plug.Parsers.MULTIPART, :multipart_to_params, _}, _, _, _}}
         ], [], 1_000_000,
         true} =
          dispatcher_module.init(parsers: [name])
      end

      {_, static} = List.keyfind(modules, Temper.Plug.Static, 0)
      {:ok, {_, [imports: static_calls]}} = :beam_lib.chunks(static, [:imports])
      for {fun, arity} <- [static_path: 5, invalid_static_segment: 1, static_delimiter: 1,
                           static_cache: 6, static_range: 6, static_variant: 5] do
        true = {Temper.Middleware, fun, arity} in static_calls
      end
      for {fun, arity} <- [get_req_header: 2, put_resp_header: 3, send_file: 3,
                           send_file: 5, send_resp: 3, halt: 1] do
        true = {Temper.Plug.Conn, fun, arity} in static_calls
      end
      true = {Temper.Plug.Router.Utils, :split, 1} in static_calls
      false = Enum.any?(static_calls, &match?({Plug.Static, _, _}, &1))

      {_, builder} = List.keyfind(modules, Temper.Plug.Builder, 0)
      {:ok, {_, [imports: builder_calls]}} = :beam_lib.chunks(builder, [:imports])
      true = {Temper.Middleware, :compile_pipeline, 7} in builder_calls
      false = Enum.any?(builder_calls, &match?({Plug.Builder, _, _}, &1))

      {_, dispatch} = List.keyfind(modules, Temper.Plug.Router, 0)
      {:ok, {_, [imports: dispatch_calls]}} = :beam_lib.chunks(dispatch, [:imports])
      true = {Temper.Middleware, :route_methods, 4} in dispatch_calls
      true = {Temper.Middleware, :nested_route, 2} in dispatch_calls
      true = {Temper.Plug.Router.Utils, :build_path_clause, 2} in dispatch_calls
      true = {Temper.Plug.Conn, :put_private, 3} in dispatch_calls
      false = Enum.any?(dispatch_calls, &match?({Plug.Router, _, _}, &1))

      {_, router} = List.keyfind(modules, Temper.Plug.Router.Utils, 0)
      {:ok, {_, [imports: calls]}} = :beam_lib.chunks(router, [:imports])
      true = {Temper.Middleware, :route_segment, 5} in calls
      true = {Temper.Middleware, :route_host, 5} in calls
      true = {Temper.Middleware, :split_path, 1} in calls
      true = {Temper.Plug, :forward, 4} in calls
      false = Enum.any?(calls, &match?({Plug.Router.Utils, _, _}, &1))

      {_, upload} = List.keyfind(modules, Temper.Plug.Upload, 0)
      {:ok, {_, [imports: upload_calls]}} = :beam_lib.chunks(upload, [:imports])
      true = {Temper.Middleware, :reserve_upload, 2} in upload_calls
      true = {Temper.Middleware, :transfer_upload, 7} in upload_calls
      false = Enum.any?(upload_calls, &match?({Plug.Upload, _, _}, &1))

      {_, multipart} = List.keyfind(modules, Temper.Plug.Parsers.MULTIPART, 0)
      {:ok, {_, [imports: multipart_calls]}} = :beam_lib.chunks(multipart, [:imports])

      for call <- [
            {Temper.Plug.Upload, :random_file!, 1},
            {Temper.Middleware, :multipart_field, 4},
            {Temper.Middleware, :accepts_multipart, 2},
            {Temper.Middleware, :multipart_budget, 2},
            {Temper.Middleware, :multipart_params, 4},
            {Temper.Middleware, :read_while, 3},
            {Temper.Plug.Conn, :read_part_headers, 2},
            {Temper.Plug.Conn, :read_part_body, 2},
            {Temper.Plug.Conn.Query, :decode_each, 2},
            {Temper.Plug.Conn.Utils, :validate_utf8!, 3}
          ] do
        true = call in multipart_calls
      end

      false = {Plug.Upload, :random_file!, 1} in multipart_calls
      false =
        Enum.any?(multipart_calls, fn {mod, _, _} ->
          mod in [Plug.Conn, Plug.Conn.Query, Plug.Conn.Utils, Plug.Parsers.MULTIPART]
        end)

      {parser_module, parser} = List.keyfind(modules, Temper.Plug.Parsers.URLENCODED, 0)
      {:ok, {_, [imports: parser_calls]}} = :beam_lib.chunks(parser, [:imports])
      true = {Temper.Plug.Conn.Query, :decode, 4} in parser_calls

      false =
        Enum.any?(parser_calls, fn {mod, _, _} ->
          mod in [Plug.Conn, Plug.Conn.Query, Plug.Parsers.URLENCODED]
        end)

      {{Temper.Plug.Conn, :read_body, []}, [length: 1_000_000]} =
        parser_module.init([])

      {_, client} = List.keyfind(modules, Temper.Plug.Test, 0)
      {:ok, {_, [imports: helpers]}} = :beam_lib.chunks(client, [:imports])
      for {name, arity} <- [delete_request_cookie: 2, response_cookies: 2, init_test_session: 4] do
        true = {Temper.Middleware, name, arity} in helpers
      end
      for {name, arity} <- [fetch_cookies: 1, get_resp_cookies: 1, put_private: 3, fetch_session: 1, put_session: 3] do
        true = {Temper.Plug.Conn, name, arity} in helpers
      end
      false = Enum.any?(helpers, fn {mod, _, _} -> mod in [Plug.Test, Plug.Conn] end)

      {_, transport} = List.keyfind(modules, Temper.Plug.Adapters.Test.Conn, 0)
      {:ok, {_, [imports: callbacks]}} = :beam_lib.chunks(transport, [:imports])
      for call <- [test_params: 5, read_segment: 3, response_payload: 3, split_path: 1] do
        {name, arity} = call
        true = {Temper.Middleware, name, arity} in callbacks
      end
      true = {Temper.Plug.Conn.Query, :encode, 1} in callbacks
      true = {Temper.Plug.Conn.Query, :decode, 1} in callbacks
      false = Enum.any?(callbacks, fn {mod, _, _} -> mod in [Plug.Test, Plug.Adapters.Test.Conn, Plug.Conn.Query] end)

      {_, adapter} = List.keyfind(modules, Temper.Plug.Conn.Adapter, 0)
      {:ok, {_, [imports: construction]}} = :beam_lib.chunks(adapter, [:imports])
      true = {Temper.Middleware, :build_request, 3} in construction
      false = {Plug.Conn.Adapter, :conn, 5} in construction

      {_, resolver} = List.keyfind(modules, Temper.Plug.Session.Store, 0)
      {:ok, {_, [imports: resolution]}} = :beam_lib.chunks(resolver, [:imports])
      true = {Temper.Middleware, :resolve_store, 3} in resolution
      false = {Plug.Session.Store, :get, 1} in resolution

      {_, store} = List.keyfind(modules, Temper.Plug.Session.ETS, 0)
      {:ok, {_, [imports: store_calls]}} = :beam_lib.chunks(store, [:imports])
      true = {Temper.Middleware, :reserve_counted, 3} in store_calls
      true = {Temper.Middleware, :load_record, 3} in store_calls
      true = {Temper.Middleware, :save_record, 3} in store_calls
      true = {:ets, :insert_new, 2} in store_calls
      false = Enum.any?(store_calls, &match?({Plug.Session.ETS, _, _}, &1))

      {_, debugger} = List.keyfind(modules, Temper.Plug.Debugger, 0)
      {:ok, {_, [imports: debug_calls]}} = :beam_lib.chunks(debugger, [:imports])
      for {name, arity} <- [debugger_catch: 5, debugger_html: 1, debugger_markdown: 10, debugger_reference: 3, debugger_snippet: 1, debugger_actions: 3, debugger_return_path: 4] do
        true = {Temper.Middleware, name, arity} in debug_calls
      end
      for {module, function, arity} <- [
        {Temper.Plug.Conn, :put_resp_header, 3},
        {Temper.Plug.Conn, :halt, 1},
        {Temper.Plug.Parsers, :init, 1},
        {Temper.Plug.Parsers, :call, 2},
        {Temper.Plug.Exception, :actions, 1},
        {Plug.Crypto, :sign, 3},
        {Plug.Crypto, :verify, 3}
      ] do
        true = {module, function, arity} in debug_calls
      end
      true = {Temper.Plug.Conn, :send_resp, 3} in debug_calls
      true = {Temper.Plug.Exception, :status, 1} in debug_calls
      false = Enum.any?(debug_calls, fn {module, _, _} -> module in [Plug.Debugger, Plug.Parsers] end)

      {_, csrf} = List.keyfind(modules, Temper.Plug.CSRFProtection, 0)
      {:ok, {_, [imports: csrf_calls]}} = :beam_lib.chunks(csrf, [:imports])
      for {name, arity} <- [csrf_request: 8, csrf_response: 7, csrf_host: 3] do
        true = {Temper.Middleware, name, arity} in csrf_calls
      end
      for {name, arity} <- [register_before_send: 2, get_session: 2, put_session: 3,
                            delete_session: 2, clear_session: 1, configure_session: 2,
                            get_req_header: 2, get_resp_header: 2] do
        true = {Temper.Plug.Conn, name, arity} in csrf_calls
      end
      true = {Plug.Crypto.MessageVerifier, :verify, 2} in csrf_calls
      true = {Temper.Middleware, :csrf_state, 2} in csrf_calls
      true = {Temper.Middleware, :csrf_token, 4} in csrf_calls
      true = {Plug.Crypto, :mask, 2} in csrf_calls
      true = {Plug.Crypto, :masked_compare, 3} in csrf_calls
      true = {Plug.Crypto.KeyGenerator, :generate, 2} in csrf_calls
      true = {Plug.Crypto.MessageVerifier, :sign, 2} in csrf_calls
      true = {Temper.Middleware, :csrf_session_size, 1} in csrf_calls
      true = {Temper.Middleware, :csrf_session_key, 0} in csrf_calls
      true = {:crypto, :strong_rand_bytes, 1} in csrf_calls
      false = Enum.any?(csrf_calls, &match?({Plug.CSRFProtection, _, _}, &1))

      {_, cookie_store} = List.keyfind(modules, Temper.Plug.Session.COOKIE, 0)
      {:ok, {_, [imports: cookie_calls]}} = :beam_lib.chunks(cookie_store, [:imports])
      for call <- [{Temper.Middleware, :read_decoded_cookie, 5},
                   {Temper.Middleware, :serialize_cookie, 4},
                   {Plug.Crypto, :non_executable_binary_to_term, 1},
                   {Plug.Crypto.MessageVerifier, :verify, 2},
                   {Plug.Crypto.MessageEncryptor, :decrypt, 3}] do
        true = call in cookie_calls
      end
      false = Enum.any?(cookie_calls, &match?({Plug.Session.COOKIE, _, _}, &1))

      {_, middleware} = List.keyfind(modules, Temper.Plug.Session, 0)
      {:ok, {_, [imports: session_calls]}} = :beam_lib.chunks(middleware, [:imports])
      true = {Temper.Middleware, :load_session, 4} in session_calls
      true = {Temper.Middleware, :commit_session, 10} in session_calls
      true = {Temper.Plug.Session.Store, :get, 1} in session_calls
      false = {Plug.Session.Store, :get, 1} in session_calls
      false = Enum.any?(session_calls, fn {mod, _, _} -> mod in [Plug.Conn, Plug.Session] end)
      {_, sender} = List.keyfind(modules, Temper.Plug.Conn, 0)
      {:ok, {_, [imports: imports]}} = :beam_lib.chunks(sender, [:imports])
      {:ok, {_, [locals: reader_locals]}} = :beam_lib.chunks(sender, [:locals])
      true = {:scan_part, 7} in reader_locals
      true = {:refill_part, 7} in reader_locals
      false = {Temper.Middleware, :read_while, 3} in imports
      true = {Temper.Plug.Conn.Utils, :content_type, 1} in imports
      true = {Temper.Plug.Multipart, :parse_headers, 2} in imports
      true = {Temper.Plug.Multipart, :parse_body, 2} in imports
      false = Enum.any?(imports, &match?({:plug_multipart, _, _}, &1))

      {_, scanner} = List.keyfind(modules, Temper.Plug.Multipart, 0)
      {:ok, {_, [imports: scan_calls]}} = :beam_lib.chunks(scanner, [:imports])
      false = {Temper.Middleware, :multipart_body, 8} in scan_calls
      true = {Temper.Middleware, :multipart_headers, 11} in scan_calls
      true = {Temper.Middleware, :multipart_frame, 6} in scan_calls
      true = {Temper.Middleware, :multipart_content, 5} in scan_calls
      true = {Temper.Middleware, :multipart_parameter, 6} in scan_calls
      true = {Temper.Middleware, :multipart_form, 5} in scan_calls
      true = {Temper.Middleware, :multipart_boundary, 1} in scan_calls
      true = {:binary, :match, 3} in scan_calls
      false = Enum.any?(scan_calls, &match?({:plug_multipart, _, _}, &1))

      false =
        Enum.any?(
          imports,
          &match?({Plug.Conn, op, _} when op in [:read_part_headers, :read_part_body], &1)
        )

      true = {Temper.Middleware, :query_length_error, 4} in imports
      true = {Temper.Middleware, :query_params, 2} in imports
      true = {Temper.Plug.Conn.Query, :decode, 4} in imports
      false = {Plug.Conn.Query, :decode, 4} in imports
      {_, query} = List.keyfind(modules, Temper.Plug.Conn.Query, 0)
      {:ok, {_, [imports: query_calls]}} = :beam_lib.chunks(query, [:imports])
      true = {Temper.Middleware, :query_fields, 5} in query_calls
      true = {Temper.Middleware, :query_pairs, 3} in query_calls
      true = {Temper.Plug.Conn.Utils, :validate_utf8!, 3} in query_calls
      false = {Plug.Conn.Utils, :validate_utf8!, 3} in query_calls
      true = {Temper.Middleware, :query_path, 1} in query_calls
      true = {Temper.Middleware, :query_insert, 10} in query_calls
      true = {Temper.Middleware, :query_finish, 8} in query_calls
      false = Enum.any?(query_calls, &match?({Plug.Conn.Query, _, _}, &1))
      true = {Temper.Middleware, :inform_action, 7} in imports
      true = {Temper.Middleware, :push_action, 6} in imports
      true = {MIME, :from_path, 1} in imports
      true = {Task, :async, 1} in imports
      true = {Task, :await, 2} in imports
      false = Enum.any?(imports, &match?({Plug.Conn, op, _}
        when op in [:push, :push!, :async_assign, :await_assign], &1))
      false = {Temper.Middleware, :upgrade_adapter, 6} in imports
      false = {Temper.Middleware, :query_adapter, 2} in imports
      false = {Temper.Middleware, :read_body, 5} in imports
      true = {Temper.Middleware, :invalid_header_key, 1} in imports
      true = {Temper.Middleware, :invalid_header_value, 1} in imports
      true = {Temper.Middleware, :cookie_options, 4} in imports
      true = {Temper.Middleware, :cookie_wire, 7} in imports
      true = {Temper.Middleware, :update_cookies, 8} in imports
      true = {Temper.Middleware, :store_session, 5} in imports
      true = {Temper.Middleware, :session_action, 5} in imports
      false = {Plug.Conn, :get_session, 1} in imports
      true = {Temper.Middleware, :request_cookies, 1} in imports
      true = {Temper.Middleware, :resolve_cookies, 8} in imports
      false = {Temper.Middleware, :read_cookie_values, 6} in imports
      true = {Temper.Middleware, :response_cookies, 2} in imports
      false = {Plug.Conn.Cookies, :decode, 1} in imports
      true = {Temper.Middleware, :set_entry, 3} in imports
      true = {Temper.Middleware, :remove_entry, 2} in imports
      true = {Temper.Middleware, :merge_entries, 2} in imports
      true = {Temper.Middleware, :prepend_headers, 2} in imports
      true = {Temper.Middleware, :put_header, 3} in imports
      true = {Temper.Middleware, :content_type, 2} in imports
      true = {Temper.Middleware, :invalid_file_path, 1} in imports
      true = {Temper.Middleware, :updated_header_value, 4} in imports

      false =
        Enum.any?(imports, fn {mod, fun, arity} -> mod == Plug.Conn and {fun, arity} in @conn end)

      true = {Temper.Plug.Conn.Cookies, :encode, 2} in imports
      false = {Plug.Conn.Cookies, :encode, 2} in imports
      {_, encoder} = List.keyfind(modules, Temper.Plug.Conn.Cookies, 0)
      {:ok, {_, [imports: cookie_calls]}} = :beam_lib.chunks(encoder, [:imports])
      true = {Temper.Middleware, :decode_cookies, 1} in cookie_calls
      true = {Temper.Middleware, :encode_cookie, 9} in cookie_calls
      true = {Temper.Middleware, :cookie_expiry, 8} in cookie_calls
      false = Enum.any?(cookie_calls, &match?({Plug.Conn.Cookies, _, _}, &1))
      true = {Temper.Plug.Conn.Status, :code, 1} in imports
      false = {Plug.Conn.Status, :code, 1} in imports
    end

    {path, helper} = read!(root, "test_helper")
    {:ok, _} = Plug.Crypto.Application.start(:normal, [])
    {:ok, _} = Plug.Application.start(:normal, [])
    if mode == "generated" do
      if native do
        true = Inspect.Temper.Plug.Conn in Application.spec(:temper_middleware, :modules)
        true = is_struct(apply(Temper.Plug.Test, :conn, [:get, "/"]), Temper.Plug.Conn)
      else
        Code.require_file("temper.out/elixir/middleware/lib/application.ex", __DIR__)
      end
      {:ok, _} = apply(Temper.Plug.Application, :start, [:normal, []])
    end
    ExUnit.start(autorun: false)
    Code.compile_quoted(helper, path)

    suites = [
      "head",
      "method_override",
      "request_id",
      "rewrite_on",
      "basic_auth",
      "ssl",
      "telemetry",
      "logger",
      "error_handler",
      "html",
      "conn",
      "session",
      "csrf_protection",
      "debugger",
      "session/ets",
      "session/cookie",
      "upload",
      "router/utils",
      "router",
      "builder",
      "static",
      "adapters/test/conn",
      "conn/adapter",
      "conn/wrapper_error",
      "conn/status",
      "conn/cookies",
      "conn/query",
      "conn/utils",
      "parsers",
      "parsers/json",
      "plug"
    ]

    sources = for name <- suites do
      source = if name == "plug", do: "plug_test", else: "plug/#{name}_test"
      {name, source}
    end

    expected = Enum.map(sources, fn {_, source} -> "test/#{source}.exs" end)
    files = Path.wildcard(Path.join(root, "test/**/*_test.exs")) |> Enum.map(&Path.relative_to(&1, root))
    unless Enum.sort(expected) == Enum.sort(files) do
      raise "Plug test inventory mismatch. Uncovered #{inspect(files -- expected)}, missing #{inspect(expected -- files)}"
    end

    counts =
      for {name, source} <- sources do
        {path, quoted} = read!(root, source, if(name == "debugger", do: sandbox))

        definition =
          if name == "telemetry" do
            {:__block__, _, [startup, definition]} = quoted
            Code.eval_quoted(startup)
            definition
          else
            quoted
          end

        {:defmodule, meta, [module, [do: {:__block__, block, forms}]]} = definition

        # The upload suite calls the shared upload service’s termination callback.
        # Running that cleanup beside multipart parsing can delete another
        # test's files between reservation and open. Debugger mutates PLUG_EDITOR.
        forms =
          if name in ["upload", "debugger"] do
            [{:use, m, [{:__aliases__, _, [:ExUnit, :Case]} = exunit, [async: true]]} | rest] = forms
            [{:use, m, [exunit, [async: false]]} | rest]
          else
            forms
          end

        selected =
          Enum.map(forms, fn
            {:doctest, meta, _} when name == "session" ->
              {:doctest_file, meta, [store_examples(root, mode, work)]}

            {:doctest, meta, _} when name == "router/utils" ->
              {:doctest_file, meta, [router_examples(root, mode, work)]}

            {:doctest, meta, _} when name == "conn/utils" ->
              {:doctest_file, meta, [utils_examples(root, work)]}

            {:doctest, meta, _} when name == "conn/query" ->
              {:doctest_file, meta, [query_examples(root, mode, work)]}

            {:doctest, meta, _} when name == "conn/cookies" ->
              {:doctest_file, meta, [cookie_examples(root, work)]}

            {:doctest, meta, _} when name == "html" ->
              {:doctest_file, meta, [html_examples(root, mode, work)]}

            form ->
              form
          end)

        forms =
          cond do
            native -> Enum.map(selected, &redirect(native_connection(&1), name))
            mode == "generated" -> Enum.map(selected, &redirect(&1, name))
            true -> selected
          end

        modules =
          Code.compile_quoted(
            {:defmodule, meta, [module, [do: {:__block__, block, forms}]]},
            path
          )

        {:__aliases__, _, parts} = module
        {compiled, beam} = List.keyfind(modules, Module.concat(parts), 0)
        if native do
          for {target, bytes} <- modules, do: verify_native_imports!(target, bytes)
        end

        case name do
          "builder" ->
            {_, sample} = List.keyfind(modules, Module.concat(compiled, Sample), 0)
            {:ok, {_, [imports: calls]}} = :beam_lib.chunks(sample, [:imports])
            assign = if mode == "generated", do: Temper.Plug.Conn, else: Plug.Conn
            true = {assign, :assign, 3} in calls
            true = {Module.concat(compiled, Module), :call, 2} in calls
            false = Enum.any?(calls, &match?({Temper.Middleware, :compile_pipeline, _}, &1))

          "debugger" ->
            verify_imports!(name, mode, beam)
            for child <- [Router, StyledRouter] do
              {_, router} = List.keyfind(modules, Module.concat(compiled, child), 0)
              verify_imports!("debugger_router", mode, router)
            end

          "error_handler" ->
            {_, router} = List.keyfind(modules, Module.concat(compiled, Router), 0)
            verify_imports!(name, mode, router)
            {:ok, {_, [imports: calls]}} = :beam_lib.chunks(router, [:imports])
            sender = if mode == "generated", do: Temper.Plug.Conn, else: Plug.Conn
            true = {sender, :send_resp, 3} in calls

          "logger" ->
            for pipeline <- [MyPlug, MyChunkedPlug, MyDebugLevelPlug] do
              {_, bytes} = List.keyfind(modules, Module.concat(compiled, pipeline), 0)
              verify_imports!("logging_pipeline", mode, bytes)
              delivery = if pipeline == MyChunkedPlug, do: "logging_chunked", else: "logging_send"
              verify_imports!(delivery, mode, bytes)
            end

          _ ->
            verify_imports!(name, mode, beam)
        end

        if name == "static" do
          {_, filter} = List.keyfind(modules, Module.concat(compiled, FilterPlug), 0)
          verify_imports!("static_filter", mode, filter)
        end

        if name == "router" do
          for pipeline <- [Sample, Forward, Reforward] do
            {_, bytes} = List.keyfind(modules, Module.concat(compiled, pipeline), 0)
            verify_imports!("router_match", mode, bytes)
            verify_imports!("error_handler", mode, bytes)
            if pipeline != Forward, do: verify_imports!("forward", mode, bytes)
            if mode == "generated" do
              {:ok, {_, [imports: calls]}} = :beam_lib.chunks(bytes, [:imports])
              true = {Temper.Plug.Router, :__put_route__, 3} in calls
              true = {Temper.Plug.Conn.WrapperError, :reraise, 4} in calls
              true = {:telemetry, :span, 3} in calls
              false = Enum.any?(calls, &match?({Plug.Router, _, _}, &1))
            end
          end
        end

        if name == "telemetry" do
          for pipeline <- [MyPlug, MyNoSendPlug, MyCrashingPlug] do
            {_, bytes} = List.keyfind(modules, Module.concat(compiled, pipeline), 0)
            verify_imports!("instrumented_pipeline", mode, bytes)
          end
        end

        if name in ["parsers", "parsers/json"] do
          {_, reader} = List.keyfind(modules, Module.concat(compiled, BodyReader), 0)
          verify_imports!("parser_reader", mode, reader)

          verify_imports!("dispatcher", mode, beam)
        end

        if name == "conn" do
          verify_imports!("conn_helpers", mode, beam)
          verify_imports!("conn_setup", mode, beam)
        end

        if name == "adapters/test/conn" do
          verify_imports!("test_helpers", mode, beam)
          verify_imports!("test_metadata", mode, beam)
        end

        if name == "session/cookie" do
          verify_imports!("cookie_pipeline", mode, beam)
          verify_imports!("cookie_helpers", mode, beam)
        end

        if name == "session" do
          verify_imports!("session/store", mode, beam)
          verify_imports!("session_helpers", mode, beam)
        end

        if name == "plug" do
          {_, forward} = List.keyfind(modules, PlugTest.Forward, 0)
          verify_imports!("forward", mode, forward)
        end

        count = length(compiled.__ex_unit__().tests)
        IO.puts("#{profile} #{name} #{count} tests")
        count
      end

    [3, 8, 7, 13, 10, 35, 5, 5, 5, 8, 135, 15, 27, 36, 4, 20, 4, 25, 51, 7, 45, 18, 1, 2, 12, 16, 29, 41, 32, 16, 6] = counts
    %{total: total, failures: 0, skipped: 0, excluded: 0} = File.cd!(sandbox, fn -> ExUnit.run() end)
    true = total == Enum.sum(counts)
  end
end

[root, mode, work] = System.argv()
Upstream.run(root, mode, work)
