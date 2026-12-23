//! Generate a Mix project with optional Hex metadata.
use crate::translate::string;
use temper_tmpl::{
    naming,
    version::{self, Spelling},
};

fn mix_version(version: &str) -> String {
    string(&version::respell(
        if version.is_empty() { "0.0.0" } else { version },
        Spelling::SemVer,
    ))
}

fn sibling(lib: &crate::libraries::Library, packaged: bool) -> String {
    let app = naming::snake_case(lib.root.strip_prefix("Temper.").unwrap());
    if packaged {
        format!("{{:temper_{app}, {}}}", mix_version(&lib.version))
    } else {
        format!("{{:temper_{app}, path: \"../{}\"}}", lib.name)
    }
}

pub fn project(
    alias: &str,
    program: &temper_tmpl::Program,
    host: Option<&crate::bindings::HostModule>,
    late_protocols: bool,
    network: bool,
    libraries: &[crate::libraries::Library],
) -> Result<String, String> {
    let metadata = program
        .host
        .files
        .iter()
        .find(|file| file.path == "elixir.package.json")
        .map(|file| package_metadata(&file.text).map_err(|err| format!("{}: {err}", file.path)))
        .transpose()?;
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
    let version = mix_version(&program.library.version);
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
    let siblings: Vec<_> = libraries
        .iter()
        .map(|lib| sibling(lib, metadata.is_some()))
        .collect();
    packages.extend(siblings.iter().map(String::as_str));
    let metadata = metadata.unwrap_or_default();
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
    Ok(format!(
        r#"defmodule TemperMix.{library} do
  use Mix.Project

  def project do
    [
      app: :{app},
      version: {version},
      elixir: "~> 1.18",
{metadata}{consolidation}      deps: {deps}
    ]
  end

  def application, do: [extra_applications: {applications}{startup}{env}]
end
"#
    ))
}

fn package_metadata(text: &str) -> Result<String, String> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Package {
        description: String,
        licenses: Vec<String>,
        links: std::collections::BTreeMap<String, String>,
    }

    let package: Package = serde_json::from_str(text).map_err(|err| err.to_string())?;
    if package.description.trim().is_empty()
        || package.licenses.is_empty()
        || package.licenses.iter().any(|s| s.trim().is_empty())
        || package.links.is_empty()
        || package
            .links
            .iter()
            .any(|(key, url)| key.trim().is_empty() || url.trim().is_empty())
    {
        return Err("expected a description, licenses and links with nonempty strings".into());
    }
    let description = string(&package.description);
    let licenses = package
        .licenses
        .iter()
        .map(|s| string(s))
        .collect::<Vec<_>>()
        .join(", ");
    let links = package
        .links
        .iter()
        .map(|(label, url)| format!("{} => {}", string(label), string(url)))
        .collect::<Vec<_>>()
        .join(", ");
    Ok(format!(
        "      description: {description},\n      package: [licenses: [{licenses}], links: %{{{links}}}],\n"
    ))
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

#[cfg(test)]
mod tests {
    use super::{mix_version, package_metadata, sibling};

    #[test]
    fn packaged_siblings_follow_the_producer_version_and_local_builds_keep_paths() {
        let mut lib = crate::libraries::Library {
            name: "web-label".into(),
            root: "Temper.WebLabel".into(),
            version: "1.2.3-rc.1".into(),
        };
        assert_eq!(
            sibling(&lib, false),
            r#"{:temper_web_label, path: "../web-label"}"#
        );
        assert_eq!(sibling(&lib, true), r#"{:temper_web_label, "1.2.3-rc.1"}"#);
        lib.version.clear();
        assert_eq!(sibling(&lib, true), r#"{:temper_web_label, "0.0.0"}"#);
        assert_eq!(mix_version(""), mix_version("0.0.0"));
    }

    #[test]
    fn hex_metadata_escapes_elixir_strings_and_orders_links() {
        let actual = package_metadata(
            r##"{"description":"#{literal}\n\"demo\"","licenses":["A","B"],
                "links":{"Z":"https://z.invalid","A":"https://a.invalid/#here"}}"##,
        )
        .unwrap();
        assert_eq!(
            actual,
            r#"      description: "\#{literal}\n\"demo\"",
      package: [licenses: ["A", "B"], links: %{"A" => "https://a.invalid/\#here", "Z" => "https://z.invalid"}],
"#
        );
    }

    #[test]
    fn hex_metadata_requires_explicit_fields_and_disallows_project_overrides() {
        for invalid in [
            r#"{"description":"ok","licenses":["A"]}"#,
            r#"{"description":" ","licenses":["A"],"links":{"A":"url"}}"#,
            r#"{"description":"ok","licenses":[],"links":{"A":"url"}}"#,
            r#"{"description":"ok","licenses":[" "],"links":{"A":"url"}}"#,
            r#"{"description":"ok","licenses":["A"],"links":{}}"#,
            r#"{"description":"ok","licenses":["A"],"links":{"A":""}}"#,
            r#"{"description":"ok","licenses":["A"],"links":{"A":"url"},"app":"other"}"#,
        ] {
            assert!(package_metadata(invalid).is_err(), "{invalid}");
        }
    }
}
