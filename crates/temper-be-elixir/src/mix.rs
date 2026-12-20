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
    let deps = if host.is_some_and(|h| h.needs_telemetry) {
        r#"[{:plug, "~> 1.18.1"}, {:telemetry, "~> 1.0"}]"#
    } else if host.is_some_and(|h| h.needs_plug) {
        r#"[{:plug, "~> 1.18.1"}]"#
    } else {
        "[]"
    };
    let applications = if host.is_some_and(|h| h.needs_crypto) {
        "[:logger, :crypto]"
    } else {
        "[:logger]"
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

  def application, do: [extra_applications: {applications}]
end
"#
    )
}
