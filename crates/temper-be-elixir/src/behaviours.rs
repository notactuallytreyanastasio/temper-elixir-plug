//! Resolve Plug contracts from validated behaviour_info/1 definitions.
//! Only native connection packages opt into generated behaviour identities.
use super::Binding;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Behaviours<'a> {
    // None means multiple declarations could satisfy the same contract.
    providers: BTreeMap<&'static str, Option<&'a str>>,
}

impl<'a> Behaviours<'a> {
    pub(super) fn register(&mut self, module: &'a str, binding: &Binding) {
        let contract = match binding {
            Binding::PlugRun { .. } => "Plug",
            Binding::AdapterConn { .. } => "Plug.Conn.Adapter",
            Binding::PlugParsers { .. } => "Plug.Parsers",
            // Only a resolver selected by PlugSession reserves behaviour_info/1.
            Binding::ModuleResolver { .. } => "Plug.Session.Store",
            _ => return,
        };
        self.providers
            .entry(contract)
            .and_modify(|owner| *owner = None)
            .or_insert(Some(module));
    }

    pub(super) fn owner(&self, contract: &str) -> Option<&'a str> {
        self.providers.get(contract).copied().flatten()
    }

    // The parser provider itself implements Plug. Struct dependencies take
    // precedence over both, as the provider bodies can match on the struct.
    pub(super) fn priority(&self, module: &str) -> u8 {
        match self
            .providers
            .iter()
            .find(|(_, owner)| **owner == Some(module))
        {
            Some((&"Plug.Parsers", _)) => 3,
            Some(_) => 2,
            None => 4,
        }
    }

    pub(super) fn resolve(&self, source: &str, available: &[&str]) -> String {
        // Only rewrite complete compiler directives, including Builder's
        // quoted pair. User strings are escaped onto a single source line.
        let mut output = String::with_capacity(source.len());
        for line in source.split_inclusive('\n') {
            let target = line.trim().split_once(' ').and_then(|(directive, host)| {
                if !matches!(directive, "@behaviour" | "defoverridable") {
                    return None;
                }
                let owner = self.owner(host)?;
                // Never introduce self-references or forward compile dependencies.
                available.contains(&owner).then_some((host, owner))
            });
            if let Some((host, owner)) = target {
                output.push_str(&line.replacen(host, owner, 1));
            } else {
                output.push_str(line);
            }
        }
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_unambiguous_available_contracts_change_directives() {
        let mut contracts = Behaviours::default();
        let pipeline = Binding::PlugRun {
            module: "Temper.Pipeline".into(),
            function: "run".into(),
        };
        let source = concat!(
            "  @behaviour Plug\n",
            "  @behaviour Plug.Parsers\n",
            "  defoverridable Plug\n",
            "  def message, do: \"@behaviour Plug\"\n",
            "  defoverridable call: 2"
        );
        let available = ["Temper.Pipeline"];
        assert_eq!(contracts.resolve(source, &available), source);
        contracts.register("Temper.Pipeline", &pipeline);
        assert_eq!(contracts.resolve(source, &[]), source);
        assert_eq!(
            contracts.resolve(source, &available),
            source
                .replace("@behaviour Plug\n", "@behaviour Temper.Pipeline\n")
                .replace("defoverridable Plug\n", "defoverridable Temper.Pipeline\n")
        );
        contracts.register("Temper.Second", &pipeline);
        assert_eq!(contracts.resolve(source, &available), source);
    }
}
