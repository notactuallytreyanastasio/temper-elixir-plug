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
) -> String {
    // The validated module alias is ASCII. Prefix applications to avoid
    // shadowing host applications such as :plug, :mix or :logger.
    let library = alias.strip_prefix("Temper.").unwrap();
    let app = naming::snake_case(library);
    let version = string(&version::respell(
        if version.is_empty() { "0.0.0" } else { version },
        Spelling::SemVer,
    ));
    let mut packages = Vec::new();
    if let Some(host) = host {
        if host.needs_plug {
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
    let deps = format!("[{}]", packages.join(", "));
    let mut applications = vec![":logger"];
    if host.is_some_and(|h| h.needs_crypto) {
        applications.push(":crypto");
    }
    if host.is_some_and(|h| h.needs_ssl) {
        applications.push(":ssl");
    }
    let applications = format!("[{}]", applications.join(", "));
    let startup = if host.is_some_and(|h| !h.children.is_empty()) {
        format!(", mod: {{TemperMix.{library}.Application, []}}")
    } else {
        String::new()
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
      app: :temper_{app},
      version: {version},
      elixir: "~> 1.18",
{consolidation}      deps: {deps}
    ]
  end

  def application, do: [extra_applications: {applications}{startup}]
end
"#
    )
}

pub fn application(alias: &str, children: &[String]) -> String {
    let library = alias.strip_prefix("Temper.").unwrap();
    let children = children.join(", ");
    format!(
        r#"defmodule TemperMix.{library}.Application do
  use Application

  @impl true
  def start(_type, _args) do
    Supervisor.start_link([{children}], strategy: :one_for_one)
  end
end
"#
    )
}
