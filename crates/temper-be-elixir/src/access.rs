//! Access implementations for markers whose keys cannot be read or updated.
//! The formatter stays in Temper. Elixir owns the native key and error.
use super::check_name;
use temper_tmpl::TypeId;

// The first operation is the primary export. Use this same table to
// reserve the other definitions before combining bindings in a module.
const OPERATIONS: [(&str, Option<&str>); 4] = [
    ("fetch", None),
    ("get", Some("_default")),
    ("get_and_update", Some("_fun")),
    ("pop", None),
];

pub(super) fn additional() -> Vec<(&'static str, usize)> {
    let mut definitions = vec![
        ("__struct__", 0),
        ("__struct__", 1),
        ("raise_access_error", 3),
    ];
    definitions.extend(
        OPERATIONS[1..]
            .iter()
            .map(|&(operation, extra)| (operation, 2 + usize::from(extra.is_some()))),
    );
    definitions
}

pub(super) fn emit(
    field: Option<&str>,
    target: &str,
    params: &[TypeId],
    result: TypeId,
) -> Result<(String, usize, String), String> {
    if params
        != [
            TypeId::STRING,
            TypeId::STRING,
            TypeId::STRING,
            TypeId::BOOLEAN,
        ]
        || result != TypeId::STRING
    {
        let kind = if field.is_some() {
            "Access error"
        } else {
            "unfetched"
        };
        return Err(format!(
            "expected {kind} formatter (String, String, String, Boolean): String"
        ));
    }
    let field = field.unwrap_or("aspect");
    check_name(field).map_err(|_| format!("invalid Access field {field:?}"))?;
    let mut code = format!(
        "defstruct [:{field}]\n@type t :: %__MODULE__{{{field}: atom()}}\n\n@behaviour Access"
    );
    for (operation, extra) in OPERATIONS {
        code.push_str("\n\n");
        // get/3 is a convenience function outside the Access behaviour.
        if operation != "get" {
            code.push_str("@impl true\n");
        }
        let tail = extra.map(|name| format!(", {name}")).unwrap_or_default();
        code.push_str(&format!(
            "def {operation}(%{{{field}: context}}, key{tail}), do: raise_access_error(\"{operation}\", context, key)"
        ));
    }
    code.push_str(&format!(
        "\n\ndefp raise_access_error(operation, context, key) do\n  raise ArgumentError,\n        {target}(operation, inspect(key), to_string(context), is_atom(context))\nend"
    ));
    Ok((OPERATIONS[0].0.into(), 2, code))
}
