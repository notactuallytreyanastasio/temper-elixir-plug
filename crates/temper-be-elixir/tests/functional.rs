//! Exercise Tempest's shared backend cases against Elixir and the interpreter.
use std::{collections::BTreeMap, path::Path, process::Command};
use temper_be_testkit::{self as kit, Case};

fn inventory() -> Vec<Case> {
    let groups = [
        &kit::CLASSES[..],
        &kit::NULLABLES[..],
        &kit::GENERICS[..],
        &kit::FUNCTIONS[..],
        &kit::DEFAULTS[..],
        &kit::CORE_TYPES[..],
        &kit::CONNECTED[..],
        &kit::DIVISIONS[..],
        &kit::LOOPS_AND_CLASSES[..],
        &kit::TYPING[..],
        &kit::ANY_VALUES[..],
        &kit::ERRORS[..],
        &kit::TYPE_VALUES[..],
        &kit::ASYNC[..],
        &kit::TESTS[..],
        &kit::WITH_STD[..],
        &kit::NET[..],
    ]
    .concat();
    kit::cases_with("elixir", &kit::PROGRAMS, &groups)
}

// The matrix records the first unsupported operation, never a runtime
// failure. A newly translated case must pass before it can be promoted.
fn evaluate(case: &Case, elixir: &str) -> String {
    let p = kit::program_for(case, temper_be_elixir::BACKEND.rules);
    let files = match temper_be_elixir::translate(&p) {
        Ok(files) => files,
        Err(e) => {
            let diagnostic = e
                .strip_prefix("not yet in the Elixir backend: ")
                .unwrap_or(&e);
            return diagnostic.split(" at ").next().unwrap().to_owned();
        }
    };
    assert!(case.tests.is_none(), "{} needs an ExUnit runner", case.key);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(&case.key);
    kit::write_files(
        &dir,
        files.iter().map(|f| (f.path.as_str(), f.text.as_str())),
    );
    let out = Command::new(elixir)
        .current_dir(dir.join(&p.library.name))
        .arg("run.exs")
        .output()
        .unwrap();
    let mut failures = vec![];
    kit::check_case(&mut failures, &case.key, &out, case);
    kit::assert_none(&failures);
    if case.sources.iter().any(|(path, _)| path.ends_with(".tmpl")) {
        return "pass (IR only)".into();
    }
    let (failure, logged) = kit::interpret(case);
    assert_eq!(failure.is_some(), case.fails, "{}: {failure:?}", case.key);
    // The interpreter records one string per console.log call. The fixture
    // and check_case compare stdout lines. A trailing newline in a message
    // creates a blank line before the newline added by console.log itself.
    let lines: Vec<_> = logged.iter().flat_map(|entry| entry.split('\n')).collect();
    assert_eq!(lines, case.expected, "{} interpreter log", case.key);
    "pass".into()
}

#[test]
fn shared_functional_cases() {
    kit::with_stack(|| {
        let Some(elixir) = kit::tool("ELIXIR", "elixir") else {
            return kit::missing("elixir");
        };
        let mut matrix = BTreeMap::new();
        for row in include_str!("conformance.tsv").lines() {
            let (key, expected) = row.split_once('\t').unwrap();
            assert!(matrix.insert(key, expected).is_none(), "duplicate {key}");
        }
        for path in kit::COVERED {
            assert_eq!(matrix[path.replace('/', "-").as_str()], "pass", "{path}");
        }
        let mut changes = vec![];
        let mut passed = 0;
        let mut deferred = 0;
        for case in inventory() {
            let key = case.key.as_str();
            let expected = matrix.remove(key).unwrap_or("missing from matrix");
            // The testkit opens a loopback server even for translation.
            if kit::NET.iter().any(|path| path.replace('/', "-") == key)
                && std::env::var_os("TEMPER_ELIXIR_NET").is_none()
                && expected == "core.async()"
            {
                deferred += 1;
                continue;
            }
            let actual = evaluate(&case, &elixir);
            if actual != expected {
                changes.push(format!("{key}: expected {expected}, got {actual}"));
            }
            passed += usize::from(actual == "pass");
        }
        if std::env::var_os("TEMPER_CASES").is_none() {
            assert!(matrix.is_empty(), "unknown cases: {matrix:?}");
        }
        eprintln!("{passed} interpreter and Elixir passes, {deferred} network cases deferred");
        kit::assert_none(&changes);
    });
}

#[test]
fn recovery_observes_completed_writes() {
    kit::with_stack(|| {
        let Some(elixir) = kit::tool("ELIXIR", "elixir") else {
            return kit::missing("elixir");
        };
        let source = r#"
            let recover(next: Int): Int {
                var n = 1;
                do {
                    n = next;
                    bubble();
                } orelse console.log("caught ${n}");
                n
            }
            console.log("after ${recover(7)}");
            let record(): Int { console.log("value"); 3 }
            let show(): String {
                let s: String = record();
                let absent: String = null;
                "n=${s}, absent=${absent}"
            }
            console.log(show());
        "#;
        let case = Case {
            key: "elixir-recovery".into(),
            library: "recovery".into(),
            sources: vec![("recovery/main.temper".into(), source.into())],
            dir: Default::default(),
            expected: ["caught 7", "after 7", "value", "n=3, absent=null"]
                .map(String::from)
                .into(),
            libraries: vec![],
            host_files: vec![],
            no_connected: false,
            tests: None,
            fails: false,
        };
        assert_eq!(evaluate(&case, &elixir), "pass");
    });
}

// The synchronous part of async-turns also tests lazy infinite sequences,
// generator parameters, an early break and resuming a partially read stream.
#[test]
fn generator_values() {
    kit::with_stack(|| {
        let Some(elixir) = kit::tool("ELIXIR", "elixir") else {
            return kit::missing("elixir");
        };
        let Some(mut case) = inventory().into_iter().find(|c| c.key == "async-turns") else {
            assert!(std::env::var_os("TEMPER_CASES").is_some());
            return;
        };
        case.key.push_str("-generators");
        let (_, source) = case
            .sources
            .iter_mut()
            .find(|(_, source)| source.contains("let generated<"))
            .unwrap();
        let start = source.find("    @fun export interface Tick").unwrap();
        let end = source.find("class Counter").unwrap();
        *source = source[start..end].to_string();
        case.expected.truncate(5);
        assert_eq!(evaluate(&case, &elixir), "pass");
    });
}

// Run the original parse/cast/array checks even while the full program
// needs the diagnostic producer and nullable adapters later in the file.
#[test]
fn json_array_reads() {
    kit::with_stack(|| {
        let Some(elixir) = kit::tool("ELIXIR", "elixir") else {
            return kit::missing("elixir");
        };
        let Some(mut case) = inventory()
            .into_iter()
            .find(|c| c.key == "types-json-syntax-tree")
        else {
            assert!(std::env::var_os("TEMPER_CASES").is_some());
            return;
        };
        case.key.push_str("-array-reads");
        let (_, source) = case
            .sources
            .iter_mut()
            .find(|(_, text)| text.contains("## Empty list"))
            .unwrap();
        source.truncate(source.find("## Malformed").unwrap());
        case.expected.truncate(5);
        assert_eq!(evaluate(&case, &elixir), "pass");
    });
}
