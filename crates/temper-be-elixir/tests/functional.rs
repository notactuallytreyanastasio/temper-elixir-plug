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
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(&case.key);
    let dependencies = kit::libraries(case, "elixir");
    for dependency in &dependencies {
        let library = kit::program_for(dependency, temper_be_elixir::BACKEND.rules);
        let sibling = temper_be_elixir::translate(&library).unwrap();
        kit::write_files(
            &dir,
            sibling.iter().map(|f| (f.path.as_str(), f.text.as_str())),
        );
    }
    kit::write_files(
        &dir,
        files.iter().map(|f| (f.path.as_str(), f.text.as_str())),
    );
    // Shared programs can contain tests as well as a main output trace.
    if case.tests.is_some() || p.modules.iter().any(|m| !m.tests.is_empty()) {
        let mut reference = kit::interpret_tests(case).unwrap();
        let library = temper_tmpl::Tested {
            name: p.library.name.clone(),
            tests: reference.len(),
            metadata: Default::default(),
        };
        let mut actual =
            (temper_be_elixir::BACKEND.tools.unwrap().test)(&dir, &library, &[]).unwrap();
        reference.sort();
        actual.sort();
        assert_eq!(actual, reference, "{}", case.key);
        let failures: Vec<_> = actual
            .into_iter()
            .filter_map(|(name, cause)| cause.map(|msg| (name, msg)))
            .collect();
        let mut expected = case.tests.clone().unwrap_or_default();
        expected.sort();
        assert_eq!(failures, expected, "{}", case.key);
        if case.tests.is_some() {
            return "pass".into();
        }
    }
    let out = Command::new(elixir)
        .current_dir(dir.join(&p.library.name))
        .arg("run.exs")
        .output()
        .unwrap();
    let mut failures = vec![];
    kit::check_case(&mut failures, &case.key, &out, case);
    kit::assert_none(&failures);
    if !dependencies.is_empty() && std::env::var_os("TEMPER_ELIXIR_MIX").is_some() {
        let project = dir.join(&p.library.name);
        let mix = kit::tool("MIX", "mix").expect("TEMPER_ELIXIR_MIX requires Mix");
        let run = |args: &[&str]| {
            let result = Command::new(&mix)
                .current_dir(&project)
                .env("HEX_OFFLINE", "1")
                .args(args)
                .output()
                .unwrap();
            assert!(result.status.success(), "{} {args:?}: {result:?}", case.key);
            result.stdout
        };
        run(&["compile", "--warnings-as-errors"]);
        assert_eq!(
            run(&["run", "--no-compile", "run.exs"]),
            out.stdout,
            "{} Mix output",
            case.key
        );
    }
    if case.sources.iter().any(|(path, _)| path.ends_with(".tmpl")) {
        return "pass (IR only)".into();
    }
    let (failure, logged) = kit::interpret(case);
    assert_eq!(failure.is_some(), case.fails, "{}: {failure:?}", case.key);
    // The interpreter records one string per console.log call. The fixture
    // and check_case compare stdout lines. A trailing newline in a message
    // creates a blank line before the newline added by console.log itself.
    let lines: Vec<_> = logged.iter().flat_map(|entry| entry.split('\n')).collect();
    // Connected programs deliberately have different reference and host
    // results. Both traces must independently match the fixture.
    if !case.host_files.is_empty()
        && !case.no_connected
        && let Some(reference) = kit::functional_cases("interp", &kit::CONNECTED)
            .into_iter()
            .find(|candidate| candidate.key == case.key)
        && reference.expected != case.expected
    {
        assert_eq!(lines, reference.expected, "{} interpreter log", case.key);
        return "pass (host-specific)".into();
    }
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
        let mut host = 0;
        let mut deferred = 0;
        for case in inventory() {
            let key = case.key.as_str();
            let expected = matrix.remove(key).unwrap_or("missing from matrix");
            // The testkit opens a loopback server even for translation.
            if kit::NET.iter().any(|path| path.replace('/', "-") == key)
                && std::env::var_os("TEMPER_ELIXIR_NET").is_none()
            {
                deferred += 1;
                continue;
            }
            let actual = evaluate(&case, &elixir);
            if actual != expected {
                changes.push(format!("{key}: expected {expected}, got {actual}"));
            }
            passed += usize::from(actual == "pass");
            host += usize::from(actual == "pass (host-specific)");
        }
        if std::env::var_os("TEMPER_CASES").is_none() {
            assert!(matrix.is_empty(), "unknown cases: {matrix:?}");
        }
        eprintln!(
            "{passed} interpreter and Elixir passes, {host} host-specific passes, {deferred} network cases deferred"
        );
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

// Completing a pending promise queues waiters in registration order.
// Awaiting a settled promise continues in the current turn.
#[test]
fn ordered_promise_turns() {
    kit::with_stack(|| {
        let Some(elixir) = kit::tool("ELIXIR", "elixir") else {
            return kit::missing("elixir");
        };
        let source = r#"
            let gate = new PromiseBuilder<Int>();
            let ready = new PromiseBuilder<Int>();
            ready.complete(9);
            async { (): GeneratorResult<Empty> extends GeneratorFn =>
              console.log("first");
              let x = await gate.promise orelse -1;
              console.log("first got ${x}");
            }
            async { (): GeneratorResult<Empty> extends GeneratorFn =>
              console.log("second");
              let x = await gate.promise orelse -1;
              console.log("second got ${x}");
            }
            async { (): GeneratorResult<Empty> extends GeneratorFn =>
              console.log("third");
              let x = await ready.promise orelse -1;
              console.log("third got ${x}");
            }
            async { (): GeneratorResult<Empty> extends GeneratorFn =>
              gate.complete(7);
              gate.breakPromise();
              console.log("released");
            }
            console.log("scheduled");
        "#;
        let case = Case {
            key: "elixir-promise-order".into(),
            library: "order".into(),
            sources: vec![("order/main.temper".into(), source.into())],
            dir: Default::default(),
            expected: [
                "scheduled",
                "first",
                "second",
                "third",
                "third got 9",
                "released",
                "first got 7",
                "second got 7",
            ]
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

#[test]
fn host_polls_independent_promises() {
    kit::with_stack(|| {
        let Some(elixir) = kit::tool("ELIXIR", "elixir") else {
            return kit::missing("elixir");
        };
        let Some(mut case) = inventory().into_iter().find(|c| c.key == "async-turns") else {
            assert!(std::env::var_os("TEMPER_CASES").is_some());
            return;
        };
        case.key.push_str("-host");
        let (_, source) = case
            .sources
            .iter_mut()
            .find(|(_, s)| s.contains("export let later"))
            .unwrap();
        source.truncate(source.find("    @fun export interface Tick").unwrap());
        source.push_str(
            r#"
    export let pending(): Promise<Int> {
      new PromiseBuilder<Int>().promise
    }
    export let broken(): Promise<Int> {
      let pb = new PromiseBuilder<Int>();
      pb.breakPromise();
      pb.promise
    }
"#,
        );
        case.expected.clear();
        assert_eq!(evaluate(&case, &elixir), "pass");
        let project = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(&case.key)
            .join(&case.library);
        let script = r#"
          alias Temper.AsyncTurns
          {first, state} = AsyncTurns.later(%{}, 21)
          {second, state} = AsyncTurns.later(state, -8)
          {pending, state} = AsyncTurns.pending(state)
          {broken, state} = AsyncTurns.broken(state)
          {{:ok, -16}, state} = AsyncTurns.temper_poll(state, second)
          {{:ok, 42}, ^state} = AsyncTurns.temper_poll(state, first)
          {:pending, ^state} = AsyncTurns.temper_poll(state, pending)
          {:broken, ^state} = AsyncTurns.temper_poll(state, broken)
        "#;
        let output = Command::new(elixir)
            .current_dir(project)
            .args(["-r", "lib/main.ex", "-e", script])
            .output()
            .unwrap();
        assert!(
            output.status.success() && output.stderr.is_empty(),
            "{output:?}"
        );
    });
}

// A response pipeline can recover after a callback fails. The handler must
// observe completed writes through an alias without replaying the callback.
#[test]
fn response_callbacks_observe_completed_writes() {
    kit::with_stack(|| {
        let Some(elixir) = kit::tool("ELIXIR", "elixir") else {
            return kit::missing("elixir");
        };
        let source = r#"
            class Audit {
                public var count: Int = 0;
                public mark(): Int {
                    count += 1;
                    count
                }
            }
            let send(status: Int, mark: fn (): Int): Int throws Bubble {
                let n = mark();
                console.log("attempt ${n}: ${status}");
                if (status >= 500) { bubble() }
                status
            }
            let run(first: Int): Void {
                let audit = new Audit();
                let observer = audit;
                let callback: fn (): Int = fn (): Int { audit.mark() };
                let status = send(first, callback) orelse 502;
                console.log("reply ${status}: ${observer.count}");
                let next = send(204, callback) orelse 502;
                console.log("reply ${next}: ${observer.count}");
            }
            run(503);
            run(201);
            let plain = send(200, fn (): Int { 9 }) orelse 502;
            console.log("plain ${plain}");
        "#;
        let case = Case::inline(
            "responses",
            "responses/main.temper",
            source,
            [
                "attempt 1: 503",
                "reply 502: 1",
                "attempt 2: 204",
                "reply 204: 2",
                "attempt 1: 201",
                "reply 201: 1",
                "attempt 2: 204",
                "reply 204: 2",
                "attempt 9: 200",
                "plain 200",
            ]
            .map(String::from)
            .into(),
        );
        assert_eq!(evaluate(&case, &elixir), "pass");
    });
}

// An exported function keeps its host ABI while the compiler specializes
// calls from Temper that capture an object and update it across retries.
#[test]
fn exported_callbacks_preserve_captured_writes_and_native_arity() {
    kit::with_stack(|| {
        let Some(elixir) = kit::tool("ELIXIR", "elixir") else {
            return kit::missing("elixir");
        };
        let source = r#"
            class Audit {
                public var count: Int = 0;
                public mark(): Int { count += 1; count }
            }
            export let invoke(mark: fn (): Int): Int { mark() }
            let run(): Void {
                let audit = new Audit();
                let observer = audit;
                let callback: fn (): Int = fn (): Int { audit.mark() };
                let first = invoke(callback);
                let plain = invoke(fn (): Int { 42 });
                let retry = invoke(callback);
                console.log("${first} ${plain} ${retry} ${observer.count}");
            }
            run();
            run();
        "#;
        let case = Case::inline(
            "audit",
            "audit/main.temper",
            source,
            vec!["1 42 2 2".into(), "1 42 2 2".into()],
        );
        assert_eq!(evaluate(&case, &elixir), "pass");
        let output = Command::new(elixir)
            .current_dir(
                Path::new(env!("CARGO_TARGET_TMPDIR"))
                    .join(&case.key)
                    .join(&case.library),
            )
            .args([
                "-r",
                "lib/main.ex",
                "-e",
                "17 = Temper.Audit.invoke(fn -> 17 end)",
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success() && output.stderr.is_empty(),
            "{output:?}"
        );
    });
}

#[test]
fn callbacks_must_have_a_closed_calling_convention() {
    kit::with_stack(|| {
        for (visibility, extra) in [
            ("export ", "callback();"),
            ("export ", "let other = callback; other();"),
            ("export ", "invoke(fn (): Int { callback() });"),
            ("", "callback();"),
            ("", "let other = callback; other();"),
            ("", "invoke(fn (): Int { callback() });"),
        ] {
            let source = format!(
                r#"
                class Audit {{
                    public var count: Int = 0;
                    public mark(): Int {{ count += 1; count }}
                }}
                {visibility}let invoke(mark: fn (): Int): Int {{ mark() }}
                let run(): Int {{
                    let audit = new Audit();
                    let callback: fn (): Int = fn (): Int {{ audit.mark() }};
                    {extra}
                    invoke(callback)
                }}
                console.log(run().toString());
                "#
            );
            let case = Case::inline("boundary", "boundary/main.temper", source, vec![]);
            let p = kit::program_for(&case, temper_be_elixir::BACKEND.rules);
            let err = temper_be_elixir::translate(&p)
                .err()
                .unwrap_or_else(|| panic!("expected open callback for {visibility} {extra}"));
            assert!(
                err.contains("function literal requiring mutable state"),
                "{extra}: {err}"
            );
        }
    });
}

#[test]
fn callback_aliased_by_a_default_argument_cannot_change_arity() {
    kit::with_stack(|| {
        // The default can copy mark into a slot called with the public ABI.
        let source = r#"
            class Audit {
                public var count: Int = 0;
                public mark(): Int { count += 1; count }
            }
            export let invoke(mark: fn (): Int, other: fn (): Int = mark): Int {
                mark() + other()
            }
            let run(): Int {
                let audit = new Audit();
                let callback: fn (): Int = fn (): Int { audit.mark() };
                invoke(callback)
            }
            console.log(run().toString());
        "#;
        let optional = source.replace(
            "export let invoke(mark: fn (): Int,",
            "let zero(): Int { 0 }\nexport let invoke(mark: fn (): Int = zero,",
        );
        for input in [source, &optional] {
            let case = Case::inline("defaults", "defaults/main.temper", input, vec![]);
            let p = kit::program_for(&case, temper_be_elixir::BACKEND.rules);
            let err = temper_be_elixir::translate(&p)
                .expect_err("a default can alias the stateful callback");
            assert!(
                err.contains("function literal requiring mutable state"),
                "{err}"
            );
        }
    });
}

#[test]
fn response_hook_failure_preserves_order_and_short_circuits() {
    kit::with_stack(|| {
        let Some(elixir) = kit::tool("ELIXIR", "elixir") else {
            return kit::missing("elixir");
        };
        let case = Case::inline(
            "hooks",
            "hooks/main.temper",
            include_str!("response_hooks.temper"),
            [
                "failed 502: PV",
                "retry 203: PVPVF",
                "denied 401: PVPVFP",
                "defaults 204 201: PVPVFPD",
                "recovered 401: R",
                "pure 401 200 429",
            ]
            .map(String::from)
            .into(),
        );
        assert_eq!(evaluate(&case, &elixir), "pass");

        // The host can call either arity. Only a Temper bubble is recoverable.
        let script = r#"
          alias Temper.Hooks
          inc = &(&1 + 1)
          203 = Hooks.deliver(inc, inc, inc)
          207 = Hooks.deliver(inc, inc, inc, 204)
          204 = Hooks.prepare_status(fn -> raise "default ran" end, 204)
          201 = Hooks.prepare_status(fn -> 201 end)
          try do
            Hooks.deliver(inc, fn 500 -> throw(:temper_bubble) end, fn _ -> raise "finished" end, 499)
            raise "lost failure"
          catch
            :temper_bubble -> :ok
          end
          201 = Hooks.apply(&(&1 + 1), 200)
          401 = Hooks.apply(fn _ -> throw(:temper_bubble) end, 403)
          429 = Hooks.apply(fn _ -> throw(:temper_bubble) end, 403, 429)
          try do
            Hooks.apply(fn _ -> throw(:host_failure) end, 403)
            raise "unexpected recovery"
          catch
            :host_failure -> :ok
          end
        "#;
        let output = Command::new(elixir)
            .current_dir(
                Path::new(env!("CARGO_TARGET_TMPDIR"))
                    .join(&case.key)
                    .join(&case.library),
            )
            .args(["-r", "lib/main.ex", "-e", script])
            .output()
            .unwrap();
        assert!(
            output.status.success() && output.stderr.is_empty(),
            "{output:?}"
        );
    });
}
