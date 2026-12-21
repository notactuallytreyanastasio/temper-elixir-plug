//! A generated library can be compiled standalone or consumed as a Mix path dependency.
use crate::translate::string;
use temper_tmpl::{
    naming,
    version::{self, Spelling},
};

pub fn project(
    alias: &str,
    version: &str,
    host: Option<&crate::bindings::HostModule>,
    late_protocols: bool,
    network: bool,
    libraries: &[crate::libraries::Library],
) -> String {
    // The validated module alias is ASCII. Prefix applications to avoid
    // shadowing host applications such as :plug, :mix or :logger.
    let library = alias.strip_prefix("Temper.").unwrap();
    let replacement = host
        .and_then(|h| h.application.as_ref())
        .is_some_and(|app| app.replace_plug);
    let app = if replacement {
        "plug".to_owned()
    } else {
        format!("temper_{}", naming::snake_case(library))
    };
    let version = string(&version::respell(
        if version.is_empty() { "0.0.0" } else { version },
        Spelling::SemVer,
    ));
    let mut packages = Vec::new();
    if let Some(host) = host {
        if host.optional_plug {
            packages.push(r#"{:plug, "~> 1.18.1", optional: true}"#);
        } else if host.needs_plug {
            packages.push(r#"{:plug, "~> 1.18.1"}"#);
        }
        if host.needs_plug_crypto {
            packages.push(r#"{:plug_crypto, "~> 2.1"}"#);
        }
        if host.needs_telemetry {
            packages.push(r#"{:telemetry, "~> 1.0"}"#);
        }
        if host.needs_mime {
            packages.push(r#"{:mime, "~> 2.0"}"#);
        }
    }
    let paths: Vec<_> = libraries
        .iter()
        .map(|lib| {
            let app = naming::snake_case(lib.root.strip_prefix("Temper.").unwrap());
            format!("{{:temper_{app}, path: \"../{}\"}}", lib.name)
        })
        .collect();
    packages.extend(paths.iter().map(String::as_str));
    let deps = format!("[{}]", packages.join(", "));
    let mut applications = vec![":logger"];
    if host.is_some_and(|h| h.needs_crypto) {
        applications.push(":crypto");
    }
    if network {
        applications.push(":inets");
    }
    if network || host.is_some_and(|h| h.needs_ssl) {
        applications.push(":ssl");
    }
    if host.is_some_and(|h| h.debugger) {
        applications.push(":eex");
    }
    let applications = format!("[{}]", applications.join(", "));
    let startup = if let Some(host) = host.filter(|h| !h.children.is_empty()) {
        let module = application_module(alias, host);
        format!(", mod: {{{module}, []}}")
    } else {
        String::new()
    };
    let env = if replacement {
        ", env: [validate_header_keys_during_test: true]"
    } else {
        ""
    };
    let consolidation = if late_protocols {
        "      consolidate_protocols: Mix.env() != :test,\n"
    } else {
        ""
    };
    format!(
        r#"defmodule TemperMix.{library} do
  use Mix.Project

  def project do
    [
      app: :{app},
      version: {version},
      elixir: "~> 1.18",
{consolidation}      deps: {deps}
    ]
  end

  def application, do: [extra_applications: {applications}{startup}{env}]
end
"#
    )
}

fn application_module(alias: &str, host: &crate::bindings::HostModule) -> String {
    if let Some(config) = &host.application {
        return config.module.clone();
    }
    let library = alias.strip_prefix("Temper.").unwrap();
    format!("TemperMix.{library}.Application")
}

pub fn application(alias: &str, host: &crate::bindings::HostModule) -> String {
    let module = application_module(alias, host);
    let children = host.children.join(", ");
    let (setup, name) = if let Some(config) = &host.application {
        let keys = &config.keys;
        (
            format!(
                "    {keys} = :ets.new({keys}, [:named_table, :public, read_concurrency: true])\n"
            ),
            "name: __MODULE__, ",
        )
    } else {
        (String::new(), "")
    };
    format!(
        r#"defmodule {module} do
  use Application

  @impl true
  def start(_type, _args) do
{setup}    Supervisor.start_link([{children}], {name}strategy: :one_for_one)
  end
end
"#
    )
}
