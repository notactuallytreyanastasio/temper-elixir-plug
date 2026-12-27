//! Tests of the `temper` binary's command line. What `test` reports is
//! tested in temper-frontend's `tests/library_tests.rs`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Runs `temper`, giving its exit code, stdout and stderr.
fn tempest(args: &[&str]) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_temper"))
        .args(args)
        .output()
        .unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
    (
        output.status.code().unwrap(),
        text(output.stdout),
        text(output.stderr),
    )
}

#[test]
fn usage() {
    // Usage errors are 2, as before; Kotlin's are 127, kotlinx-cli's.
    assert_eq!(tempest(&["build", "-b"]).0, 2);
    assert_eq!(tempest(&["build", "-b", "cobol"]).0, 2);
    assert_eq!(tempest(&["build", "-b", "interp"]).0, 2);
    assert_eq!(tempest(&["build", "dir"]).0, 2);
    assert_eq!(tempest(&["build", "--bogus"]).0, 2);
    assert_eq!(tempest(&["build", "--logformat", "xml"]).0, 2);
    assert_eq!(tempest(&["build", "-w", "a", "-w", "b"]).0, 2);
    assert_eq!(tempest(&["build", "--no-connected=yes"]).0, 2);
    assert_eq!(tempest(&["test", "-b", "cobol"]).0, 2);
    assert_eq!(tempest(&["frobnicate"]).0, 2);
    assert_eq!(tempest(&[]).0, 2);
    assert_eq!(tempest(&["test", "a", "b"]).0, 2);
    assert_eq!(tempest(&["test", "-w", "a", "b"]).0, 2);
    assert_eq!(tempest(&["test", "--std"]).0, 2);
    assert_eq!(tempest(&["test", "--bench"]).0, 2);
    assert_eq!(tempest(&["run", "-b", "py"]).0, 2);
    assert_eq!(tempest(&["run", "--library", "a"]).0, 2);
    assert_eq!(
        tempest(&["run", "--library", "a", "-b", "py", "-b", "js"]).0,
        2
    );
    assert_eq!(tempest(&["init", "dir"]).0, 2);
    assert_eq!(tempest(&["lsp", "--stdio-ish"]).0, 2);
    assert_eq!(tempest(&["serve", "--tokens", "some"]).0, 2);
    assert_eq!(tempest(&["version", "now"]).0, 2);
    assert_eq!(tempest(&["help", "frobnicate"]).0, 2);
    // The one-backend commands are gone, and say what does their work.
    for backend in temper_driver::KNOWN {
        let (code, _, err) = tempest(&[backend, "a.temper"]);
        assert_eq!(code, 2);
        let expected = format!("`temper build -b {backend}`");
        assert!(err.contains(&expected), "{err}");
    }
}

/// `help`, `--help`, and each command's `--help` print to stdout and
/// succeed, as Kotlin's.
#[test]
fn help() {
    for args in [&["help"][..], &["--help"], &["-h"]] {
        let (code, out, _) = tempest(args);
        assert_eq!(code, 0);
        assert!(
            out.starts_with("temper, Temper's command line tool"),
            "{out}"
        );
        for command in [
            "build", "doc", "help", "init", "license", "licenses", "lsp", "repl", "run", "serve",
            "test", "version", "watch",
        ] {
            assert!(
                out.contains(&format!("\n    {command} - ")),
                "{command}: {out}"
            );
        }
    }
    let (code, out, _) = tempest(&["help", "build"]);
    assert_eq!(code, 0);
    assert!(
        out.starts_with("usage: temper build [OPTION]...\n"),
        "{out}"
    );
    for flag in [
        "-w, --workroot DIR",
        "-ign, --ignorefile FILE",
        "-o, --output-directory DIR",
        "-b, --backend BACKEND",
        "--no-connected",
        "-v, --verbose",
        "--logformat text|json",
        "--std DIR",
    ] {
        assert!(out.contains(flag), "{flag}: {out}");
    }
    // The work root as Kotlin's code finds it, which its help text
    // words the other way around (notes/kotlin-differences.md).
    let rule = "for the nearest\n            directory holding a temper.out directory, or else the\n            farthest holding a config.temper.md.";
    assert!(out.contains(rule), "{out}");
    assert_eq!(
        tempest(&["build", "--help"]),
        (0, out.clone(), String::new())
    );
    assert_eq!(tempest(&["build", "-h", "-b", "cobol"]).1, out);
    for command in [
        "test", "run", "repl", "init", "serve", "lsp", "version", "license", "licenses", "help",
    ] {
        let (code, out, _) = tempest(&["help", command]);
        assert_eq!(code, 0, "{command}");
        assert!(
            out.starts_with(&format!("usage: temper {command}")),
            "{out}"
        );
    }
}

/// `version` names the build's version, and the commit where git says,
/// marked where the tree had changes: `temper 0.7.0-alpha.0.123
/// (3f2b063, modified)`.
#[test]
fn version() {
    let expected = format!("temper {}\n", temper_driver::version::describe());
    let workspace = temper_tmpl::version::workspace();
    assert!(
        temper_driver::version::built().base >= workspace,
        "{expected}"
    );
    if let Some(commit) = temper_driver::version::commit() {
        assert!(expected.contains(&format!(" ({commit}")), "{expected}");
    }
    for flag in ["version", "--version"] {
        let (code, out, err) = tempest(&[flag]);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(out, expected);
    }
}

/// `license` prints the repository's legal files, each under a heading,
/// as Kotlin's `temper license` does; `licenses`, the crates built in
/// (kept current by tests/licenses.rs).
#[test]
fn license_and_licenses() {
    let (code, out, _) = tempest(&["license"]);
    assert_eq!(code, 0);
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    for file in [
        "COPYRIGHT",
        "NOTICE",
        "LICENSE-APACHE",
        "LICENSE-MIT",
        "LICENSE-CC-BY-SA-4.0",
    ] {
        let dashes = "-".repeat(file.len() + 8);
        let heading = format!("{dashes}\n--- {file} ---\n{dashes}\n");
        assert!(out.contains(&heading), "{file}");
        let text = fs::read_to_string(root.join(file)).unwrap();
        assert!(out.contains(&text), "{file}");
    }
    let (code, out, _) = tempest(&["licenses"]);
    assert_eq!(code, 0);
    let file =
        fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/licenses.txt"));
    assert_eq!(out, file.unwrap());
    assert!(out.contains("\n--- serde_json "), "{out}");
}

/// What isn't available yet says so, with a pointer, and exits with 3:
/// `watch` and `doc`, `repl -b`, its backends `cppv`, `data`,
/// `java8`, and `mypyc`, and its language server's `--port`.
#[test]
fn not_yet() {
    for command in ["watch", "doc"] {
        let (code, out, err) = tempest(&[command, "-w", "."]);
        assert_eq!((code, out.as_str()), (3, ""), "{command}");
        let expected = format!("temper: {command} isn't available yet; ");
        assert!(err.starts_with(&expected), "{err}");
        assert!(err.ends_with(" (docs/tools/cli.md).\n"), "{err}");
        // Its help says the same.
        let (code, out, _) = tempest(&["help", command]);
        assert_eq!(code, 0);
        assert!(out.starts_with(&expected), "{out}");
    }
    for backend in temper_driver::NOT_YET {
        for args in [&["build", "-b", backend][..], &["test", "-b", backend]] {
            let (code, _, err) = tempest(args);
            let expected = format!("temper: the {backend} backend isn't available yet ");
            assert_eq!(code, 3, "{args:?}");
            assert!(err.starts_with(&expected), "{err}");
        }
    }
    let (code, _, err) = tempest(&["repl", "-b", "py"]);
    assert_eq!(code, 3);
    assert!(
        err.starts_with("temper repl: -b py isn't available yet"),
        "{err}"
    );
    let (code, _, err) = tempest(&["serve", "--port", "4000"]);
    assert_eq!(code, 3);
    assert!(
        err.contains("over standard input and output, not a TCP port"),
        "{err}"
    );
}

/// Whether this build of `temper` has a backend (a cargo feature).
fn built_in(backend: &str) -> bool {
    temper_driver::Registry::built_in().get(backend).is_some()
}

#[test]
fn backends_left_out() {
    for backend in temper_driver::KNOWN.into_iter().filter(|b| !built_in(b)) {
        let (code, _, err) = tempest(&["build", "-b", backend]);
        let expected = format!("temper: built without the {backend} backend\n");
        assert_eq!((code, err.as_str()), (1, expected.as_str()));
    }
}

/// Tests of a class's `==`, its method marked `@operator("==")`, in
/// `assert`: with a nullable side, either way round, and a failing one,
/// whose message can't show the class's values, which have no
/// `toString()`, so it's the plain one; and a nullable list's, which
/// has none either.
const CLASS_ASSERTS: (&str, &str) = (
    "c.temper",
    "class P(public n: Int) {\n\
     \x20 @operator(\"==\")\n\
     \x20 public eq(other: P): Boolean { n == other.n }\n\
     }\n\
     let maybeP(n: Int): P? { if (n > 0) { new P(n) } else { null } }\n\
     let names(n: Int): List<String>? { if (n > 0) { [\"a\"] } else { null } }\n\
     test(\"c\") {\n\
     \x20 let p = new P(1);\n\
     \x20 assert(p == new P(1));\n\
     \x20 assert(maybeP(1) == p);\n\
     \x20 assert(p == maybeP(1));\n\
     \x20 assert(maybeP(0) == null);\n\
     \x20 assert(names(0) == null);\n\
     }\n\
     test(\"d\") { assert(new P(1) == maybeP(2)) }\n",
);

/// What a failing test of [`CLASS_ASSERTS`] says, lowercased.
const CLASS_ASSERT_FAILED: &str = "  failed  d - expected new p(1) == maybep(2)\n";

/// A fresh directory for a test, with a library of these files beside its
/// config file, removed when the test is done.
fn with_library(test: &str, files: &[(&str, &str)], f: impl FnOnce(&str)) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    // Concurrent tests can use the same descriptive label. Never let one
    // fixture clean up another's generated library or ExUnit report.
    static NEXT_LIBRARY: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT_LIBRARY.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("tempest-cli-{}-{id}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("config.temper.md"),
        "    export let name = \"a\";\n",
    )
    .unwrap();
    for (name, text) in files {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    f(&dir.to_string_lossy());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_a_library() {
    let files = [("a.temper", "test(\"a\") { assert(1 + 1 == 2) }\n")];
    with_library("plain", &files, |dir| {
        let std_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../lib/std");
        let std_dir = std_dir.to_string_lossy();
        // Only the summary, as `temper test` prints when all pass.
        let (code, out, err) = tempest(&["test", "--std", &std_dir, dir]);
        assert_eq!(err, "");
        assert_eq!(out, "Tests passed: 1 of 1\n");
        assert_eq!(code, 0);
        // With --verbose, every test's result too.
        // `-b interp`, as Kotlin's `temper test` takes it, is the same.
        let (code, out, _) = tempest(&["test", "-b", "interp", "--std", &std_dir, dir]);
        assert_eq!(out, "Tests passed: 1 of 1\n");
        assert_eq!(code, 0);
        // On a backend, it builds for it and runs the tests with the
        // language's own tools, here Python's, if there's a `python3`.
        let (code, out, err) = tempest(&["test", "-b", "py", dir]);
        if !cfg!(feature = "py") {
            assert!(
                err.contains("temper: built without the py backend"),
                "{err}"
            );
            assert_eq!(code, 1);
        } else if Command::new("python3").arg("--version").output().is_ok() {
            assert_eq!((code, out.as_str()), (0, "Tests passed: 1 of 1\n"), "{err}");
            assert!(Path::new(dir).join("temper.out/py/std").is_dir());
        }
        // A failing test fails the run, saying why.
        fs::write(
            Path::new(dir).join("b.temper"),
            "test(\"b\") { assert(1 + 1 == 3) }\n",
        )
        .unwrap();
        fs::write(Path::new(dir).join(CLASS_ASSERTS.0), CLASS_ASSERTS.1).unwrap();
        let mut runs = vec![tempest(&["test", "--std", &std_dir, dir])];
        if cfg!(feature = "py") && Command::new("python3").arg("--version").output().is_ok() {
            runs.push(tempest(&["test", "-b", "py", dir]));
        }
        for (code, out, err) in runs {
            assert!(
                out.contains("  failed  b - expected 1 + 1 == (3) not (2)"),
                "{out}{err}"
            );
            assert!(out.to_lowercase().contains(CLASS_ASSERT_FAILED), "{out}");
            assert!(out.ends_with("Tests passed: 2 of 4\n"), "{out}");
            assert_eq!(code, 1);
        }
        fs::remove_file(Path::new(dir).join("b.temper")).unwrap();
        fs::remove_file(Path::new(dir).join(CLASS_ASSERTS.0)).unwrap();
        // Each with the steps it took on the interpreter.
        let (code, out, _) = tempest(&["test", "-v", "--std", &std_dir, dir]);
        assert!(out.contains("  ok      a ("), "{out}");
        assert!(out.ends_with(" steps)\nTests passed: 1 of 1\n"), "{out}");
        assert_eq!(code, 0);
    });
}

/// Hints, advice about correct code, are said only with `-v`; editors
/// show them anyway. A warning is always said.
#[test]
fn hints_only_with_verbose() {
    let source = "let z: Int = 1;\nlet b = 2147483648;\ntest(\"a\") { assert(z is Int) }\n";
    with_library("hints", &[("a.temper", source)], |dir| {
        let hint = "a.temper:3:20: hint: Unnecessary type check to Int32";
        let warn = "a.temper:2:9: warn: Int32 value, 2147483648, out of representable bounds; \
                    add i64 at the end for an Int64\n";
        let (code, _, err) = tempest(&["test", dir]);
        assert!(!err.contains("hint:"), "{err}");
        assert!(err.contains(warn), "{err}");
        assert_eq!(code, 0);
        let (code, _, err) = tempest(&["test", "-v", dir]);
        assert!(err.contains(hint), "{err}");
        assert_eq!(code, 0);
        let (_, _, err) = tempest(&["build", "-b", "js", "-o", &format!("{dir}/out"), dir]);
        assert!(!err.contains("hint:"), "{err}");
    });
}

/// A function literal and a function reference where another library's
/// `@fun` interface is wanted: `b`'s code gets the interface's `apply`,
/// so both translate and run.
#[test]
fn another_librarys_fun_interface() {
    if !built_in("py") {
        return;
    }
    let dir = std::env::temp_dir().join(format!("tempest-cli-{}-fun", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let files = [
        ("a/config.temper.md", "export let name = \"a\";\n"),
        (
            "a/a.temper",
            "export @fun interface Pred(x: Int): Boolean;\n\
             export let countIf(xs: List<Int>, p: Pred): Int {\n\
             var n = 0;\n\
             for (let x of xs) { if (p(x)) { n += 1; } }\n\
             n\n\
             }\n",
        ),
        ("b/config.temper.md", "export let name = \"b\";\n"),
        (
            "b/b.temper",
            "let { Pred, countIf } = import(\"a\");\n\
             let isOdd(x: Int): Boolean { x % 2 != 0 }\n\
             export let one(): Int { countIf([1, 2, 3], fn (x: Int): Boolean { x > 1 }) }\n\
             export let two(): Int { let p: Pred = isOdd; countIf([1, 2, 3], p) }\n\
             test(\"counts\") { assert(one() == 2); assert(two() == 2) }\n",
        ),
    ];
    for (name, text) in files {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let root = dir.to_string_lossy().to_string();
    let out = format!("{root}-out");
    let (code, _, err) = tempest(&["build", "-w", &root, "-b", "py", "-o", &out]);
    assert_eq!((code, err.as_str()), (0, ""));
    let _ = fs::remove_dir_all(&out);
    if Command::new("python3").arg("--version").output().is_ok() {
        let (code, out, err) = tempest(&["test", "-w", &root, "-b", "py"]);
        assert!(out.ends_with("Tests passed: 1 of 1\n"), "{out}{err}");
        assert_eq!(code, 0, "{err}");
    }
    let _ = fs::remove_dir_all(&dir);
}

/// The audit's probe (scratch/deps): `b` imports `a`, which has an
/// error. Each command reports it once, under `a`, the library it's in,
/// though settling `b` finds it again; and still fails.
#[test]
fn imported_errors_are_reported_once() {
    let dir = std::env::temp_dir().join(format!("tempest-cli-{}-deps", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let files = [
        ("a/config.temper.md", "export let name = \"a\";\n"),
        (
            "a/a.temper",
            "export let one(): Int { 1 }\nlet bad: String = 5;\n",
        ),
        ("b/config.temper.md", "export let name = \"b\";\n"),
        (
            "b/b.temper",
            "let { one } = import(\"a\");\nexport let two(): Int { one() + 1 }\n",
        ),
    ];
    for (name, text) in files {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let root = dir.to_string_lossy().to_string();
    // Diagnostics name files with `/`, on Windows too.
    let shown = root.replace('\\', "/");
    let error = format!("{shown}/a/a.temper:2:19: error: Cannot assign to String from Int32\n");
    let error = error.as_str();
    for args in [
        &["test", "-w", &root][..],
        &["test", "-w", &root, "--library", "b"],
    ] {
        let (code, out, err) = tempest(args);
        assert_eq!((code, err.as_str()), (1, error), "{args:?}");
        assert_eq!(out, "Tests passed: 0 of 0\n");
    }
    let (code, _, err) = tempest(&["run", "-w", &root, "--library", "b", "-b", "interp"]);
    assert_eq!((code, err), (1, format!("{error}a: 1 error\n")));
    if built_in("js") {
        let out = format!("{root}-out");
        let (code, _, err) = tempest(&["build", "-w", &root, "-b", "js", "-o", &out]);
        assert_eq!((code, err), (1, format!("{error}a: 1 error\n")));
        let json = [
            "build",
            "-w",
            &root,
            "-b",
            "js",
            "-o",
            &out,
            "--logformat",
            "json",
        ];
        let (_, _, err) = tempest(&json);
        assert_eq!(
            err.matches("Cannot assign to String from Int32").count(),
            1,
            "{err}"
        );
        let _ = fs::remove_dir_all(&out);
    }
    let _ = fs::remove_dir_all(&dir);
}

/// `--fuel`: each test's steps on the interpreter. The audit's probe, a
/// loop missing its `i++` at the top level, used to log until memory ran
/// out; now it stops at its budget, its output cut short, and fails.
#[test]
fn test_fuel() {
    let files = [(
        "a.temper",
        "for (var i = 0; i < 5;) { console.log(i.toString()); }\n\
             test(\"a\") { assert(true) }\n",
    )];
    with_library("fuel", &files, |dir| {
        let started = std::time::Instant::now();
        let (code, out, err) = tempest(&["test", "--fuel", "1_000_000", dir]);
        assert!(started.elapsed().as_secs() < 30);
        assert_eq!(err, "");
        assert!(out.len() < 70_000, "{} bytes", out.len());
        assert!(
            out.ends_with(
                " more lines past 65536 bytes]\n  \
                 Panicked: ran out of steps (the top-level code may take 1000000)\n\
                 Tests passed: 0 of 1 (1 not run)\n"
            ),
            "{}",
            &out[out.len().saturating_sub(300)..]
        );
        assert_eq!(code, 1);
        fs::write(
            Path::new(dir).join("a.temper"),
            "test(\"a\") {\n  var n = 0;\n  for (var i = 0; i < 100; i++) { n += i; }\n  assert(n == 4950);\n}\n",
        )
        .unwrap();
        // A test that needs more steps than given fails; none lifts the
        // limit.
        let (code, out, _) = tempest(&["test", "--fuel", "100", dir]);
        assert!(
            out.contains("  failed  a - Panicked: ran out of steps (each test may take 100)\n"),
            "{out}"
        );
        assert_eq!(code, 1);
        for fuel in ["none", "1,000,000"] {
            let (code, out, _) = tempest(&["test", "--fuel", fuel, dir]);
            assert_eq!((code, out.as_str()), (0, "Tests passed: 1 of 1\n"));
        }
        for fuel in ["0", "-5", "lots", ""] {
            let (code, _, err) = tempest(&["test", &format!("--fuel={fuel}"), dir]);
            assert_eq!(code, 2, "{fuel}");
            assert!(
                err.starts_with(&format!(
                    "temper test: --fuel is a number of steps above 0, or none, not {fuel}\n"
                )),
                "{err}"
            );
        }
    });
}

/// Std is built in, and `--std` replaces it.
#[test]
fn built_in_std() {
    let files = [(
        "a.temper",
        "let { Date } = import(\"std/temporal\");\n\
         test(\"a\") { assert((new Date(2024, 3, 5) orelse panic()).year == 2024) }\n",
    )];
    with_library("std", &files, |dir| {
        let (code, out, err) = tempest(&["test", dir]);
        assert_eq!(err, "");
        assert_eq!(out, "Tests passed: 1 of 1\n");
        assert_eq!(code, 0);
        let (code, _, err) = tempest(&["test", "--std", dir, dir]);
        assert!(err.contains("Import of std/temporal failed"), "{err}");
        assert_eq!(code, 1);
    });
}

/// Fibonacci, from Kotlin's functional tests, as a library of its name.
fn with_fibonacci(test: &str, f: impl FnOnce(&str)) {
    let fib = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../temper-funtests/cases/algos/fibonacci/fibonacci.temper.md");
    let fib = fs::read_to_string(fib).unwrap();
    let files = [
        ("config.temper.md", "    export let name = \"fibonacci\";\n"),
        ("fibonacci.temper.md", fib.as_str()),
    ];
    with_library(test, &files, f);
}

/// `build -b BACKEND -o DIR`, which replaced `tempest BACKEND --out DIR`,
/// writes each backend's files under DIR, as Kotlin lays them out under
/// `temper.out`, and nothing in the work root.
#[test]
fn build_writes_each_backend_to_a_directory() {
    // Each backend, files it writes, and a line one of them has.
    let expected: [(&str, &[&str], &str, &str); 7] = [
        (
            "py",
            &["pyproject.toml", "fibonacci/fibonacci.py"],
            "fibonacci/fibonacci.py",
            "def _fib(i: int, /) -> int:\n",
        ),
        (
            "rust",
            &[
                "Cargo.toml",
                "src/lib.rs",
                "src/main.rs",
                "src/mod.rs",
                "src/support/mod.rs",
            ],
            "src/mod.rs",
            "pub(crate) fn fib(mut i: i32) -> i32 {\n",
        ),
        (
            "js",
            &[
                "package.json",
                "index.js",
                "fibonacci.js",
                "fibonacci.internal.js",
                "fibonacci.internal.js.map",
            ],
            "fibonacci.internal.js",
            "function fib(i) {\n",
        ),
        (
            "java",
            &[
                "pom.xml",
                "src/main/java/fibonacci/FibonacciGlobal.java",
                "src/main/java/fibonacci/FibonacciMain.java",
            ],
            "src/main/java/fibonacci/FibonacciGlobal.java",
            "    static int fib(int i) {\n",
        ),
        (
            "csharp",
            &[
                "src/Fibonacci.csproj",
                "src/FibonacciGlobal.cs",
                "src/Logging.cs",
                "program/FibonacciProgram.csproj",
                "program/Program.cs",
            ],
            "src/FibonacciGlobal.cs",
            "    internal static int Fib(int i)\n",
        ),
        (
            "cpp",
            &["init.hpp", "init.cpp", "main.cpp"],
            "init.cpp",
            "static int32_t fib(int32_t i) {\n",
        ),
        (
            "lua",
            &["init.lua", "fibonacci-dev-1.rockspec"],
            "init.lua",
            "local function fib(i)\n",
        ),
    ];
    with_fibonacci("out-dir", |dir| {
        let out = std::env::temp_dir().join(format!("tempest-cli-{}-out", std::process::id()));
        let _ = fs::remove_dir_all(&out);
        for (backend, files, file, line) in expected {
            if !built_in(backend) {
                continue;
            }
            let out_dir = out.to_string_lossy();
            let (code, stdout, err) = tempest(&["build", "-w", dir, "-b", backend, "-o", &out_dir]);
            assert_eq!((code, stdout.as_str()), (0, ""), "{backend}: {err}");
            let package = out.join(backend).join("fibonacci");
            for file in files {
                assert!(package.join(file).is_file(), "{backend}: {file}");
            }
            let text = fs::read_to_string(package.join(file)).unwrap();
            assert!(text.contains(line), "{backend}: {text}");
            assert!(out.join(backend).join("temper-core").is_dir(), "{backend}");
        }
        assert!(!Path::new(dir).join("temper.out").exists());
        // JS's source map names the source by a path that leads to it.
        if built_in("js") {
            let package = out.join("js/fibonacci");
            let module = fs::read_to_string(package.join("fibonacci.internal.js")).unwrap();
            assert!(module.ends_with("\n//# sourceMappingURL=fibonacci.internal.js.map\n"));
            let map = fs::read_to_string(package.join("fibonacci.internal.js.map")).unwrap();
            let source = map.split("\"sources\":[\"").nth(1).unwrap();
            let source = &source[..source.find('"').unwrap()];
            assert!(source.ends_with("/fibonacci.temper.md"), "{map}");
            assert_eq!(
                fs::canonicalize(package.join(source)).unwrap(),
                fs::canonicalize(Path::new(dir).join("fibonacci.temper.md")).unwrap()
            );
        }
        let _ = fs::remove_dir_all(&out);
    });
}

/// `temper build` writes each library under `temper.out`, laid out as
/// Kotlin's, with the runtime beside it, and says what it can't build.
#[test]
#[cfg(all(feature = "py", feature = "lua", feature = "cpp"))]
fn build_writes_temper_out() {
    let fib = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../temper-funtests/cases/algos/fibonacci/fibonacci.temper.md");
    let files = [
        ("fib.temper.md", fs::read_to_string(fib).unwrap()),
        (
            "other/config.temper.md",
            "# Other\n\n    export let name = \"other\";\n    export let version = \"1.2.0\";\n"
                .into(),
        ),
        ("other/o.temper", "export let o = 1;\n".into()),
        (
            "user/config.temper.md",
            "# User\n\n    export let name = \"user\";\n".into(),
        ),
        (
            "user/u.temper",
            "let { o } = import(\"other\");\nconsole.log(o.toString());\n".into(),
        ),
        (
            "bad/config.temper.md",
            "# Bad\n\n    export let name = \"bad\";\n".into(),
        ),
        (
            "bad/b.temper",
            "export let f(var x: Int = 1): Int { x }\n".into(),
        ),
    ];
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
    with_library("build", &files, |dir| {
        let (code, out, err) = tempest(&[
            "build", "-w", dir, "-b", "py", "-b", "lua", "-b", "cpp", "-v",
        ]);
        // `a`, the root library, holds `fib`; `other` builds; `user`
        // imports `other`, naming it as a dependency; `bad` has a `var`
        // parameter's default, which tmpl can't translate yet.
        // With `-v`, every gap in tmpl first, then each backend's line.
        assert_eq!(code, 1, "{out}{err}");
        let lines: Vec<&str> = err.lines().collect();
        assert_eq!(lines.len(), 4, "{err}");
        assert!(
            lines[0].starts_with("bad: not yet in tmpl: a var parameter's default at "),
            "{err}"
        );
        for (line, backend) in lines[1..].iter().zip(["py", "lua", "cpp"]) {
            let start = format!("bad: {backend}: not yet in tmpl: a var parameter's default at ");
            assert!(line.starts_with(&start), "{err}");
        }
        let out_dir = Path::new(dir).join("temper.out");
        for file in [
            "py/a/pyproject.toml",
            "py/a/a/a.py",
            "py/other/pyproject.toml",
            "py/temper-core/temper_core/__init__.py",
            "lua/a/init.lua",
            "lua/other/other-1.2.0-1.rockspec",
            "cpp/a/CMakeLists.txt",
            "cpp/temper-core/core.hpp",
        ] {
            assert!(out_dir.join(file).is_file(), "{file}");
        }
        // The runtime's rockspec, named for the build's version.
        let rock = temper_driver::version::built().spell(temper_tmpl::version::Spelling::Rockspec);
        let rockspec = out_dir.join(format!("lua/temper-core/temper-core-{rock}.rockspec"));
        let text = fs::read_to_string(&rockspec).unwrap();
        assert!(text.contains(&format!("version = \"{rock}\"")), "{text}");
        let pyproject = fs::read_to_string(out_dir.join("py/other/pyproject.toml")).unwrap();
        assert!(pyproject.contains("version = \"1.2.0\"\n"), "{pyproject}");
        let pyproject = fs::read_to_string(out_dir.join("py/a/pyproject.toml")).unwrap();
        assert!(pyproject.contains("version = \"0.0.1\"\n"), "{pyproject}");
        let pyproject = fs::read_to_string(out_dir.join("py/user/pyproject.toml")).unwrap();
        assert!(pyproject.contains("\"other==1.2.0\""), "{pyproject}");
        let user = fs::read_to_string(out_dir.join("py/user/user/user.py")).unwrap();
        assert!(user.contains("from other import o as _o\n"), "{user}");
        // A file left from before is gone.
        fs::write(out_dir.join("py/a/stale.py"), "").unwrap();
        let (code, _, _) = tempest(&["build", "-w", dir, "-b", "py"]);
        assert_eq!(code, 1);
        assert!(!out_dir.join("py/a/stale.py").exists());
    });
}

/// A library's host code goes with it: Python takes `__connected__.py`
/// for a connected function, or its Temper body under `--no-connected`.
#[test]
#[cfg(feature = "py")]
fn build_reads_host_code() {
    let files = [
        (
            "c.temper",
            "@connected([\"py\"])\nexport let twice(i: Int): Int { i * 2 + 1000 }\n",
        ),
        (
            "__connected__.py",
            "class _connected:\n    def twice(i: int) -> int:\n        return i * 2\n",
        ),
    ];
    with_library("build-host", &files, |dir| {
        let out = Path::new(dir).join("temper.out/py/a/a/a.py");
        let (code, _, err) = tempest(&["build", "-w", dir, "-b", "py"]);
        assert_eq!(code, 0, "{err}");
        let text = fs::read_to_string(&out).unwrap();
        assert!(text.contains("class _connected:"), "{text}");
        assert!(text.contains("return _connected.twice(i)"), "{text}");
        let (code, _, err) = tempest(&["build", "-w", dir, "-b", "py", "--no-connected"]);
        assert_eq!(code, 0, "{err}");
        let text = fs::read_to_string(&out).unwrap();
        assert!(!text.contains("return _connected.twice(i)"), "{text}");
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_connected_uses_module_local_code_and_preserves_effects() {
    let files = [
        (
            "main.temper",
            r#"
let { render } = import("./helpers");

@connected(["elixir"])
export let resolve(path: String, enabled: Boolean = true): String {
  let values = new ListBuilder<String>();
  values.add(path);
  if (enabled) { "fallback:${values[0]}" } else { "disabled" }
}
@connected(["js"])
let untouched(): String { "temper" }

export let route(path: String): String { resolve(path) }
console.log(route("/orders"));
console.log(route("/orders"));
console.log(resolve("/draft", false));
console.log(render(untouched()));
"#,
        ),
        (
            "helpers/main.temper",
            "@connected\nexport let render(value: String): String;",
        ),
        ("helpers/_connected/render.ex", "&String.upcase/1"),
        ("_connected/render.ex", "wrong module"),
        ("_connected/untouched.ex", "unselected backend"),
        (
            "_connected/resolve.ex",
            r#"
fn path, enabled ->
  IO.puts("called")
  if enabled == false, do: "off", else: path
end
"#,
        ),
    ];
    with_library("elixir-connected-host", &files, |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        let root = Path::new(dir).join("temper.out/elixir/a");
        let text = fs::read_to_string(root.join("lib/main.ex")).unwrap();
        assert!(
            text.contains(r"def resolve(path, enabled \\ nil)"),
            "{text}"
        );
        assert!(!text.contains("fallback:"), "{text}");
        assert!(text.contains("String.upcase(value)"), "{text}");
        if let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") {
            let output = Command::new(elixir)
                .current_dir(&root)
                .args([
                    "-r",
                    "lib/main.ex",
                    "-e",
                    r#"
                Temper.A.temper_main()
                "/orders" = Temper.A.resolve("/orders")
                "off" = (&Temper.A.resolve/2).("/orders", false)
                "#,
                ])
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
            assert!(output.stderr.is_empty(), "{output:?}");
            assert_eq!(
                String::from_utf8(output.stdout).unwrap(),
                "called\n/orders\ncalled\n/orders\ncalled\noff\nTEMPER\ncalled\ncalled\n"
            );
            let (code, out, err) = tempest(&[
                "run",
                "-w",
                dir,
                "-b",
                "elixir",
                "--library",
                "a",
                "--no-connected",
            ]);
            assert_eq!(code, 0, "{out}{err}");
            assert_eq!(
                out,
                "fallback:/orders\nfallback:/orders\ndisabled\nTEMPER\n"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_connected_relative_root_keeps_child_host_paths() {
    // The dependency sorts before main.temper and is discovered first.
    let files = [
        (
            "http/main.temper",
            "@connected export let echo(value: String): String;",
        ),
        ("http/_connected/echo.ex", "&String.upcase/1"),
        ("_connected/echo.ex", "&String.downcase/1"),
        (
            "main.temper",
            r#"let { echo } = import("./http"); console.log(echo("Ok"));"#,
        ),
    ];
    with_library("elixir-relative-host", &files, |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        let generated = Path::new(dir).join("temper.out/elixir/a/lib/main.ex");
        let absolute = fs::read_to_string(&generated).unwrap();
        assert!(absolute.contains("String.upcase(value)"), "{absolute}");
        fs::remove_file(&generated).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_temper"))
            .current_dir(dir)
            .args(["build", "-w", ".", "-b", "elixir"])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(fs::read_to_string(generated).unwrap(), absolute);
    });
}

#[cfg(feature = "elixir")]
const HOST_BOX: &str = r#"
@connected
export class Box<C>(private item: C) {
  public values(): List<C>;
  public applyTo(callback: fn (C): C): C;
}
"#;

#[cfg(feature = "elixir")]
#[test]
fn elixir_imports_share_host_class_across_typed_callers() {
    let files = [
        ("http/main.temper", HOST_BOX),
        ("http/_connected/Box/constructor.ex", "&Function.identity/1"),
        ("http/_connected/Box/values.ex", "fn value -> [value] end"),
        (
            "http/_connected/Box/applyTo.ex",
            "fn value, callback -> callback.(value) end",
        ),
        ("_connected/Box/constructor.ex", "wrong module"),
        (
            "audit/main.temper",
            r#"
let { Box } = import("../http");
export let audit(text: String): String {
  let suffix = "!";
  new Box<String>(text).applyTo(fn (s: String): String { "${s}${suffix}" })
}
"#,
        ),
        (
            "main.temper",
            r#"
let { Box } = import("./http");
let { audit } = import("./audit");
let first = new Box<Int>(42);
console.log(first.values()[0].toString());
console.log(audit("accepted"));
"#,
        ),
    ];
    with_library("elixir-host-class-import", &files, |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["run", "-w", dir, "-b", "elixir", "--library", "a"]);
            assert_eq!(code, 0, "{out}{err}");
            assert_eq!(out, "42\naccepted!\n");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_imports_check_host_class_types_files_and_state() {
    let mutable = HOST_BOX.replace("private item", "private var item");
    for (class, source, host, expected) in [
        (
            HOST_BOX,
            r#"new Box<Int>("bad");"#,
            true,
            "expected [Int32], but got [String]",
        ),
        (
            HOST_BOX,
            "new Box<Int>(1).applyTo(fn (v: String): String { v });",
            true,
            "Expected subtype of fn (Int32): Int32",
        ),
        (
            HOST_BOX,
            "export let read(): String { new Box<Int>(1).values()[0] }",
            true,
            "Cannot assign to String from Int32",
        ),
        (
            HOST_BOX,
            "export let read(): Int { let xs = new ListBuilder<Int>(); new Box<Int>(1).applyTo(fn (v: Int): Int { xs.add(v); v }) }",
            true,
            "function literal requiring mutable state",
        ),
        (
            &mutable,
            "new Box<Int>(1);",
            true,
            "unsupported Elixir import class Box",
        ),
        (
            HOST_BOX,
            "new Box<Int>(1);",
            false,
            "http/_connected/Box/constructor.ex",
        ),
    ] {
        let main = format!(r#"let {{ Box }} = import("./http"); {source}"#);
        let mut files = vec![
            ("main.temper", main.as_str()),
            ("http/main.temper", class),
            ("_connected/Box/constructor.ex", "&Function.identity/1"),
            ("http/_connected/Box/values.ex", "fn value -> [value] end"),
            (
                "http/_connected/Box/applyTo.ex",
                "fn value, callback -> callback.(value) end",
            ),
        ];
        if host {
            files.push(("http/_connected/Box/constructor.ex", "&Function.identity/1"));
        }
        with_library("elixir-host-class-rejected", &files, |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_ne!(code, 0, "{main}");
            assert!(
                format!("{out}{err}").contains(expected),
                "{main}: {out}{err}"
            );
        });
    }
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_connected_imports_preserve_types_and_host_effects() {
    let files = [
        (
            "main.temper",
            r#"
let { preserve, relay } = import("./helpers");
export let number(): Int { preserve(42) }
export let order(id: String): String { relay<String>(id) }
export let flag(): Boolean { preserve<Boolean>(false) }
"#,
        ),
        (
            "helpers/main.temper",
            r#"
@connected
export let preserve<T>(value: T): T;
export let relay<C>(conn: C): C { preserve<C>(conn) }
"#,
        ),
        (
            "helpers/_connected/preserve.ex",
            "fn value -> IO.inspect(value) end",
        ),
    ];
    with_library("elixir-connected-imports", &files, |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        if let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") {
            let output = Command::new(elixir)
                .current_dir(Path::new(dir).join("temper.out/elixir/a"))
                .args([
                    "-r",
                    "lib/main.ex",
                    "-e",
                    r#"
                    42 = Temper.A.number()
                    "A-42" = Temper.A.order("A-42")
                    false = Temper.A.flag()
                    "#,
                ])
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
            assert!(output.stderr.is_empty(), "{output:?}");
            assert_eq!(
                String::from_utf8(output.stdout).unwrap(),
                "42\n\"A-42\"\nfalse\n"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_connected_classes_share_only_aliases_and_keep_host_effects() {
    let files = [
        (
            "main.temper",
            r#"
@connected
export class Counter {
  private var count: Int = 0;
  public add(i: Int): Void { count += i; }
  public total(): Int { count + 1000 }
}
let first = new Counter();
let other = new Counter();
let alias = first;
first.add(2);
console.log(first.total().toString());
alias.add(3);
console.log(first.total().toString());
console.log(other.total().toString());
console.log(alias.total().toString());

@connected(["elixir"])
export class Label(private value: String) {
  public render(): String { "fallback" }
}
let label = new Label("host");
console.log(label.render());
console.log(label.render());

@connected(["js"])
export class Local {
  public text(): String { "local" }
}
console.log(new Local().text());
"#,
        ),
        ("_connected/Counter/constructor.ex", "fn -> 0 end"),
        ("_connected/Counter/add.ex", "fn n, i -> {nil, n + i} end"),
        ("_connected/Counter/total.ex", "fn n -> {n, n} end"),
        ("_connected/Label/constructor.ex", "&Function.identity/1"),
        (
            "_connected/Label/render.ex",
            r#"fn label -> IO.puts("render"); label end"#,
        ),
        ("_connected/Local/text.ex", "not selected"),
    ];
    with_library("elixir-connected-classes", &files, |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(text.contains("defstruct [:value]"), "{text}");
        assert!(
            !text.contains("1000") && !text.contains("fallback"),
            "{text}"
        );
        let fallback = "1002\n1005\n1000\n1005\nfallback\nfallback\nlocal\n";
        for (backend, disabled, expected) in [
            ("interp", false, fallback),
            (
                "elixir",
                false,
                "2\n5\n0\n5\nrender\nhost\nrender\nhost\nlocal\n",
            ),
            ("elixir", true, fallback),
        ] {
            if backend == "elixir" && temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
                continue;
            }
            let mut args = vec!["run", "-w", dir, "-b", backend, "--library", "a"];
            if disabled {
                args.push("--no-connected");
            }
            let (code, out, err) = tempest(&args);
            assert_eq!(code, 0, "{out}{err}");
            assert_eq!(out, expected, "{backend} {err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_connected_host_only_methods_run_even_without_fallbacks() {
    let source = r#"
@connected
export class Sequence(private var next: Int) {
  public take(): Int;
}
let s = new Sequence(7);
let alias = s;
console.log(s.take().toString());
console.log(alias.take().toString());
"#;
    let files = [
        ("main.temper", source),
        ("_connected/Sequence/constructor.ex", "&Function.identity/1"),
        ("_connected/Sequence/take.ex", "fn n -> {n, n + 1} end"),
    ];
    with_library("elixir-host-only", &files, |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir", "--no-connected"]);
        assert_eq!(code, 0, "{out}{err}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&[
                "run",
                "-w",
                dir,
                "-b",
                "elixir",
                "--library",
                "a",
                "--no-connected",
            ]);
            assert_eq!(code, 0, "{out}{err}");
            assert_eq!(out, "7\n8\n");
        }
    });
    with_library("elixir-host-only-missing", &files[..2], |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir", "--no-connected"]);
        assert_ne!(code, 0);
        assert!(
            format!("{out}{err}").contains("_connected/Sequence/take.ex"),
            "{out}{err}"
        );
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_connected_classes_report_missing_or_incompatible_methods() {
    for (implementation, expected) in [
        ("", "_connected/Label/render.ex"),
        ("&String.length/2", "expected arity 1"),
    ] {
        let files = [
            (
                "main.temper",
                r#"@connected export class Label { public render(): Int { 42 } }"#,
            ),
            ("_connected/Label/constructor.ex", "fn -> 0 end"),
            ("_connected/Label/render.ex", implementation),
        ];
        with_library("elixir-connected-class-error", &files, |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_ne!(code, 0);
            assert!(format!("{out}{err}").contains(expected), "{out}{err}");
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir", "--no-connected"]);
            assert_eq!(code, 0, "{out}{err}");
        });
    }
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_connected_requires_host_only_when_selected() {
    let source = r#"@connected export let select(): Int { 42 }"#;
    with_library(
        "elixir-connected-arity",
        &[
            ("main.temper", source),
            ("_connected/select.ex", "&String.length/1"),
        ],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_ne!(code, 0);
            assert!(
                format!("{out}{err}").contains("expected arity 0"),
                "{out}{err}"
            );
        },
    );
    for files in [
        vec![("main.temper", source)],
        vec![("main.temper", source), ("_connected/select.ex", "  ")],
    ] {
        with_library("elixir-connected-missing", &files, |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_ne!(code, 0);
            assert!(
                format!("{out}{err}").contains("_connected/select.ex"),
                "{out}{err}"
            );
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir", "--no-connected"]);
            assert_eq!(code, 0, "{out}{err}");
        });
    }
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_connected_test_helpers_stay_in_exunit() {
    let files = [
        (
            "example.test.temper",
            r#"
@connected
let normalize(input: String): String;
test("trim input") {
  assert(normalize(" cleaned ") == "cleaned");
}
"#,
        ),
        (
            "_connected/normalize.ex",
            "&String.trim(&1) # keep the placeholder",
        ),
    ];
    with_library("elixir-connected-test", &files, |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        let root = Path::new(dir).join("temper.out/elixir/a");
        let main = fs::read_to_string(root.join("lib/main.ex")).unwrap();
        let test = fs::read_to_string(root.join("test/main_test.exs")).unwrap();
        assert!(!main.contains("normalize"), "{main}");
        assert!(test.contains("defp normalize(input)"), "{test}");
        assert!(test.contains("&String.trim(&1)"), "{test}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 1 of 1\n"), "{out}{err}");
        }
    });
}

/// Two libraries of one name, or none, fail the build.
#[test]
fn build_needs_libraries_with_names_of_their_own() {
    let files = [("b/config.temper.md", "    export let name = \"a\";\n")];
    with_library("build-names", &files, |dir| {
        let (code, _, err) = tempest(&["build", "-w", dir]);
        assert_eq!(code, 1);
        assert_eq!(err, format!("Two libraries are named a under {dir}\n"));
    });
    let empty = std::env::temp_dir().join(format!("tempest-cli-{}-empty", std::process::id()));
    fs::create_dir_all(&empty).unwrap();
    let (code, _, err) = tempest(&["build", "-w", &empty.to_string_lossy()]);
    assert_eq!(code, 1);
    assert!(err.starts_with("No Temper library"), "{err}");
    let _ = fs::remove_dir_all(&empty);
}

/// A C++ library's generated CMake project builds and runs, with g++,
/// where CMake is installed (skipped, with a message, otherwise; required
/// with `TEMPER_REQUIRE_CHECKERS`).
#[test]
#[cfg(feature = "cpp")]
fn cmake_builds_a_library() {
    let cmake_runs = Command::new("cmake")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !cmake_runs {
        assert!(
            std::env::var_os("TEMPER_REQUIRE_CHECKERS").is_none(),
            "no cmake (needed with TEMPER_REQUIRE_CHECKERS)"
        );
        eprintln!("skipped: no cmake");
        return;
    }
    let fib = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../temper-funtests/cases/algos/fibonacci/fibonacci.temper.md");
    let files = [("fib.temper.md", fs::read_to_string(fib).unwrap())];
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
    with_library("cmake", &files, |dir| {
        let (code, _, err) = tempest(&["build", "-w", dir, "-b", "cpp"]);
        assert_eq!(code, 0, "{err}");
        let source = Path::new(dir).join("temper.out/cpp/a");
        let build = Path::new(dir).join("cmake-build");
        let run = |args: &[&std::ffi::OsStr]| {
            let out = Command::new("cmake").args(args).output().unwrap();
            assert!(
                out.status.success(),
                "cmake {args:?}:\n{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
        };
        run(&[
            "-S".as_ref(),
            source.as_os_str(),
            "-B".as_ref(),
            build.as_os_str(),
        ]);
        run(&[
            "--build".as_ref(),
            build.as_os_str(),
            "-j".as_ref(),
            "2".as_ref(),
        ]);
        let out = Command::new(build.join("a-main")).output().unwrap();
        let expected = temper_funtests::test("algos/fibonacci")
            .unwrap()
            .expected_log("cpp");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(stdout.lines().collect::<Vec<_>>(), expected);
    });
}

/// `temper test -b cpp` builds a library's tests with CMake and runs
/// them, reading the JUnit XML they write, where CMake is installed
/// (skipped otherwise; required with `TEMPER_REQUIRE_CHECKERS`).
#[test]
#[cfg(feature = "cpp")]
fn test_a_library_in_cpp() {
    let cmake_runs = Command::new("cmake")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !cmake_runs {
        assert!(
            std::env::var_os("TEMPER_REQUIRE_CHECKERS").is_none(),
            "no cmake (needed with TEMPER_REQUIRE_CHECKERS)"
        );
        eprintln!("skipped: no cmake");
        return;
    }
    let files = [
        ("a.temper", "test(\"a\") { assert(1 + 1 == 2) }\n"),
        ("b.temper", "test(\"b\") { assert(1 + 1 == 3) }\n"),
        CLASS_ASSERTS,
    ];
    with_library("cpp-tests", &files, |dir| {
        let (code, out, err) = tempest(&["test", "-b", "cpp", dir]);
        assert!(out.contains("  failed  b - expected"), "{out}{err}");
        assert!(
            out.to_lowercase().contains(CLASS_ASSERT_FAILED),
            "{out}{err}"
        );
        assert!(out.ends_with("Tests passed: 2 of 4\n"), "{out}{err}");
        assert_eq!(code, 1);
        assert!(
            Path::new(dir)
                .join("temper.out/cpp/a/test-results.xml")
                .is_file()
        );
    });
}

/// `temper test -b BACKEND` on a small library, two tests passing and
/// two failing, one of them [`CLASS_ASSERTS`]'s, on every backend whose
/// tools run here: it builds, runs
/// the language's own test tools, and reads their results, so each
/// backend's runner (its crate's `tools` module) is tested on every push without the
/// real libraries, which run nightly. A backend whose tools are missing is
/// skipped, with a message, unless `TEMPER_REQUIRE_CHECKERS` is set.
#[test]
fn test_a_library_on_each_backend() {
    let files = [
        ("a.temper", "test(\"a\") { assert(1 + 1 == 2) }\n"),
        ("b.temper", "test(\"b\") { assert(1 + 1 == 3) }\n"),
        CLASS_ASSERTS,
    ];
    for backend in ["js", "lua", "rust", "java", "csharp"] {
        if !built_in(backend) {
            continue;
        }
        with_library(&format!("each-{backend}"), &files, |dir| {
            let (code, out, err) = tempest(&["test", "-b", backend, dir]);
            if out.contains("couldn't run") || err.contains("couldn't run") {
                assert!(
                    std::env::var_os("TEMPER_REQUIRE_CHECKERS").is_none(),
                    "{backend}'s tools are missing (needed with TEMPER_REQUIRE_CHECKERS):\n{out}{err}"
                );
                eprintln!("skipped {backend}: its tools are missing");
                return;
            }
            // As each tool names it: `b`, or C#'s method `B`.
            let failed = out.to_lowercase().contains("  failed  b - expected");
            assert!(failed, "{backend}:\n{out}{err}");
            let failed = out.to_lowercase().contains(CLASS_ASSERT_FAILED);
            assert!(failed, "{backend}:\n{out}{err}");
            assert!(
                out.ends_with("Tests passed: 2 of 4\n"),
                "{backend}:\n{out}{err}"
            );
            assert_eq!(code, 1, "{backend}");
        });
    }
}

/// A library with no root module, only `x/`, `y/`, and `z/`, as some
/// real libraries are, on the interpreter and each backend whose tools
/// run here (skipped where they're missing, unless
/// `TEMPER_REQUIRE_CHECKERS` is set): `run` loads every module, and
/// `test` runs every module's tests. A module that fails as it loads
/// should be one failure by its name while the others' results still
/// count; Python names its tests module, Lua its tests file, and Java the
/// test, but the rest don't yet, nor does Java's `run` load every
/// module, so those check what they do now.
fn library_without_root_module(backend: &str) {
    let files = [
        (
            "x/x.temper",
            "export let one = 1;\nconsole.log(\"x\");\ntest(\"x\") { assert(one == 1) }\n",
        ),
        (
            "y/y.temper",
            "let { one } = import(\"../x\");\nconsole.log(\"y\");\n\
             test(\"y\") { assert(one + 1 == 2) }\ntest(\"y2\") { assert(one == 2) }\n",
        ),
        ("z/z.temper", "test(\"z\") { assert(true) }\n"),
    ];
    let mut missing = false;
    with_library(&format!("rootless-{backend}"), &files, |dir| {
        let (code, out, err) = tempest(&["run", "-w", dir, "--library", "a", "-b", backend]);
        if tools_missing(backend, &err) {
            missing = true;
            return;
        }
        // Java runs one module's `…Main`, for now.
        // The program's own line ends: CRLF on Windows for some languages.
        if backend != "java" {
            let out = out.replace("\r\n", "\n");
            assert_eq!((code, out.as_str()), (0, "x\ny\n"), "{backend}: {err}");
        }
        assert_eq!(code, 0, "{backend}: {err}");
        if backend == "lua" {
            let lua = Path::new(dir).join("temper.out/lua/a");
            assert_eq!(
                fs::read_to_string(lua.join("init.lua")).unwrap(),
                "require(\"a/x\")\nrequire(\"a/y\")\nrequire(\"a/z\")\n"
            );
            assert!(!lua.join("tests/init-test.lua").exists());
        }
        let (code, out, err) = tempest(&["test", "-b", backend, dir]);
        if tools_missing(backend, &format!("{out}{err}")) {
            missing = true;
            return;
        }
        // As each tool names it: `y2`, or C#'s method `Y2`.
        let failed = out.to_lowercase().contains("  failed  y2 - expected");
        assert!(failed, "{backend}:\n{out}{err}");
        assert!(
            out.ends_with("Tests passed: 3 of 4\n"),
            "{backend}:\n{out}{err}"
        );
        assert_eq!(code, 1, "{backend}");
    });
    if missing {
        return;
    }
    // `y`'s module failing as it loads, and so its tests.
    let files = [
        ("x/x.temper", "test(\"x\") { assert(true) }\n"),
        (
            "y/y.temper",
            "export let broken(): Int { panic() }\nlet n = broken();\n\
             test(\"y\") { assert(n == 1) }\n",
        ),
    ];
    with_library(&format!("rootless-broken-{backend}"), &files, |dir| {
        let (code, out, err) = tempest(&["test", "-b", backend, dir]);
        let (failed, summary) = match backend {
            "py" => (
                Some("  failed  unittest.loader._FailedTest.tests.test_y - ImportError: "),
                "1 of 2",
            ),
            "lua" => (
                Some("  failed  a/tests/y-test.lua - no test results: "),
                "1 of 2",
            ),
            "java" => (Some("  failed  y - panic"), "1 of 2"),
            // Every test fails, for now.
            "rust" => (None, "0 of 2"),
            // No results at all, for now.
            _ => (None, "0 of 2 (2 not run)"),
        };
        if let Some(failed) = failed {
            assert!(out.contains(failed), "{backend}:\n{out}{err}");
        }
        let summary = format!("Tests passed: {summary}\n");
        assert!(out.ends_with(&summary), "{backend}:\n{out}{err}");
        assert_eq!(code, 1, "{backend}");
    });
}

/// A library whose path has a space and non-ASCII letters, with modules
/// that import each other: found, built, tested, and run, as anywhere.
#[test]
fn paths_with_spaces_and_unicode() {
    let files = [
        ("x/x.temper", "export let one = 1;\n"),
        (
            "y/y.temper",
            "let { one } = import(\"../x\");\nconsole.log(\"y ${(one + 1).toString()}\");\n\
             test(\"y\") { assert(one + 1 == 2) }\n",
        ),
    ];
    with_library("Zoë's Lib", &files, |dir| {
        let (code, out, err) = tempest(&["test", "-b", "interp", dir]);
        assert_eq!((code, out.as_str()), (0, "Tests passed: 1 of 1\n"), "{err}");
        let (code, out, err) = tempest(&["run", "-w", dir, "--library", "a", "-b", "interp"]);
        assert_eq!(
            (code, out.replace("\r\n", "\n").as_str()),
            (0, "y 2\n"),
            "{err}"
        );
        let (code, _, err) = tempest(&["build", "-w", dir]);
        assert_eq!(code, 0, "{err}");
        for backend in ["js", "py"].into_iter().filter(|b| built_in(b)) {
            let out = Path::new(dir).join("temper.out").join(backend).join("a");
            assert!(out.is_dir(), "{backend}");
        }
    });
}

#[test]
fn library_without_root_module_interp() {
    library_without_root_module("interp");
}

#[test]
#[cfg(feature = "cpp")]
fn library_without_root_module_cpp() {
    library_without_root_module("cpp");
}

#[test]
#[cfg(feature = "csharp")]
fn library_without_root_module_csharp() {
    library_without_root_module("csharp");
}

#[test]
#[cfg(feature = "java")]
fn library_without_root_module_java() {
    library_without_root_module("java");
}

#[test]
#[cfg(feature = "js")]
fn library_without_root_module_js() {
    library_without_root_module("js");
}

#[test]
#[cfg(feature = "lua")]
fn library_without_root_module_lua() {
    library_without_root_module("lua");
}

#[test]
#[cfg(feature = "py")]
fn py_empty_equality_avoids_literal_identity_checks() {
    let source = "export let same(x: Empty?): Boolean { x == empty() }";
    with_library("py-empty", &[("main.temper", source)], |dir| {
        let (code, _, err) = tempest(&["build", "-w", dir, "-b", "py"]);
        assert_eq!(code, 0, "{err}");
        let text = fs::read_to_string(Path::new(dir).join("temper.out/py/a/a/a.py")).unwrap();
        assert!(text.contains("x is None"), "{text}");
        assert!(!text.contains("() is "), "{text}");
    });
}

#[test]
#[cfg(feature = "py")]
fn library_without_root_module_py() {
    library_without_root_module("py");
}

#[test]
#[cfg(feature = "rust")]
fn library_without_root_module_rust() {
    library_without_root_module("rust");
}

/// A library that doesn't build for a backend, as it uses what tmpl
/// doesn't cover yet, still counts its tests, as not run, so the summary
/// says how many there are.
#[test]
#[cfg(feature = "py")]
fn tests_of_a_library_that_does_not_build_count() {
    let files = [(
        "a.temper",
        "export let f(): Void? { null }\ntest(\"a\") { assert(true) }\ntest(\"b\") { assert(true) }\n",
    )];
    with_library("unbuilt", &files, |dir| {
        let (code, out, err) = tempest(&["test", "-b", "py", dir]);
        assert!(
            out.ends_with("Tests passed: 0 of 2 (2 not run)\n"),
            "{out}{err}"
        );
        assert_eq!(code, 1);
    });
}

/// An operator missing, as in the playground's `cents  100`, is one error
/// at the stray operand; `part` is still declared, so its later uses are
/// no errors; every backend's code is written; and the run fails there.
#[test]
#[cfg(feature = "py")]
fn missing_operator_is_one_error() {
    let files = [(
        "a.temper",
        "let cents = 1234;\nlet part = cents  100;\nconsole.log(\"${part}\");\n\
         let more = part + 1;\n",
    )];
    with_library("missing-operator", &files, |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir]);
        // The one error, with its path, and the count.
        let error = "a.temper:2:19: error: Expected an operator or `;` before `100`\n";
        assert!(err.ends_with(&format!("{error}a: 1 error\n")), "{err}");
        assert_eq!(
            (code, out.as_str(), err.lines().count()),
            (1, "", 2),
            "{err}"
        );
        for backend in ["csharp", "java", "js", "lua", "py", "rust"]
            .into_iter()
            .filter(|b| built_in(b))
        {
            let written = Path::new(dir).join("temper.out").join(backend).join("a");
            assert!(written.is_dir(), "{backend}");
        }
        let (code, out, err) = tempest(&["run", "-w", dir, "--library", "a", "-b", "interp"]);
        assert!(
            err.contains("Failed: Expected an operator or `;` before `100`"),
            "{out}{err}"
        );
        assert_eq!(code, 1);
    });
}

/// Errors don't stop `build` or `test`, as in
/// Kotlin Temper: each is reported, and fails only where it runs, so
/// every backend's code is written, the tests that don't reach an error
/// pass, and the exit status is 1; a type-only error runs on as written
/// on the interpreter and Python (notes/kotlin-differences.md, "Keep on
/// trucking").
#[test]
#[cfg(feature = "py")]
fn errors_fail_only_where_they_run() {
    let files = [
        (
            "a.temper",
            "export let good(x: Int): Int { x + 1 }\n\
         export let mismatched(x: Int): Int { let s: String = x; 1 }\n\
         export let misspelled(s: String): Int { s.lenght }\n\
         export let typo(x: Nope): Int { 1 }\n\
         export let unclosed(x: Int: Int { x * 2 }\n\
         export let after(x: Int): Int { x * 3 }\n\
         export let shown(x: Gone): String { \"${x}\" + x.toString() }\n\
         export let named(): String { missing.toString() }\n",
        ),
        (
            "tests.temper",
            "test(\"good\") { assert(good(1) == 2) }\n\
         test(\"after\") { assert(after(1) + typo(1) == 4) }\n\
         test(\"mismatched\") { assert(mismatched(1) == 1) }\n\
         test(\"misspelled\") { assert(misspelled(\"a\") == 1) }\n",
        ),
    ];
    with_library("errors", &files, |dir| {
        let errors = [
            "a.temper:2:54: error: Cannot assign to String from Int32",
            "a.temper:3:41: error: No member lenght in String",
            "a.temper:4:20: error: Nope has not been declared",
            "a.temper:5:27: error: Expected `)` to close the `(` on line 5",
            "a.temper:7:21: error: Gone has not been declared",
            "a.temper:8:30: error: missing has not been declared",
        ];
        // Every backend's code, each error reported once, and 1.
        let (code, out, err) = tempest(&["build", "-w", dir]);
        for error in errors {
            assert_eq!(err.matches(error).count(), 1, "{error}:\n{err}");
        }
        assert!(err.ends_with("a: 6 errors\n"), "{err}");
        assert_eq!((code, out.as_str()), (1, ""), "{err}");
        for backend in ["csharp", "java", "js", "lua", "py", "rust"]
            .into_iter()
            .filter(|b| built_in(b))
        {
            let written = Path::new(dir).join("temper.out").join(backend).join("a");
            assert!(written.is_dir(), "{backend}");
        }
        // One backend, to a directory: the code, and the errors.
        // Outside the library, where it would be host code.
        let py = format!("{dir}-py-out");
        let (code, _, err) = tempest(&["build", "-w", dir, "-b", "py", "-o", &py]);
        let text = fs::read_to_string(format!("{py}/py/a/a/a.py")).unwrap();
        assert!(text.contains("def after(x: int, /) -> int:"), "{text}");
        assert!(err.ends_with("a: 6 errors\n"), "{err}");
        assert_eq!(code, 1);
        let _ = fs::remove_dir_all(&py);
        // Tests run, on the interpreter and on a backend, those that
        // reach an error failing, but for a type-only error, which runs
        // on as written there (`mismatched`), still exiting with 1.
        let mut runs = vec![tempest(&["test", dir])];
        if Command::new("python3").arg("--version").output().is_ok() {
            runs.push(tempest(&["test", "-b", "py", dir]));
        }
        for (code, out, err) in runs {
            assert!(out.ends_with("Tests passed: 3 of 4\n"), "{out}{err}");
            assert!(!out.contains("  failed  mismatched - "), "{out}");
            assert!(out.contains("  failed  misspelled - "), "{out}");
            assert_eq!(code, 1);
        }
    });
}

/// `--logformat json` writes Kotlin's records, a line each, all to
/// stderr: each diagnostic with its position in UTF-16 code units, each
/// failed test, the summary, and the task's result last.
#[test]
fn logformat_json() {
    let files = [(
        "a.temper",
        "export let f(n: Int): Int { n * 3 }\n\
         let g(): Int { tripel(1) }\n\
         test(\"t1\") { assert(f(2) == 6); }\n\
         test(\"t2\") { assert(f(2) == 7); }\n",
    )];
    with_library("json", &files, |dir| {
        // Records name files with `/`, on Windows too, as JSON wants.
        let shown = dir.replace('\\', "/");
        let undeclared = format!(
            "{{ \"level\": \"error\", \"template\": \"UndeclaredName\", \"pos\": {{ \"loc\": \
             \"{shown}/a.temper\", \"left\": 51, \"right\": 57 }}, \"values\": [], \"message\": \
             \"tripel has not been declared\" }}"
        );
        // A build needs a backend; one built without js (as CI's
        // --no-default-features run) skips this part.
        if built_in("js") {
            let (code, out, err) =
                tempest(&["build", "-w", dir, "-b", "js", "--logformat", "json"]);
            assert_eq!((code, out.as_str()), (1, ""), "{err}");
            assert_eq!(
                err,
                format!("{undeclared}\n{{ \"task\": \"Build\", \"ok\": false }}\n")
            );
        }
        let (code, out, err) = tempest(&["test", "-w", dir, "--logformat", "json"]);
        assert_eq!((code, out.as_str()), (1, ""), "{err}");
        let expected = [
            undeclared.as_str(),
            "{ \"level\": \"error\", \"template\": \"TestFailed\", \"values\": [ \"interp\", \
             \"t2\", \"expected f(2) == (7) not (6)\" ], \"message\": \"Test failed (interp): t2 \
             - expected f(2) == (7) not (6)\" }",
            "{ \"level\": \"summary\", \"template\": \"TestSummaryAllRun\", \"values\": [ 1, 2 ], \
             \"message\": \"Tests passed: 1 of 2\" }",
            "{ \"task\": \"Test\", \"ok\": false }",
        ];
        assert_eq!(err.lines().collect::<Vec<_>>(), expected);
        // Python's results, as Kotlin's records name the backend.
        if built_in("py") && Command::new("python3").arg("--version").output().is_ok() {
            let (code, _, err) = tempest(&["test", "-w", dir, "-b", "py", "--logformat", "json"]);
            assert_eq!(code, 1);
            assert!(err.contains("\"values\": [ \"py\", \"t2\", "), "{err}");
            assert!(
                err.ends_with("{ \"task\": \"Test\", \"ok\": false }\n"),
                "{err}"
            );
        }
        // Nothing to test is a record too.
        let (code, _, err) = tempest(&["test", "-w", dir, "--library", "b", "--logformat", "json"]);
        assert_eq!(code, 1);
        assert!(
            err.starts_with("{ \"level\": \"error\", \"template\": \"NoSuchLibrary\", "),
            "{err}"
        );
    });
}

/// `init` writes Kotlin's skeleton, byte for byte, named after its
/// directory, and won't write over a project.
#[test]
fn init_writes_kotlins_skeleton() {
    let base = std::env::temp_dir().join(format!("tempest-cli-{}-init", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    let dir = base.join("my-Proj");
    let (code, out, err) = tempest(&["init", "-o", &dir.to_string_lossy()]);
    assert_eq!((code, err.as_str()), (0, ""));
    let real = fs::canonicalize(&dir).unwrap();
    assert_eq!(
        out,
        format!(
            "Initialized new Temper project \"my-proj\" in {}\n",
            real.display()
        )
    );
    // As Kotlin's `temper init -o my-Proj` writes them (2026-11-09).
    let config = "# My Proj\n\
                  \n\
                  This file is used for library configuration.\n\
                  \n\
                  The `name` export defines the library name:\n\
                  \n\
                  \x20   export let name = \"my-proj\";\n\
                  \n\
                  By default, the current directory is imported as a module. It can import\n\
                  other module directories. See Temper documentation for additional config\n\
                  options.\n";
    let module = "# Implementation for My Proj\n\
                  \n\
                  Library discussion goes here.\n\
                  \n\
                  \x20   // Library implementation code goes here.\n\
                  \n\
                  Additional documentation and code blocks may follow.\n";
    assert_eq!(
        fs::read_to_string(dir.join("src/config.temper.md")).unwrap(),
        config
    );
    assert_eq!(
        fs::read_to_string(dir.join("src/my-proj.temper.md")).unwrap(),
        module
    );
    assert_eq!(fs::read_dir(dir.join("src")).unwrap().count(), 2);
    // It builds and tests as a library.
    let (code, out, err) = tempest(&["test", "-w", &dir.to_string_lossy()]);
    assert_eq!((code, out.as_str()), (0, "Tests passed: 0 of 0\n"), "{err}");
    // Not over a project.
    let (code, out, err) = tempest(&["init", "-o", &dir.to_string_lossy()]);
    assert_eq!(
        (code, out.as_str(), err.as_str()),
        (1, "", "Directory src already exists\nInit failed\n")
    );
    let other = base.join("other");
    fs::create_dir_all(&other).unwrap();
    fs::write(other.join("config.temper.md"), "").unwrap();
    let (code, _, err) = tempest(&["init", "-o", &other.to_string_lossy()]);
    assert_eq!(
        (code, err.as_str()),
        (1, "Temper config already exists\nInit failed\n")
    );
    assert!(!other.join("src").exists());
    // `config` is `config-lib`, so it isn't the config file.
    let (code, out, _) = tempest(&["init", "-o", &base.join("config").to_string_lossy()]);
    assert_eq!(code, 0);
    assert!(
        out.starts_with("Initialized new Temper project \"config-lib\" in "),
        "{out}"
    );
    assert!(base.join("config/src/config-lib.temper.md").is_file());
    let _ = fs::remove_dir_all(&base);
}

/// `run` builds the work root and runs a library's top level on the
/// interpreter and each backend whose tools are here (skipped where
/// they're missing, unless `TEMPER_REQUIRE_CHECKERS` is set), what it
/// logs on stdout; a library that imports another runs with it.
#[test]
fn run_a_library() {
    let files = [
        ("a.temper", "export let triple(n: Int): Int { n * 3 }\n"),
        ("b/config.temper.md", "    export let name = \"b\";\n"),
        (
            "b/b.temper",
            "let { triple } = import(\"a\");\nconsole.log(\"hello ${triple(14).toString()}\");\n",
        ),
    ];
    with_library("run", &files, |dir| {
        let (code, out, err) = tempest(&["run", "-w", dir, "--library", "b", "-b", "interp"]);
        assert_eq!((code, out.as_str()), (0, "hello 42\n"), "{err}");
        assert!(!Path::new(dir).join("temper.out").exists());
        for backend in ["py", "js", "lua", "rust", "java", "cpp", "csharp"] {
            if !built_in(backend) {
                continue;
            }
            let (code, out, err) = tempest(&["run", "-w", dir, "--library", "b", "-b", backend]);
            if err.contains("couldn't run") {
                assert!(
                    std::env::var_os("TEMPER_REQUIRE_CHECKERS").is_none(),
                    "{backend}'s tools are missing (needed with TEMPER_REQUIRE_CHECKERS):\n{err}"
                );
                eprintln!("skipped {backend}: its tools are missing");
                continue;
            }
            assert_eq!((code, out.trim_end()), (0, "hello 42"), "{backend}: {err}");
            assert!(
                Path::new(dir)
                    .join("temper.out")
                    .join(backend)
                    .join("b")
                    .is_dir()
            );
        }
        // A library that isn't there.
        let (code, _, err) = tempest(&["run", "-w", dir, "--library", "c", "-b", "interp"]);
        assert_eq!(code, 1);
        assert!(err.contains("No library named c under "), "{err}");
    });
    // Errors don't stop it, but fail it.
    let files = [(
        "a.temper",
        "console.log(\"before\");\nlet x: Int = nope;\nconsole.log(\"after\");\n",
    )];
    with_library("run-errors", &files, |dir| {
        let (code, out, err) = tempest(&["run", "-w", dir, "--library", "a", "-b", "interp"]);
        assert!(out.starts_with("before\n"), "{out}");
        assert!(err.contains("nope has not been declared"), "{err}");
        assert_eq!(code, 1);
    });
}

/// `test`'s flags: `-w`, `--library`, several `-b` (each backend's
/// summary, then the total, as Kotlin's), and `--ignorefile` and
/// `.temperignore` beside `.gitignore`.
#[test]
fn test_flags() {
    let files = [
        ("a.temper", "test(\"a\") { assert(true) }\n"),
        ("b/config.temper.md", "    export let name = \"b\";\n"),
        ("b/b.temper", "test(\"b\") { assert(false) }\n"),
    ];
    with_library("test-flags", &files, |dir| {
        let (code, out, _) = tempest(&["test", "-w", dir]);
        assert!(out.ends_with("Tests passed: 1 of 2\n"), "{out}");
        assert_eq!(code, 1);
        let (code, out, _) = tempest(&["test", "-w", dir, "--library", "a"]);
        assert_eq!((code, out.as_str()), (0, "Tests passed: 1 of 1\n"));
        let (code, _, err) = tempest(&["test", "-w", dir, "--library", "c"]);
        assert_eq!(code, 1);
        assert_eq!(err, format!("No library named c under {dir}\n"));
        // Each backend in turn, then the total.
        if built_in("py") && Command::new("python3").arg("--version").output().is_ok() {
            let (code, out, err) = tempest(&[
                "test",
                "-w",
                dir,
                "--library",
                "a",
                "-b",
                "interp",
                "-b",
                "py",
            ]);
            assert_eq!(
                (code, out.as_str()),
                (
                    0,
                    "interp: Tests passed: 1 of 1\npy: Tests passed: 1 of 1\nTests passed: 2 of 2\n"
                ),
                "{err}"
            );
        }
        // An ignore file, from anywhere, relative to its own directory.
        let list = format!("{dir}-ignore");
        fs::write(&list, "b/\n").unwrap();
        let (code, out, _) = tempest(&["test", "-w", dir, "-ign", &list]);
        assert_eq!((code, out.as_str()), (0, "Tests passed: 1 of 1\n"));
        // An empty one ignores nothing. (Not /dev/null, which Windows lacks.)
        let empty = Path::new(dir).join("empty-ignore");
        fs::write(&empty, "").unwrap();
        let empty = empty.to_string_lossy();
        let (code, out, err) = tempest(&["test", "-w", dir, "--ignorefile", &empty]);
        assert!(out.ends_with("Tests passed: 1 of 2\n"), "{out}{err}");
        assert_eq!(code, 1);
        let (code, _, err) = tempest(&["test", "-w", dir, "-ign", &format!("{list}-not")]);
        assert_eq!(code, 1);
        assert!(err.starts_with("temper: --ignorefile "), "{err}");
        // A .temperignore is read as a .gitignore is, after it.
        fs::write(Path::new(dir).join(".temperignore"), "b/\n").unwrap();
        let (code, out, _) = tempest(&["test", "-w", dir]);
        assert_eq!((code, out.as_str()), (0, "Tests passed: 1 of 1\n"));
        fs::write(Path::new(dir).join(".gitignore"), "b/\n").unwrap();
        fs::write(Path::new(dir).join(".temperignore"), "!b/\n").unwrap();
        let (_, out, _) = tempest(&["test", "-w", dir]);
        assert!(out.ends_with("Tests passed: 1 of 2\n"), "{out}");
        // And --ignorefile has the last word over both.
        let (_, out, _) = tempest(&["test", "-w", dir, "-ign", &list]);
        assert_eq!(out, "Tests passed: 1 of 1\n");
        fs::write(&list, "!b/\n").unwrap();
        fs::remove_file(Path::new(dir).join(".temperignore")).unwrap();
        let (_, out, _) = tempest(&["test", "-w", dir, "-ign", &list]);
        assert!(out.ends_with("Tests passed: 1 of 2\n"), "{out}");
        // `run` and `build` take it too, where Kotlin's `run` reads no
        // ignore file at all.
        fs::write(&list, "b/\n").unwrap();
        let (code, _, err) = tempest(&[
            "run",
            "-w",
            dir,
            "--library",
            "b",
            "-b",
            "interp",
            "-ign",
            &list,
        ]);
        assert_eq!(code, 1);
        assert!(err.contains("No library named b under "), "{err}");
        if built_in("js") {
            let (code, _, err) = tempest(&["build", "-w", dir, "-b", "js", "-ign", &list]);
            assert_eq!(code, 0, "{err}");
            assert!(!Path::new(dir).join("temper.out/js/b").exists());
        }
        let _ = fs::remove_file(&list);
    });
}

/// A library with a test that never ends, in `x/`, and one that passes,
/// in `y/`.
#[cfg(all(target_os = "linux", feature = "lua", feature = "py"))]
const HANGING: [(&str, &str); 2] = [
    (
        "x/x.temper",
        "test(\"hang\") { for (var i = 0; i < 5;) {} }\n",
    ),
    ("y/y.temper", "test(\"y\") { assert(true) }\n"),
];

/// The processes whose working directory is under `dir`, which are what
/// tempest started there, by their ids.
#[cfg(all(target_os = "linux", feature = "lua", feature = "py"))]
fn processes_in(dir: &Path) -> Vec<u32> {
    let dir = fs::canonicalize(dir).unwrap();
    let mut found = Vec::new();
    for entry in fs::read_dir("/proc").unwrap().flatten() {
        let Ok(id) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        if fs::read_link(entry.path().join("cwd")).is_ok_and(|cwd| cwd.starts_with(&dir)) {
            found.push(id);
        }
    }
    found
}

/// Whether a process is running: there, and not a zombie.
#[cfg(all(target_os = "linux", feature = "lua", feature = "py"))]
fn alive(id: u32) -> bool {
    let stat = fs::read_to_string(format!("/proc/{id}/stat")).unwrap_or_default();
    // `ID (NAME) STATE …`, the name possibly holding spaces.
    let state = stat.rsplit_once(") ").map(|(_, rest)| &rest[..1]);
    state.is_some_and(|s| s != "Z" && s != "X")
}

/// Waits up to `secs` for none of `ids` to be running.
#[cfg(all(target_os = "linux", feature = "lua", feature = "py"))]
fn all_gone(ids: &[u32], secs: u64) -> bool {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(secs);
    while ids.iter().any(|&id| alive(id)) {
        if std::time::Instant::now() > deadline {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    true
}

/// Whether a backend's tools are missing, by what tempest said; which
/// fails the test with `TEMPER_REQUIRE_CHECKERS`.
fn tools_missing(backend: &str, err: &str) -> bool {
    if !err.contains("couldn't run") {
        return false;
    }
    assert!(
        std::env::var_os("TEMPER_REQUIRE_CHECKERS").is_none(),
        "{backend}'s tools are missing (needed with TEMPER_REQUIRE_CHECKERS):\n{err}"
    );
    eprintln!("skipped {backend}: its tools are missing");
    true
}

/// Runs tempest in the background, noting the processes it starts in
/// `dir`'s `temper.out` while it runs; once it's started one, `signal`,
/// if given, is sent to tempest. Its status, stdout, stderr, and what it
/// started.
#[cfg(all(target_os = "linux", feature = "lua", feature = "py"))]
fn watch_tempest(
    args: &[&str],
    dir: &str,
    signal: Option<&str>,
) -> (std::process::ExitStatus, String, String, Vec<u32>) {
    let logs = std::env::temp_dir().join(format!(
        "tempest-cli-{}-{}",
        std::process::id(),
        Path::new(dir).file_name().unwrap().to_string_lossy()
    ));
    let (out_log, err_log) = (logs.with_extension("out"), logs.with_extension("err"));
    let mut tempest = Command::new(env!("CARGO_BIN_EXE_temper"))
        .args(args)
        .stdout(fs::File::create(&out_log).unwrap())
        .stderr(fs::File::create(&err_log).unwrap())
        .spawn()
        .unwrap();
    let out_dir = Path::new(dir).join("temper.out");
    let mut started: Vec<u32> = Vec::new();
    let mut signalled = false;
    let watch = std::time::Instant::now();
    let status = loop {
        if let Some(status) = tempest.try_wait().unwrap() {
            break status;
        }
        if out_dir.is_dir() {
            for id in processes_in(&out_dir) {
                if !started.contains(&id) {
                    started.push(id);
                }
            }
        }
        if let (Some(signal), false) = (signal, started.is_empty() || signalled) {
            // Once tempest has registered it, as it does right after
            // starting it.
            std::thread::sleep(std::time::Duration::from_millis(200));
            let id = tempest.id().to_string();
            let sent = Command::new("kill").args([signal, &id]).status().unwrap();
            assert!(sent.success());
            signalled = true;
        }
        if watch.elapsed().as_secs() > 180 {
            let _ = tempest.kill();
            panic!("{args:?}: temper still running after 180 s");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    let read = |path: &Path| {
        let text = fs::read_to_string(path).unwrap_or_default();
        let _ = fs::remove_file(path);
        text
    };
    (status, read(&out_log), read(&err_log), started)
}

/// `--timeout`: a test that never ends is killed, with nothing it
/// started left running, and fails, its run's other results kept: on
/// Lua, each tests file is its own run, and on Python, a library's tests
/// are one.
#[test]
#[cfg(all(target_os = "linux", feature = "lua", feature = "py"))]
fn test_timeout() {
    with_library("timeout", &HANGING, |dir| {
        for backend in ["lua", "py"] {
            let args = ["test", "-b", backend, "--timeout", "3", dir];
            let (status, out, err, started) = watch_tempest(&args, dir, None);
            if tools_missing(backend, &format!("{out}{err}")) {
                continue;
            }
            assert!(!started.is_empty(), "{backend}: nothing seen running");
            assert!(all_gone(&started, 0), "{backend}: left running");
            match backend {
                "lua" => {
                    let failed = "  failed  a/tests/x-test.lua - timed out after 3 s\n";
                    assert!(out.contains(failed), "{out}{err}");
                    assert!(out.ends_with("Tests passed: 1 of 2\n"), "{out}{err}");
                }
                _ => {
                    assert!(out.contains("a: py: timed out after 3 s\n"), "{out}{err}");
                    let tally = "Tests passed: 0 of 2 (2 not run)\n";
                    assert!(out.ends_with(tally), "{out}{err}");
                }
            }
            assert_eq!(status.code(), Some(1), "{out}{err}");
        }
        // TEMPER_TIMEOUT is the same; a wrong one is a usage error.
        let (code, _, err) = tempest(&["test", "--timeout", "0", dir]);
        assert_eq!(code, 2);
        assert!(
            err.starts_with("temper test: --timeout is whole seconds above 0, or none, not 0\n"),
            "{err}"
        );
        let output = Command::new(env!("CARGO_BIN_EXE_temper"))
            .args(["run", "-w", dir, "--library", "a", "-b", "interp"])
            .env("TEMPER_TIMEOUT", "soon")
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(2));
        assert!(
            err.starts_with(
                "temper run: TEMPER_TIMEOUT is whole seconds above 0, or none, not soon\n"
            ),
            "{err}"
        );
    });
}

/// Killing tempest kills what it started: by SIGTERM (or SIGINT, which
/// a test run may ignore), its handler kills each process group it
/// started; by SIGKILL, which no
/// handler sees, the parent-death signal kills each process it started.
#[test]
#[cfg(all(target_os = "linux", feature = "lua", feature = "py"))]
fn killing_tempest_kills_its_children() {
    with_library("killed", &HANGING, |dir| {
        for backend in ["lua", "py"] {
            for (signal, number) in [("-TERM", 15), ("-KILL", 9)] {
                let args = ["test", "-b", backend, "--timeout", "none", dir];
                let (status, out, err, started) = watch_tempest(&args, dir, Some(signal));
                if tools_missing(backend, &format!("{out}{err}")) {
                    break;
                }
                use std::os::unix::process::ExitStatusExt;
                assert_eq!(
                    status.signal(),
                    Some(number),
                    "{backend} {signal}: {out}{err}"
                );
                assert!(
                    !started.is_empty(),
                    "{backend} {signal}: nothing seen running"
                );
                // Orphans now, once tempest's gone, for init to reap.
                assert!(all_gone(&started, 5), "{backend} {signal}: left running");
            }
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_qualified_imports_keep_private_helpers_and_compose() {
    let files = [
        (
            "math/deep/ops.temper",
            r#"let twice(x: Int): Int { x + x }
export let scale(x: Int): Int { twice(x) }
"#,
        ),
        (
            "math/main.temper",
            r#"let { scale } = import("./deep");
export let adjust(x: Int): Int { scale(x) + 1 }
"#,
        ),
        (
            "temperTests/subtract.temper",
            "export let subtract(acc: Int, n: Int): Int { acc - n }",
        ),
        (
            "main.temper",
            r#"let { adjust as change } = import("./math");
let { subtract } = import("./temperTests");
let { scale } = import("./math/deep");
export let adjust(x: Int): Int { change(x) - 2 }
export let callback(): fn (Int): Int { scale }
export let fold(xs: Listed<Int>): Int { xs.reduceFrom(0, subtract) }
console.log("${adjust(4)} ${callback()(5)}");
"#,
        ),
        (
            "main.test.temper",
            r#"test("calls across modules") {
  assert(adjust(4) == 7);
  assert(callback()(5) == 10);
  assert(change(4) == 9);
  assert(fold([1, 2, 3]) == -6);
}
"#,
        ),
    ];
    with_library("elixir-imports", &files, |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        let root = Path::new(dir).join("temper.out/elixir/a");
        let text = fs::read_to_string(root.join("lib/main.ex")).unwrap();
        for expected in [
            "defp twice(x)",
            "Temper.A.Math.Deep.scale(x)",
            "Temper.A.Math.adjust(x)",
            "&Temper.A.Math.Deep.scale/1",
            "&Temper.A.TemperTests.subtract(&2, &1)",
        ] {
            assert!(text.contains(expected), "{text}");
        }
        assert_eq!(text.matches("def temper_main()").count(), 1);
        assert_eq!(text.matches("defmodule Temper.A.Math.Deep do").count(), 1);
        let tests = fs::read_to_string(root.join("test/main_test.exs")).unwrap();
        assert!(
            tests.contains("defmodule Temper.A.TemperTestsTest do"),
            "{tests}"
        );
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_imports_pass_immutable_types_between_dependencies() {
    let files = [
        (
            "data/main.temper",
            r#"
@auto("==")
export class Point(public x: Int) {}
export let point(x: Int): Point { new Point(x) }
"#,
        ),
        (
            "math/main.temper",
            r#"
let { Point, point } = import("../data");
export let next(p: Point): Point { point(p.x + 1) }
"#,
        ),
        (
            "main.temper",
            r#"
let { point } = import("./data");
let { next } = import("./math");
test("typed imports") {
  let p = point(41);
  assert(next(p) == point(42));
  assert(p.x == 41);
}
"#,
        ),
    ];
    with_library("elixir-typed-imports", &files, |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        let root = Path::new(dir).join("temper.out/elixir/a");
        let text = fs::read_to_string(root.join("lib/main.ex")).unwrap();
        assert!(text.contains("Temper.A.Data.point("), "{text}");
        assert!(!text.contains("temper_id"), "{text}");
        let tests = fs::read_to_string(root.join("test/main_test.exs")).unwrap();
        assert!(tests.contains("Temper.A.Data.Point.eq("), "{tests}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_imports_resolve_class_owners_and_identity() {
    let files = [
        (
            "models/main.temper",
            r#"export class Token(public x: Int) {
  public twice(): Int { x + x }
}"#,
        ),
        ("other/main.temper", "export class Token(public x: Int) {}"),
        (
            "main.temper",
            r#"
let { Token as Key } = import("./models");
let { Token as Other } = import("./other");
export let same(a: Key?, b: Key?): Boolean { a == b }
test("class imports") {
  let a = new Key(21);
  assert(same(a, a));
  assert(!same(a, new Key(21)));
  assert(a.twice() == 42);
  assert(new Other(5).x == 5);
}
"#,
        ),
    ];
    with_library("elixir-class-imports", &files, |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        let root = Path::new(dir).join("temper.out/elixir/a");
        let text = fs::read_to_string(root.join("lib/main.ex")).unwrap();
        let (models, other) = text.split_once("defmodule Temper.A.Other do").unwrap();
        assert!(models.contains("defstruct [:temper_id, :x]"), "{text}");
        assert!(other.contains("defstruct [:x]"), "{text}");
        assert_eq!(text.matches("make_ref()").count(), 1, "{text}");
        let tests = fs::read_to_string(root.join("test/main_test.exs")).unwrap();
        for call in [
            "Temper.A.Models.Token.new(21)",
            "Temper.A.Models.Token.twice(a)",
            "Temper.A.Other.Token.new(5)",
        ] {
            assert!(tests.contains(call), "{tests}");
        }
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_imports_dispatch_protocols_across_library_and_test_modules() {
    let files = [
        (
            "models/main.temper",
            r#"
export interface Metric {
  public get value(): Int;
  public score(): Int { value + 1 }
}
export class Base(public value: Int = 4) extends Metric {}
export let score(item: Metric): Int { item.score() }
"#,
        ),
        (
            "main.temper",
            r#"
let { Metric as Measure, Base, score } = import("./models");
export class Weighted(public value: Int) extends Measure {
  public score(): Int { value * 2 }
}
export let accepts(item: AnyValue?): Boolean { item is Measure }
export let attempt(item: AnyValue?): Int { score(item as Measure) orelse -1 }
export let baseline(): Int { score(new Base()) }
"#,
        ),
        (
            "main.test.temper",
            r#"
class Stub(public value: Int) extends Measure {}
test("imported protocol") {
  assert(baseline() == 5);
  assert(attempt(new Weighted(6)) == 12);
  assert(accepts(new Stub(7)));
  assert(attempt(new Stub(7)) == 8);
  assert(!accepts("wrong"));
  assert(attempt(null) == -1);
}
"#,
        ),
    ];
    with_library("elixir-import-protocol", &files, |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        let root = Path::new(dir).join("temper.out/elixir/a");
        let text = fs::read_to_string(root.join("lib/main.ex")).unwrap();
        let tests = fs::read_to_string(root.join("test/main_test.exs")).unwrap();
        let mix = fs::read_to_string(root.join("mix.exs")).unwrap();
        assert_eq!(text.matches("defprotocol Metric do").count(), 1, "{text}");
        assert!(
            text.contains("defimpl Temper.A.Models.Metric, for: Weighted"),
            "{text}"
        );
        assert!(
            tests.contains("defimpl Temper.A.Models.Metric, for: Stub"),
            "{tests}"
        );
        assert!(mix.contains("consolidate_protocols: Mix.env() != :test"));
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_imports_reject_protocol_implementations_requiring_a_heap() {
    with_library(
        "elixir-import-stateful",
        &[
            (
                "models/main.temper",
                "export interface Metric { public get value(): Int; }",
            ),
            (
                "main.temper",
                r#"
let { Metric } = import("./models");
export class Counter(public var value: Int) extends Metric {}
export let read(item: Metric): Int { item.value }
"#,
            ),
        ],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_ne!(code, 0, "{out}{err}");
            assert!(
                format!("{out}{err}").contains("stateful imported protocol implementation"),
                "{out}{err}"
            );
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_imports_keep_same_named_protocols_distinct_between_dependencies() {
    let files = [
        (
            "left/main.temper",
            "export interface Label { public text(): String; }",
        ),
        (
            "right/main.temper",
            "export interface Label { public text(): String; }",
        ),
        (
            "messages/main.temper",
            r#"
let { Label as Left } = import("../left");
let { Label as Right } = import("../right");
export class First() extends Left {
  public text(): String { "first" }
}
export class Second() extends Right {
  public text(): String { "second" }
}
export let first(): Left { new First() }
export let second(): Right { new Second() }
"#,
        ),
        (
            "main.temper",
            r#"
let { Label as Left } = import("./left");
let { Label as Right } = import("./right");
let { first, second } = import("./messages");
export let describe(item: AnyValue): String {
  if (item is Left) {
    "left ${item.text()}"
  } else if (item is Right) {
    "right ${item.text()}"
  } else {
    "unknown"
  }
}
test("protocol identity") {
  assert(describe(first()) == "left first");
  assert(describe(second()) == "right second");
  assert(describe("label") == "unknown");
}
"#,
        ),
    ];
    with_library("elixir-import-peers", &files, |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        let root = Path::new(dir).join("temper.out/elixir/a");
        let mix = fs::read_to_string(root.join("mix.exs")).unwrap();
        assert!(!mix.contains("consolidate_protocols"));
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_imports_reject_mutable_classes_and_nested_module_conflicts() {
    for (path, source, class, error) in [
        (
            "other",
            r#"let { Entry } = import("./models");
let { one } = import("./other");
export let value(): Int { new Entry(one()).x }"#,
            "export class Entry(public var x: Int) {}",
            "unsupported Elixir import class Entry",
        ),
        (
            "models/entry",
            r#"let { Entry } = import("./models");
let { one } = import("./models/entry");
export let value(): Int { new Entry(one()).x }"#,
            "export class Entry(public x: Int) {}",
            "duplicate Elixir dependency module Temper.A.Models.Entry",
        ),
    ] {
        with_library(
            "elixir-class-import-errors",
            &[
                ("main.temper", source),
                ("models/main.temper", class),
                (
                    &format!("{path}/main.temper"),
                    "export let one(): Int { 1 }",
                ),
            ],
            |dir| {
                let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
                assert_ne!(code, 0, "{out}{err}");
                assert!(format!("{out}{err}").contains(error), "{out}{err}");
            },
        );
    }
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_imports_follow_frontend_initializer_order() {
    // Temper schedules the assignment before both exports, including first.
    let files = [
        (
            "math/main.temper",
            r#"
var n = 40;
export let first = n;
n = n + 2;
export let last = n;
export let wrapped = last * 1073741824;
"#,
        ),
        (
            "main.temper",
            r#"
let { first, last, wrapped } = import("./math");
test("scalar snapshots") {
  assert(first == 42);
  assert(last == 42);
  assert(wrapped == -2147483648);
}
"#,
        ),
    ];
    with_library("elixir-value-imports", &files, |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        for expected in [
            "def first(), do: 42",
            "def last(), do: 42",
            "def wrapped(), do: -2147483648",
        ] {
            assert!(text.contains(expected), "{text}");
        }
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_imports_decline_unsafe_initializers() {
    for dependency in [
        r#"let log(): Int { console.log("side effect"); 2 }
           export let number = [1, log()][0];"#,
        "export let number = [1, 2][2];",
        "export let number = [1, 2][-1];",
        "let loopForever(): Int { loopForever() } export let number = loopForever();",
        "export var number = 1; number = 2;",
        "var n = 1; export let number = n; n = 2; export let current(): Int { n }",
    ] {
        with_library(
            "elixir-unsafe-imports",
            &[
                ("math/main.temper", dependency),
                (
                    "main.temper",
                    r#"let { number } = import("./math"); export let read(): Int { number }"#,
                ),
            ],
            |dir| {
                let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
                assert_ne!(code, 0, "{dependency}");
                assert!(
                    format!("{out}{err}").contains("without runtime initialization"),
                    "{dependency}: {out}{err}"
                );
            },
        );
    }
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_imports_evaluate_defaults_lazily_in_parameter_order() {
    let files = [
        (
            "helpers/main.temper",
            r##"
let fallback(): Int {
  console.log("default");
  21
}
export let pick(x: Int = fallback(), y: Int = x): Int { x + y }
export let flag(enabled: Boolean = true): Boolean { enabled }
export let label(name: String? = "guest"): String? { name }
export class Pairing(public x: Int = fallback(), public y: Int = x) {
  public total(extra: Int = fallback()): Int { x + y + extra }
}
"##,
        ),
        (
            "main.temper",
            r##"
let { pick, flag, label, Pairing } = import("./helpers");
let missing(): Int? { console.log("missing"); null }
console.log("${pick()} ${pick(2)} ${pick(missing(), 1)}");
console.log("${flag(false)} ${flag()} ${label(null) ?? "-"}");
console.log("${new Pairing(3).total(1)} ${new Pairing().total()}");
"##,
        ),
    ];
    with_library("elixir-import-defaults", &files, |dir| {
        let run = |backend| tempest(&["run", "-w", dir, "-b", backend, "--library", "a"]);
        let (code, expected, err) = run("interp");
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            expected,
            "default\nmissing\ndefault\n42 4 22\nfalse true guest\ndefault\ndefault\n7 63\n"
        );
        let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(text.contains(r"def pick(x \\ nil, y \\ nil)"), "{text}");
        assert!(text.contains("%__MODULE__{x: x, y: y}"), "{text}");
        assert!(!text.contains("pairing = %__MODULE__{}"), "{text}");
        assert!(!text.contains("%{pairing |"), "{text}");
        assert!(!text.contains("state"), "{text}");
        if let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") {
            // Temper passes explicit nil for omitted arguments. Also check
            // the shorter arities exposed directly to Elixir callers.
            let host = Command::new(elixir)
                .current_dir(Path::new(dir).join("temper.out/elixir/a"))
                .args([
                    "-r",
                    "lib/main.ex",
                    "-e",
                    r#"
alias Temper.A.Helpers
alias Temper.A.Helpers.Pairing
42 = Helpers.pick()
4 = Helpers.pick(2)
false = Helpers.flag(false)
true = Helpers.flag()
"guest" = Helpers.label()
%Pairing{x: 21, y: 21} = p = Pairing.new()
63 = Pairing.total(p)
7 = Pairing.total(Pairing.new(3), 1)
"#,
                ])
                .output()
                .unwrap();
            assert!(
                host.status.success(),
                "{}",
                String::from_utf8_lossy(&host.stderr)
            );
            assert_eq!(host.stdout, b"default\ndefault\ndefault\n");
            let (code, out, err) = run("elixir");
            assert_eq!(code, 0, "{err}");
            assert_eq!(out, expected, "{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_optional_captures_apply_defaults_at_invocation() {
    let files = [
        (
            "headers/main.temper",
            r#"
let fallback(): String {
  console.log("default");
  "application/json"
}
export let select(path: String, accept: String = fallback(), reply: String = accept): String {
  "${path}:${accept}:${reply}"
}
"#,
        ),
        (
            "main.temper",
            r#"
let { select } = import("./headers");
let missing(): String? { console.log("missing"); null }
let local(enabled: Boolean = true, size: Int = 42): String { "${enabled}:${size}" }
export let route(path: String): Void {
  let direct = select;
  let transform = [select][0];
  let options = [local][0];
  console.log("start");
  console.log(direct(path, "alias"));
  console.log(transform(path));
  console.log(transform(path, "text/plain"));
  console.log(transform(path, missing(), "reply"));
  console.log(transform(path, "given", "exact"));
  console.log(options());
  console.log(options(false, 0));
}
route("/one");
"#,
        ),
    ];
    with_library("elixir-optional-captures", &files, |dir| {
        let run = |backend| tempest(&["run", "-w", dir, "-b", backend, "--library", "a"]);
        let (code, expected, err) = run("interp");
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            expected,
            "start\n/one:alias:alias\ndefault\n/one:application/json:application/json\n/one:text/plain:text/plain\nmissing\ndefault\n/one:application/json:reply\n/one:given:exact\ntrue:42\nfalse:0\n"
        );
        let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(!text.contains("direct = &"), "{text}");
        for fragment in [
            "&Temper.A.Headers.select/3",
            "&local/2",
            "transform.(path, nil, nil)",
            "options.(false, 0)",
        ] {
            assert!(text.contains(fragment), "{text}");
        }
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = run("elixir");
            assert_eq!(code, 0, "{err}");
            assert_eq!(out, expected, "{err}");
            assert!(!err.contains("warning:"), "{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_local_defaults_capture_outer_values_and_prior_arguments() {
    let source = r#"
let trace(value: String): String {
  console.log("default:${value}");
  value
}
export let route(path: String): Void {
  let render(name: String = trace(path), header: String = trace(name)): String {
    "${name}:${header}"
  }
  console.log("ready");
  console.log(render());
  console.log(render("json"));
  console.log(render("text", "plain"));
}
route("/orders");
"#;
    with_library("elixir-local-defaults", &[("main.temper", source)], |dir| {
        let run = |backend| {
            let (code, out, err) = tempest(&["run", "-w", dir, "--library", "a", "-b", backend]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(!err.contains("warning:"), "{err}");
            out
        };
        let expected = run("interp");
        assert_eq!(
            expected,
            "ready\ndefault:/orders\ndefault:/orders\n/orders:/orders\ndefault:json\njson:json\ntext:plain\n"
        );
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            assert_eq!(run("elixir"), expected);
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_libraries_check_state_arguments_before_startup() {
    // The producer also exports next/1 through its default argument.
    // That argument is the state map, not the caller's Int.
    let files = [
        (
            "main.temper",
            r#"export var count = 0;
export let next(n: Int = 1): Int { count += n; count }
console.log("producer started");"#,
        ),
        (
            "buyer/config.temper.md",
            "    export let name = \"buyer\";\n",
        ),
        (
            "buyer/main.temper",
            r#"let { next } = import("a");
console.log("consumer started");
console.log("${next(2)}");"#,
        ),
    ];
    with_library("elixir-state-abi", &files, |dir| {
        let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") else {
            return;
        };
        let (code, out, err) = tempest(&["run", "-w", dir, "--library", "buyer", "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        assert_eq!(out, "producer started\nconsumer started\n2\n");

        // Loading stale packages must fail before either initializer.
        for (producer, error) in [
            (
                "def next(n), do: n",
                "expected stateful Temper export Temper.A.next/2",
            ),
            (
                r#"Module.register_attribute(__MODULE__, :temper_state, persist: true)
  @temper_state %{next: [{Temper.A, :old_count}]}
  def next(state, n), do: {n, state}"#,
                "incompatible Temper state for Temper.A.next/2",
            ),
        ] {
            let script = format!(
                r#"defmodule Temper.A do
  {producer}
  def temper_main(), do: IO.puts("producer started")
end
Code.require_file("temper.out/elixir/buyer/lib/main.ex")
Temper.Buyer.temper_main()"#
            );
            let result = Command::new(&elixir)
                .current_dir(dir)
                .args(["-e", &script])
                .output()
                .unwrap();
            assert!(!result.status.success(), "{result:?}");
            assert!(result.stdout.is_empty(), "{result:?}");
            let log = String::from_utf8(result.stderr).unwrap();
            assert!(log.contains(error), "{log}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_libraries_share_qualified_scalar_snapshots_across_diamond() {
    let files = [
        (
            "main.temper",
            r#"export var count = 0;
export let next(n: Int = 1): Int { count += n; count }
console.log("producer started");
"#,
        ),
        (
            "left/config.temper.md",
            r#"    export let name = "left";
"#,
        ),
        (
            "left/main.temper",
            r#"let { next } = import("a");
export var count = 10;
export let advance(): Int { count += 1; next() }
console.log("left ${advance()}");
"#,
        ),
        (
            "right/config.temper.md",
            r#"    export let name = "right";
"#,
        ),
        (
            "right/main.temper",
            r#"let { next } = import("a");
export let advance(): Int { next(2) }
console.log("right ${advance()}");
"#,
        ),
        (
            "shop/config.temper.md",
            r#"    export let name = "shop";
"#,
        ),
        (
            "shop/main.temper",
            r#"let { count as baseline, next } = import("a");
let { count as seed, advance as left } = import("left");
let { advance as right } = import("right");
export var count = 20;
export let step(): Int { count += 1; left() + right() }
console.log("${baseline} ${seed} ${step()} ${next()} ${count}");
test("first") { assert(next() == 8); }
test("second") { assert(step() == 20); assert(baseline == 3); }
"#,
        ),
    ];
    with_library("elixir-state-diamond", &files, |dir| {
        let run = |backend| tempest(&["run", "-w", dir, "-b", backend, "--library", "shop"]);
        let (code, expected, err) = run("interp");
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            expected,
            "producer started\nleft 1\nright 3\n3 11 10 7 21\n"
        );
        let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") else {
            return;
        };
        let (code, out, err) = run("elixir");
        assert_eq!(code, 0, "{out}{err}");
        assert_eq!(out, expected);
        let (code, out, err) = tempest(&[
            "test",
            "-w",
            dir,
            "--library",
            "shop",
            "-b",
            "interp",
            "-b",
            "elixir",
        ]);
        assert_eq!(code, 0, "{out}{err}");
        assert!(out.ends_with("Tests passed: 4 of 4\n"), "{out}{err}");
        let result = Command::new(elixir)
            .current_dir(dir)
            .args([
                "-r",
                "temper.out/elixir/shop/lib/main.ex",
                "-e",
                r#"
initial = Temper.Shop.temper_main()
{18, updated} = Temper.Shop.step(initial)
10 = Temper.A.count(updated)
13 = Temper.Left.count(updated)
22 = Temper.Shop.count(updated)
7 = Temper.A.count(initial)
12 = Temper.Left.count(initial)
21 = Temper.Shop.count(initial)
^initial = Temper.Shop.temper_main()
"#,
            ])
            .output()
            .unwrap();
        assert!(
            result.status.success() && result.stderr.is_empty(),
            "{result:?}"
        );
        assert_eq!(
            String::from_utf8(result.stdout).unwrap(),
            expected.repeat(2)
        );
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_libraries_initialize_shared_dependencies_once_per_run() {
    let files = [
        (
            "main.temper",
            r#"console.log("setup"); export let price(n: Int): Int { n * 3 }"#,
        ),
        ("left/config.temper.md", "    export let name = \"left\";\n"),
        (
            "left/main.temper",
            r#"let { price } = import("a");
console.log("left");
export let subtotal(n: Int): Int { price(n) }"#,
        ),
        (
            "right/config.temper.md",
            "    export let name = \"right\";\n",
        ),
        (
            "right/main.temper",
            r#"let { price } = import("a");
console.log("right");
export let shipping(): Int { price(1) }"#,
        ),
        ("shop/config.temper.md", "    export let name = \"shop\";\n"),
        (
            "shop/main.temper",
            r#"let { shipping } = import("right");
let { subtotal } = import("left");
export let total(n: Int): Int { subtotal(n) + shipping() }
console.log("total ${total(4)}");
test("one item") { assert(total(1) == 6); }"#,
        ),
    ];
    with_library("elixir-import-libraries", &files, |dir| {
        let run = |backend| tempest(&["run", "-w", dir, "-b", backend, "--library", "shop"]);
        let (code, expected, err) = run("interp");
        assert_eq!(code, 0, "{err}");
        assert_eq!(expected.matches("setup\n").count(), 1, "{expected}");
        assert!(expected.ends_with("total 15\n"), "{expected}");
        let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") else {
            return;
        };
        let (code, out, err) = run("elixir");
        assert_eq!(code, 0, "{out}{err}");
        assert_eq!(out, expected, "{err}");
        let (code, out, err) = tempest(&["test", "-w", dir, "-b", "elixir", "--library", "shop"]);
        assert_eq!(code, 0, "{out}{err}");
        assert!(out.ends_with("Tests passed: 1 of 1\n"), "{out}{err}");
        let result = Command::new(elixir)
            .current_dir(dir)
            .args([
                "-r",
                "temper.out/elixir/shop/lib/main.ex",
                "-e",
                "IO.puts(:loaded); Temper.Shop.temper_main(); Temper.Shop.temper_main()",
            ])
            .output()
            .unwrap();
        assert!(
            result.status.success() && result.stderr.is_empty(),
            "{result:?}"
        );
        assert_eq!(
            String::from_utf8(result.stdout).unwrap(),
            format!("loaded\n{expected}{expected}")
        );
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_imports_share_updates_across_root_functions_and_tests() {
    let files = [
        (
            "counter/main.temper",
            r#"
export var calls = 0;
export let bump(): Int { calls += 1; calls }
"#,
        ),
        (
            "main.temper",
            r#"
let { calls, bump } = import("./counter");
export let request(): Int { bump() }
export let original(): Int { calls }
request();
test("first") { assert(request() == 2); assert(original() == 0); }
test("next") { assert(request() == 3); assert(calls == 0); }
"#,
        ),
    ];
    with_library("elixir-import-update", &files, |dir| {
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 4 of 4\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_imports_snapshot_owner_counters_and_isolate_runs() {
    let counter = r#"
export var calls = 0;
export let bump(): Int { calls += 1; calls }
console.log("setup");
"#;
    let files = [
        ("left/main.temper", counter),
        ("right/main.temper", counter),
        (
            "main.temper",
            r#"
let { calls as left, bump as nextLeft } = import("./left");
let { calls as right, bump as nextRight } = import("./right");
export var calls = 30;
console.log("${left} ${nextLeft()} ${left} ${nextLeft()}");
console.log("${right} ${nextRight()} ${right} ${nextLeft()} ${calls}");
"#,
        ),
    ];
    with_library("elixir-import-counter", &files, |dir| {
        let run = |backend| tempest(&["run", "-w", dir, "-b", backend, "--library", "a"]);
        let (code, expected, err) = run("interp");
        assert_eq!(code, 0, "{err}");
        assert_eq!(expected, "setup\nsetup\n0 1 0 2\n0 1 0 3 30\n");
        let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") else {
            return;
        };
        let (code, out, err) = run("elixir");
        assert_eq!(code, 0, "{err}");
        assert_eq!(out, expected);
        let result = Command::new(elixir)
            .current_dir(dir)
            .args([
                "-r",
                "temper.out/elixir/a/lib/main.ex",
                "-e",
                r#"
alias Temper.A
snapshot = A.temper_main()
30 = A.calls(snapshot)
3 = A.Left.calls(snapshot)
1 = A.Right.calls(snapshot)
{4, next} = A.Left.bump(snapshot)
1 = A.Right.calls(next)
3 = A.Left.calls(snapshot)
^snapshot = A.temper_main()
"#,
            ])
            .output()
            .unwrap();
        assert!(
            result.status.success() && result.stderr.is_empty(),
            "{result:?}"
        );
        assert_eq!(
            String::from_utf8(result.stdout).unwrap(),
            expected.repeat(2)
        );
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_imports_thread_snapshots_through_intermediate_startup_and_calls() {
    let files = [
        (
            "counter/main.temper",
            r#"
export var calls = 0;
export let bump(): Int { calls += 1; calls }
console.log("counter");
"#,
        ),
        (
            "gate/main.temper",
            r#"
let { calls, bump } = import("../counter");
export let original(): Int { calls }
export let request(): Int { bump() }
console.log("gate ${request()}");
"#,
        ),
        (
            "service/main.temper",
            r#"
let { request } = import("../gate");
export let forward(): Int { request() }
"#,
        ),
        (
            "main.temper",
            r#"
let { calls, bump } = import("./counter");
let { original } = import("./gate");
let { forward } = import("./service");
export let step(): Int { forward() }
console.log("${calls} ${original()} ${step()} ${bump()} ${step()}");
test("direct and forwarded calls") { assert(step() == 5); assert(bump() == 6); }
test("later snapshot") { assert(step() == 7); assert(calls == 1); assert(original() == 0); }
"#,
        ),
    ];
    with_library("elixir-import-chain", &files, |dir| {
        let run = |backend| tempest(&["run", "-w", dir, "-b", backend, "--library", "a"]);
        let (code, expected, err) = run("interp");
        assert_eq!(code, 0, "{err}");
        assert_eq!(expected, "counter\ngate 1\n1 0 2 3 4\n");
        let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") else {
            return;
        };
        let (code, out, err) = run("elixir");
        assert_eq!(code, 0, "{err}");
        assert_eq!(out, expected);
        let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        assert!(out.ends_with("Tests passed: 4 of 4\n"), "{out}{err}");
        let result = Command::new(elixir)
            .current_dir(dir)
            .args([
                "-r",
                "temper.out/elixir/a/lib/main.ex",
                "-e",
                r#"
alias Temper.A
initial = A.temper_main()
{5, left} = A.step(initial)
{5, ^left} = A.Counter.bump(initial)
{6, right} = A.Service.forward(left)
4 = A.Counter.calls(initial)
5 = A.Counter.calls(left)
6 = A.Counter.calls(right)
{0, ^right} = A.Gate.original(right)
^initial = A.temper_main()
"#,
            ])
            .output()
            .unwrap();
        assert!(
            result.status.success() && result.stderr.is_empty(),
            "{result:?}"
        );
        assert_eq!(
            String::from_utf8(result.stdout).unwrap(),
            expected.repeat(2)
        );
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_imports_test_only_snapshot_after_library_startup() {
    let files = [
        (
            "counter/main.temper",
            r#"
export var calls = 0;
export let bump(): Int { calls += 1; calls }
"#,
        ),
        (
            "main.temper",
            r#"
let { bump } = import("./counter");
export let step(): Int { bump() }
step();
"#,
        ),
        (
            "main.test.temper",
            r#"
let { calls as baseline } = import("./counter");
test("post-start snapshot") { assert(baseline == 1); assert(step() == 2); }
test("stable snapshot") { assert(step() == 3); assert(baseline == 1); }
"#,
        ),
    ];
    with_library("elixir-test-only-import", &files, |dir| {
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 4 of 4\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_imports_run_clients_after_the_library_root() {
    let files = [
        (
            "shared/main.temper",
            r#"
export let prefix = "/orders";
console.log("shared");
"#,
        ),
        (
            "main.temper",
            r#"
let { prefix } = import("./shared");
export class Reply(public status: Int, public path: String) {}
export let route(id: Int): Reply {
  new Reply(if (id > 0) { 200 } else { 404 }, "${prefix}/${id}")
}
console.log("root");
"#,
        ),
        (
            "client/main.temper",
            r#"
let { route, Reply } = import("..");
let { prefix } = import("../shared");
export let request(id: Int): String {
  let reply: Reply = route(id);
  "${reply.status} ${reply.path}"
}
console.log(prefix);
console.log(request(42));
"#,
        ),
        (
            "client/retry/main.temper",
            r#"
let { request } = import("..");
console.log(request(0));
"#,
        ),
    ];
    with_library("elixir-import-root", &files, |dir| {
        let run = |backend| tempest(&["run", "-w", dir, "-b", backend, "--library", "a"]);
        let (code, expected, err) = run("interp");
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            expected,
            "shared\nroot\n/orders\n200 /orders/42\n404 /orders/0\n"
        );
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, actual, err) = run("elixir");
            assert_eq!(code, 0, "{err}");
            assert_eq!(actual, expected, "{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_imports_run_shared_setup_once_before_requests() {
    let files = [
        (
            "shared/main.temper",
            r#"
console.log("setup:shared");
export let tag(x: String): String { "[${x}]" }
"#,
        ),
        (
            "left/main.temper",
            r#"
let { tag } = import("../shared");
console.log(tag("setup:left"));
export let left(x: String): String { tag("left:${x}") }
"#,
        ),
        (
            "right/main.temper",
            r#"
let { tag } = import("../shared");
console.log(tag("setup:right"));
export let right(x: String): String { tag("right:${x}") }
"#,
        ),
        (
            "main.temper",
            r#"
let { right } = import("./right");
let { left } = import("./left");
console.log("root");
console.log(left(right("/orders")));
console.log(left(right("/users")));
"#,
        ),
    ];
    with_library("elixir-import-startup", &files, |dir| {
        let run = |backend| tempest(&["run", "-w", dir, "-b", backend, "--library", "a"]);
        let (code, expected, err) = run("interp");
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            expected,
            "setup:shared\n[setup:left]\n[setup:right]\nroot\n[left:[right:/orders]]\n[left:[right:/users]]\n"
        );
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        assert!(out.is_empty(), "{out}");
        if let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") {
            let (code, out, err) = run("elixir");
            assert_eq!(code, 0, "{out}{err}");
            assert_eq!(out, expected);
            // Loading the library is silent. Each explicit run gets a fresh startup.
            let host = Command::new(elixir)
                .current_dir(Path::new(dir).join("temper.out/elixir/a"))
                .args([
                    "-r",
                    "lib/main.ex",
                    "-e",
                    "IO.puts(:loaded); Temper.A.temper_main(); Temper.A.temper_main()",
                ])
                .output()
                .unwrap();
            assert!(host.status.success(), "{host:?}");
            assert_eq!(
                String::from_utf8(host.stdout).unwrap(),
                format!("loaded\n{expected}{expected}")
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_imports_reject_unhandled_semantics_and_module_collisions() {
    let root =
        r#"let { scale } = import("./math"); export let applyScale(x: Int): Int { scale(x) }"#;
    let function = "export let scale(x: Int): Int { x + x }";
    for (source, dependency, error) in [
        // The surface signature is scalar, but the exported function
        // would need an extra heap argument to access the mutable list.
        (
            root.to_string(),
            r#"export let scale(x: Int): Int {
  let items = new ListBuilder<Int>();
  items.add(x);
  items.add(x);
  items[0] + items[1]
}"#
            .into(),
            "unsupported Elixir import signature",
        ),
        // A generic argument alone does not make a dependency heap-free.
        (
            root.to_string(),
            r#"export let scale<T>(x: T): T {
  let items = new ListBuilder<T>();
  items.add(x);
  items[0]
}"#
            .into(),
            "unsupported Elixir import signature",
        ),
        (
            r#"let { scale, Order } = import("./math");
export let applyScale(): Order { scale(new Order()) }"#
                .into(),
            r#"export interface Item {}
export class Order extends Item {}
export let scale<T extends Item>(x: T): T { x }"#
                .into(),
            "unsupported Elixir import signature",
        ),
        (
            r#"let { scale } = import("./math");
export let applyScale(x: Int): List<Int> { scale(x) }"#
                .into(),
            "export let scale<T>(x: T): List<T> { [x] }".into(),
            "unsupported Elixir import signature",
        ),
        (
            format!("{root}\nexport class Math {{}}"),
            function.to_string(),
            "duplicate Elixir dependency module",
        ),
    ] {
        with_library(
            "elixir-import-errors",
            &[("main.temper", &source), ("math/main.temper", &dependency)],
            |dir| {
                let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
                assert_ne!(code, 0, "{source} / {dependency}");
                assert!(format!("{out}{err}").contains(error), "{out}{err}");
            },
        );
    }
    let aliases = r#"
let { scale as left } = import("./math-lib");
let { scale as right } = import("./math_lib");
export let difference(x: Int): Int { left(x) - right(x) }
"#;
    with_library(
        "elixir-import-paths",
        &[
            ("main.temper", aliases),
            ("math-lib/main.temper", function),
            ("math_lib/main.temper", function),
        ],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_ne!(code, 0);
            assert!(
                format!("{out}{err}")
                    .contains("duplicate Elixir dependency module Temper.A.MathLib"),
                "{out}{err}"
            );
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_build_and_run() {
    let source = r##"
export let limit = 2147483647;
export let addDelta(state: Int, delta: Int): Int { state + delta }
let fib(n: Int): Int {
    if (n < 2) { return n; }
    fib(n - 1) + fib(n - 2)
}
let sum(n: Int): Int {
    var acc = 0;
    var i = 0;
    while (i < n) {
        if (i % 2 == 0) { acc += i; }
        i += 1;
    }
    acc
}
let divide(a: Int, b: Int): Int { (a / b) orelse 999 }
console.log("fib=${fib(8)} sum=${sum(5)}");
console.log("${addDelta(limit, 1)} ${divide(-5, 2)} ${divide(5, 0)}");
console.log("#{1 + 2} λ");
"##;
    with_library("elixir", &[("demo.temper", source)], |dir| {
        let (code, _, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{err}");
        let file = Path::new(dir).join("temper.out/elixir/a/lib/main.ex");
        let text = fs::read_to_string(file).unwrap();
        assert!(text.contains("def add_delta(state, delta)"));
        assert!(text.contains("defp fib(n)"));
        if temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
            eprintln!("skipping Elixir execution, elixir unavailable");
            return;
        }
        let run = |backend| tempest(&["run", "-b", backend, "-w", dir, "--library", "a"]);
        let (code, expected, err) = run("interp");
        assert_eq!(code, 0, "{err}");
        assert_eq!(expected, "fib=21 sum=6\n-2147483648 -2 999\n#{1 + 2} λ\n");
        let (code, out, err) = run("elixir");
        assert_eq!(code, 0, "{err}");
        assert_eq!(out, expected, "{err}");
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_reports_unsupported_declarations() {
    with_library(
        "elixir-class",
        &[(
            "box.temper",
            "export class Box { public static answers = [42]; }\n",
        )],
        |dir| {
            let (code, _, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
            assert_eq!(code, 1);
            assert!(
                err.contains("Elixir backend: nonconstant static property")
                    && err.contains("box.temper"),
                "{err}"
            );
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_class_constants_keep_visibility_and_scope() {
    let source = r#"
export class Limits {
  public static defaultPort = 80;
  private static tlsPort = 443;
  public static port(secure: Boolean): Int {
    if (secure) { Limits.tlsPort } else { Limits.defaultPort }
  }
}
export let readPort(): Int { Limits.defaultPort }
test("static constants") {
  assert(readPort() == 80);
  assert(Limits.defaultPort == 80);
  assert(Limits.port(true) == 443);
}
class LocalOnly { public static message = "ok"; }
test("test-only static field") { assert(LocalOnly.message == "ok"); }
"#;
    with_library(
        "elixir-class-constants",
        &[("main.temper", source)],
        |dir| {
            let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(status, 0, "{out}{err}");
            let root = Path::new(dir).join("temper.out/elixir/a");
            let code = fs::read_to_string(root.join("lib/main.ex")).unwrap();
            for snippet in [
                "defstruct []",
                "def default_port(), do: 80",
                "defp tls_port(), do: 443",
                "Limits.default_port()",
            ] {
                assert!(code.contains(snippet), "{code}");
            }
            assert!(
                !code.contains("LocalOnly") && !code.contains("temper_id"),
                "{code}"
            );
            let tests = fs::read_to_string(root.join("test/main_test.exs")).unwrap();
            assert!(
                tests.contains("defmodule LocalOnly") && tests.contains("LocalOnly.message()"),
                "{tests}"
            );
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (status, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(status, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 4 of 4\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_static_factory_folds_only_pure_literal_construction() {
    let source = r#"
export class Pairing {
  public first: String;
  public second: String;
  private constructor(a: String, b: String) {
    this.second = a;
    this.first = b;
  }
  private static pair(x: String, y: String): Pairing { new Pairing(y, x) }
  public static example = Pairing.pair("left", "right");
  public static label = Pairing.example.first;
}
test("static factory") {
  assert(Pairing.label == "left");
  assert(Pairing.example.second == "right");
}
"#;
    with_library("elixir-static-factory", &[("main.temper", source)], |dir| {
        let root = Path::new(dir);
        let path = root.join("main.temper");
        let build = || {
            let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(status, 0, "{out}{err}");
            fs::read_to_string(root.join("temper.out/elixir/a/lib/main.ex")).unwrap()
        };
        let code = build();
        assert!(
            code.contains(r#"def example(), do: %__MODULE__{second: "right", first: "left"}"#),
            "{code}"
        );
        assert!(code.contains(r#"def label(), do: "left""#), "{code}");
        assert!(
            !code.contains("defp pair(") && !code.contains("defp new("),
            "{code}"
        );
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (status, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(status, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
        fs::write(
            &path,
            source.replace(
                "public static label",
                r#"public static build(s: String): Pairing { Pairing.pair(s, s) }
  public static label"#,
            ),
        )
        .unwrap();
        let live = build();
        assert!(
            live.contains("defp pair(") && live.contains("defp new("),
            "{live}"
        );
        for bad in [
            source.replace("new Pairing(y, x)", "console.log(x); new Pairing(y, x)"),
            source.replace("this.second = a;", "console.log(a); this.second = a;"),
            source.replace("public first:", "public var first:"),
            source.to_owned() + "\nexport let same(a: Pairing?, b: Pairing?): Boolean { a == b }",
        ] {
            fs::write(&path, bad).unwrap();
            let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert!(
                status != 0 && format!("{out}{err}").contains("nonconstant static property"),
                "{out}{err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_constructor_joins_preserve_the_selected_struct() {
    let source = r#"
export class Carry {
  public carrying: Boolean;
  public state: Int;
  public constructor(start: Int) {
    this.carrying = false;
    this.state = 0;
    if (start != 0) {
      this.carrying = true;
      this.state = start;
    }
  }
}
export class Decision {
  public selected: Int;
  public result: Int;
  public constructor(left: Int, right: Int) {
    if (left > right) { this.selected = left; } else { this.selected = right; }
    this.result = this.selected + 1;
  }
}
test("branch values remain visible after construction") {
  let zero = new Carry(0);
  assert(!zero.carrying);
  assert(zero.state == 0);
  let full = new Carry(5);
  assert(full.carrying);
  assert(full.state == 5);
  assert(new Decision(7, 2).result == 8);
  assert(new Decision(1, 3).result == 4);
}
"#;
    with_library("elixir-ctor-join", &[("main.temper", source)], |dir| {
        let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(status, 0, "{out}{err}");
        let code =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(
            code.contains("carry = %__MODULE__{carrying: false, state: 0}"),
            "{code}"
        );
        assert!(
            code.contains("%{carry | carrying: true, state: start}"),
            "{code}"
        );
        assert!(code.contains("decision = if "), "{code}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (status, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(status, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_static_structs_require_unobservable_construction() {
    let source = r#"
export class Endpoint(public host: String, public port: Int) {
  public static local = new Endpoint("localhost", 4000);
  public static defaultPort = Endpoint.local.port;
}
test("constant field order") {
  assert(Endpoint.local.host == "localhost");
  assert(Endpoint.defaultPort == 4000);
}
"#;
    with_library("elixir-static-struct", &[("main.temper", source)], |dir| {
        let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(status, 0, "{out}{err}");
        let root = Path::new(dir);
        let code = fs::read_to_string(root.join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(
            code.contains(r#"def local(), do: %__MODULE__{host: "localhost", port: 4000}"#),
            "{code}"
        );
        assert!(code.contains("def default_port(), do: 4000"), "{code}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (status, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(status, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
        for unsupported in [
            format!("{source}\nexport let same(a: Endpoint?, b: Endpoint?): Boolean {{ a == b }}"),
            source.replace("public port", "public var port"),
            source.replace("4000);", "getPort());") + "\nlet getPort(): Int { 4000 }",
        ] {
            fs::write(root.join("main.temper"), unsupported).unwrap();
            let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert!(
                status != 0 && format!("{out}{err}").contains("nonconstant static property"),
                "{out}{err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_static_interface_helpers_share_state_with_default_methods() {
    if temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
        return temper_be_testkit::missing("elixir");
    }
    let source = r#"
interface Counter {
  public next(): Int;
  public static step(c: Counter): Int { c.next() }
  public twice(): Int { Counter.step(this) + Counter.step(this) }
}
class Meter(private var n: Int) extends Counter {
  public next(): Int { n += 1; n }
}
let c: Counter = new Meter(0);
console.log(Counter.step(c).toString());
console.log(c.twice().toString());
console.log(c.next().toString());
"#;
    with_library("elixir-mixed-interface", &[("api.temper", source)], |dir| {
        for backend in ["interp", "elixir"] {
            let (code, out, err) = tempest(&["run", "-w", dir, "--library", "a", "-b", backend]);
            assert_eq!(code, 0, "{out}{err}");
            assert_eq!(out, "1\n5\n4\n");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_static_interface_functions_do_not_dispatch_on_a_receiver() {
    let source = r#"
export interface Rules {
  public static port = 80;
  private static base(): Int { Rules.port }
  public static defaultPort(): Int { Rules.base() }
  public static next(c: Counter): Int { c.tick() }
}
export class Counter(private var n: Int) extends Rules {
  public tick(): Int { n += 1; n }
}
test("static interface methods") {
  assert(Rules.defaultPort() == 80);
  let c = new Counter(0);
  assert(Rules.next(c) == 1);
  assert(Rules.next(c) == 2);
}
"#;
    with_library(
        "elixir-static-interface",
        &[("main.temper", source)],
        |dir| {
            let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(status, 0, "{out}{err}");
            let code =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert!(
                code.contains("defmodule Rules do")
                    && code.contains("defp base()")
                    && code.contains("def next(state, c)"),
                "{code}"
            );
            assert!(
                !code.contains("defprotocol")
                    && !code.contains("defimpl")
                    && code.matches("defstruct").count() == 1,
                "{code}"
            );
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (status, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(status, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_private_string_builders_require_one_unobserved_append_chain() {
    let source = r#"
export let empty(): String {
  let b = new StringBuilder();
  b.toString()
}
export let single(s: String): String {
  let b = new StringBuilder();
  b.append(s);
  b.toString()
}
export let join(a: String, z: String): String {
  let b = new StringBuilder();
  b.append(a);
  b.append("/");
  b.append(z);
  b.toString()
}
export let repeat(s: String): String {
  let b = new StringBuilder();
  b.append(s);
  let first = b.toString();
  b.append(first);
  b.toString()
}
export let mutate(b: StringBuilder): String {
  b.append("before");
  "after"
}
export let effect(): String {
  let b = new StringBuilder();
  b.append(mutate(b));
  b.toString()
}
export let shared(b: StringBuilder, s: String): String {
  b.append(s);
  b.toString()
}
test("private builder results") {
  assert(empty() == "");
  assert(single("π") == "π");
  assert(join("α", "β") == "α/β");
}
test("observed operations keep order and aliasing") {
  assert(repeat("π") == "ππ");
  assert(effect() == "beforeafter");
  let b = new StringBuilder();
  b.append("a");
  assert(shared(b, "b") == "ab");
  assert(b.toString() == "ab");
}
"#;
    with_library(
        "elixir-private-builder",
        &[("strings.temper", source)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let generated =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert!(generated.contains("def empty() do\n    \"\""));
            assert!(generated.contains("def single(s) do\n    s\n"));
            assert!(generated.contains("def join(a, z) do\n    (a <> \"/\" <> z)"));
            assert!(generated.contains("def repeat(state, s)"));
            assert!(generated.contains("def effect(state)"));
            assert!(generated.contains("def shared(state, b, s)"));
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 4 of 4\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_regex_matches_interpreter_on_empty_and_unicode_captures() {
    if temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
        return temper_be_testkit::missing("elixir");
    }
    let source = r#"
let { ... } = import("std/regex");
for (let s of ["🌍a", "aa", "ba", "", "a\nb", "a\r", "π", "a\n"]) {
  console.log(/a*/.replace(s) { m => "-" });
  console.log(/a*/.split(s).join("|") { v => v });
  console.log("${/a$/.found(s)} ${/./.found(s)} ${/\w/.found(s)} ${/\ba/.found(s)}");
}
let s = "🌍πx";
let match = /(?left=π)(?tail=x)?/.find(s);
console.log(match.groups["left"].value);
console.log(match.groups["tail"].value);
console.log(match.groups["full"].value orelse "missing");
console.log(/(?a=x)(?b=y)?/.find("x").groups["b"].value orelse "absent");
console.log(/(?a=x)(?b=y*)/.find("x").groups["b"].value orelse "absent");
console.log(/(?x=a)(?x=b)/.find("ab").groups["x"].value);
console.log(/a(?full=b)/.find("ab").groups["full"].value);
"#;
    with_library(
        "elixir-regex-captures",
        &[("patterns.temper", source)],
        |dir| {
            let run = |backend| {
                let (code, out, err) =
                    tempest(&["run", "-w", dir, "--library", "a", "-b", backend]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(!err.contains("warning:"), "{err}");
                out
            };
            let expected = run("interp");
            assert!(expected.starts_with("-🌍-\n|🌍||"));
            assert!(expected.ends_with("π\nx\nmissing\nabsent\n\nb\nb\n"));
            assert_eq!(run("elixir"), expected);
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_regex_orders_nested_optional_and_repeated_capture_names() {
    if temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
        return temper_be_testkit::missing("elixir");
    }
    let source = r#"
let { ... } = import("std/regex");
for (let text of ["abc", "abcd", "ac"]) {
  let hit = /(?z=(?m=a)(?a=b)?)(?m=c)(?tail=d)?(?empty=x*)/.find(text);
  let groups = hit.groups;
  console.log(groups.keys().join("|") { name => name });
  console.log(groups.values().join("|") { g => g.value });
  console.log(groups["m"].value);
  console.log(hit.groups.toListWith { k, v => "${k}:${v.value}" }.join("/") { s => s });
}
let read(): String {
  console.log("read");
  "bc"
}
console.log(/(?z=a)?(?m=b)(?z=c)/.find(read()).groups.keys().join("|") { name => name });
console.log(/(?z=b)(?m=c)(?z=a)?/.find("bc").groups["z"].value);
"#;
    with_library(
        "elixir-regex-order",
        &[("patterns.temper", source)],
        |dir| {
            let run = |backend| {
                let (code, out, err) =
                    tempest(&["run", "-w", dir, "--library", "a", "-b", backend]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(!err.contains("warning:"), "{err}");
                out
            };
            let expected = run("interp");
            assert!(expected.starts_with("z|m|a|empty\nab|c|b|\nc\nz:ab/m:c/a:b/empty:\n"));
            assert!(expected.ends_with("z:a/m:c/empty:\nread\nm|z\nb\n"));
            assert_eq!(run("elixir"), expected);
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_net_invalid_requests_break_without_a_std_package() {
    if temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
        return temper_be_testkit::missing("elixir");
    }
    let source = r#"
let { NetRequest } = import("std/net");
async { (): GeneratorResult<Empty> extends GeneratorFn =>
  do {
    await new NetRequest("not a URL").send();
    console.log("unexpected response");
  } orelse console.log("invalid URL");
  let request = new NetRequest("http://127.0.0.1/");
  request.post("a", "text/plain\r\ninvalid");
  do {
    await request.send();
    console.log("unexpected response");
  } orelse console.log("invalid content type");
}
"#;
    with_library("elixir-net", &[("main.temper", source)], |dir| {
        let (code, _, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{err}");
        let root = Path::new(dir).join("temper.out/elixir");
        assert!(!root.join("std").exists());
        let project = fs::read_to_string(root.join("a/mix.exs")).unwrap();
        assert!(project.contains(":inets") && project.contains(":ssl"));
        let (code, out, err) = tempest(&["run", "-w", dir, "-b", "elixir", "--library", "a"]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(out, "invalid URL\ninvalid content type\n");
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_dates_match_temper_at_calendar_and_integer_boundaries() {
    if temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
        return temper_be_testkit::missing("elixir");
    }
    let source = r#"
let {Date} = import("std/temporal");
let describe(s: String): String throws Bubble {
  let d = Date.fromIsoString(s);
  "${d.toString()} ${d.dayOfWeek}"
}
for (let s of [
  "0000-02-29","-0001-02-28","-001-01-01","10000-12-20","00001-01-01","+2020-06-05",
  "2024-2-29","2024-02-29 ","2024-02-29","1900-02-29",
  " 2024-02-29","2020-+1-01","9999-12-31","9999999999-01-01"
]) {
  console.log("${s}: ${describe(s) orelse "bad"}");
}
let a = new Date(2024,2,29);
let b = new Date(2025,2,28);
console.log(Date.yearsBetween(a,b).toString());
console.log(Date.yearsBetween(b,a).toString());
let minDate = Date.fromIsoString("-2147483648-01-01");
let maxDate = Date.fromIsoString("2147483647-12-31");
console.log("${minDate} ${minDate.dayOfWeek} ${maxDate} ${maxDate.dayOfWeek}");
console.log(Date.yearsBetween(minDate, maxDate).toString());
console.log(Date.yearsBetween(maxDate, minDate).toString());
let castDate(value: AnyValue): String {
  if (value is Date) { (value as Date orelse panic()).toString() } else { "not date" }
}
console.log(castDate(a));
console.log(castDate("2024-02-29"));
console.log((new Date(2023, 2, 29).toString()) orelse "bad");

let {JsonTextProducer, NullInterchangeContext, parseJson} = import("std/json");
let dateJson(source: String): String throws Bubble {
  let d = Date.decodeFromJson(parseJson(source), NullInterchangeContext.instance);
  let p = new JsonTextProducer();
  d.encodeToJson(p);
  p.toJsonString()
}
for (let source of ['"2024-02-29"', '"1900-02-29"', 'null', '42', '"0012-11-10"']) {
  console.log(dateJson(source) orelse "invalid");
}
"#;
    with_library("elixir-calendar", &[("dates.temper", source)], |dir| {
        let run = |backend| {
            let (code, out, err) = tempest(&["run", "-w", dir, "--library", "a", "-b", backend]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(!err.contains("warning:"), "{err}");
            out
        };
        let expected = run("interp");
        assert_eq!(expected.lines().count(), 27);
        assert!(expected.ends_with(
            r#""2024-02-29"
invalid
invalid
invalid
"0012-11-10"
"#
        ));
        assert_eq!(run("elixir"), expected);
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_json_adapters_compose_lists_nullable_records_and_scalars() {
    if temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
        return temper_be_testkit::missing("elixir");
    }
    let source = r#"
let { JsonTextProducer, NullInterchangeContext, parseJson } = import("std/json");
@json class Row(public id: Int64, public name: String?) {}
@json class Batch(
  public rows: List<Row?>,
  public flags: List<Boolean?>,
  public counts: List<List<Int>>,
  public weights: List<Float64>?,
) {}

let roundTrip(text: String): String throws Bubble {
  let adapter = Batch.jsonAdapter();
  let batch = adapter.decodeFromJson(parseJson(text), NullInterchangeContext.instance);
  let out = new JsonTextProducer();
  adapter.encodeToJson(batch, out);
  out.toJsonString()
}
for (let text of [
  '{"rows":[null,{"id":9007199254740993,"name":null}],"flags":[true,null,false],"counts":[[],[1,-2]],"weights":[1,2.5]}',
  '{"rows":[],"flags":[],"counts":[],"weights":null}',
  '{"rows":[{"id":1}],"flags":[],"counts":[],"weights":null}',
  '{"rows":[],"flags":[false,0],"counts":[],"weights":null}',
  '{"rows":[],"flags":[],"counts":[[2147483648]],"weights":[]}',
  '{"rows":[],"flags":[],"counts":[],"weights":[1,"2"]}',
  '{"rows":[],"flags":[],"counts":[[0]],"weights":[-0.25]}',
]) {
  console.log(roundTrip(text) orelse "rejected");
}
"#;
    with_library("elixir-json-batches", &[("rows.temper", source)], |dir| {
        let run = |backend| {
            let (code, out, err) = tempest(&["run", "-w", dir, "--library", "a", "-b", backend]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(!err.contains("warning:"), "{err}");
            out
        };
        let expected = run("interp");
        assert_eq!(
            expected,
            r#"{"rows":[null,{"id":9007199254740993,"name":null}],"flags":[true,null,false],"counts":[[],[1,-2]],"weights":[1.0,2.5]}
{"rows":[],"flags":[],"counts":[],"weights":null}
rejected
rejected
rejected
rejected
{"rows":[],"flags":[],"counts":[[0]],"weights":[-0.25]}
"#
        );
        assert_eq!(run("elixir"), expected);
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_json_adapter_writes_to_text_and_syntax_tree_producers() {
    if temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
        return temper_be_testkit::missing("elixir");
    }
    let source = r#"
let {
  JsonProducer, JsonTextProducer, JsonSyntaxTreeProducer, JsonObject,
  JsonArray, JsonInt64, JsonNumeric, JsonString, NullInterchangeContext, parseJsonToProducer,
} = import("std/json");

@json class Edit(@jsonName("display-name") public name: String?, public revision: Int64) {}

let write(p: JsonProducer, name: String?): Void {
  p.startArray();
  Edit.jsonAdapter().encodeToJson(new Edit(name, 7i64), p);
  p.startObject();
  p.objectKey("x");
  p.int32Value(1);
  p.objectKey("x");
  p.int64Value(2i64);
  p.endObject();
  p.endArray();
}
let text = new JsonTextProducer();
write(text, null);
console.log(text.toJsonString());
let tree = new JsonSyntaxTreeProducer();
write(tree, "茶");
let array = (tree.toJsonSyntaxTree() as JsonArray).elements;
let edit = Edit.jsonAdapter().decodeFromJson(array[0], NullInterchangeContext.instance);
console.log(edit.name ?? "none");
let object = array[0] as JsonObject;
console.log((object.propertyValueOrBubble("revision") is JsonInt64).toString());
let last = (array[1] as JsonObject).propertyValueOrBubble("x");
console.log((last as JsonNumeric).asInt64().toString());
let mixed = new JsonSyntaxTreeProducer();
mixed.startArray();
console.log(if ((mixed.toJsonSyntaxTree() orelse null) == null) { "unfinished" } else { "wrong" });
parseJsonToProducer('"abc"', mixed);
mixed.endArray();
console.log(((mixed.toJsonSyntaxTree() as JsonArray).elements[0] as JsonString).content);
"#;
    with_library("elixir-json-events", &[("events.temper", source)], |dir| {
        let run = |backend| {
            let (code, out, err) = tempest(&["run", "-w", dir, "--library", "a", "-b", backend]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(!err.contains("warning:"), "{err}");
            out
        };
        let expected = run("interp");
        assert_eq!(
            expected,
            r#"[{"display-name":null,"revision":7},{"x":1,"x":2}]
茶
true
2
unfinished
abc
"#
        );
        assert_eq!(run("elixir"), expected);
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_json_diagnostics_match_interpreter() {
    if temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
        return temper_be_testkit::missing("elixir");
    }
    let source = r#"
let {JsonSyntaxTreeProducer, parseJsonToProducer} = import("std/json");
export let report(source: String): String {
  let p = new JsonSyntaxTreeProducer();
  parseJsonToProducer(source, p);
  let tree = p.toJsonSyntaxTree() orelse null;
  let msg = p.jsonError ?? "none";
  "${tree == null} ${msg}"
}
for (let s of [
  '[', ']', '[,]', '[]]', '[1,]', '[1,,2]', '{}', '{',
   '{"a":1,}', '{"a"}', '{"a":}', '0a', '', 'falsee', 'tru', 'n', 'true false',
  '-','1.', '2e','2e+','"abc','"a\\q"','"\\u12g4"', '[]']) {
  console.log("${s}: ${report(s)}");
}

export let failed(source: String): Boolean {
  let p = new JsonSyntaxTreeProducer();
  var bubbled = false;
  let alias = p;
  parseJsonToProducer(source, p);
  alias.toJsonSyntaxTree() orelse do { bubbled = true; }
  bubbled
}
console.log(failed("true").toString());
console.log(failed("[]]").toString());

let reused = new JsonSyntaxTreeProducer();
parseJsonToProducer("true", reused);
parseJsonToProducer("null", reused);
console.log(((reused.toJsonSyntaxTree() orelse null) == null).toString());
"#;
    with_library(
        "elixir-json-diagnostics",
        &[("errors.temper", source)],
        |dir| {
            let run = |backend| {
                let (code, out, err) =
                    tempest(&["run", "-w", dir, "--library", "a", "-b", backend]);
                assert_eq!(code, 0, "{out}{err}");
                out
            };
            let expected = run("interp");
            assert_eq!(expected.lines().count(), 28);
            assert!(expected.ends_with("false\ntrue\ntrue\n"));
            assert_eq!(run("elixir"), expected);
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_json_normalization_keeps_order_and_completed_prefixes() {
    if temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
        return temper_be_testkit::missing("elixir");
    }
    let source = r#"
let {JsonTextProducer, parseJsonToProducer} = import("std/json");
for (let s of ["[", "[1,]", "true x", "[]]", "null", "invalid",
               "[1e3,-0,1.20,1e999]", '{"b":1,"a":2,"b":3}']) {
  let p = new JsonTextProducer();
  parseJsonToProducer(s, p);
  console.log(p.toJsonString() orelse "bad");
}
for (let s of [" [", "[1,]", '{"a":', "invalid"]) {
  let parent = new JsonTextProducer();
  parent.startArray();
  parseJsonToProducer(s, parent);
  parent.endArray();
  console.log(parent.toJsonString() orelse "bad");
}
let out = new JsonTextProducer();
out.startArray();
parseJsonToProducer('{"tea":["茶",true,null]}', out);
parseJsonToProducer("42", out);
out.endArray();
console.log(out.toJsonString());
"#;
    with_library(
        "elixir-json-normalize",
        &[("normalize.temper", source)],
        |dir| {
            let run = |backend| {
                let (code, out, err) =
                    tempest(&["run", "-w", dir, "--library", "a", "-b", backend]);
                assert_eq!(code, 0, "{out}{err}");
                out
            };
            let expected = run("interp");
            assert_eq!(expected.lines().count(), 13);
            assert!(expected.contains(r#"{"b":1,"a":2,"b":3}"#));
            assert_eq!(run("elixir"), expected);
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_json_numbers_keep_type_precision_and_exponent_spelling() {
    if temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
        return temper_be_testkit::missing("elixir");
    }
    let source = r#"
let {parseJson, JsonNumeric, JsonInt32, JsonInt64, JsonFloat64, JsonNumericToken} = import("std/json");
for (let text of [
  "-0e3", "-0.0e-2", "-0.1", "-0.0",
  "-0.5e+1", "-2147483648", "-9223372036854775807", "99999999999999999999",
  "9007199254740991", "9007199254740992.0", "-1E+999", "0",
  "-0", "2147483647", "0.5", "-1.9",
  "1e3", "-2147483649", "2147483648", "9007199254740992",
  "9007199254740993", "9223372036854775807", "-9223372036854775808", "9223372036854775808",
  "-9223372036854775809", "1e999", "1e-999", "1.7976931348623157e308",
  "2147483647.9",
]) {
  let n = parseJson(text) as JsonNumeric;
  let kind = if (n is JsonInt32) { "i" } else if (n is JsonInt64) {
    "l"
  } else if (n is JsonFloat64) { "f" } else { "t" };
  let a = n.asInt32().toString() orelse "!";
  let b = n.asInt64().toString() orelse "!";
  let c = n.asFloat64().toString() orelse "!";
  console.log("${text} ${kind} ${n.asJsonNumericToken()} ${a} ${b} ${c}");
}
let {JsonArray, JsonObject} = import("std/json");
let root = parseJson('{"1e2":[3, "4e56", 1.0, -0e3, {"z":1E+999}],"tail":-2e999}') as JsonObject;
let values = (root.propertyValueOrBubble("1e2") as JsonArray).elements;
console.log((values[3] as JsonNumeric).asJsonNumericToken());
console.log(((values[4] as JsonObject).propertyValueOrBubble("z") as JsonNumeric).asJsonNumericToken());
console.log((root.propertyValueOrBubble("tail") as JsonNumericToken).content);
"#;
    with_library(
        "elixir-json-numbers",
        &[("numbers.temper", source)],
        |dir| {
            let run = |backend| {
                let (code, out, err) =
                    tempest(&["run", "-w", dir, "--library", "a", "-b", backend]);
                assert_eq!(code, 0, "{out}{err}");
                out
            };
            let expected = run("interp");
            assert_eq!(expected.lines().count(), 32);
            assert!(expected.ends_with("-0.0\n1E+999\n-2e999\n"));
            assert_eq!(run("elixir"), expected);
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_json_tree_reads_match_interpreter() {
    let source = r#"
let {parseJson, JsonObject, JsonString, JsonArray, JsonNumeric, JsonNull, JsonBoolean} = import("std/json");
export let name(text: String): String throws Bubble {
  let obj = parseJson(text) as JsonObject;
  let items = obj.propertyValueOrBubble("items") as JsonArray;
  (items.elements[0] as JsonString).content
}
test("nested") {
  assert(name('{"items":["a"],"items":["b"]}') == "b");
  assert((name("[]") orelse "bad") == "bad");
}
test("kinds") {
  let obj = parseJson('{"x":null,"x":false,"y":2.1}') as JsonObject;
  assert(obj.properties["x"][0] is JsonNull);
  assert(!(obj.propertyValueOrBubble("x") as JsonBoolean).content);
  assert(obj.propertyValueOrNull("absent") == null);
  assert(obj.propertyValueOrBubble("y") is JsonNumeric);
}
test("malformed and trailing input bubbles") {
  for (let text of ["", "[", "[1,]", "nullx", "[]]", "{", "01", "[,]", "[1,,2]"]) {
    assert((parseJson(text) orelse null) == null);
  }
}
test("array elements and numeric classification") {
  let a = parseJson("[null,null]") as JsonArray;
  assert(a.elements[1] is JsonNull);
  assert(parseJson(" [] ") is JsonArray);
  assert(parseJson("1e9") is JsonNumeric);
}
"#;
    with_library("elixir-json-tree", &[("tree.temper", source)], |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        let root = Path::new(dir).join("temper.out/elixir/a");
        let generated = fs::read_to_string(root.join("lib/main.ex")).unwrap();
        assert!(generated.contains("def name(text)"));
        assert!(generated.contains(":json.decode("));
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 8 of 8\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_json_text_producer_matches_interpreter() {
    let source = r#"
let { JsonTextProducer } = import("std/json");

export let values(out: JsonTextProducer): Void {
  out.startArray();
  out.nullValue();
  out.booleanValue(true);
  out.int32Value(-12);
  out.int64Value(123456789012i64);
  out.float64Value(2.5);
  out.numericTokenValue("1e+03");
  out.startObject();
  out.endObject();
  out.endArray();
}

test("nested events preserve order and raw number spelling") {
  let p = new JsonTextProducer();
  p.startObject();
  p.objectKey("x");
  values(p);
  p.objectKey("x");
  p.startArray();
  p.endArray();
  p.endObject();
  assert(p.toJsonString() == '{"x":[null,true,-12,123456789012,2.5,1e+03,{}],"x":[]}');
}
test("an unfinished snapshot bubbles without losing the open array") {
  let p = new JsonTextProducer();
  let other = new JsonTextProducer();
  let alias = p;
  p.startArray();
  let missing = alias.toJsonString() orelse "incomplete";
  other.booleanValue(false);
  alias.endArray();
  assert(missing == "incomplete");
  assert(p.toJsonString() == "[]");
  assert(other.toJsonString() == "false");
  p.nullValue();
  assert((p.toJsonString() orelse "invalid") == "invalid");
}
test("keys and values escape control bytes using lowercase hex") {
  let p = new JsonTextProducer();
  p.startObject();
  p.objectKey("π\n");
  p.stringValue("\u000b\t\"\\茶");
  p.endObject();
  assert(p.toJsonString() == "{\"π\\n\":\"\\u000b\\t\\\"\\\\茶\"}");
}
test("mismatched containers and missing values bubble") {
  let a = new JsonTextProducer();
  a.startObject();
  a.objectKey("missing");
  a.endObject();
  let b = new JsonTextProducer();
  b.startArray();
  b.endObject();
  assert((a.toJsonString() orelse "bad") == "bad");
  assert((b.toJsonString() orelse "bad") == "bad");
}
"#;
    with_library(
        "elixir-json-producer",
        &[("producer.temper", source)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let root = Path::new(dir).join("temper.out/elixir");
            assert!(!root.join("std").exists());
            let generated = fs::read_to_string(root.join("a/lib/main.ex")).unwrap();
            assert!(generated.contains("def values(state, out)"));
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 8 of 8\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_string_builder_aliases_identity_and_failures() {
    let source = r#"
export class Holder(public text: StringBuilder) {}
export let write(target: StringBuilder, text: String): Void { target.append(text); }
export let snapshot(target: StringBuilder): String { target.toString() }
export let invalid(target: StringBuilder): Int { target.append("kept"); 0xD800 }
test("snapshots survive aliased writes and clears") {
  let b = new StringBuilder();
  let other = new StringBuilder();
  let holder = new Holder(b);
  write(holder.text, "π");
  let first = snapshot(b);
  let stop = b.end;
  b.append("ok");
  let full = snapshot(holder.text);
  holder.text.clear();
  b.appendBetween(full, String.begin, stop);
  assert(first == "π");
  assert(full == "πok");
  assert(b.toString() == "π");
  assert(other.toString() == "");
}
test("failed scalar preserves argument effects") {
  let b = new StringBuilder();
  b.appendCodePoint(invalid(b)) orelse b.append("!");
  b.appendCodePoint(0x110000) orelse b.append("?");
  b.appendCodePoint(0x1F30D) orelse b.append("bad");
  assert(b.toString() == "kept!?🌍");
}
test("builder identity") {
  let b = new StringBuilder();
  assert(b == new Holder(b).text);
  assert(b != new StringBuilder());
}
export let isBuilder(x: AnyValue): Boolean { x is StringBuilder }
export let recover(x: AnyValue, fallback: StringBuilder): StringBuilder {
  x as StringBuilder orelse fallback
}
test("builder casts preserve identity") {
  let b = new StringBuilder();
  let other = new StringBuilder();
  assert(isBuilder(b));
  assert(!isBuilder("text"));
  assert(recover(b, other) == b);
  assert(recover("text", other) == other);
}
"#;
    with_library(
        "elixir-string-builder",
        &[("builder.temper", source)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let generated =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert!(generated.contains("def write(state, target, text)"));
            assert!(generated.contains("def is_builder(x)"));
            assert!(generated.contains("Elixir.IO.iodata_to_binary(:lists.reverse(chunks))"));
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 8 of 8\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_builtin_type_values_survive_calls_and_branches() {
    let source = r#"
export let same(t: Type): Type { t }
export let favorite: Type = Int64;
export let pick(n: Int): Type {
  when (n) {
    0 -> Void;
    1 -> Boolean;
    2 -> Int;
    3 -> Int64;
    4 -> Float64;
    else -> String;
  }
}
"#;
    with_library("elixir-type-values", &[("main.temper", source)], |dir| {
        let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{out}{err}");
        if let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") {
            let host = Command::new(elixir)
                .current_dir(Path::new(dir).join("temper.out/elixir/a"))
                .args([
                    "-r",
                    "lib/main.ex",
                    "-e",
                    r#"
alias Temper.A
:int64 = A.favorite()
[:void, :boolean, :int32, :int64, :float64, :string] =
  Enum.map(0..5, fn n -> A.same(A.pick(n)) end)
"#,
                ])
                .output()
                .unwrap();
            assert!(host.status.success() && host.stderr.is_empty(), "{host:?}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_tagged_templates_run_only_selected_interpolations_in_order() {
    let source = r#"
class Report {
  private parts: ListBuilder<String> = new ListBuilder<String>();
  public appendSafe(s: String): Void { parts.add(s); }
  public append(s: String): Void { parts.add("[${s}]"); }
  public get accumulated(): String { parts.join("") { (p: String): String => p } }
}
let record(s: String): String {
  console.log("read ${s}");
  s
}
export let render(yes: Boolean): String {
  if (yes) {
    Report"items ${record("a")} and ${record("b")}!"
  } else {
    Report"only ${record("c")}."
  }
}
console.log(render(true));
console.log(render(false));
"#;
    with_library(
        "elixir-tagged-template",
        &[("main.temper", source)],
        |dir| {
            for backend in ["interp", "elixir"] {
                if backend == "elixir" && temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
                    continue;
                }
                let (code, out, err) =
                    tempest(&["run", "-b", backend, "-w", dir, "--library", "a"]);
                assert_eq!(code, 0, "{backend}: {err}");
                assert_eq!(
                    out,
                    "read a\nread b\nitems [a] and [b]!\nread c\nonly [c].\n"
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_nullable_pairs_narrow_once_and_recover_lazily() {
    let source = r#"
let fetch(yes: Boolean): Pair<String, Int>? {
  console.log("fetch");
  if (yes) { new Pair("ok", 7) } else { null }
}
let missing(): Pair<String, Int> { console.log("fallback"); new Pair("missing", 0) }
export let choose(p: Pair<String, Int>?): Pair<String, Int> {
  (p as Pair<String, Int>) orelse missing()
}
export let present(p: Pair<String, Int>?): Boolean { p is Pair<String, Int> }
let a = choose(fetch(true));
let b = choose(fetch(false));
console.log("${a.key} ${a.value} ${b.key} ${b.value}");
console.log("${present(a)} ${present(null)}");
let c = (fetch(false) as Pair<String, Int>) orelse missing();
console.log(c.key);
"#;
    with_library("elixir-nullable-pair", &[("main.temper", source)], |dir| {
        for backend in ["interp", "elixir"] {
            if backend == "elixir" && temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
                continue;
            }
            let (status, out, err) = tempest(&["run", "-b", backend, "-w", dir, "--library", "a"]);
            assert_eq!(status, 0, "{out}{err}");
            assert_eq!(
                out,
                "fetch\nfetch\nfallback\nok 7 missing 0\ntrue false\nfetch\nfallback\nmissing\n"
            );
            if backend == "elixir" {
                let code =
                    fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex"))
                        .unwrap();
                assert!(
                    code.contains("case p do") && code.contains("is_nil(p)"),
                    "{code}"
                );
            }
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_empty_is_distinct_from_null_and_preserves_equality_effects() {
    let source = r#"
export let make(): Empty { empty() }
export let isEmpty(value: AnyValue): Boolean { value is Empty }
export let cast(value: AnyValue): Empty? { (value as Empty) orelse null }
export let maybe(yes: Boolean): Empty? { if (yes) { empty() } else { null } }
console.log("${isEmpty(make())} ${isEmpty("ok")} ${cast(make()) != null} ${cast(0) == null}");
console.log("${maybe(true) != null} ${maybe(false) == null}");
export let same(a: Empty?, b: Empty?): Boolean { a == b }
let note(s: String): Empty { console.log(s); empty() }
console.log("${make() == empty()} ${maybe(false) != empty()} ${same(null,null)} ${same(make(),null)}");
console.log("${note("left") != note("right")}");
let require(value: AnyValue): Empty throws Bubble { value as Empty }
console.log("${(require("ok") orelse null) == null} ${(require(make()) orelse null) != null}");
"#;
    with_library("elixir-empty", &[("main.temper", source)], |dir| {
        let (status, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(status, 0, "{out}{err}");
        let code =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        for line in ["(value === :ok)", "(a === b)", ":ok -> :ok", "_ -> nil"] {
            assert!(code.contains(line), "{code}");
        }
        for backend in ["interp", "elixir"] {
            if backend == "elixir" && temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
                continue;
            }
            let output = Command::new(env!("CARGO_BIN_EXE_temper"))
                .env("TEMPER_STRICT_WARNINGS", "1")
                .args(["run", "-b", backend, "-w", dir, "--library", "a"])
                .output()
                .unwrap();
            assert!(
                output.status.success() && output.stderr.is_empty(),
                "{output:?}"
            );
            assert_eq!(
                String::from_utf8(output.stdout).unwrap(),
                "true false true true\ntrue true\ntrue true true false\nleft\nright\nfalse\ntrue true\n"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_generic_classes_use_nominal_runtime_checks() {
    let source = r#"
export interface Effect<T> {}
export class Plain<T>(public text: String) extends Effect<T> {}
export class Happened<T>(public event: T) extends Effect<T> {}
export let describe<T>(e: Effect<T>): String {
  if (e is Plain<T>) { e.text } else { "*" }
}
export let read<T>(e: Effect<T>): String {
  (e as Plain<T>).text orelse "unknown"
}
let text: Effect<Int> = new Plain<Int>("hello");
let other: Effect<Int> = new Happened<Int>(2);
console.log("${describe(text)} ${describe(other)} ${read(text)} ${read(other)}");
export let requireText<T>(e: Effect<T>): String throws Bubble { (e as Plain<T>).text }
export let recover<T>(e: Effect<T>): String { requireText(e) orelse "miss" }
let event: Effect<String> = new Happened<String>("message");
console.log("${recover(text)} ${recover(other)} ${read(event)}");
let missing(): String { console.log("fallback"); "none" }
let lazyRead<T>(e: Effect<T>): String { (e as Plain<T>).text orelse missing() }
let lookup(e: Effect<Int>, fail: Boolean): Effect<Int> throws Bubble {
  if (fail) { bubble() }
  e
}
let computed(e: Effect<Int>, fail: Boolean): String {
  (lookup(e, fail) as Plain<Int>).text orelse "failed"
}
console.log("${lazyRead(text)} ${lazyRead(other)} ${computed(text, true)} ${computed(text, false)}");
"#;
    with_library("elixir-generic-checks", &[("main.temper", source)], |dir| {
        let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(status, 0, "{out}{err}");
        let root = Path::new(dir);
        let code = fs::read_to_string(root.join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(code.contains("%Plain{text: text} -> text"), "{code}");
        assert!(code.contains("if is_struct(e, Plain)"), "{code}");
        assert!(
            code.contains("when is_struct(temper_result, Plain)"),
            "{code}"
        );
        for backend in ["interp", "elixir"] {
            if backend == "elixir" && temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
                continue;
            }
            let (status, out, err) = tempest(&["run", "-b", backend, "-w", dir, "--library", "a"]);
            assert_eq!(status, 0, "{out}{err}");
            assert_eq!(
                out,
                "hello * hello unknown\nhello miss unknown\nfallback\nhello none failed hello\n",
                "{err}"
            );
        }
        // A runtime class test cannot establish an arbitrary type argument.
        for invalid in [
            "e is Plain<String>",
            "(e as Plain<String>).text == \"x\" orelse false",
        ] {
            let bad = format!("{source}\nexport let invalid(e: AnyValue): Boolean {{ {invalid} }}");
            fs::write(root.join("main.temper"), bad).unwrap();
            let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert!(
                status != 0
                    && format!("{out}{err}").contains("Type arguments cannot be introduced"),
                "{invalid}\n{out}{err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_classes_preserve_aliases_and_dispatch() {
    let source = r#"
let twice(n: Int): Int { n * 2 }
export sealed interface Message {}
export class Read() extends Message {}
export class Add(public delta: Int = 3) extends Message {
    public static initial(): Add { new Add() }
    public scaled(): Int { twice(delta) }
}
export class Counter(private var backing: Int) {
    private increase(n: Int): Void { backing += n; }
    public get total(): Int { backing }
    public set total(n: Int) { backing = n; }
    public handle(message: Message): Int {
        if (message is Add) { increase(message.scaled()); }
        total
    }
}
let delta(m: Message): Int { (m as Add).delta orelse 0 }
let c = new Counter(4);
let alias = c;
let other = new Counter(4);
alias.total = 7;
console.log("${c.handle(Add.initial())} ${alias.handle(new Read())} ${other.total}");
console.log("${delta(new Add(12))} ${delta(new Read())}");
"#;
    with_library("elixir-classes", &[("classes.temper", source)], |dir| {
        let (code, _, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{err}");
        let path = Path::new(dir).join("temper.out/elixir/a/lib/main.ex");
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("defmodule Counter do"));
        assert!(text.contains("defp increase("));
        assert!(text.contains("defstruct [:delta]"));
        assert!(text.contains("def handle(state, "));
        assert!(text.contains("def new(delta"));
        for hidden in ["Process.", ":ets.", "GenServer", "temper_release"] {
            assert!(!text.contains(hidden), "{hidden} in generated code");
        }
        let run = |backend| tempest(&["run", "-b", backend, "-w", dir, "--library", "a"]);
        let (code, expected, err) = run("interp");
        assert_eq!(code, 0, "{err}");
        assert_eq!(expected, "13 13 4\n12 0\n");
        let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") else {
            return;
        };
        let (code, out, err) = run("elixir");
        assert_eq!(code, 0, "{err}");
        assert_eq!(out, expected, "{err}");
        let check = r#"
alias Temper.A.{Add, Counter}
true = Add.new() === Add.new()
{c, initial} = Counter.new(%{}, 4)
{other, both} = Counter.new(initial, 10)
{nil, changed} = Counter.total(both, c, 7)
{13, updated} = Counter.handle(changed, c, Add.new())
{13, ^updated} = Counter.total(updated, c)
{10, ^updated} = Counter.total(updated, other)
{4, ^initial} = Counter.total(initial, c)
{7, ^changed} = Counter.total(changed, c)
# Passing the snapshot explicitly works in any process. Forking it does
# not affect the caller's state.
{8, fork} = Task.await(Task.async(fn -> Counter.handle(initial, c, Add.new(2)) end))
{8, ^fork} = Counter.total(fork, c)
{4, ^initial} = Counter.total(initial, c)
"#;
        let result = Command::new(elixir)
            .arg("-r")
            .arg(path)
            .args(["-e", check])
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_orders_mutations_across_calls_and_control_flow() {
    let control = r#"
export class Tally(public var n: Int) {
  public inc(): Int { n += 1; n }
  public fail(): Int throws Bubble { n += 1; bubble() }
  public loop(limit: Int): Int {
    var i = 0;
    while (inc() < limit) {
      if (n == 2) { i += inc(); }
    }
    i + n
  }
}
export let step(t: Tally, count: Int): Int {
  if (count == 0) { return t.n; }
  t.inc();
  step(t, count - 1)
}
let lazy(t: Tally, flag: Boolean): Boolean {
  flag && t.inc() > 0
}
let t = new Tally(0);
console.log("${t.loop(5)} ${t.n}");
console.log("${lazy(t, false)} ${lazy(t, true)} ${t.n}");
console.log("${step(t, 2)}");
console.log("${t.fail() orelse t.n} ${t.n}");
let divide(x: Int, y: Int): Int throws Bubble { x / y }
console.log("${divide(t.inc(), 0) orelse t.n} ${t.n}");
console.log("${t.n + t.inc() + t.n}");
"#;
    let callback = include_str!(
        "../../temper-funtests/cases/classes/write-back-through-field/write-back-through-field.temper.md"
    );
    for (name, file, source, expected) in [
        (
            "elixir-control",
            "test.temper",
            control,
            "8 5\nfalse true 6\n8\n9 9\n10 10\n32\n",
        ),
        (
            "elixir-callback",
            "test.temper.md",
            callback,
            "ping=1\npass=2\nrecord=true most=3\naround=29 n=13\n",
        ),
    ] {
        with_library(name, &[(file, source)], |dir| {
            let run = |backend| tempest(&["run", "-b", backend, "-w", dir, "--library", "a"]);
            let (code, out, err) = run("interp");
            assert_eq!(code, 0, "{err}");
            assert_eq!(out, expected, "{name}");
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) = run("elixir");
                assert_eq!(code, 0, "{err}");
                assert_eq!(out, expected, "{name}: {err}");
            }
        });
    }
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_genserver_example() {
    let files = [
        (
            "config.temper.md",
            include_str!("../../temper-be-elixir/examples/counter/src/config.temper.md"),
        ),
        (
            "counter.temper",
            include_str!("../../temper-be-elixir/examples/counter/src/counter.temper"),
        ),
        (
            "actors.exs",
            include_str!("../../temper-be-elixir/examples/counter/actors.exs"),
        ),
    ];
    with_library("elixir-genserver", &files, |dir| {
        let (code, _, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{err}");
        let text = fs::read_to_string(Path::new(dir).join("temper.out/elixir/counter/lib/main.ex"))
            .unwrap();
        let counter = text
            .split_once("defmodule CounterState do")
            .unwrap()
            .1
            .split_once("\n  end\n")
            .unwrap()
            .0;
        assert_eq!(counter.matches("def handle(").count(), 2);
        assert!(counter.contains("def handle(%__MODULE__{} = counter, %Add{} = message)"));
        assert!(counter.contains("def handle(%__MODULE__{} = counter, %Read{})"));
        for hidden in ["throw", "catch", "is_struct"] {
            assert!(!counter.contains(hidden), "{counter}");
        }
        assert_eq!(text.matches("use GenServer").count(), 1);
        assert!(text.contains("GenServer.cast(pid, {ref, request})"));
        assert!(!text.contains(":gen_server"));
        assert!(text.contains("defmodule CounterState.Actor do"));
        assert!(text.contains("def request({pid, token}, %Add{delta: delta} = message)"));
        assert!(text.contains("def request({pid, token}, %Read{} = message)"));
        assert!(text.contains("is_integer(delta) and delta in -2147483648..2147483647"));
        assert_eq!(text.matches("def request(").count(), 2);
        let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") else {
            return;
        };
        let result = Command::new(elixir)
            .current_dir(dir)
            .arg("actors.exs")
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&result.stdout).trim(),
            "Isolated counters returned 5 and 11"
        );
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_game_escapes_through_a_mutable_field() {
    let files = [
        (
            "config.temper.md",
            include_str!("../../temper-be-elixir/examples/blocks/src/config.temper.md"),
        ),
        (
            "blocks.temper",
            include_str!("../../temper-be-elixir/examples/blocks/src/blocks.temper"),
        ),
        (
            "probe.temper",
            include_str!("../../temper-be-elixir/examples/blocks/src/probe.temper"),
        ),
        (
            "harness.temper",
            include_str!("../../temper-be-elixir/examples/blocks/harness.temper"),
        ),
    ];
    with_library("elixir-escape", &files, |dir| {
        let run = |backend| tempest(&["run", "-b", backend, "-w", dir, "--library", "blocks"]);
        let (code, expected, err) = run("interp");
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            expected,
            "saved=3 game=4 alias=4\ninstalled original=3 saved=4 alias=5\n"
        );
        let (code, _, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{err}");
        let text = fs::read_to_string(Path::new(dir).join("temper.out/elixir/blocks/lib/main.ex"))
            .unwrap();
        let body = text
            .split_once("def trace_move() do")
            .unwrap()
            .1
            .split_once("\n  end")
            .unwrap()
            .0;
        assert!(body.contains("before = sample()"), "{body}");
        assert!(body.contains("game = GameState.shifted(before, 1)"));
        assert!(body.contains("MoveTrace.new(before, game, game)"));
        assert!(!body.contains("to_string("));
        assert!(!text.contains("temper_this") && !text.contains("Temper.Blocks."));
        assert!(text.contains("def shifted(%__MODULE__{} = piece, dx)"));
        assert!(text.contains("def shifted(%__MODULE__{} = game, dx)"));
        assert!(text.contains("%{piece | x: temper_wrap((piece.x + dx), 32)}"));
        assert!(text.contains("%{game | active: Piece.shifted(game.active, dx)}"));
        assert!(body.contains("GameState.shifted("));
        assert!(!body.contains("temper_state") && !body.contains("Game.new("));
        assert!(text.contains("def install(state, slot)"));
        assert!(!text.contains("temper_value_"));
        assert!(text.contains("{fresh, state} = Game.new(state, sample)"));
        assert_eq!(text.matches("Slot.game(state, slot)").count(), 1);
        assert!(text.contains("Game.shift(state, observer, 1)"));
        assert!(text.contains("{current, state} = current(state, game)"));
        assert!(text.contains("shifted = GameState.shifted(current, dx)"));
        assert!(text.contains("    current(state, game, shifted)\n    end"));
        assert!(
            text.contains("{EscapeTrace.new(original_current, saved, observer_current), state}")
        );
        assert!(text.contains("defstruct [:saved, :current, :observed]"));
        assert_eq!(text.matches("make_ref()").count(), 2, "{text}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = run("elixir");
            assert_eq!(code, 0, "{err}");
            assert_eq!(out, expected, "{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_scalar_replacement_preserves_aliases_and_returned_handles() {
    let source = r#"
export class Box(public var value: Int) {}
export let localBox(n: Int): Int {
    let box = new Box(n);
    let other = box;
    let third = other;
    let saved = box.value;
    third.value = other.value + 1;
    box.value = box.value + 2;
    saved * 10 + other.value
}
export let escapeBox(n: Int): Box {
    let box = new Box(n);
    let other = box;
    box.value = box.value + 1;
    other
}
export let viaBranch(flag: Boolean): Int {
    let box = new Box(4);
    if (flag) { box.value = 5; }
    box.value
}
console.log("${localBox(3)} ${escapeBox(8).value} ${viaBranch(true)} ${viaBranch(false)}");
"#;
    with_library("elixir-local-box", &[("box.temper", source)], |dir| {
        let (code, _, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(text.contains("def local_box(n)"), "{text}");
        assert!(text.contains("def escape_box(state, n)"), "{text}");
        assert!(text.contains("def via_branch(state, flag)"), "{text}");
        let run = |backend| tempest(&["run", "-b", backend, "-w", dir, "--library", "a"]);
        let (code, expected, err) = run("interp");
        assert_eq!(code, 0, "{err}");
        assert_eq!(expected, "36 9 5 4\n");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = run("elixir");
            assert_eq!(code, 0, "{err}");
            assert_eq!(out, expected, "{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_keeps_references_for_observable_identity() {
    let source = include_str!("../../temper-be-elixir/examples/equality/equality.temper");
    with_library("elixir-equality", &[("eq.temper", source)], |dir| {
        let run = |backend| tempest(&["run", "-b", backend, "-w", dir, "--library", "a"]);
        let (code, expected, err) = run("interp");
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            expected,
            concat!(
                "interface=true false\n",
                "identity=true false false true\n",
                "alias=true distinct=true different=false\n",
                "custom=true nullable=true nulls=true oneNull=false\n",
            )
        );
        let (code, _, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        for name in ["Dot", "Token"] {
            assert!(text.contains(&format!(
                "defmodule {name} do\n    defstruct [:temper_id, :x]"
            )));
        }
        for name in ["Plain", "Point"] {
            assert!(text.contains(&format!("defmodule {name} do\n    defstruct [:x]")));
        }
        assert_eq!(text.matches("make_ref()").count(), 2, "{text}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = run("elixir");
            assert_eq!(code, 0, "{err}");
            assert_eq!(out, expected, "{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_updates_only_plain_immutable_copies() {
    let source = r#"
export class Row(public x: Int, public y: Int, public z: Int) {}
export let copy(r: Row): Row { new Row(r.x, r.y, r.z) }
export let mix(a: Row, b: Row): Row { new Row(a.x, b.y, b.z) }
export let swap(r: Row): Row { new Row(r.y, r.x, r.z) }
export class Clock(public var tick: Int) {
  public next(): Int { tick += 1; tick }
}
export let ordered(r: Row, clock: Clock): Row {
  new Row(clock.next(), clock.next(), r.z)
}
export class Token(public x: Int, public y: Int) {
  public copy(): Token { new Token(x, y) }
}
export let same(a: Token?, b: Token?): Boolean { a == b }
export class Defaulted(public x: Int, public y: Int = 9) {
  public reset(): Defaulted { new Defaulted(x) }
}
export class Adjusted {
  public x: Int;
  public y: Int;
  public constructor(x: Int, y: Int) {
    this.x = x;
    this.y = y + 1;
  }
  public copy(): Adjusted { new Adjusted(x, y) }
}
let r = new Row(3, 4, 5);
let other = new Row(6, 7, 8);
let mixed = mix(r, other);
let swapped = swap(r);
let result = ordered(r, new Clock(0));
let t = new Token(1, 2);
console.log("${copy(r).x} ${mixed.x} ${mixed.y} ${swapped.x} ${swapped.y} ${result.x} ${result.y} ${result.z}");
console.log("${same(t, t.copy())} ${new Defaulted(1, 2).reset().y} ${new Adjusted(1, 2).copy().y}");
"#;
    with_library("elixir-updates", &[("updates.temper", source)], |dir| {
        let (code, _, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(text.contains("def copy(r) do\n    r\n"), "{text}");
        assert!(text.contains("%{b | x: a.x}"), "{text}");
        assert!(text.contains("%{r | x: r.y, y: r.x}"), "{text}");
        assert!(text.contains("%{r | x: next, y: next_2}"), "{text}");
        // Both the observable Token and the computed Adjusted constructor
        // must still run, even when every argument appears unchanged.
        assert!(text.contains("new(token.x, token.y)"));
        assert!(text.contains("new(adjusted.x, adjusted.y)"));
        assert!(text.contains("new(defaulted.x, nil)"));
        let run = |backend| tempest(&["run", "-b", backend, "-w", dir, "--library", "a"]);
        let (code, expected, err) = run("interp");
        assert_eq!(code, 0, "{err}");
        assert_eq!(expected, "3 3 7 4 3 1 2 5\nfalse 9 4\n");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = run("elixir");
            assert_eq!(code, 0, "{err}");
            assert_eq!(out, expected, "{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_receiver_names_and_forward_aliases_avoid_shadowing() {
    let source = r#"
let twice(n: Int): Int { n + n }
export class Early(public n: Int) {
  public plus(early: Int): Later { new Later(n + early) }
  public same(): Boolean { this is Early }
}
export class Later(public n: Int) {
  public back(): Early { new Early(n) }
  public read(): Int {
    let later = 10;
    later + n
  }
}
export class Temper(public var n: Int) {}
export class Case(public n: Int) {
  public value(): Int { twice(n) }
}
let first = new Early(3);
let m = new Temper(2);
console.log("${first.plus(4).read()} ${first.same()} ${m.n} ${new Case(5).value()}");
"#;
    with_library("elixir-names", &[("names.temper", source)], |dir| {
        let (code, _, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(text.contains("alias __MODULE__.Early") || text.contains("alias __MODULE__.Later"));
        assert!(text.contains("A.twice(case_.n)"));
        assert!(text.contains("is_struct(early, __MODULE__)"));
        assert!(text.contains("early_.n + early"));
        assert!(text.contains("later + later_.n"));
        let run = |backend| tempest(&["run", "-b", backend, "-w", dir, "--library", "a"]);
        let (code, expected, err) = run("interp");
        assert_eq!(code, 0, "{err}");
        assert_eq!(expected, "17 true 2 10\n");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = run("elixir");
            assert_eq!(code, 0, "{err}");
            assert_eq!(out, expected, "{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_forwards_only_matching_state_pairs() {
    let source = r#"
export class Meter(public var n: Int) {
  public next(): Int { n += 1; n }
  public set(x: Int): Void { n = x; }
  public reset(): Void { set(0); }
  public discard(): Void { next(); }
  public read(): Int { let value = n; value }
  public choose(flag: Boolean): Int { if (flag) { next() } else { n } }
}
export let collect(m: Meter, state: Int, next: Int): Int {
  state + next + m.next() * 10 + m.next()
}
let m = new Meter(7);
m.reset();
m.discard();
console.log("${m.read()} ${collect(m, 10, 20)} ${m.choose(false)} ${m.choose(true)}");
"#;
    with_library("elixir-pair-results", &[("meter.temper", source)], |dir| {
        let (code, _, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{err}");
        let path = Path::new(dir).join("temper.out/elixir/a/lib/main.ex");
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("def collect(temper_state, m, state, next)"));
        assert!(text.contains("{next_2, temper_state} = Meter.next("));
        assert!(text.contains("{next_3, temper_state} = Meter.next("));
        assert!(text.contains("do\n      set(state, meter, 0)\n    end"));
        assert!(text.contains("def read(state, %__MODULE__{} = meter) do\n      n(state, meter)"));
        assert!(text.contains("if flag do\n        next(state, meter)"));
        let run = |backend| tempest(&["run", "-b", backend, "-w", dir, "--library", "a"]);
        let (code, expected, err) = run("interp");
        assert_eq!(code, 0, "{err}");
        assert_eq!(expected, "1 53 3 4\n");
        let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") else {
            return;
        };
        let (code, out, err) = run("elixir");
        assert_eq!(code, 0, "{err}");
        assert_eq!(out, expected, "{err}");
        // Calling from Elixir also checks the Void result discarded by Temper.
        let result = Command::new(elixir)
            .arg("-r")
            .arg(path)
            .args([
                "-e",
                r#"
alias Temper.A.Meter
{meter, state} = Meter.new(%{}, 8)
{nil, state} = Meter.reset(state, meter)
{nil, state} = Meter.discard(state, meter)
{1, ^state} = Meter.choose(state, meter, false)
"#,
            ])
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_reuses_only_stable_expressions() {
    let source = r#"
export class Cell(public var x: Int, public var y: Int) {
  public read(): Int { x }
  public bump(): Void { x += 1; }
  public changeY(): Void { y += 1; }
}
export let change(c: Cell): Void { c.bump(); }
export let check(c: Cell, alias: Cell): Int {
  let start = c.x;
  let prior = c.read();
  alias.changeY();
  let mid = c.x + c.read();
  change(alias);
  start * 1000 + prior * 100 + mid * 10 + c.x + c.read()
}
export let repeated(c: Cell): Int { c.x * c.x + c.x }
export let arithmetic(n: Int): Int { (n + 1) * (n + 1) }
export let flow(c: Cell, flag: Boolean): Int {
  let old = c.x;
  if (flag) { change(c); }
  var i = 0;
  while (i < 2) { c.bump(); i += 1; }
  old * 10 + c.x
}
export let noisy(n: Int): Int { console.log("called"); n }
let c = new Cell(2, 9);
console.log("${check(c,c)} ${repeated(c)} ${arithmetic(3)} ${flow(c,true)}");
console.log("${noisy(1) + noisy(1)}");
"#;
    with_library("elixir-cse", &[("cse.temper", source)], |dir| {
        let (code, _, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        let body = |name: &str| {
            text.split_once(&format!("def {name}("))
                .unwrap()
                .1
                .split_once("\n  end")
                .unwrap()
                .0
        };
        assert_eq!(body("check").matches("Cell.x(").count(), 2);
        assert_eq!(body("check").matches("Cell.read(").count(), 2);
        assert_eq!(body("repeated").matches("Cell.x(").count(), 1);
        assert_eq!(body("arithmetic").matches("n + 1").count(), 1);
        let run = |backend| tempest(&["run", "-b", backend, "-w", dir, "--library", "a"]);
        let (code, expected, err) = run("interp");
        assert_eq!(code, 0, "{err}");
        assert_eq!(expected, "2246 12 16 36\ncalled\ncalled\n2\n");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = run("elixir");
            assert_eq!(code, 0, "{err}");
            assert_eq!(out, expected, "{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_cse_joins_only_reaching_paths() {
    let source = include_str!("../../temper-be-elixir/examples/branches/branches.temper");
    with_library("elixir-branches", &[("branches.temper", source)], |dir| {
        let (code, _, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        for (name, read, count) in [
            ("stable", "Cell.x(", 1),
            ("changed", "Cell.x(", 2),
            ("early", "Cell.read(", 2),
            ("nested", "Cell.read(", 3),
            ("scoped", "Cell.x(", 3),
            ("rebind", "Cell.x(", 2),
            ("choose", "Cell.x(", 1),
            ("lazy", "Cell.x(", 1),
            ("arithmetic", "n + 1", 1),
        ] {
            let body = text
                .split_once(&format!("def {name}("))
                .unwrap()
                .1
                .split_once("\n  end")
                .unwrap()
                .0;
            assert_eq!(body.matches(read).count(), count, "{name}: {body}");
        }
        let run = |backend| tempest(&["run", "-b", backend, "-w", dir, "--library", "a"]);
        let (code, expected, err) = run("interp");
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            expected,
            "4 4 4 4 5\n6 4 12 12 14\n5 5 14 10 15 16\nfalse true 16 0\n"
        );
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = run("elixir");
            assert_eq!(code, 0, "{err}");
            assert_eq!(out, expected, "{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_actor_adapter_requires_opt_in_and_value_messages() {
    let source = include_str!("../../temper-be-elixir/examples/counter/src/counter.temper");
    let ordinary = source.replace(" extends ElixirActor", "");
    with_library(
        "ordinary-counter",
        &[("counter.temper", &ordinary)],
        |dir| {
            let (code, _, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
            assert_eq!(code, 0, "{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert!(!text.contains("GenServer"));
            assert!(!text.contains("defmodule ActorSystem"));
        },
    );
    let mutable = source.replace("class Read()", "class Read(public var id: Int)");
    with_library("mutable-message", &[("counter.temper", &mutable)], |dir| {
        let (code, _, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_ne!(code, 0);
        assert!(err.contains("actor payload requiring identity"), "{err}");
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_sealed_parameter_dispatch() {
    let source = r#"
export sealed interface Msg {}
export interface Open {}
export class Sum(public var total: Int) {
  public apply(m: Msg): Int {
    if (m is Plus) {
      total += m.amount;
      return total;
    }
    total
  }
}
export class Plus(public amount: Int) extends Msg, Open {}
export class Skip() extends Msg {}
export class Clear() extends Msg {}
export let tag(m: Msg, n: Int): Int {
  if (m is Plus) { return m.amount + n; }
  if (m is Skip) { return 2; }
  3
}
export let choose(m: Msg): Int { if (m is Skip) { 1 } else { 0 } }
export let yes(m: Msg): Boolean { m is Clear }
export let kind(m: Msg): Int { when (m) { is Plus -> 1; is Skip -> 2; else -> 3; } }
export let openTest(m: Open): Boolean { m is Plus }
export let continueAfter(m: Msg, s: Sum): Int {
  if (m is Plus) { s.apply(m); }
  s.total + 1
}
let a = new Plus(4);
let b = new Skip();
let c = new Clear();
let sum = new Sum(1);
console.log("${sum.apply(a)} ${sum.apply(b)} ${sum.apply(c)} ${continueAfter(a,sum)} ${continueAfter(b,sum)}");
console.log("${tag(a,3)} ${tag(b,3)} ${tag(c,3)} ${choose(b)} ${choose(c)}");
console.log("${kind(a)} ${kind(b)} ${kind(c)} ${yes(a)} ${yes(c)} ${openTest(a)}");
"#;
    with_library("elixir-sealed", &[("dispatch.temper", source)], |dir| {
        let (code, _, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        for name in ["tag", "apply", "choose", "yes", "kind"] {
            assert_eq!(text.matches(&format!("def {name}(")).count(), 3, "{text}");
        }
        assert!(text.contains("def tag(%Plus{} = m, n)"));
        assert!(text.contains("def tag(%Skip{}, _)"));
        assert!(text.contains("def yes(%Clear{})"));
        assert!(text.contains("def open_test(m) do\n    is_struct(m, Plus)"));
        assert!(text.contains("state = if is_struct(m, Plus)"));
        assert!(!text.contains(":temper_return"));
        let run = |backend| tempest(&["run", "-b", backend, "-w", dir, "--library", "a"]);
        let (code, expected, err) = run("interp");
        assert_eq!(code, 0, "{err}");
        assert_eq!(expected, "5 5 5 10 10\n7 2 3 1 0\n1 2 3 false true true\n");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = run("elixir");
            assert_eq!(code, 0, "{err}");
            assert_eq!(out, expected, "{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_actor_text_is_validated_before_registration_and_dispatch() {
    let files = [
        ("config.temper.md", "    export let name = \"orders\";\n"),
        (
            "jobs.temper",
            include_str!("../../temper-be-elixir/examples/plug/order_client/jobs.temper"),
        ),
        (
            "events.temper",
            r#"
let queued = new JobStatus("orders/☕", null, "queued");
let ignored = queued.handle(new Ready("other", "wrong"));
let ready = ignored.handle(new Ready("orders/☕", "π.bin"));
let done = ready.handle(new Finish("orders/☕", true));
let replay = done.handle(new Finish("orders/☕", false));
console.log("${queued.phase} ${ignored.phase} ${ready.phase} ${done.phase} ${replay.phase}");
console.log("${replay.key} ${replay.filename}");
"#,
        ),
        (
            "jobs.exs",
            include_str!("../../temper-be-elixir/examples/plug/order_actor_cases.exs"),
        ),
    ];
    with_library("elixir-text-actors", &files, |dir| {
        let (code, _, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{err}");
        let path = Path::new(dir).join("temper.out/elixir/orders/lib/main.ex");
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text.matches("use GenServer").count(), 1);
        assert_eq!(text.matches("def handle(").count(), 3);
        assert!(text.contains("is_binary(filename)"));
        assert!(text.contains("String.valid?(filename)"));
        assert!(!text.contains(":temper_return"));
        let run = |backend| tempest(&["run", "-b", backend, "-w", dir, "--library", "orders"]);
        let (code, expected, err) = run("interp");
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            expected,
            "queued queued ready collected collected\norders/☕ π.bin\n"
        );
        let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") else {
            return;
        };
        let (code, output, err) = run("elixir");
        assert_eq!(code, 0, "{err}");
        assert_eq!(output, expected);
        let result = Command::new(elixir)
            .current_dir(dir)
            .arg("-r")
            .arg(path)
            .args(["-e", r#"ExUnit.start(); Code.require_file("jobs.exs")"#])
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_actor_nullable_scalars_preserve_nil_and_validate_present_values() {
    let source = r#"
export interface ElixirActor {}
export sealed interface Event {}
export class Replace(public count: Int?, public size: Int64?, public ok: Boolean?, public label: String?) extends Event {}
export class Read() extends Event {}
export class Record(public count: Int?, public size: Int64?, public ok: Boolean?, public label: String?) extends ElixirActor {
  public handle(event: Event): Record {
    if (event is Replace) {
      new Record(event.count, event.size, event.ok, event.label)
    } else { this }
  }
}
"#;
    let check = r#"
alias Temper.A.{Read, Record, Replace}
alias Record.Actor
empty = Record.new(nil, nil, nil, nil)
{pid, token} = owner = Actor.start(empty)
^empty = Actor.await(Actor.request(owner, Read.new()))
for {count, size} <- [{-2147483648, 9223372036854775807}, {2147483647, -9223372036854775808}] do
  expected = Record.new(count, size, false, "")
  ^expected = Actor.await(Actor.request(owner, Replace.new(count, size, false, "")))
end
partial = Record.new(0, nil, true, "π")
^partial = Actor.await(Actor.request(owner, Replace.new(0, nil, true, "π")))
for invalid <- [Replace.new(2147483648, nil, nil, nil),
                Replace.new(nil, -9223372036854775809, nil, nil),
                Replace.new(nil, nil, 0, nil),
                Replace.new(nil, nil, nil, :bad),
                Replace.new(nil, nil, nil, <<255>>)] do
  {:error, :rejected} = GenServer.call(pid, {token, invalid})
  try do
    Actor.request(owner, invalid)
    raise "accepted invalid message"
  rescue
    e in [ArgumentError, FunctionClauseError] ->
      true = e.__struct__ == if(is_binary(invalid.label), do: ArgumentError, else: FunctionClauseError)
  end
  ^partial = Actor.await(Actor.request(owner, Read.new()))
end
^empty = Actor.await(Actor.request(owner, Replace.new(nil, nil, nil, nil)))
:closed = Actor.await(Actor.close(owner))
"#;
    with_library(
        "elixir-nullable-actors",
        &[("actors.temper", source)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
            assert_eq!(code, 0, "{out}{err}");
            let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") else {
                return;
            };
            let result = Command::new(elixir)
                .arg("-r")
                .arg(Path::new(dir).join("temper.out/elixir/a/lib/main.ex"))
                .arg("-e")
                .arg(check)
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_registry_names_are_scoped_by_actor_type() {
    let source = r#"
export interface ElixirActor {}
export sealed interface Msg {}
export class Read() extends Msg {}
export class One(public key: Int) extends ElixirActor {
  public handle(m: Msg): One { this }
}
export class Two(public owner: Int) extends ElixirActor {
  public handle(m: Msg): Two { this }
}
export class ActorSystem() {}
export class ArgumentError() {}
export class Supervisor() {}
export class DynamicSupervisor() {}
export class Registry() {}
export class Process() {}
"#;
    let check = r#"
alias Temper.A.{ActorSystemRuntime, One, Two, Read}
{:error, :not_started} = One.Actor.lookup("shared")
{:error, :not_started} = GenServer.start(One.Actor, {"shared", make_ref(), One.new(1)})
{:ok, system} = ActorSystemRuntime.start_link()
{:ok, first} = One.Actor.start_named("shared", One.new(1))
:error = Two.Actor.lookup("shared")
{:ok, second} = Two.Actor.start_named("shared", Two.new(2))
{:ok, a} = One.Actor.lookup("shared")
{:ok, b} = Two.Actor.lookup("shared")
%One{key: 1} = One.Actor.await(One.Actor.request(a, Read.new()))
%Two{owner: 2} = Two.Actor.await(Two.Actor.request(b, Read.new()))
:closed = One.Actor.await(One.Actor.close(first))
:error = One.Actor.lookup("shared")
{:ok, ^b} = Two.Actor.lookup("shared")
:closed = Two.Actor.await(Two.Actor.close(second))
Supervisor.stop(system)
"#;
    with_library("elixir-registry", &[("actors.temper", source)], |dir| {
        let (code, _, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{err}");
        let path = Path::new(dir).join("temper.out/elixir/a/lib/main.ex");
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text.matches("defmodule ActorSystemRuntime do").count(), 1);
        assert_eq!(text.matches("restart: :temporary").count(), 2);
        let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") else {
            return;
        };
        let result = Command::new(elixir)
            .arg("-r")
            .arg(path)
            .arg("-e")
            .arg(check)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_generates_and_runs_exunit() {
    let files = [
        (
            "counter.temper",
            include_str!("../../temper-be-elixir/examples/counter/src/counter.temper"),
        ),
        (
            "counter.test.temper",
            include_str!("../../temper-be-elixir/examples/counter/src/counter.test.temper"),
        ),
    ];
    with_library("elixir-exunit", &files, |dir| {
        let (code, _, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{err}");
        let library = Path::new(dir).join("temper.out/elixir/a");
        let source = fs::read_to_string(library.join("test/main_test.exs")).unwrap();
        assert!(source.contains("use ExUnit.Case"), "{source}");
        assert!(
            source.contains("test \"Read observes the total"),
            "{source}"
        );
        assert!(source.contains("next = CounterState.handle(initial, Add.new(2))"));
        assert!(source.contains("assert {next.total, initial.total} === {42, 40}"));
        assert!(source.contains("assert snapshot.total === 11"));
        for hidden in [
            "Checks.",
            "make_ref()",
            "state = %{}",
            "temper_wrap",
            "actual =",
        ] {
            assert!(!source.contains(hidden), "{source}");
        }
        let main = fs::read_to_string(library.join("lib/main.ex")).unwrap();
        assert!(!main.contains("ExUnit"));
        assert!(!main.contains("Read observes the total"));

        let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") else {
            return;
        };
        // The generated file also works without the CLI's report formatter.
        let result = Command::new(elixir)
            .current_dir(&library)
            .arg("test/main_test.exs")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&result.stdout);
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(result.status.success(), "{stdout}{stderr}");
        assert!(stdout.contains("2 tests, 0 failures"), "{stdout}{stderr}");

        let (code, out, err) = tempest(&["test", "-b", "elixir", dir]);
        assert_eq!(code, 0, "{out}{err}");
        assert_eq!(out, "Tests passed: 2 of 2\n");

        // Rebuild in place. The previous passing report must not mask a new
        // failure. Its name must survive the ExUnit and XML round trip.
        fs::write(
            Path::new(dir).join("wrong.test.temper"),
            r#"
let wrongTotal(): Int { new CounterState(1).handle(new Add(2)).total }
test("Add & Read <wrong>") {
  assert(wrongTotal() == 4);
  assert(false) { "extra context" }
}
test("hard stop") { t =>
  t.assertHard(false) { "stop here" }
  assert(false) { "unreachable" }
}
"#,
        )
        .unwrap();
        let (code, expected, err) = tempest(&["test", "-b", "interp", dir]);
        assert_eq!(code, 1, "{expected}{err}");
        let failure = expected
            .lines()
            .find(|line| line.starts_with("  failed  Add & Read <wrong> - expected"))
            .unwrap_or_else(|| panic!("{expected}{err}"));
        assert!(failure.contains("extra context"), "{expected}");
        let (code, out, err) = tempest(&["test", "-b", "elixir", "-v", dir]);
        assert_eq!(code, 1, "{out}{err}");
        assert!(
            out.contains("  ok      Read observes the total"),
            "{out}{err}"
        );
        assert!(out.contains(failure), "{out}{err}");
        assert!(out.contains("failed  hard stop - stop here"), "{out}{err}");
        assert!(!out.contains("unreachable"), "{out}{err}");
        assert!(out.ends_with("Tests passed: 2 of 4\n"), "{out}{err}");
        assert!(library.join("test-results.xml").is_file());
        let main = fs::read_to_string(library.join("lib/main.ex")).unwrap();
        assert!(!main.contains("wrong_total"));
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_exunit_observes_library_setup_once_across_ordered_tests() {
    let source = r#"
export var requests = 0;
export var unrelated = "not shared";
export let submit(): Int { requests += 1; requests }
let setup(): Int { console.log("initialize"); submit() }
let first = setup();
let read(): Int { requests }
var local = 7;
test("initial") { assert(first == 1); assert(read() == 1); assert(submit() == 2); local += 1; }
test("update") { assert(local == 8); assert(read() == 2); requests = 10; }
test("last") { assert(submit() == 11); assert(first == 1); }
test("pure") { assert(3 + 4 == 7); }
"#;
    let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") else {
        return;
    };
    with_library("elixir-library-setup", &[("main.temper", source)], |dir| {
        for backend in ["interp", "elixir"] {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", backend]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 4 of 4\n"), "{out}{err}");
        }
        let library = Path::new(dir).join("temper.out/elixir/a");
        let tests = fs::read_to_string(library.join("test/main_test.exs")).unwrap();
        assert!(tests.contains(r#"test "pure" do"#), "{tests}");
        assert!(!tests.contains(":unrelated"), "{tests}");
        for seed in [12, 93] {
            let result = Command::new(&elixir)
                .current_dir(&library)
                .args([
                    "-e",
                    &format!(
                        "ExUnit.start(seed: {seed}); Code.require_file(\"test/main_test.exs\")"
                    ),
                ])
                .output()
                .unwrap();
            let out = String::from_utf8_lossy(&result.stdout);
            assert!(
                result.status.success() && result.stderr.is_empty(),
                "{result:?}"
            );
            assert_eq!(
                out.lines().filter(|line| *line == "initialize").count(),
                1,
                "{out}"
            );
            assert!(out.contains("4 tests, 0 failures"), "{out}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_exunit_shares_only_test_module_slots_in_source_order() {
    let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") else {
        return;
    };
    let source = r#"
var count = 5;
var key = "first";
let bump(): Int { count += 1; count }
test("one") { assert(bump() == 6); }
test("two") { t =>
  assert(count == 6);
  console.log("second body");
  count = 10;
  t.assertHard(false) { "stop" }
  count = 33;
}
test("three") { assert(bump() == 11); key = "last"; }
test("alone") { assert(2 + 2 == 4); }
test("four") { assert("FIELDS" == "FIELDS"); assert(key == "last"); assert(count == 11); }
test("soft failure") { count = 17; assert(false) { "keep going" }; count += 1; }
test("after failure") { assert(count == 18); }
"#;
    with_library("elixir-test-slots", &[("cases.temper", source)], |dir| {
        for backend in ["interp", "elixir"] {
            let (code, out, err) = tempest(&["test", "-b", backend, "-v", dir]);
            assert_eq!(code, 1, "{out}{err}");
            assert!(out.contains("failed  two - stop"), "{out}{err}");
            assert!(
                out.contains("failed  soft failure - keep going"),
                "{out}{err}"
            );
            assert!(out.ends_with("Tests passed: 5 of 7\n"), "{out}{err}");
        }
        let library = Path::new(dir).join("temper.out/elixir/a");
        let main = fs::read_to_string(library.join("lib/main.ex")).unwrap();
        assert!(!main.contains("bump"), "{main}");
        let tests = fs::read_to_string(library.join("test/main_test.exs")).unwrap();
        assert!(tests.contains(r#"test "alone" do"#), "{tests}");
        // Repeat the suite with randomized ExUnit presentation order.
        for seed in [42, 867] {
            let result = Command::new(&elixir)
                .current_dir(&library)
                .args([
                    "-e",
                    &format!(
                        "ExUnit.start(seed: {seed}); Code.require_file(\"test/main_test.exs\")"
                    ),
                ])
                .output()
                .unwrap();
            let out = String::from_utf8_lossy(&result.stdout);
            assert!(
                out.contains("7 tests, 2 failures")
                    && out.contains("test two")
                    && out.contains("test soft failure"),
                "{result:?}"
            );
            assert!(result.stderr.is_empty(), "{result:?}");
        }
        let filtered = Command::new(&elixir)
            .current_dir(&library)
            .args(["-e", r#"ExUnit.start(exclude: [:test], include: [temper_slot: 0]); Code.require_file("test/main_test.exs")"#])
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&filtered.stdout);
        assert!(
            filtered.status.success() && out.contains("6 excluded"),
            "{filtered:?}"
        );
        assert!(!out.contains("second body"), "{out}");
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_exunit_threads_mutable_game_state() {
    let files = [
        (
            "blocks.temper",
            include_str!("../../temper-be-elixir/examples/blocks/src/blocks.temper"),
        ),
        (
            "probe.temper",
            include_str!("../../temper-be-elixir/examples/blocks/src/probe.temper"),
        ),
        (
            "probe.test.temper",
            include_str!("../../temper-be-elixir/examples/blocks/src/probe.test.temper"),
        ),
    ];
    with_library("elixir-game-tests", &files, |dir| {
        if temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
            return;
        }
        let (code, out, err) = tempest(&["test", "-b", "interp", "-b", "elixir", dir]);
        assert_eq!(code, 0, "{out}{err}");
        let source =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/test/main_test.exs"))
                .unwrap();
        assert!(
            source.contains("{trace, _} = Temper.A.trace_escape(%{})"),
            "{source}"
        );
        assert!(source.contains("left = GameState.shifted(initial, -1)"));
        assert!(source.contains("right = GameState.shifted(initial, 1)"));
        assert!(!source.contains("left = initial"));
        assert!(!source.contains("right = initial"));
        assert!(!source.contains("Checks.run"));
        assert!(!source.contains("state = %{}"));
        assert!(out.ends_with("Tests passed: 6 of 6\n"), "{out}{err}");
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_native_assertions_preserve_soft_failures_and_observable_state() {
    let source = r#"
class Box(public var n: Int) {
  public bump(): Void { n += 1; }
}
test("several failures") {
  assert(1 == 8);
  assert(3 == 3);
  assert("red" == "blue");
}
test("observes failure") { t =>
  assert(false) { "first" }
  assert(!t.passing);
  assert(false) { "last" }
}
test("live state") {
  let box = new Box(1);
  box.bump();
  assert(box.n == 2);
}
test("predicate") { assert(3 > 1); }
test("empty") {}
"#;
    with_library("elixir-native", &[("suite.test.temper", source)], |dir| {
        let (code, _, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{err}");
        let tests =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/test/main_test.exs"))
                .unwrap();
        assert!(
            tests.contains(r#"assert {1, 3, "red"} === {8, 3, "blue"}"#),
            "{tests}"
        );
        assert_eq!(tests.matches("Checks.run(").count(), 1, "{tests}");
        assert!(tests.contains("Box.bump(state, "), "{tests}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let run = |backend| tempest(&["test", "-w", dir, "-b", backend]);
            let (code, expected, err) = run("interp");
            assert_eq!(code, 1, "{expected}{err}");
            let (code, out, err) = run("elixir");
            assert_eq!(code, 1, "{out}{err}");
            for line in expected
                .lines()
                .filter(|line| line.starts_with("  failed  "))
            {
                assert!(out.contains(line), "{line} missing from {out}{err}");
            }
            assert!(out.ends_with("Tests passed: 3 of 5\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_propagates_copies_only_until_rebinding() {
    let source = r#"
export let chain(n: Int): Int {
    let first = n;
    var second = first;
    second += 1;
    second + n
}
export let snapshot(n: Int, flag: Boolean): Int {
    var current = n + 1;
    let saved = current;
    if (flag) { current += 1; }
    saved * 10 + current
}
export let conditional(n: Int, flag: Boolean): Int {
    var copy = n;
    if (flag) { copy += 1; }
    copy + n
}
console.log("${chain(2)} ${snapshot(2,true)} ${snapshot(2,false)} ${conditional(2,true)} ${conditional(2,false)}");
"#;
    with_library("elixir-copies", &[("copies.temper", source)], |dir| {
        let (code, _, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(
            !text.contains("first =") && !text.contains("second = n\n"),
            "{text}"
        );
        assert!(
            text.contains("current = if(flag, do: temper_wrap((saved + 1), 32), else: saved)"),
            "{text}"
        );
        assert!(
            text.contains("copy = if(flag, do: temper_wrap((n + 1), 32), else: n)"),
            "{text}"
        );
        let run = |backend| tempest(&["run", "-b", backend, "-w", dir, "--library", "a"]);
        let (code, expected, err) = run("interp");
        assert_eq!(code, 0, "{err}");
        assert_eq!(expected, "5 34 33 5 4\n");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = run("elixir");
            assert_eq!(code, 0, "{err}");
            assert_eq!(out, expected, "{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_branch_copies_respect_reaching_writes() {
    let source = r#"
export let early(n: Int, flag: Boolean): Int {
    var current = n + 1;
    let prior = current;
    if (flag) { current += 2; return current; }
    prior
}
export let reaching(n: Int, flag: Boolean): Int {
    var current = n + 1;
    let saved = current;
    if (flag) { current += 2; current += 3; }
    saved * 10 + current
}
export let loopCopy(n: Int): Int {
    var current = n + 1;
    let old = current;
    while (current < 5) { current += 1; }
    old * 10 + current
}
export class Calls(public var count: Int) {
    public bump(): Int { count += 1; count }
}
export let lazyCopy(n: Int, calls: Calls, flag: Boolean): Int {
    var copy = n;
    if (flag) { copy += calls.bump(); }
    copy
}
let calls = new Calls(0);
console.log("${early(2,true)} ${early(2,false)} ${reaching(2,true)} ${reaching(2,false)} ${loopCopy(2)}");
console.log("${lazyCopy(5,calls,false)} ${lazyCopy(5,calls,true)} ${calls.count}");
"#;
    with_library(
        "elixir-branch-copies",
        &[("branches.temper", source)],
        |dir| {
            let (code, _, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
            assert_eq!(code, 0, "{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert!(!text.contains("prior ="), "{text}");
            assert!(text.contains("saved = current"), "{text}");
            assert!(text.contains("old = current"), "{text}");
            assert!(!text.contains("copy = n\n"), "{text}");
            let run = |backend| tempest(&["run", "-b", backend, "-w", dir, "--library", "a"]);
            let (code, expected, err) = run("interp");
            assert_eq!(code, 0, "{err}");
            assert_eq!(expected, "5 3 38 33 35\n5 6 1\n");
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) = run("elixir");
                assert_eq!(code, 0, "{err}");
                assert_eq!(out, expected, "{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_long_conditional_values_preserve_lazy_operands() {
    let source = r#"
let mark(s: String): String { console.log(s); s }
let wrap(s: String): String { "[${s}]" }
export let choose(first: Boolean, second: Boolean): String {
  let hint = if (first) { mark("first") } else if (second) {
    mark("second")
  } else { mark("this branch should never run") };
  let label = wrap(if (second) { mark("inside") } else {
    mark("another branch that must never be evaluated as a call argument")
  });
  "${hint}/${label}/${if (first) { mark("another branch that must never be evaluated during interpolation") } else { mark("last") }}"
}
console.log(choose(false, true));
export let delta(skip: Boolean, value: Int): Int {
  let chosen = if (!skip) { (value + 1) * (value + 1) } else { 0 };
  chosen + 1
}
console.log("${delta(false, 4)} ${delta(true, 4)}");
"#;
    with_library(
        "elixir-conditional-values",
        &[("main.temper", source)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert!(text.contains("hint = if first do"), "{text}");
            assert!(text.contains("wrap((if second do"), "{text}");
            assert!(text.contains("<> (if first do"), "{text}");
            assert!(
                text.contains("chosen = if not skip do\n      result = "),
                "{text}"
            );
            assert_eq!(text.matches("value + 1").count(), 1, "{text}");
            for backend in ["interp", "elixir"] {
                if backend == "elixir" && temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
                    continue;
                }
                let (code, out, err) =
                    tempest(&["run", "-w", dir, "--library", "a", "-b", backend]);
                assert_eq!(code, 0, "{out}{err}");
                assert_eq!(out, "second\ninside\nlast\nsecond/[inside]/last\n26 1\n");
                assert!(err.is_empty(), "{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_connection_selections_return_directly() {
    let source = include_str!("../../temper-be-elixir/examples/connections/connections.temper");
    let tests = include_str!("../../temper-be-elixir/examples/connections/connections.test.temper");
    with_library(
        "elixir-connections",
        &[("conn.temper", source), ("conn.test.temper", tests)],
        |dir| {
            let (code, _, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
            assert_eq!(code, 0, "{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert!(!text.contains("result ="), "{text}");
            assert!(text.contains("if(not allowed, do: Conn.with_status(conn, 403), else: conn)"));
            assert!(text.contains("if found do\n      if(cached, do:"), "{text}");
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 4 of 4\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_plug_string_and_branch_semantics() {
    let files = [
        (
            "elixir.bindings.json",
            include_str!("../../temper-be-elixir/examples/plug/src/elixir.bindings.json"),
        ),
        (
            "test_cookies.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/test_cookies.temper"),
        ),
        (
            "test_cookies.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/test_cookies.test.temper"),
        ),
        (
            "unfetched.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/unfetched.temper"),
        ),
        (
            "unfetched.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/unfetched.test.temper"),
        ),
        (
            "test_params.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/test_params.temper"),
        ),
        (
            "test_params.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/test_params.test.temper"),
        ),
        (
            "transport.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/transport.temper"),
        ),
        (
            "transport.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/transport.test.temper"),
        ),
        (
            "adapter.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/adapter.temper"),
        ),
        (
            "adapter.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/adapter.test.temper"),
        ),
        (
            "store.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/store.temper"),
        ),
        (
            "store.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/store.test.temper"),
        ),
        (
            "ets.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/ets.temper"),
        ),
        (
            "ets.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/ets.test.temper"),
        ),
        (
            "debugger.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/debugger.temper"),
        ),
        (
            "debugger.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/debugger.test.temper"),
        ),
        (
            "csrf_protection.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/csrf_protection.temper"),
        ),
        (
            "csrf_protection.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/csrf_protection.test.temper"),
        ),
        (
            "csrf.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/csrf.temper"),
        ),
        (
            "csrf.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/csrf.test.temper"),
        ),
        (
            "exceptions.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/exceptions.temper"),
        ),
        (
            "exceptions.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/exceptions.test.temper"),
        ),
        (
            "handler.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/handler.temper"),
        ),
        (
            "handler.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/handler.test.temper"),
        ),
        (
            "wrapper.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/wrapper.temper"),
        ),
        (
            "wrapper.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/wrapper.test.temper"),
        ),
        (
            "logger.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/logger.temper"),
        ),
        (
            "logger.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/logger.test.temper"),
        ),
        (
            "telemetry.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/telemetry.temper"),
        ),
        (
            "telemetry.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/telemetry.test.temper"),
        ),
        (
            "basic_auth.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/basic_auth.temper"),
        ),
        (
            "basic_auth.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/basic_auth.test.temper"),
        ),
        (
            "ssl.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/ssl.temper"),
        ),
        (
            "ssl.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/ssl.test.temper"),
        ),
        (
            "rewrite.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/rewrite.temper"),
        ),
        (
            "rewrite.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/rewrite.test.temper"),
        ),
        (
            "middleware.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/middleware.temper"),
        ),
        (
            "status.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/status.temper"),
        ),
        (
            "callbacks.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/callbacks.temper"),
        ),
        (
            "cookies.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/cookies.temper"),
        ),
        (
            "body.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/body.temper"),
        ),
        (
            "cowboy.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/cowboy.temper"),
        ),
        (
            "mime.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/mime.temper"),
        ),
        (
            "mime.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/mime.test.temper"),
        ),
        (
            "static.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/static.temper"),
        ),
        (
            "static.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/static.test.temper"),
        ),
        (
            "builder.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/builder.temper"),
        ),
        (
            "builder.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/builder.test.temper"),
        ),
        (
            "routes.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/routes.temper"),
        ),
        (
            "routes.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/routes.test.temper"),
        ),
        (
            "uploads.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/uploads.temper"),
        ),
        (
            "uploads.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/uploads.test.temper"),
        ),
        (
            "sessions.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/sessions.temper"),
        ),
        (
            "parsers.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/parsers.temper"),
        ),
        (
            "query_pair.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/query_pair.temper"),
        ),
        (
            "query_pair.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/query_pair.test.temper"),
        ),
        (
            "query.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/query.temper"),
        ),
        (
            "maps.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/maps.temper"),
        ),
        (
            "headers.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/headers.temper"),
        ),
        (
            "multipart_content.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/multipart_content.temper"),
        ),
        (
            "multipart_content.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/multipart_content.test.temper"),
        ),
        (
            "multipart_builder.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/multipart_builder.temper"),
        ),
        (
            "multipart_builder.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/multipart_builder.test.temper"),
        ),
        (
            "multipart_headers.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/multipart_headers.temper"),
        ),
        (
            "multipart_headers.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/multipart_headers.test.temper"),
        ),
        (
            "multipart_body.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/multipart_body.temper"),
        ),
        (
            "multipart_body.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/multipart_body.test.temper"),
        ),
        (
            "multipart.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/multipart.test.temper"),
        ),
        (
            "multipart.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/multipart.temper"),
        ),
        (
            "media.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/media.temper"),
        ),
        (
            "token.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/token.temper"),
        ),
        (
            "middleware.test.temper",
            include_str!("../../temper-be-elixir/examples/plug/src/middleware.test.temper"),
        ),
    ];
    with_library("elixir-plug", &files, |dir| {
        let (code, _, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(text.contains("c in [127, 40, 41"), "{text}");
        let head = text
            .split_once("def head(method)")
            .unwrap()
            .1
            .split_once("\n  end")
            .unwrap()
            .0;
        assert!(!head.contains("throw") && !head.contains("catch"), "{head}");
        assert_eq!(text.matches("defp temper_get(").count(), 1);
        assert!(text.contains(
            r#"def parse_form("application", "x-www-form-urlencoded", read, _), do: read.()"#
        ));
        assert!(text.contains("def parse_form(_, _, _, unhandled), do: unhandled"));
        assert!(text.contains("Enum.any?(pass, fn pattern ->"));
        assert!(text.contains("Enum.any?(hosts, fn candidate -> same.(candidate, host) end)"));
        assert!(
            text.contains(
                "Enum.any?(prefixes, fn prefix -> String.starts_with?(first, prefix) end)"
            )
        );
        assert!(text.contains("((only === []) and (prefixes === []))"));
        let credentials = text
            .split_once("def basic_credentials(")
            .unwrap()
            .1
            .split_once("\n  end")
            .unwrap()
            .0;
        assert!(
            credentials.contains("[header] ->")
                && credentials.contains(r#":binary.match(decoded, ":")"#)
                && !credentials.contains("throw("),
            "{credentials}"
        );
        let adapters =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/bindings.ex")).unwrap();
        assert!(
            adapters.contains("@optional_callbacks push: 3, get_sock_data: 1, get_ssl_data: 1")
        );
        assert!(adapters.contains("@callback call(conn :: Plug.Conn.t(), opts())"));
        assert!(adapters.contains("@callback parse(conn :: Plug.Conn.t()"));
        assert!(adapters.contains("@callback get(conn :: Plug.Conn.t(), cookie()"));
        assert!(adapters.contains("@spec assign(Plug.Conn.t(), atom(), term()) :: Plug.Conn.t()"));
        assert!(adapters.contains("@spec get_req_header(Plug.Conn.t(), binary()) :: [binary()]"));
        assert!(adapters.contains("@spec halt(Plug.Conn.t()) :: Plug.Conn.t()"));
        assert!(adapters.contains("@spec forward(Plug.Conn.t(), [String.t()], atom(), opts())"));
        assert!(adapters.contains("@spec form_data(headers())"));
        // Count module declarations separately from Builder's quoted declaration.
        assert_eq!(adapters.matches("\n  @behaviour Plug\n").count(), 11);
        assert_eq!(adapters.matches("\n      @behaviour Plug\n").count(), 1);
        assert!(adapters.contains("Temper.A.debugger_catch("));
        assert!(adapters.contains("Temper.A.debugger_html("));
        assert!(adapters.contains("Temper.A.debugger_markdown("));
        assert!(adapters.contains("Temper.A.debugger_clause("));
        assert!(
            Path::new(dir)
                .join("temper.out/elixir/a/LICENSE-PLUG")
                .is_file()
        );
        assert!(adapters.contains("Temper.A.debugger_reference("));
        assert!(adapters.contains("Temper.A.debugger_snippet("));
        assert!(adapters.contains("Temper.A.debugger_actions("));
        assert!(adapters.contains("Temper.A.debugger_return_path("));
        assert!(!adapters.contains("Plug.Debugger.render("));
        assert!(adapters.contains("Temper.A.csrf_request("));
        assert!(adapters.contains("Temper.A.csrf_response("));
        assert!(!adapters.contains("Plug.CSRFProtection.call("));
        assert!(adapters.contains("use Temper.Plug.Builder, unquote(options)"));
        assert!(adapters.contains("Temper.A.ssl_excluded(hosts, host, &Kernel.===/2)"));
        assert!(adapters.contains("Temper.A.static_range("));
        assert!(adapters.contains("Temper.A.static_exact(validators, tag)"));
        assert!(!adapters.contains("Plug.Static.call("));
        assert!(adapters.contains("Temper.A.compile_pipeline("));
        assert!(!adapters.contains("Plug.Builder.compile("));
        assert!(adapters.contains("defp try_parsers(current, [step | steps], media)"));
        assert!(
            adapters.contains("Temper.A.parser_params(conn.query_params, existing, body, path)")
        );
        assert!(adapters.contains("Temper.A.parses_body(conn.method)"));
        assert!(adapters.contains("Temper.A.accepts_media(type, subtype, pass)"));
        assert!(adapters.contains("Temper.Plug.Parsers.call(conn, opts)"));
        assert!(
            !adapters
                .replace("Temper.Plug.Parsers.call(", "")
                .contains("Plug.Parsers.call(")
        );
        assert_eq!(adapters.matches("@behaviour Plug.Parsers").count(), 3);
        assert!(adapters.contains("Temper.A.accepts_json(type, subtype)"));
        assert!(adapters.contains("Temper.A.json_params(value, is_map(value), nest !== false"));
        assert!(text.contains(r#"String.ends_with?(subtype, "+json")"#));
        assert!(text.contains(r#":binary.split(path, "/", [:global, :trim_all])"#));
        assert!(!adapters.contains("Plug.Parsers.JSON.parse("));
        assert!(adapters.contains("Keyword.pop(:body_reader, {Temper.Plug.Conn, :read_body, []})"));
        assert!(adapters.contains(
            "Temper.Plug.Conn.Query.decode(raw, %{}, Plug.Parsers.BadEncodingError, validation)"
        ));
        assert!(!adapters.contains("Temper.A.parse_form("));
        assert!(adapters.contains("defmodule Temper.Plug.Session do"));
        assert!(adapters.contains("Temper.A.commit_session("));
        assert!(
            adapters.contains("Temper.A.set_entry(get_session(conn), session_key(key), value)")
        );
        assert!(adapters.contains("Temper.A.remove_entry(get_session(conn), session_key(key))"));
        for callback in [
            "get_peer_data",
            "get_http_protocol",
            "get_sock_data",
            "get_ssl_data",
        ] {
            assert!(adapters.contains(&format!("adapter.{callback}(state)")));
            assert_eq!(
                adapters.contains(&format!("function_exported?(adapter, :{callback}, 1)")),
                matches!(callback, "get_sock_data" | "get_ssl_data")
            );
        }
        assert!(!adapters.contains("Temper.A.query_adapter("));
        assert!(adapters.contains("Temper.A.query_params(query, existing)"));
        assert!(adapters.contains("Temper.A.query_pairs(query,"));
        assert_eq!(adapters.matches("Temper.A.query_fields(").count(), 2);
        assert!(adapters.contains("Temper.Plug.Conn.Query.encode(encoded)"));
        assert!(
            !adapters
                .replace("Temper.Plug.Conn.Query.", "")
                .contains("Plug.Conn.Query.encode(")
        );
        assert!(adapters.contains("Temper.A.query_path(key)"));
        assert_eq!(
            adapters
                .matches("Temper.Plug.Conn.Utils.validate_utf8!(")
                .count(),
            5
        );
        assert!(!adapters.contains(" Plug.Conn.Utils.validate_utf8!"));
        assert!(!adapters.contains("defp validate_utf8!"));
        assert!(adapters.contains("Temper.A.invalid_utf8_message(to_string(context), byte)"));
        assert!(!adapters.contains(" Plug.Conn.Query.decode_"));
        assert!(adapters.contains("Temper.Plug.Conn.Query.decode("));
        assert!(
            !adapters
                .replace("Temper.Plug.Conn.fetch_query_params(", "")
                .contains("Plug.Conn.fetch_query_params(")
        );
        assert!(adapters.contains("Temper.A.inform_action("));
        assert!(adapters.contains(
            "dispatch_inform(conn, Temper.Plug.Conn.Status.code(status), headers, true)"
        ));
        assert!(adapters.contains("case adapter.inform(payload, code, headers) do"));
        assert!(text.contains("strict -> required\n      true -> optional"));
        assert!(adapters.contains("case adapter.upgrade(payload, protocol, args) do"));
        assert!(adapters.contains("%{conn | adapter: {adapter, next}, state: :upgraded}"));
        assert!(!adapters.contains("Temper.A.upgrade_adapter("));
        assert!(adapters.contains("case adapter.read_req_body(state, opts) do"));
        assert!(adapters.contains("{tag, data, %{conn | adapter: {adapter, next}}}"));
        assert!(adapters.contains("Temper.A.read_while("));
        assert!(adapters.contains("def read_part_body(%Plug.Conn{} = conn, opts)"));
        assert!(!adapters.contains(" Plug.Conn.read_part_"));
        assert!(adapters.contains("Temper.A.multipart_field("));
        assert!(adapters.contains("Temper.A.multipart_params("));
        assert!(adapters.contains("Temper.A.accepts_multipart(type, subtype)"));
        assert!(adapters.contains("Temper.Plug.Conn.read_part_body(current, opts)"));
        assert!(adapters.contains("Temper.Plug.Conn.Query.decode_each({name, body}, acc)"));
        assert!(adapters.contains(r#"path = Temper.Plug.Upload.random_file!("multipart")"#));
        assert!(adapters.contains("%Plug.Upload{"));
        assert_eq!(adapters.matches("cache: Temper.Plug.Keys").count(), 3);
        assert!(!adapters.contains(" Plug.Keys"));
        assert!(!adapters.contains(":temper_multipart"));
        assert!(!adapters.contains("Temper.A.read_body("));
        assert!(!adapters.contains("Plug.Conn.read_body("));
        let project =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/mix.exs")).unwrap();
        assert!(project.contains(r#"{:telemetry, "~> 1.0"}"#), "{project}");
        assert!(project.contains(r#"{:plug, "~> 1.18.1"}"#), "{project}");
        assert!(project.contains(r#"{:plug_crypto, "~> 2.1"}"#), "{project}");
        assert!(project.contains(r#"{:mime, "~> 2.0"}"#), "{project}");
        assert!(adapters.contains("defp run_steps(current, [step | steps], level)"));
        assert!(!adapters.contains("Temper.A.run_steps("));
        assert!(adapters.contains("Temper.A.forward_path(path, script, requested)"));
        assert!(text.contains("(prefix ++ suffix)"));
        assert!(
            text.contains("def set_entry(source, key, value), do: Map.put(source, key, value)")
        );
        assert!(
            text.contains("def merge_entries(source, entries), do: Enum.into(entries, source)")
        );
        assert!(
            adapters.contains(r#"def put_resp_content_type(conn, media_type, charset \\ "utf-8")"#)
        );
        assert!(adapters.contains(
            r#"put_resp_header(conn, "content-type", Temper.A.content_type(media_type, charset))"#
        ));
        assert!(!adapters.contains("Plug.run("));
        assert!(
            adapters.contains(
                r#"def call(%Plug.Conn{method: "POST", body_params: params} = conn, [])"#
            )
        );
        assert!(adapters.contains(r#"case params["_method"] do"#));
        assert!(adapters.contains("def call(%Plug.Conn{} = conn, []), do: conn"));
        assert!(adapters.contains("Temper.A.method_override(conn.method, value)"));
        assert!(text.contains(
            "byte_size(value) == byte_size(verb) and String.upcase(value, :ascii) === verb"
        ));
        assert!(adapters.contains("Temper.A.request_url(Atom.to_string(conn.scheme)"));
        assert!(adapters.contains("when is_function(callback, 1)"));
        assert!(adapters.contains(
            "Temper.A.send_response(conn.private[:before_send] || [], conn, deliver, notify)"
        ));
        assert!(adapters.contains("Temper.A.error_response("));
        assert!(!adapters.contains("Plug.Conn.send_chunked("));
        assert!(!adapters.contains("Plug.Conn.send_file("));
        assert!(adapters.contains("Temper.Plug.Conn.Cookies.encode(key, options)"));
        assert!(!adapters.contains("= Plug.Conn.Cookies.encode("));
        assert!(adapters.contains("Temper.A.invalid_header_key(key)"));
        assert!(adapters.contains("Temper.A.invalid_header_value(value)"));
        assert!(adapters.contains("Temper.A.invalid_header_value(cookie)"));
        assert!(adapters.contains("Temper.A.cookie_options("));
        assert!(adapters.contains("Temper.A.cookie_wire("));
        for method in [
            "put_resp_cookie",
            "delete_resp_cookie",
            "send_resp",
            "put_status",
        ] {
            let call = format!("Plug.Conn.{method}(");
            let generated = format!("Temper.{call}");
            assert!(adapters.contains(&generated));
            assert_eq!(
                adapters.matches(&call).count(),
                adapters.matches(&generated).count()
            );
        }
        assert!(adapters.contains("Temper.A.cookie_expiry("));
        assert!(
            text.contains("def remove_entry(source, key), do: Map.delete(source, key)"),
            "{text}"
        );
        assert!(
            text.contains("def overlay_map(source, updates), do: Map.merge(source, updates)"),
            "{text}"
        );
        assert!(
            text.contains(
                "def set_default(source, key, value), do: Map.put_new(source, key, value)"
            ),
            "{text}"
        );
        assert!(
            text.contains("cond do\n      enabled.(renew) -> renew"),
            "{text}"
        );
        assert!(text.contains("initial = %{}"), "{text}");
        assert!(text.contains("&cookie_segment(&2, &1)"), "{text}");
        assert!(adapters.contains("Temper.A.encode_cookie("));
        assert!(
            adapters.contains(
                "def decode(data) when is_binary(data), do: Temper.A.decode_cookies(data)"
            )
        );
        assert!(
            text.contains(r#"key <> "=" <> value <> "; path=" <> path <> domain_part <> expiry"#)
        );
        assert!(adapters.contains("if Temper.A.invalid_file_path(path) do"));
        assert!(
            adapters.contains(
                "adapter.send_file(payload, ready.status, headers, path, offset, length)"
            )
        );
        assert!(!adapters.contains("Plug.Conn.chunk("));
        assert!(adapters.contains("adapter.send_chunked(payload, ready.status, headers)"));
        assert!(adapters.contains("adapter.chunk(payload, data)"));
        assert!(adapters.contains("Temper.Plug.Conn.resp(401,"));
        assert!(
            !adapters
                .replace("Temper.Plug.Conn.resp(", "")
                .contains("Plug.Conn.resp(")
        );
        assert!(adapters.contains("Temper.Plug.Conn.Status.code(status)"));
        assert!(adapters.contains("418 => \"I'm a teapot\""));
        assert!(!adapters.contains("Temper.A.statuses()"));
        assert!(adapters.contains("@unsent [:unset, :set, :set_chunked, :set_file]"));
        assert!(adapters.contains("conn |> resp(status, body) |> send_resp()"));
        assert!(adapters.contains("def send_resp(%Plug.Conn{} = conn, status, body)"));
        assert!(
            adapters.contains("adapter.send_resp(payload, ready.status, headers, ready.resp_body)")
        );
        assert!(!adapters.contains("def run_callbacks("));
        assert!(adapters.contains(
            "Temper.A.send_response(conn.private[:before_send] || [], conn, deliver, notify)"
        ));
        assert!(adapters.contains("update_in(conn.private[:before_send], &Temper.A.register_before_send(&1 || [], callback))"));
        assert!(adapters.contains("def halt(%Plug.Conn{} = conn), do: %{conn | halted: true}"));
        assert!(adapters.contains("Temper.A.token(text) || false"));
        assert!(adapters.contains("Temper.Plug.Conn.Utils.content_type(raw)"));
        assert!(!adapters.contains("case Plug.Conn.Utils.content_type("));
        for flag in ["true", "false"] {
            assert!(adapters.contains(&format!(
                "Temper.A.media_type(text, {flag}, :error, &{{:ok, &1, &2, &3}})"
            )));
        }
        assert_eq!(adapters.matches("defmodule Temper.Plug.Conn do").count(), 1);
        for side in ["req", "resp"] {
            assert!(adapters.contains(&format!(
                "def get_{side}_header(%Plug.Conn{{}} = conn, key) when is_binary(key)"
            )));
            assert!(adapters.contains(&format!(
                "%{{conn | {side}_headers: Temper.A.delete_header(conn.{side}_headers, key)}}"
            )));
            assert!(adapters.contains(&format!("Temper.A.get_header(conn.{side}_headers, key)")));
        }
        assert!(text.contains(r#"case :binary.match(part, "=") do"#));
        assert!(text.contains(":nomatch -> byte_size(part)"));
        // The upstream hint names Plug.Conn inside a string. Reject every
        // other reference in the dependency-free portable module.
        let hint = r#"". Call Plug.Conn.fetch_""#;
        assert!(text.contains(hint));
        assert!(!text.replacen(hint, "", 1).contains("Plug.Conn"));
        assert!(text.contains("List.keydelete(headers, key, 0)"));
        assert!(text.contains(
            "case values do\n      [] -> initial\n      [first | _] -> transform.(first)"
        ));
        assert!(text.contains("(incoming ++ current)"));
        assert!(text.contains(
            "def put_header(headers, key, value), do: List.keystore(headers, key, 0, {key, value})"
        ));
        assert!(text.contains("[callback | callbacks]"));
        assert!(text.contains("Enum.reduce(callbacks, initial, & &1.(&2))"));
        assert!(
            text.contains(r#":binary.replace(realm, "\"", "", [:global])"#),
            "{text}"
        );
        let mix = fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/mix.exs")).unwrap();
        assert!(mix.contains("[:logger, :crypto, :ssl, :eex]"), "{mix}");
        assert!(adapters.contains("def configure(options)"));
        assert!(!adapters.contains("Plug.SSL.configure("));
        for (name, update) in [("ssl_files", "ssl_file"), ("ssl_credentials", "ssl_pair")] {
            assert!(adapters.contains(&format!("defp {name}(current, [step | steps], app)")));
            assert!(
                adapters.contains(&format!("{name}({update}(current, step, app), steps, app)"))
            );
        }
        for hook in ["ssl_missing_option", "ssl_session_defaults", "ssl_ciphers"] {
            assert!(adapters.contains(&format!("Temper.A.{hook}(")), "{hook}");
        }
        let route = text
            .split_once("def route_segment(")
            .unwrap()
            .1
            .split_once("\n  end")
            .unwrap()
            .0;
        assert!(
            route.contains("cond do") && !route.contains(":temper_return"),
            "{route}"
        );
        assert!(adapters.contains(":cookie -> Temper.Plug.Session.COOKIE"));
        assert!(adapters.contains(":ets -> Temper.Plug.Session.ETS"));
        let read = text
            .split_once("def read_stored_cookie(")
            .unwrap()
            .1
            .split_once("\n  end")
            .unwrap()
            .0;
        assert!(
            read.contains("Enum.reduce_while(")
                && !read.contains("temper_at(")
                && !read.contains(":temper_return"),
            "{read}"
        );
        let credentials = text
            .split_once("def ssl_missing_option(")
            .unwrap()
            .1
            .split_once("\n  end")
            .unwrap()
            .0;
        assert!(
            credentials.contains("cond do")
                && credentials.contains("(sni or pairs) -> nil")
                && !credentials.contains(":temper_return"),
            "{credentials}"
        );
        let ssl = text
            .split_once("def secure_request(")
            .unwrap()
            .1
            .split_once("\n  end")
            .unwrap()
            .0;
        assert!(
            ssl.contains("cond do")
                && ssl.contains("secure -> protect.()")
                && ssl.contains("true -> redirect.(")
                && !ssl.contains(":temper_return"),
            "{ssl}"
        );
        assert!(text.contains(
            "{start, _} = multipart_field_loop({start, i}, prefix, extended, byte_size(prefix))"
        ));
        assert!(text.contains("read_while(advance.(current), pending, advance)"));
        assert!(text.contains("def run_steps(current, [], _, _), do: current"));
        assert!(text.contains("if halted.(current) do"));
        assert!(text.contains("run_steps(invoke.(current, step), steps, halted, invoke)"));
        assert!(text.contains("for {^key, value} <- headers, do: value"));
        assert!(text.contains("Enum.map(:binary.split(text, \",\", [:global]), &strip_spaces/1)"));
        assert!(text.contains("Enum.filter(parts, fn item ->"));
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            // Count the portable cases independently of the generated ExUnit runner.
            let cases = files
                .iter()
                .flat_map(|(_, source)| source.lines())
                .filter(|line| line.starts_with("test("))
                .count();
            assert!(cases >= 101, "missing Plug regressions: {cases}");
            for backend in ["interp", "elixir"] {
                assert!(
                    out.contains(&format!("{backend}: Tests passed: {cases} of {cases}\n")),
                    "{out}{err}"
                );
            }
        }
        // Recompile the real cookie encoder with a builder in place of its
        // interpolation. Require the same pure host ABI and exact Elixir.
        let cookies = Path::new(dir).join("cookies.temper");
        let original = fs::read_to_string(&cookies).unwrap();
        let changed = original.replace(r#"  "${key}=${value}; path=${path}${domainPart}${expiry}${securePart}${httpPart}${sitePart}${extraPart}""#, r#"  let buffer = new StringBuilder();
  buffer.append(key);
  buffer.append("=");
  buffer.append(value);
  buffer.append("; path=");
  buffer.append(path);
  buffer.append(domainPart);
  buffer.append(expiry);
  buffer.append(securePart);
  buffer.append(httpPart);
  buffer.append(sitePart);
  buffer.append(extraPart);
  buffer.toString()"#);
        assert_ne!(original, changed);
        fs::write(&cookies, changed).unwrap();
        let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{out}{err}");
        let lib = Path::new(dir).join("temper.out/elixir/a/lib");
        assert_eq!(fs::read_to_string(lib.join("main.ex")).unwrap(), text);
        assert_eq!(
            fs::read_to_string(lib.join("bindings.ex")).unwrap(),
            adapters
        );
        if let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") {
            let baseline = Path::new(dir).join("interpolation.ex");
            fs::write(&baseline, &text).unwrap();
            let result = Command::new(elixir)
                .arg(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../temper-be-elixir/examples/plug/compare_formatters.exs"
                ))
                .arg(baseline)
                .arg(lib.join("main.ex"))
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
        }
        fs::write(&cookies, original).unwrap();

        let (file, manifest) = files[0];
        let path = Path::new(dir).join(file);
        // Even an Access struct with an aspect field is only a connection
        // marker if it opts into that role.
        let unregistered = manifest
            .replace(
                r#""connection_marker": true"#,
                r#""connection_marker": false"#,
            )
            .replace(
                r#""kind": "test_connection""#,
                r#""kind": "test_connection", "unfetched": "Temper.Plug.Conn.Unfetched""#,
            );
        fs::write(&path, unregistered).unwrap();
        let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert!(
            code != 0 && format!("{out}{err}").contains("requires an unfetched binding"),
            "{out}{err}"
        );
        fs::write(&path, manifest.replace("readWhile", "runSteps")).unwrap();
        let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_ne!(code, 0);
        assert!(
            format!("{out}{err}").contains("expected an opaque reader loop"),
            "{out}{err}"
        );
        assert!(adapters.contains("Temper.A.resolve_parser("));
        let legacy = manifest
            .lines()
            .filter(|line| !line.contains(r#""kind": "plug_application""#))
            .filter(|line| !line.contains(r#""builder":"#))
            .filter(|line| !line.contains(r#""upload":"#))
            .filter(|line| !line.contains(r#""helpers":"#))
            .filter(|line| !line.contains(r#""resolve": "resolveParser""#))
            .filter(|line| !line.contains(r#""resolver":"#))
            .filter(|line| !line.contains(r#""multipart":"#) && !line.contains(r#""json":"#))
            .collect::<Vec<_>>()
            .join("\n")
            .replacen(r#", "steps": "runSteps""#, "", 1)
            .replace(r#", "excluded": "sslExcluded""#, "")
            .replace(r#", "match_etag": "staticExact""#, "");
        fs::write(&path, legacy).unwrap();
        let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{out}{err}");
        let legacy =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/bindings.ex")).unwrap();
        assert!(legacy.contains(r#"path = Plug.Upload.random_file!("multipart")"#));
        assert_eq!(legacy.matches("keys: Plug.Keys").count(), 2);
        assert!(legacy.contains("cache: Plug.Keys"));
        assert!(legacy.contains("{conn, tag in validators}"));
        assert!(legacy.contains("do: host in hosts"));
        assert!(legacy.contains("ssl_reduce(state, entries, &ssl_file(&1, &2, app))"));
        assert!(legacy.contains("ssl_reduce(state, entries, &ssl_pair(&1, &2, app))"));
        assert!(legacy.contains("use Plug.Builder, unquote(options)"));
        assert!(!legacy.contains("def init_test_session("));
        assert!(legacy.contains("other -> Plug.Session.Store.get(other)"));
        assert!(!legacy.contains("Temper.A.resolve_parser("));
        assert!(legacy.contains(r#""MULTIPART" -> Plug.Parsers.MULTIPART"#));
        assert!(legacy.contains(r#""JSON" -> Plug.Parsers.JSON"#));
        for (name, wrong, error) in [
            (
                "basicCredentials",
                "basicHeader",
                "expected basic credentials parser",
            ),
            (
                "basicHeader",
                "basicCredentials",
                "expected basic header encoder",
            ),
            (
                "basicAccess",
                "secureRequest",
                "expected basic access policy",
            ),
            (
                "basicChallenge",
                "redirectLocation",
                "expected basic challenge formatter",
            ),
            (
                r#""connection": "Temper.Plug.Conn", "challenge""#,
                r#""connection": "Temper.Missing", "challenge""#,
                "basic_auth requires put_resp_header/3",
            ),
            (
                "readDecodedCookie",
                "resolveStore",
                "expected cookie reader",
            ),
            ("serializeCookie", "resolveStore", "expected cookie writer"),
            (
                r#""cookie": "Temper.Plug.Session.COOKIE""#,
                r#""cookie": "Temper.Plug.Session.ETS""#,
                "plug_session requires cookie_store",
            ),
            ("secureRequest", "rewriteOn", "expected SSL policy"),
            ("sslExcluded", "rewriteOn", "expected SSL exclusion policy"),
            (
                "sslMissingOption",
                "hstsHeader",
                "expected SSL credential check",
            ),
            (
                "sslSessionDefaults",
                "sslCiphers",
                "expected SSL session defaults",
            ),
            (
                "sslCiphers",
                "sslSessionDefaults",
                "expected SSL cipher profile",
            ),
            ("hstsHeader", "redirectLocation", "expected SSL formatter"),
            ("redirectLocation", "hstsHeader", "expected SSL formatter"),
            (
                r#""rewrite": "Temper.Plug.RewriteOn""#,
                r#""rewrite": "Temper.Missing""#,
                "plug_ssl requires rewrite_on",
            ),
            ("staticPath", "routeHost", "expected a non-generic function"),
            (
                "staticDelimiter",
                "invalidFilePath",
                "expected invalidFilePath to search",
            ),
            (
                "invalidStaticSegment",
                "staticDelimiter",
                "expected static segment predicate",
            ),
            ("staticVariant", "staticCache", "expected static variant"),
            ("staticRange", "staticCache", "expected static range"),
            (
                "staticExact",
                "staticDelimiter",
                "expected static ETag matcher",
            ),
            ("staticCache", "staticRange", "expected static cache"),
            (
                r#""router_utils": "Temper.Plug.Router.Utils""#,
                r#""router_utils": "Temper.Missing""#,
                "plug_static requires router_utils",
            ),
            ("compilePipeline", "routeHost", "expected builder fold"),
            (
                r#""builder": "Temper.Plug.Builder""#,
                r#""builder": "Temper.Missing""#,
                "router requires plug_builder",
            ),
            ("routeMethods", "routeHost", "expected route methods"),
            ("nestedRoute", "routeHost", "expected nested route"),
            (
                r#""utils": "Temper.Plug.Router.Utils""#,
                r#""utils": "Temper.Missing""#,
                "router requires router_utils",
            ),
            ("routeSegment", "routeHost", "expected route segment"),
            ("routeHost", "routeSegment", "expected route host"),
            (
                r#""forward": "Temper.Plug""#,
                r#""forward": "Temper.Missing""#,
                "router_utils requires plug_forward",
            ),
            (
                r#""host": "routeHost", "split": "splitPath""#,
                r#""host": "routeHost", "split": "routeHost""#,
                "expected test path splitter",
            ),
            (
                r#""upload": "Temper.Plug.Upload""#,
                r#""upload": "Temper.Plug.Conn""#,
                "multipart_parser requires upload",
            ),
            (
                "Temper.Plug.Parsers.JSON",
                "Missing.Json",
                "json must name a json_parser",
            ),
            (
                r#""kind": "test_connection""#,
                r#""kind": "connection_struct", "module": "Temper.Plug.Conn", "unfetched": "Temper.Plug.Conn.Unfetched"}, {"kind": "test_connection""#,
                "test_connection must use the connection_struct",
            ),
            (
                r#""kind": "test_connection""#,
                r#""kind": "connection_struct", "module": "Temper.Plug.Conn", "unfetched": "Temper.Plug.Head"}, {"kind": "test_connection""#,
                "connection_struct requires an unfetched",
            ),
            (
                r#""kind": "test_connection""#,
                r#""kind": "connection_struct", "module": "Temper.Plug.Head", "unfetched": "Temper.Plug.Conn.Unfetched"}, {"kind": "test_connection""#,
                "connection_struct requires assign/3",
            ),
            (
                r#""kind": "test_connection""#,
                r#""kind": "test_connection", "unfetched": "Temper.Plug.BadRequestError""#,
                "requires an unfetched binding",
            ),
            (
                "testParams",
                "readSegment",
                "expected generic test parameter policy",
            ),
            ("splitPath", "testParams", "expected test path splitter"),
            (
                "Temper.Plug.Adapters.Test.Conn",
                "Temper.Other",
                "requires test_transport",
            ),
            (
                r#""client": "Temper.Plug.Test""#,
                r#""client": "Temper.Plug.Conn""#,
                "conflicting test client",
            ),
            (
                r#""split": "splitPath", "query_module": "Temper.Plug.Conn.Query""#,
                r#""split": "splitPath", "query_module": "Temper.Other""#,
                "requires query_decoder and query_encoder",
            ),
            (
                "deleteRequestCookie",
                "getHeader",
                "expected test cookie deletion",
            ),
            (
                "initTestSession",
                "testParams",
                "expected generic test session setup",
            ),
            (
                r#""helpers": {"connection":"Temper.Plug.Conn""#,
                r#""helpers": {"connection":"Temper.Other""#,
                "test helpers require fetch_cookies",
            ),
            ("acceptsJson", "parsesBody", "expected JSON predicate"),
            ("jsonParams", "readWhile", "expected JSON nesting policy"),
            (
                "Temper.Plug.Conn.Utils",
                "Missing.Utils",
                "requires media_type",
            ),
            ("mediaType", "parseForm", "expected a media parser"),
            (
                r#""function": "list""#,
                r#""function": "params""#,
                "expected (String): List<String>",
            ),
            (
                "readWhile",
                "runSteps",
                "requires matching multipart_reader",
            ),
            (
                r#""function": "readWhile""#,
                r#""function": "runSteps""#,
                "requires matching multipart_reader",
            ),
            (
                r#""body_module": "Temper.Plug.Multipart""#,
                r#""body_module": "Temper.Plug.Conn.Utils""#,
                "multipart_reader requires multipart_body",
            ),
            (
                r#""headers_module": "Temper.Plug.Multipart""#,
                r#""headers_module": "Temper.Plug.Conn.Utils""#,
                "multipart_reader requires multipart_headers",
            ),
            (
                "debuggerClause",
                "debuggerReference",
                "expected debugger clause formatter",
            ),
            (
                "debuggerActions",
                "debuggerReference",
                "expected debugger action mapping",
            ),
            (
                "debuggerReturnPath",
                "debuggerHtml",
                "expected debugger return path policy",
            ),
            (
                r#""parsers": "Temper.Plug.Parsers""#,
                r#""parsers": "Temper.Missing""#,
                "debugger requires plug_parsers",
            ),
            (
                "debuggerSnippet",
                "debuggerHtml",
                "expected debugger snippet window",
            ),
            (
                "debuggerReference",
                "debuggerMarkdown",
                "expected debugger reference parser with opaque result",
            ),
            (
                "debuggerCatch",
                "debuggerHtml",
                "expected debugger dispatch policy",
            ),
            (
                "debuggerHtml",
                "debuggerMarkdown",
                "expected debugger HTML selector",
            ),
            (
                "debuggerMarkdown",
                "debuggerCatch",
                "expected debugger Markdown renderer",
            ),
            (
                r#""escape": "Temper.Plug.HTML""#,
                r#""escape": "Temper.Missing""#,
                "debugger requires html_escape/1",
            ),
            (
                r#""protocol": "Temper.Plug.Exception""#,
                r#""protocol": "Temper.Missing""#,
                "debugger requires matching error_handler",
            ),
            (
                "csrfRequest",
                "csrfResponse",
                "expected CSRF request policy",
            ),
            ("csrfResponse", "csrfHost", "expected CSRF response policy"),
            ("csrfHost", "csrfRequest", "expected CSRF host policy"),
            (
                r#", "token": "csrfToken""#,
                "",
                "csrf_protection requires csrf_state with token",
            ),
            (
                r#""host": "csrfHost", "connection": "Temper.Plug.Conn""#,
                r#""host": "csrfHost", "connection": "Temper.Other""#,
                "csrf_protection requires conn_session and before_send",
            ),
            (
                "invalidCrossOriginRequestErrorDefaults",
                "badRequestErrorDefaults",
                "requires an exception binding with status 403",
            ),
            (
                "multipartContent",
                "multipartParameter",
                "expected multipart content policy",
            ),
            (
                "multipartParameter",
                "multipartForm",
                "expected multipart parameter policy",
            ),
            (
                "multipartForm",
                "multipartContent",
                "expected multipart form policy",
            ),
            (
                "multipartHeaders",
                "multipartBody",
                "expected multipart header policy",
            ),
            (
                "multipartBody",
                "readWhile",
                "expected multipart body policy",
            ),
            (
                "multipartField",
                "parseForm",
                "expected a multipart disposition",
            ),
            (
                "multipartParams",
                "multipartField",
                "expected multipart parameter fold",
            ),
            (
                "multipartBudget",
                "acceptsMultipart",
                "expected multipart budget predicate",
            ),
            (
                "acceptsMultipart",
                "parsesBody",
                "expected multipart predicate",
            ),
            (
                r#""upload": "Temper.Plug.Upload","#,
                r#""native_upload": true,"#,
                "native_upload requires an upload binding",
            ),
            (
                "Temper.Plug.Parsers.MULTIPART",
                "Missing.Multipart",
                "multipart must name a multipart_parser",
            ),
            (
                r#""kind": "plug_parsers""#,
                r#""kind": "plug_parsers", "too_large": "Temper.Plug.TimeoutError""#,
                "requires an exception binding with status 413",
            ),
            (
                r#""kind": "plug_parsers""#,
                r#""kind": "plug_parsers", "unsupported_media": "Temper.Plug.Parsers.ParseError""#,
                "requires media_type renderer with status 415",
            ),
            (
                r#""kind": "multipart_parser""#,
                r#""kind": "multipart_parser", "parse_error": "Temper.Plug.BadRequestError""#,
                "requires exception renderer with status 400",
            ),
            ("parserParams", "overlayMap", "expected four maps"),
            ("runSteps", "runPipeline", "expected generic SSL steps"),
            (
                r#""form_parser": "Temper.Plug.Parsers.URLENCODED", "steps": "runSteps""#,
                r#""form_parser": "Temper.Plug.Parsers.URLENCODED", "steps": "runPipeline""#,
                "expected generic parser steps",
            ),
            ("parsesBody", "parserParams", "expected methods"),
            ("acceptsMedia", "parsesBody", "expected accepts"),
            (
                "resolveParser",
                "parserParams",
                "expected a parser resolver",
            ),
            (
                "Temper.Plug.Parsers.URLENCODED",
                "Missing.Form",
                "requires a form_parser",
            ),
            (
                r#""function": "parserParams", "connection": "Temper.Plug.Conn""#,
                r#""function": "parserParams", "connection": "Missing.Conn""#,
                "requires fetch_query",
            ),
        ] {
            fs::write(&path, manifest.replacen(name, wrong, 1)).unwrap();
            let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
            assert_ne!(code, 0, "{wrong}");
            assert!(format!("{out}{err}").contains(error), "{wrong}: {out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_pair_updates_require_a_private_first_match_flag() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/headers.temper");
    with_library("elixir-delete", &[], |dir| {
        for variant in [
            source.replace("removed = true", "removed = false"),
            source.replace("entry.key == key", "entry.value == key"),
            source.replace("var removed = false", "var removed = true"),
            source.replace("replaced = true", "replaced = false"),
            source.replace("if (replaced)", "if (!replaced)"),
            source.replacen("new Pair(key, value)", "new Pair(value, key)", 1),
            source.replace(
                "result.add(new Pair(key, value))",
                "result.add(new Pair(key, key))",
            ),
            source.replace("changed.toListBuilder()", "headers.toListBuilder()"),
            source.replace(
                "result.add(new Pair(key, value))",
                "result.add(new Pair(key, value), 0)",
            ),
        ] {
            fs::write(Path::new(dir).join("headers.temper"), variant).unwrap();
            let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
            assert_ne!(code, 0);
            assert!(
                format!("{out}{err}").contains("callback requiring mutable state"),
                "{out}{err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_pair_lookup_fuses_only_exact_projections() {
    let source = r#"
export let choose(items: List<Pair<String, String>>, value: String): List<String> {
  items.filter { (item: Pair<String, String>): Boolean => item.key == value }.map { (item: Pair<String, String>): String => item.value }
}
export let reverse(items: List<Pair<String, String>>, key: String): List<String> {
  items.filter { (item: Pair<String, String>): Boolean => item.value == key }.map { (item: Pair<String, String>): String => item.key }
}
test("pin the captured value and preserve reversed projections") {
  let items = [new Pair("a", "b"), new Pair("b", "c"), new Pair("a", "d")];
  let chosen = choose(items, "a");
  assert(chosen.length == 2);
  assert(chosen[1] == "d");
  assert(reverse(items, "c")[0] == "b");
}
"#;
    with_library("elixir-pairs", &[("pairs.temper", source)], |dir| {
        let (code, _, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert_eq!(text.matches("for {^").count(), 1, "{text}");
        assert!(text.contains("Enum.map(Enum.filter("), "{text}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_membership_preserves_short_circuit_and_subject() {
    let source = r#"
export let verb(m: String): Boolean { m == "GET" || m == "HEAD" }
export let anyText(a: String): Boolean {
  a.indexOf("東京") is StringIndex || a.indexOf("abc") is StringIndex
}
export let mixedText(a: String, b: String): Boolean {
  a.indexOf("x") is StringIndex || b.indexOf("y") is StringIndex
}
export let mixed(a: Int, b: Int): Boolean { a == 1 || b == 2 }
export class Counter(public var count: Int) {
  public next(): Int { count += 1; count }
}
export let twice(c: Counter): Boolean { c.next() == 0 || c.next() == 2 }
test("only equivalent subject reads are merged") {
  assert(verb("GET"));
  assert(!verb("POST"));
  assert(!mixed(2, 3));
  assert(anyText("1東京"));
  assert(anyText("abc"));
  assert(!anyText("ab"));
  assert(!mixedText("y", "x"));
  assert(mixedText("a", "y"));
  let c = new Counter(0);
  assert(twice(c));
  assert(c.count == 2);
}
"#;
    with_library("elixir-membership", &[("verbs.temper", source)], |dir| {
        let (code, _, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(text.contains(r#"m in ["GET", "HEAD"]"#), "{text}");
        assert!(
            text.contains(r#":binary.match(a, ["東京", "abc"])"#),
            "{text}"
        );
        assert!(text.contains(r#":binary.match(b, "y")"#), "{text}");
        assert!(!text.contains("a in ["), "{text}");
        assert_eq!(text.matches("Counter.next(").count(), 2, "{text}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_list_callbacks_keep_local_returns_and_captures() {
    let source = r#"
export let parts(s: String, delimiter: String, suffix: String): List<String> {
  s.split(delimiter).map { (value: String): String =>
    if (value.isEmpty) { return suffix; }
    "${value}${suffix}"
  }
}
test("dynamic separators and callback scope") {
  let items = parts("a||b|", "|", "!");
  assert(items.length == 4);
  assert(items[0] == "a!");
  assert(items[1] == "!");
  assert(items[2] == "b!");
  assert(items[3] == "!");
  assert(parts("🍵é", "", ".").length == 3);
}
"#;
    with_library(
        "elixir-list-callbacks",
        &[("parts.temper", source)],
        |dir| {
            let (code, _, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
            assert_eq!(code, 0, "{err}");
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
            }
        },
    );
    let writes = r#"
export class Count(public var n: Int) {}
export let change(c: Count, items: List<Int>): List<Int> {
  items.map { (state: Int): Int =>
    c.n = c.n + state;
    if (state == 2) { return 42; }
    c.n
  }
}
test("map threads mutations through local returns") {
  let c = new Count(5);
  let alias = c;
  let results = change(c, [1, 2, 3]);
  assert(results[0] == 6);
  assert(results[1] == 42);
  assert(results[2] == 11);
  assert(alias.n == 11);
  let empty: List<Int> = [];
  assert(change(c, empty).length == 0);
  assert(c.n == 11);
  let xs = [1, 2].toListBuilder();
  let ys = xs.map { (i: Int): Int =>
    if (i == 1) { xs[1] = 4; }
    i
  };
  assert(ys[1] == 2);
  assert(xs[1] == 4);
}
"#;
    with_library("elixir-list-writes", &[("writes.temper", writes)], |dir| {
        let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(text.contains("Enum.map_reduce(items,"), "{text}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
        fs::write(
            Path::new(dir).join("writes.temper"),
            r#"
export let change(): List<Int> {
  var count = 0;
  [1, 2].map { (i: Int): Int => count += i; count }
}
"#,
        )
        .unwrap();
        let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_ne!(code, 0);
        assert!(
            format!("{out}{err}").contains("callback requiring mutable state"),
            "{out}{err}"
        );
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_reduce_from_preserves_argument_order_and_callback_scope() {
    let source = r#"
export let digits(items: List<Int>, seed: Int, base: Int): Int {
  items.reduceFrom(seed) { (total: Int, digit: Int): Int =>
    if (digit < 0) { return total; }
    total * base + digit
  }
}
let subtract(a: Int, b: Int): Int { a - b }
export let reversed(items: List<Int>): Int {
  items.reduceFrom(10) { (acc: Int, i: Int): Int => subtract(i, acc) }
}
export let repeated(items: List<Int>): Int {
  items.reduceFrom(10) { (acc: Int, i: Int): Int => subtract(acc, acc) }
}
export let fold(items: List<Int>, step: fn (Int, Int): Int): Int {
  items.reduceFrom(10, step)
}
test("fold from the seed in list order") {
  assert(fold([2, 3], subtract) == 5);
  assert([2, 3].reduceFrom(10, subtract) == 5);
  assert([10, 2, 3].reduce(subtract) == 5);
  assert(reversed([2, 3]) == 11);
  assert(repeated([2, 3]) == 0);
  assert(digits([1, -1, 2], 3, 10) == 312);
  let empty: List<Int> = [];
  assert(digits(empty, 4, 10) == 4);
}
"#;
    with_library("elixir-reduce", &[("digits.temper", source)], |dir| {
        let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(
            text.contains("Enum.reduce(items, 10, &subtract/2)")
                && text.contains("Enum.reduce(items, 10, fn _, acc ->")
                && text.contains("subtract(acc, acc)")
                && text.contains("Enum.reduce(items, seed, fn digit, total ->"),
            "{text}"
        );
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
        let writes = r#"
export let sum(items: List<Int>): Int {
  var count = 0;
  items.reduceFrom(0) { (total: Int, digit: Int): Int =>
    count += 1;
    total + digit + count
  }
}
"#;
        fs::write(Path::new(dir).join("digits.temper"), writes).unwrap();
        let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_ne!(code, 0);
        assert!(
            format!("{out}{err}").contains("callback requiring mutable state"),
            "{out}{err}"
        );
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_stored_handlers_receive_the_current_heap_only_in_closed_lists() {
    // The shared case ignores the final log. Observe both rounds explicitly.
    let (_, handlers) =
        include_str!("../../temper-funtests/cases/functions/locals/locals.temper.md")
            .split_once("### Capture scope in a loop")
            .unwrap();
    let source = format!(
        r#"{handlers}

    console.log(items.join(",") {{ i => i.toString() }});
    hub.actionPerformed(10);
    console.log(items.join(",") {{ i => i.toString() }});
"#
    );
    with_library("elixir-stored-handler", &[], |dir| {
        let build = |src: &str| {
            fs::write(Path::new(dir).join("handlers.temper.md"), src).unwrap();
            tempest(&["build", "-w", dir, "-b", "elixir"])
        };
        let verify = |src: &str, expected: &str| {
            let (code, out, err) = build(src);
            assert_eq!(code, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                for backend in ["interp", "elixir"] {
                    let (code, out, err) =
                        tempest(&["run", "--library", "a", "-w", dir, "-b", backend]);
                    assert_eq!(code, 0, "{out}{err}");
                    assert_eq!(out.trim_end(), expected, "{backend}: {err}");
                }
            }
            text
        };
        let text = verify(&source, "1,2,3\n1,2,3,10,11,12");
        assert!(text.contains("handler = fn item, state ->"), "{text}");
        assert!(
            text.contains("{_, state} = handler.(item, state)"),
            "{text}"
        );

        let mixed = source.replace(
            "hub.actionPerformed(1);",
            r#"hub.onAction { item => console.log(item.toString()); }
    items.add(9);
    hub.actionPerformed(1);"#,
        );
        verify(&mixed, "1\n9,1,2,3\n10\n9,1,2,3,10,11,12");
        let pure = handlers.replace(
            "items.add(item + i);",
            "console.log((item + i).toString());",
        );
        let text = verify(&pure, "1\n2\n3");
        assert!(
            text.contains("fn item ->") && !text.contains("fn item, state ->"),
            "{text}"
        );

        // Without the shadowing let, all three handlers read the same
        // captured loop cell after the loop has advanced it to three.
        verify(&source.replace("let i = i;", ""), "4,4,4\n4,4,4,13,13,13");

        for open in [
            source.replace("class Hub", "export class Hub"),
            source.replace("public onAction", "public first(): Handler<T> { handlers[0] }\n      public onAction"),
            source.replace("hub.actionPerformed(1);", "let attach(h: Hub<Int>, extra: Handler<Int>): Void { h.onAction(extra); }\n    attach(hub) { item => console.log(item.toString()); }\n    hub.actionPerformed(1);"),
        ] {
            let (code,out,err) = build(&open);
            assert_ne!(code, 0, "{open}");
            assert!(format!("{out}{err}").contains("function literal requiring mutable state"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_mutual_recursion_forwards_only_required_captures() {
    let source = r#"
export let alternate(n: Int, seed: Int, delta: Int): Int {
  let left(i: Int): Int {
    if (i <= 0) { seed } else { right(i - 1, 2) }
  }
  let right(i: Int, weight: Int): Int {
    weight * delta + left(i)
  }
  left(n) + right(0, 3)
}
test("each side forwards the other side's captures") {
  assert(alternate(0, 3, 5) == 21);
  assert(alternate(2, 3, 5) == 41);
}
export let forward(base: Int, delta: Int): Int {
  let first(x: Int): Int { second(x + base) }
  let second(x: Int): Int { x + delta }
  first(1)
}
test("forward reference needs only downstream captures") {
  assert(forward(5, 7) == 13);
}
"#;
    with_library(
        "elixir-mutual-recursion",
        &[("pair.temper", source)],
        |dir| {
            let build = || tempest(&["build", "-w", dir, "-b", "elixir"]);
            let (code, out, err) = build();
            assert_eq!(code, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            for expected in [
                "defp alternate_left(i, seed, delta)",
                "defp alternate_right(i, weight, seed, delta)",
                "defp forward_first(x, base, delta)",
                "defp forward_second(x, delta)",
            ] {
                assert!(text.contains(expected), "{text}");
            }
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 4 of 4\n"), "{out}{err}");
            }
            fs::write(
                Path::new(dir).join("pair.temper"),
                r#"
export let escape(): fn (Int): Int {
  let left(i: Int): Int { if (i <= 0) { 1 } else { right(i - 1) } }
  let right(i: Int): Int { left(i) }
  right
}
"#,
            )
            .unwrap();
            let (code, out, err) = build();
            assert_ne!(code, 0);
            assert!(
                format!("{out}{err}").contains("reassigned or recursive binding"),
                "{out}{err}"
            );
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_recursive_defaults_run_only_on_omitted_arguments() {
    let source = r#"
let trace(value: String): String {
  console.log("default:${value}");
  value
}
export let route(path: String): String {
  let retry(n: Int, header: String = trace(path)): String {
    if (n == 0) { header } else { retry(n - 1) }
  }
  retry(2, "explicit")
}
console.log(route("/orders"));
export let alternate(path: String): String {
  let left(n: Int, value: String = trace(path)): String {
    if (n == 0) { value } else { right(n - 1) }
  }
  let right(n: Int, value: String = trace("right")): String {
    if (n == 0) { value } else { left(n - 1) }
  }
  right(3, "skip")
}
console.log(alternate("left"));
"#;
    with_library(
        "elixir-recursive-defaults",
        &[("main.temper", source)],
        |dir| {
            let run = |backend| {
                let (code, out, err) =
                    tempest(&["run", "-w", dir, "--library", "a", "-b", backend]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(!err.contains("warning:"), "{err}");
                out
            };
            let expected = run("interp");
            assert_eq!(
                expected,
                "default:/orders\ndefault:/orders\n/orders\ndefault:left\ndefault:right\ndefault:left\nleft\n"
            );
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                assert_eq!(run("elixir"), expected);
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_direct_recursion_requires_stable_captures_and_no_escape() {
    let source = r#"
export let count_step(x: Int): Int { x + 1 }
export let count(seed: Int, delta: Int, n: Int): Int {
  let start = seed + 1;
  let step(i: Int, acc: Int): Int {
    if (i <= 0) { return start + acc; }
    step(i - 1, acc + delta)
  }
  step(n, 0) + step(0, 1)
}
test("capture stable inputs") {
  assert(count(1, 3, 4) == 17);
  assert(count(1, 3, 0) == 5);
  assert(count_step(2) == 3);
}
"#;
    with_library(
        "elixir-local-recursion",
        &[("local.temper", source)],
        |dir| {
            let build = || tempest(&["build", "-w", dir, "-b", "elixir"]);
            let (code, out, err) = build();
            assert_eq!(code, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert!(
                text.contains("def count_step(x)")
                    && text.contains("defp count_step2(i, acc, delta, start)"),
                "{text}"
            );
            assert!(!text.contains("state"), "{text}");
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
            }
            for src in [
                r#"export let escape(): fn (Int): Int {
              let step(n: Int): Int { if (n <= 0) { 0 } else { step(n - 1) } }
              step
            }"#,
                r#"export let changing(): Int {
              var seed = 0;
              let step(n: Int): Int { if (n <= 0) { seed } else { step(n - 1) } }
              seed = 5;
              step(2)
            }"#,
            ] {
                fs::write(Path::new(dir).join("local.temper"), src).unwrap();
                let (code, out, err) = build();
                assert_ne!(code, 0, "{src}");
                assert!(
                    format!("{out}{err}").contains("reassigned or recursive binding"),
                    "{out}{err}"
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_void_wrapper_preserves_callback_local_returns() {
    let source = r#"
let once(block: fn (): Void): Void { block() }
export let guarded(stop: Boolean): Int {
  once { (): Void =>
    if (stop) { return; }
  }
  42
}
test("callback return does not exit the caller") {
  assert(guarded(true) == 42);
  assert(guarded(false) == 42);
}
"#;
    with_library("elixir-void-wrapper", &[("guard.temper", source)], |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(text.contains("once(fn"), "{text}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_nested_maps_require_an_exactly_once_wrapper() {
    // Use the shared examples through the mutually recursive local declarations.
    let (prefix, _) = include_str!("../../temper-funtests/cases/functions/locals/locals.temper.md")
        .split_once("### Capture scope in a loop")
        .unwrap();
    with_library(
        "elixir-nested-map",
        &[("locals.temper.md", prefix)],
        |dir| {
            let build = || tempest(&["build", "-w", dir, "-b", "elixir"]);
            let (code, out, err) = build();
            assert_eq!(code, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert_eq!(
                text.matches("{out, sum} = Enum.map_reduce(").count(),
                2,
                "{text}"
            );
            assert!(!text.contains("nest_block("), "{text}");
            assert!(!text.contains("nest_block_void("), "{text}");
            for expected in [
                "defp mutual_recursion_walker(state, i, out, x)",
                "defp mutual_recursion_putter(state, i, out, x)",
                "mutual_recursion_walker(state, temper_wrap((i + 1), 32), out, x)",
            ] {
                assert!(text.contains(expected), "{text}");
            }
            assert!(
                text.contains("defp self_recursion_nested_mapper(state, i, out, x)"),
                "{text}"
            );
            assert!(
                text.contains("defp self_recursion_mapper(state, i, out, x)"),
                "{text}"
            );
            assert!(
                text.contains("self_recursion_mapper(state, temper_wrap((i + 1), 32), out, x)"),
                "{text}"
            );
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let run = |backend| {
                    let (code, out, err) =
                        tempest(&["run", "--library", "a", "-w", dir, "-b", backend]);
                    assert_eq!(code, 0, "{out}{err}");
                    out
                };
                let reference = run("interp");
                assert!(
                    reference.contains("mutableCaptureNested = [1, 3, 6]; sum=6"),
                    "{reference}"
                );
                assert!(
                    reference.contains("selfRecursion = [2, 4, 6]"),
                    "{reference}"
                );
                assert!(
                    reference.contains("selfRecursionNested = [2, 4, 6]"),
                    "{reference}"
                );
                assert!(
                    reference.contains("mutualRecursion = [2, 4, 6]"),
                    "{reference}"
                );
                assert_eq!(reference, run("elixir"));
            }
            for body in ["[]", "f(); f()", "if (enabled()) { f() } else { [] }"] {
                let src = format!(
                    r#"
    export let enabled(): Boolean {{ true }}
    let applyMap(f: fn (): List<Int>): List<Int> {{ {body} }}
    export let nested(xs: List<Int>): Int {{
      var sum = 0;
      let out = applyMap {{ (): List<Int> =>
        xs.map {{ (n: Int): Int => sum += n; sum }}
      }};
      sum + out.length
    }}
"#
                );
                fs::write(Path::new(dir).join("locals.temper.md"), src).unwrap();
                let (code, out, err) = build();
                assert_ne!(code, 0, "{body}");
                assert!(
                    format!("{out}{err}")
                        .contains("function literal capturing a reassigned or recursive binding"),
                    "{body}: {out}{err}"
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_nested_maps_retain_other_wrapper_calls() {
    let source = r#"
let runNow<T>(f: fn (): T): T { f() }
export let totals(xs: List<Int>, k: Int): Int {
  var sum = k;
  let first = runNow { (): List<Int> =>
    xs.map { (x: Int): Int => sum += x; sum }
  };
  let second = runNow { (): List<Int> =>
    xs.map { (x: Int): Int => sum += x; sum }
  };
  let base = runNow { (): Int => k + 1 };
  first.length + second.length + sum + base
}
test("retained wrapper") {
  assert(totals([1, 3], 2) == 17);
  assert(totals([], 2) == 5);
}
"#;
    with_library("elixir-mixed-map", &[("mixed.temper", source)], |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert_eq!(
            text.matches("Enum.map_reduce(xs, sum,").count(),
            2,
            "{text}"
        );
        assert!(text.contains("defp run_now(f)"), "{text}");
        assert!(text.contains("base = run_now(fn"), "{text}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (status, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(status, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_map_captured_accumulator() {
    let source = r#"
export let sums(xs: List<Int>, initial: Int): Int {
  var sum = initial;
  let before = sum;
  let out = xs.map { (n: Int): Int => sum += n; sum * 2 };
  if (out.length == 0) { return sum; }
  before * 10000 + out[0] * 1000 + out[1] * 100 + out[2] * 10 + sum
}
export let repeated(xs: Listed<Int>, count: Int): Int {
  var sum = 0;
  var i = 0;
  var score = 0;
  while (i < count) {
    if (i != 1) {
      let out = xs.map { (n: Int): Int => sum += n; sum };
      score += out[0];
    }
    i += 1;
  }
  score * 100 + sum
}
export let last(xs: List<Int>): Int {
  var state = 5;
  let out = xs.map { (n: Int): Int => state = n; n };
  state + out.length
}
test("carry one local") {
  assert(sums([1, 2, 3], 2) == 27168);
  assert(sums([], 7) == 7);
  assert(repeated([1, 2, 3], 3) == 812);
  assert(repeated([1, 2, 3], 0) == 0);
  assert(last([1, 2, 3]) == 6);
  assert(last([]) == 5);
}
export let prefixes(xs: Listed<Int>): List<Int> {
  var sum = 0;
  let out = xs.map { (n: Int): Int => sum += n; sum };
  out
}
test("running totals wrap") {
  let wrapped = prefixes([2147483647, 1]);
  assert(wrapped[1] == -2147483647 - 1);
  let builder = new ListBuilder<Int>();
  builder.add(4);
  builder.add(7);
  let totals = prefixes(builder);
  assert(totals[1] == 11);
  assert(builder[1] == 7);
}
"#;
    with_library("elixir-map-capture", &[("map.temper", source)], |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        for expected in [
            "{out, sum} = Enum.map_reduce(xs, sum, fn n, sum ->",
            "{out, sum} = Enum.map_reduce(temper_items(state, xs), sum, fn n, sum ->",
            "{out, state} = Enum.map_reduce(xs, state, fn n, _ ->",
            "{out, _} = Enum.map_reduce(temper_items(state, xs), sum, fn n, sum ->",
        ] {
            assert!(text.contains(expected), "{text}");
        }
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (status, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(status, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 4 of 4\n"), "{out}{err}");
        }

        // A second captured write cannot be represented by the single seed.
        fs::write(
            Path::new(dir).join("map.temper"),
            r#"
export let multiple(xs: List<Int>): Int {
  var sum = 0;
  var count = 0;
  let out = xs.map { (n: Int): Int => sum += n; count += 1; sum };
  sum + count + out.length
}
"#,
        )
        .unwrap();
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_ne!(code, 0);
        assert!(
            format!("{out}{err}").contains("collection callback requiring mutable state"),
            "{out}{err}"
        );
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_trailing_callbacks_skip_defaults_on_members_constructors_and_values() {
    let source = include_str!("../../temper-be-elixir/tests/trailing_callbacks.temper");
    with_library(
        "elixir-trailing-callbacks",
        &[("main.temper", source)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let tests =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/test/main_test.exs"))
                    .unwrap();
            for call in [
                r#"Route.scale(["one", "two"], nil,"#,
                "selected.(4, nil, nil,",
                "Route.new(nil,",
                "Route.deliver(route, 4, nil, nil,",
            ] {
                assert!(tests.contains(call), "{tests}");
            }
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_specializes_supplied_optional_callbacks_without_evaluating_the_default() {
    let source = r#"
let identity(n: Int): Int { n }
export let deliver(n: Int, before: fn (Int): Int = identity): Int { before(n) }
export let retry(n: Int, last: fn (Int): Int = identity, extra: Int = 2): Int {
  deliver(n, last) + extra
}
export let prepare(n: Int, a: Int = 1, b: Int = 2, hook: fn (Int): Int = identity, c: Int = 3): Int {
  hook(n + a + b) + c
}
export let evaluate<T>(items: List<T>, n: Int = 3, hook: fn (Int): Int = identity): Int {
  hook(items.length + n)
}
export let observe(): Int {
  var count = 0;
  let log(n: Int): Int { count += 1; n + count }
  let first = retry(200, log);
  let second = retry(200, log, 10);
  first + second + count
}
test("default, forwarded and inline callbacks") {
  assert(deliver(204) == 204);
  assert(retry(200) == 202);
  assert(observe() == 417);
  let calls = [0].toListBuilder();
  let result = retry(201, fn (n: Int): Int { calls.add(n); n + 1 });
  assert(result == 204 && calls.length == 2 && calls[1] == 201);
  let prepared = prepare(10, fn (n: Int): Int { calls.add(n); n * 2 });
  assert(prepared == 29 && calls.length == 3 && calls[2] == 13);
  let explicit = evaluate<String>(["a", "b"], fn (n: Int): Int { calls.add(n); n * 3 });
  assert(explicit == 15 && calls.length == 4 && calls[3] == 5);
  assert(prepare(10) == 16);
}
"#;
    with_library(
        "elixir-default-callback",
        &[("main.temper", source)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let project = Path::new(dir).join("temper.out/elixir/a");
            let generated = fs::read_to_string(project.join("lib/main.ex")).unwrap();
            let tests = fs::read_to_string(project.join("test/main_test.exs")).unwrap();
            for text in [&generated, &tests] {
                assert!(text.contains("defp temper_callback_1_retry("), "{text}");
                assert!(
                    text.contains(
                        "defp temper_callback_1_deliver(state, n, before) do\n    before.(n, state)"
                    ),
                    "{text}"
                );
            }
            assert!(
                tests.contains("temper_callback_3_prepare(state, 10, nil, nil,"),
                "{tests}"
            );
            assert!(!tests.contains("identity/1"), "{tests}");
            if let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
                let result = Command::new(elixir).current_dir(project).args([
                "-r", "lib/main.ex", "-e",
                "202 = Temper.A.retry(200); 203 = Temper.A.retry(200, &(&1 + 1)); 211 = Temper.A.retry(200, &(&1 + 1), 10)",
            ]).output().unwrap();
                assert!(
                    result.status.success() && result.stderr.is_empty(),
                    "{result:?}"
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_specializes_callback_sets_across_reordered_recursive_calls() {
    let source = r#"
export let run(n: Int, first: fn (Int): Int, last: fn (Int): Int): Int {
  step(last, n, first)
}
let step(last: fn (Int): Int, n: Int, first: fn (Int): Int): Int {
  if (n == 0) { 0 } else {
    let a = first(n);
    let b = last(a);
    b + step(last, n - 1, first)
  }
}
export let observe(): Int {
  var count = 0;
  let first(n: Int): Int { count += n; count }
  let last(n: Int): Int { count += 10; n + count }
  let plain(n: Int): Int { n }
  let a = run(2, first, last);
  let b = run(1, first, plain);
  a + b + count
}
test("shared captures and mixed callback conventions") {
  assert(observe() == 98);
  let log = [0].toListBuilder();
  let add(n: Int): Int { log.add(n); n }
  let record(n: Int): Int { log.add(n + 10); n }
  assert(run(2, add, record) == 3);
  assert(log.length == 5 && log[1] == 2 && log[2] == 12 && log[3] == 1 && log[4] == 11);
}
"#;
    with_library("elixir-callback-sets", &[("main.temper", source)], |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        let project = Path::new(dir).join("temper.out/elixir/a");
        let generated = fs::read_to_string(project.join("lib/main.ex")).unwrap();
        for fragment in [
            "def run(n, first, last)",
            "defp temper_callback_1_2_run(",
            "defp temper_callback_0_2_step(",
            "defp temper_callback_1_run(",
            "defp temper_callback_2_step(",
        ] {
            assert!(generated.contains(fragment), "{fragment}: {generated}");
        }
        if let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
            let result = Command::new(elixir)
                .current_dir(dir)
                .args([
                    "-r",
                    "temper.out/elixir/a/lib/main.ex",
                    "-e",
                    "10 = Temper.A.run(2, &(&1 + 1), &(&1 * 2))",
                ])
                .output()
                .unwrap();
            assert!(result.status.success(), "{result:?}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_specializes_closed_producers_without_changing_exported_callbacks() {
    let source = r#"
export let run(n: Int, pull: fn (Int): Int): Int { step(n, pull, 0) }
let step(n: Int, pull: fn (Int): Int, total: Int): Int {
  if (n <= 0) { total } else {
    let next = pull(n);
    step(n - 1, pull, total + next)
  }
}
export let record(): Int {
  let log = [0].toListBuilder();
  let read(n: Int): Int { log.add(n); log.length }
  let first = run(2, read);
  let second = run(1, read);
  first + second + log.length
}
test("a public callback keeps its plain arity beside a stateful producer") {
  assert(record() == 13);
  let pure(n: Int): Int { n }
  assert(run(3, pure) == 6);
  let entries = [0].toListBuilder();
  let capture(n: Int): Int { entries.add(n); n }
  assert(run(3, capture) == 6);
  assert(entries.length == 4 && entries[3] == 1);
}
"#;
    with_library("elixir-producer", &[], |dir| {
        let root = Path::new(dir);
        let build = |input: &str| {
            fs::write(root.join("producer.temper"), input).unwrap();
            tempest(&["build", "-b", "elixir", "-w", dir])
        };
        let (code, out, err) = build(source);
        assert_eq!(code, 0, "{out}{err}");
        let project = root.join("temper.out/elixir/a");
        let text = fs::read_to_string(project.join("lib/main.ex")).unwrap();
        assert!(
            text.contains("def run(n, pull)") && text.contains("pull.(n)"),
            "{text}"
        );
        for file in ["lib/main.ex", "test/main_test.exs"] {
            let generated = fs::read_to_string(project.join(file)).unwrap();
            assert_eq!(
                generated.matches("defp temper_callback_1_run(").count(),
                1,
                "{generated}"
            );
            assert!(generated.contains("pull.(n, state)"), "{generated}");
        }
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
        // Copy propagation removes a stable alias before the use proof.
        let alias = source.replace(
            "let next = pull(n);",
            "let alias = pull; let next = alias(n);",
        );
        let (code, out, err) = build(&alias);
        assert_eq!(code, 0, "{out}{err}");
        for invalid in [
            source.replace("let second = run(1, read);", "let second = read(1);"),
            r#"
export let keep(f: fn (Int): Int): fn (Int): Int { f }
export let escape(): fn (Int): Int {
  let log = [0].toListBuilder();
  let read(n: Int): Int { log.add(n); n }
  keep(read)
}
"#
            .to_owned(),
            r#"
export let both(f: fn (Int): Int, g: fn (Int): Int): fn (Int): Int { f(1); g }
export let record(): fn (Int): Int {
  let log = [0].toListBuilder();
  let first(n: Int): Int { log.add(n); n }
  let second(n: Int): Int { log.add(n); n }
  both(first, second)
}
"#
            .to_owned(),
        ] {
            let (code, out, err) = build(&invalid);
            assert_ne!(code, 0, "{invalid}");
            assert!(
                format!("{out}{err}").contains("function literal requiring mutable state"),
                "{invalid}\n{out}{err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_inline_producers_share_private_helpers_and_reject_escapes() {
    let source = r#"
export let twice(f: fn (Int): Int): Int {
  let a = f(1);
  let b = f(2);
  a + b
}
export let trace(): Int {
  let parts = [0].toListBuilder();
  let first = twice(fn (n: Int): Int { parts.add(n); parts.length });
  let next = twice(fn (n: Int): Int { parts.add(n); parts.length });
  first + next
}
test("two inline producers share a builder and keep pure calls native") {
  assert(trace() == 14);
  assert(twice(fn (n: Int): Int { n }) == 3);
  let log = [0].toListBuilder();
  assert(both(fn (n: Int): Int { log.add(n); log.length },
              fn (n: Int): Int { log.add(n); log.length }) == 5);
  assert(log.length == 3 && log[1] == 1 && log[2] == 2);
}
export let both(f: fn (Int): Int, g: fn (Int): Int): Int { f(1) + g(2) }
"#;
    with_library("elixir-inline-producer", &[], |dir| {
        let root = Path::new(dir);
        let build = |input: &str| {
            fs::write(root.join("producer.temper"), input).unwrap();
            tempest(&["build", "-b", "elixir", "-w", dir])
        };
        let (code, out, err) = build(source);
        assert_eq!(code, 0, "{out}{err}");
        let generated = fs::read_to_string(root.join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(
            generated.contains("def twice(f)") && generated.contains("f.(1)"),
            "{generated}"
        );
        assert_eq!(
            generated.matches("defp temper_callback_0_twice(").count(),
            1,
            "{generated}"
        );
        assert!(generated.contains("f.(2, state)"), "{generated}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
        for invalid in [
            r#"
export let keep(f: fn (Int): Int): fn (Int): Int { f }
export let escape(): fn (Int): Int {
  let parts = [0].toListBuilder();
  keep(fn (n: Int): Int { parts.add(n); n })
}
"#,
            r#"
export let both(f: fn (Int): Int, g: fn (Int): Int): Int { f(1) }
export let record(): Int {
  let parts = [0].toListBuilder();
  let shared(n: Int): Int { parts.add(n); n }
  let plain(n: Int): Int { n }
  let a = both(shared, plain);
  a + both(shared, fn (n: Int): Int { parts.add(n); n })
}
"#,
        ] {
            let (code, out, err) = build(invalid);
            assert_ne!(code, 0, "{invalid}");
            assert!(
                format!("{out}{err}").contains("function literal requiring mutable state"),
                "{invalid}\n{out}{err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_callbacks_preserve_effects_and_reject_stateful_captures() {
    let source = r#"
export let invoke(f: fn (Int): Int, x: Int): Int { f(x) }
export let repeat(f: fn (Int): Int): Int {
  let a = invoke(f, 5);
  let b = invoke(f, 5);
  a + b
}
"#;
    with_library("elixir-callbacks", &[("callback.temper", source)], |dir| {
        let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert_eq!(text.matches("invoke(f, 5)").count(), 2, "{text}");
        assert!(text.contains("f.(x)"), "{text}");
        fs::write(
            Path::new(dir).join("callback.temper"),
            r#"
export class Box(public var n: Int) {}
let read(box: Box): Int { box.n }
export let capture(): fn (Box): Int { read }
"#,
        )
        .unwrap();
        let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_ne!(code, 0);
        assert!(
            format!("{out}{err}").contains("capture requiring state"),
            "{out}{err}"
        );
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_byte_escape_requires_pure_ascii_substitutions() {
    let binding = r#"{"kind":"byte_escape","module":"Temper.Example.Text","function":"entity","name":"quote_text"}"#;
    let source = r#"export let entity(c: Int): String? {
  if (c == 0) { "zero" } else if (c == 127) { "end" } else { null }
}"#;
    with_library("elixir-byte-escape", &[], |dir| {
        let build = |src: &str, config: &str| {
            fs::write(Path::new(dir).join("entity.temper"), src).unwrap();
            fs::write(
                Path::new(dir).join("elixir.bindings.json"),
                format!("[{config}]"),
            )
            .unwrap();
            tempest(&["build", "-b", "elixir", "-w", dir])
        };
        let (code, out, err) = build(source, binding);
        assert_eq!(code, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/bindings.ex")).unwrap();
        assert!(text.contains(r#"[{0, "zero"}, {127, "end"}]"#), "{text}");
        assert!(text.contains("def quote_text_to_iodata("), "{text}");
        for invalid in [
            source.replace("127", "128"),
            source.replace("127", "0"),
            source.replace("null", r#""fallback""#),
            source.replace("if (c == 0)", r#"console.log("called"); if (c == 0)"#),
        ] {
            let (code, out, err) = build(&invalid, binding);
            assert_ne!(code, 0);
            assert!(
                format!("{out}{err}").contains("ASCII comparisons"),
                "{out}{err}"
            );
        }
        let (code, out, err) = build(source, &binding.replace("quote_text", "end"));
        assert_ne!(code, 0);
        assert!(
            format!("{out}{err}").contains("invalid Elixir function name"),
            "{out}{err}"
        );
        let other = binding.replace("quote_text", "quote_text_to_iodata");
        let (code, out, err) = build(source, &format!("{binding},{other}"));
        assert_ne!(code, 0);
        assert!(
            format!("{out}{err}").contains("duplicate definition"),
            "{out}{err}"
        );
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_access_error_supports_independent_markers() {
    let formatter = r#"
export let reason(op: String, key: String, label: String, atom: Boolean): String {
  "${op} ${key} ${label} ${atom}"
}
"#;
    let binding =
        r#"{"kind":"access_error","module":"Temper.Locked","field":"key","function":"reason"}"#;
    with_library(
        "elixir-access-error",
        &[("reason.temper", formatter)],
        |dir| {
            let root = Path::new(dir);
            let build = |manifest: &str| {
                fs::write(root.join("elixir.bindings.json"), format!("[{manifest}]")).unwrap();
                tempest(&["build", "-w", dir, "-b", "elixir"])
            };
            let (status, out, err) = build(binding);
            assert_eq!(status, 0, "{out}{err}");
            let project = root.join("temper.out/elixir/a");
            let code = fs::read_to_string(project.join("lib/bindings.ex")).unwrap();
            assert!(
                code.contains("@type t :: %__MODULE__{key: atom()}"),
                "{code}"
            );
            assert!(
                !code.contains("Plug.") && !code.contains("aspect"),
                "{code}"
            );
            assert!(
                fs::read_to_string(project.join("mix.exs"))
                    .unwrap()
                    .contains("deps: []")
            );
            if let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") {
                let probe = r##"
alias Temper.Locked
for context <- [:private, "private"],
    {operation, tail} <- [fetch: [], get: [42], pop: [], get_and_update: [fn _ -> raise "called updater" end]] do
  marker = struct!(Locked, key: context)
  expected = "#{operation} {:id, 2} private #{is_atom(context)}"
  try do
    apply(Locked, operation, [marker, {:id, 2} | tail])
    raise "missing Access error"
  rescue
    error in ArgumentError -> ^expected = Exception.message(error)
  end
end
"##;
                let result = Command::new(elixir)
                    .current_dir(&project)
                    .args(["-r", "lib/main.ex", "-r", "lib/bindings.ex", "-e", probe])
                    .output()
                    .unwrap();
                assert!(
                    result.status.success() && result.stderr.is_empty(),
                    "{result:?}"
                );
            }
            for (bad, diagnostic) in [
                (
                    binding.replace("\"key\"", "\"bad.field\""),
                    "invalid Access field",
                ),
                (
                    binding.replace("\"key\"", "\"end\""),
                    "invalid Access field",
                ),
                (
                    binding.replace("\"key\"", "\"key\",\"connection_marker\":true"),
                    "connection_marker requires",
                ),
                (format!("{binding},{binding}"), "duplicate definition"),
            ] {
                let (status, out, err) = build(&bad);
                assert!(
                    status != 0 && format!("{out}{err}").contains(diagnostic),
                    "{bad}\n{out}{err}"
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_unfetched_requires_a_typed_formatter_without_plug() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/unfetched.temper");
    let binding = r#"{"kind":"unfetched","module":"Temper.Marker","function":"unfetchedMessage"}"#;
    with_library("elixir-unfetched", &[], |dir| {
        let root = Path::new(dir);
        let build = |text: &str, manifest: &str| {
            fs::write(root.join("marker.temper"), text).unwrap();
            fs::write(root.join("elixir.bindings.json"), format!("[{manifest}]")).unwrap();
            tempest(&["build", "-w", dir, "-b", "elixir"])
        };
        let (status, out, err) = build(source, binding);
        assert_eq!(status, 0, "{out}{err}");
        let project = root.join("temper.out/elixir/a");
        assert!(
            fs::read_to_string(project.join("mix.exs"))
                .unwrap()
                .contains("deps: []")
        );
        let code = fs::read_to_string(project.join("lib/bindings.ex")).unwrap();
        assert!(code.contains("@behaviour Access"));
        assert!(code.contains("Temper.A.unfetched_message("));
        assert!(!code.contains("Plug.Conn.Unfetched"));
        let explicit = binding.replace(
            r#""unfetched""#,
            r#""access_error","field":"aspect","connection_marker":true"#,
        );
        let (status, out, err) = build(source, &explicit);
        assert_eq!(status, 0, "{out}{err}");
        assert_eq!(
            fs::read_to_string(project.join("lib/bindings.ex")).unwrap(),
            code
        );
        let (status, out, err) = build(
            "export let unfetchedMessage(): String { panic() }",
            &explicit,
        );
        assert!(
            status != 0 && format!("{out}{err}").contains("expected Access error formatter"),
            "{out}{err}"
        );
        for signature in [
            "(op: String, key: String, aspect: String): String",
            "(op: String, key: String, aspect: String, atom: String): String",
            "(op: String, key: String, aspect: String, atom: Boolean): Int",
        ] {
            let (status, out, err) = build(
                &format!("export let unfetchedMessage{signature} {{ panic() }}"),
                binding,
            );
            assert!(
                status != 0 && format!("{out}{err}").contains("expected unfetched formatter"),
                "{out}{err}"
            );
        }
        let (status, out, err) = build(source, &format!("{binding},{binding}"));
        assert!(
            status != 0 && format!("{out}{err}").contains("duplicate definition"),
            "{out}{err}"
        );
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_csrf_state_checks_callbacks_and_uses_only_otp() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/csrf.temper");
    let manifest = r#"[{"kind":"csrf_state","module":"Temper.State","function":"csrfState","session_key":"csrfSessionKey","session_size":"csrfSessionSize"}]"#;
    with_library("elixir-csrf-state", &[("state.temper", source)], |dir| {
        let root = Path::new(dir);
        let build = |bindings: &str| {
            fs::write(root.join("elixir.bindings.json"), bindings).unwrap();
            tempest(&["build", "-w", dir, "-b", "elixir"])
        };
        let (code, out, err) = build(manifest);
        assert_eq!(code, 0, "{out}{err}");
        let project = root.join("temper.out/elixir/a");
        let mix = fs::read_to_string(project.join("mix.exs")).unwrap();
        assert!(mix.contains("deps: []") && mix.contains(":crypto"));
        let generated = fs::read_to_string(project.join("lib/bindings.ex")).unwrap();
        assert!(generated.contains("Temper.A.csrf_state("));
        assert!(!generated.contains("Plug.CSRFProtection"));
        assert!(!generated.contains("get_csrf_token"));
        let tokens = manifest.replace(r#""session_key":"#, r#""token":"csrfToken","session_key":"#);
        let (code, out, err) = build(&tokens);
        assert_eq!(code, 0, "{out}{err}");
        let mix = fs::read_to_string(project.join("mix.exs")).unwrap();
        assert!(
            mix.contains(":plug_crypto,") && !mix.contains(":plug,"),
            "{mix}"
        );
        let generated = fs::read_to_string(project.join("lib/bindings.ex")).unwrap();
        assert_eq!(generated.matches("Temper.A.csrf_token(").count(), 2);
        assert!(generated.contains("def get_csrf_token_for(%URI{host: nil})"));
        assert!(generated.contains("Plug.Crypto.KeyGenerator.generate("));
        assert!(generated.contains("Plug.Crypto.MessageVerifier.sign("));
        assert!(generated.contains("Plug.Crypto.masked_compare("));
        assert!(!generated.contains("Plug.CSRFProtection"));
        let (code, out, err) = build(&tokens.replace("csrfToken", "csrfState"));
        assert!(
            code != 0 && format!("{out}{err}").contains("expected CSRF token policy"),
            "{out}{err}"
        );
        let wrong_write = source.replace("remember: fn (T): Void", "remember: fn (T): Int");
        fs::write(root.join("state.temper"), wrong_write).unwrap();
        let (code, out, err) = build(&tokens);
        assert!(
            code != 0 && format!("{out}{err}").contains("expected CSRF token policy"),
            "{out}{err}"
        );
        fs::write(root.join("state.temper"), source).unwrap();
        for (old, new, expected) in [
            ("csrfState", "csrfSessionSize", "expected CSRF state policy"),
            (
                "csrfSessionSize",
                "csrfSessionKey",
                "expected CSRF session size",
            ),
            ("csrfSessionKey", "csrfState", "expected CSRF session key"),
        ] {
            let (code, out, err) = build(&manifest.replace(old, new));
            assert!(
                code != 0 && format!("{out}{err}").contains(expected),
                "{out}{err}"
            );
        }
        fs::write(
            root.join("state.temper"),
            source
                .replace("fn (Int): T", "fn (Int64): T")
                .replace("fresh(18)", "fresh(18i64)")
                .replace("fn (bytes: Int)", "fn (bytes: Int64)")
                .replace("fn (T, Int): T", "fn (T, Int64): T"),
        )
        .unwrap();
        let (code, out, err) = build(manifest);
        assert!(
            code != 0 && format!("{out}{err}").contains("expected CSRF state policy"),
            "{out}{err}"
        );
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_exception_defaults_are_literal_and_dependency_free() {
    let binding = r#"{"kind":"exception","module":"Temper.Failure","function":"failure"}"#;
    with_library(
        "elixir-exception",
        &[("elixir.bindings.json", &format!("[{binding}]"))],
        |dir| {
            let root = Path::new(dir);
            let build = |source: &str| {
                fs::write(root.join("failure.temper"), source).unwrap();
                tempest(&["build", "-w", dir, "-b", "elixir"])
            };
            for declaration in [
                r#"failure(n: Int): String { "message" }"#,
                r#"failure(): Int? { null }"#,
                r#"failure(): Pair<Int, Int?> { new Pair<Int, Int?>(400, null) }"#,
                r#"failure(): String? { dynamicMessage() }"#,
                r#"failure(): String { "first\n${dynamicMessage()}\nlast" }"#,
                r#"failure(): Pair<Int, String?> { new Pair<Int, String?>(99, null) }"#,
                r#"failure(): Int { 500 }"#,
                r#"failure(): Pair<Int, String> { new Pair(99, "low") }"#,
                r#"failure(): Pair<Int, String> { new Pair(1000, "high") }"#,
                r#"failure(): String { console.log("effect"); "message" }"#,
                r#"failure(): Pair<Int, String> { new Pair(400, dynamicMessage()) }"#,
            ] {
                let (code, out, err) = build(&format!(
                    r#"let dynamicMessage(): String {{ "dynamic" }}
export let {declaration}"#
                ));
                assert!(
                    code != 0 && format!("{out}{err}").contains("expected a nullary literal"),
                    "{declaration}: {out}{err}"
                );
            }
            for (declaration, expected) in [
                ("String? { null }", "defexception [:message]"),
                (
                    r#"Pair<Int, String> { new Pair(403, "one\n\n  two\t#{literal}\r\n") }"#,
                    r#"defexception message: "one\n\n  two\t\#{literal}\r\n", plug_status: 403"#,
                ),
                (r#"String? { "" }"#, r#"defexception message: """#),
                (
                    "Pair<Int, String?> { new Pair<Int, String?>(400, null) }",
                    "defexception message: nil, plug_status: 400",
                ),
                (
                    r#"Pair<Int, String?> { new Pair<Int, String?>(400, "nil") }"#,
                    r#"defexception message: "nil", plug_status: 400"#,
                ),
            ] {
                let (code, out, err) = build(&format!("export let failure(): {declaration}"));
                assert_eq!(code, 0, "{out}{err}");
                let text =
                    fs::read_to_string(root.join("temper.out/elixir/a/lib/bindings.ex")).unwrap();
                assert!(text.contains(expected), "{text}");
            }
            let source = r#"export let failure(): String { "literal #{raise 1}" }"#;
            let (code, out, err) = build(source);
            assert_eq!(code, 0, "{out}{err}");
            let project = root.join("temper.out/elixir/a");
            assert!(
                fs::read_to_string(project.join("mix.exs"))
                    .unwrap()
                    .contains("deps: []")
            );
            let text = fs::read_to_string(project.join("lib/bindings.ex")).unwrap();
            assert!(
                text.contains(r#"defexception message: "literal \#{raise 1}""#),
                "{text}"
            );
            fs::write(
                root.join("elixir.bindings.json"),
                format!("[{binding},{binding}]"),
            )
            .unwrap();
            let (code, out, err) = build(source);
            assert!(
                code != 0 && format!("{out}{err}").contains("duplicate definition"),
                "{out}{err}"
            );
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_status_binding_requires_static_unique_numeric_keys() {
    let config = r#"[{"kind":"status","module":"Temper.Example.Status","function":"statuses"}]"#;
    with_library(
        "elixir-status",
        &[("elixir.bindings.json", config)],
        |dir| {
            for body in [
                r#"[new Pair(99, "Too low")]"#,
                r#"[new Pair(1000, "Too high")]"#,
                r#"[new Pair(200, "OK"), new Pair(200, "Other")]"#,
                r#"console.log("side effect"); [new Pair(200, "OK")]"#,
                r#"[new Pair(200, phrase())]"#,
            ] {
                let source = format!(
                    r#"let phrase(): String {{ "OK" }}
export let statuses(): List<Pair<Int, String>> {{ {body} }}"#
                );
                fs::write(Path::new(dir).join("status.temper"), source).unwrap();
                let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
                assert_ne!(code, 0);
                assert!(
                    format!("{out}{err}").contains("unique status codes"),
                    "{out}{err}"
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_before_send_requires_an_opaque_unary_callback() {
    let config = r#"[{"kind":"before_send","module":"Temper.Example.Conn","function":"registerBeforeSend"}]"#;
    let source = include_str!("../../temper-be-elixir/examples/plug/src/callbacks.temper");
    with_library(
        "elixir-before-send",
        &[("elixir.bindings.json", config)],
        |dir| {
            for (kind, function) in [
                ("before_send", "runCallbacks"),
                ("run_before_send", "registerBeforeSend"),
                ("run_before_send", "sendResponse"),
                ("send_resp", "runCallbacks"),
            ] {
                let invalid = config
                    .replace("before_send", kind)
                    .replace("registerBeforeSend", function);
                fs::write(Path::new(dir).join("elixir.bindings.json"), invalid).unwrap();
                fs::write(Path::new(dir).join("callbacks.temper"), source).unwrap();
                let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
                assert_ne!(code, 0);
                assert!(format!("{out}{err}").contains("expected <T>"), "{out}{err}");
            }
            let send = config
                .replace("before_send", "send_resp")
                .replace("registerBeforeSend", "sendResponse");
            fs::write(Path::new(dir).join("elixir.bindings.json"), &send).unwrap();
            fs::write(
                Path::new(dir).join("callbacks.temper"),
                source.replace("notify: fn (): Void", "notify: fn (): Int"),
            )
            .unwrap();
            let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
            assert_ne!(code, 0);
            assert!(format!("{out}{err}").contains("fn (): Void"), "{out}{err}");
            let bad_module = send.replace('}', r#","status_module":"Temper.Example.Missing"}"#);
            fs::write(Path::new(dir).join("elixir.bindings.json"), bad_module).unwrap();
            fs::write(Path::new(dir).join("callbacks.temper"), source).unwrap();
            let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
            assert_ne!(code, 0);
            assert!(
                format!("{out}{err}").contains("status_module must name a status binding"),
                "{out}{err}"
            );
            let guarded = send.replace('}', r#","unsent":"isUnsent"}"#);
            fs::write(Path::new(dir).join("elixir.bindings.json"), guarded).unwrap();
            for invalid in [
                source.replace("state == \"unset\" ||", "state == \"unknown\" ||"),
                source.replace(
                    "state == \"unset\" ||",
                    "console.log(state); state == \"unset\" ||",
                ),
            ] {
                fs::write(Path::new(dir).join("callbacks.temper"), invalid).unwrap();
                let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
                assert_ne!(code, 0);
                assert!(
                    format!("{out}{err}").contains("literal Plug states"),
                    "{out}{err}"
                );
            }
            let restricted = source.replace("state == \"unset\" || ", "");
            fs::write(Path::new(dir).join("callbacks.temper"), restricted).unwrap();
            let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
            assert_eq!(code, 0, "{out}{err}");
            let generated =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/bindings.ex"))
                    .unwrap();
            assert!(
                generated.contains("@unsent [:set, :set_chunked, :set_file]"),
                "{generated}"
            );
            for (name, inputs, arity) in [
                ("send_resp", r#""arg","arg""#, 3),
                ("send_chunked", r#""arg""#, 2),
                ("chunk", r#""arg""#, 2),
                ("deliver_response", "", 1),
                ("deliver_response", r#""arg""#, 2),
            ] {
                let duplicate = format!(
                    r#"{{"kind":"conn","module":"Temper.Example.Conn","function":"other","name":"{name}","inputs":[{inputs}]}}"#
                );
                let conflict = format!("[{duplicate},{}]", &send[1..send.len() - 1]);
                fs::write(Path::new(dir).join("elixir.bindings.json"), conflict).unwrap();
                let args = ["", "a: String", "a: String, b: String"][arity - 1];
                fs::write(
                    Path::new(dir).join("callbacks.temper"),
                    format!("{source}\nexport let other({args}): String {{ \"ok\" }}"),
                )
                .unwrap();
                let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
                assert_ne!(code, 0);
                assert!(
                    format!("{out}{err}").contains(&format!("{name}/{arity}")),
                    "{out}{err}"
                );
            }
            fs::write(Path::new(dir).join("elixir.bindings.json"), config).unwrap();
            let source = source.split_once("export let runCallbacks").unwrap().0;
            for invalid in [
                source.replace("fn (T): T", "fn (T, T): T"),
                source.replace("fn (T): T", "fn (T): Boolean"),
                source
                    .replace("<T>", "")
                    .replace("fn (T): T", "fn (Int): Int"),
            ] {
                fs::write(Path::new(dir).join("callbacks.temper"), invalid).unwrap();
                let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
                assert_ne!(code, 0);
                assert!(format!("{out}{err}").contains("expected <T>"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_conn_specs_follow_checked_results_through_renaming() {
    let source = r#"
export let observe(field: String, needle: String): Boolean { field == needle }
export let details(port: Int): List<Pair<Int, String?>> {
  [new Pair<Int, String?>(port, null)]
}
export let stop(): Boolean { true }
"#;
    let config = r#"[
      {"kind":"conn","module":"Temper.Demo","function":"observe","name":"get_req_header","inputs":["host","arg"]},
      {"kind":"conn","module":"Temper.Demo","function":"details","inputs":["port"]},
      {"kind":"conn","module":"Temper.Demo","function":"stop","inputs":[],"update":"halted"}
    ]"#;
    with_library(
        "elixir-conn-specs",
        &[("demo.temper", source), ("elixir.bindings.json", config)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
            assert_eq!(code, 0, "{out}{err}");
            let generated =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/bindings.ex"))
                    .unwrap();
            for spec in [
                "@spec get_req_header(Plug.Conn.t(), binary()) :: boolean()",
                "@spec details(Plug.Conn.t()) :: [{integer(), binary() | nil}]",
                "@spec stop(Plug.Conn.t()) :: Plug.Conn.t()",
            ] {
                assert!(generated.contains(spec), "{generated}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_binding_literals_preserve_effects() {
    let manifest = r#"[{"kind":"conn","module":"Temper.Example.Conn","function":"stop","inputs":[],"update":"halted"}]"#;
    let source = r#"export let stop(): Boolean { console.log("stopping"); true }"#;
    with_library(
        "elixir-binding-literals",
        &[("stop.temper", source), ("elixir.bindings.json", manifest)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
            assert_eq!(code, 0, "{out}{err}");
            let generated =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/bindings.ex"))
                    .unwrap();
            assert!(
                generated.contains("%{conn | halted: Temper.A.stop()}"),
                "{generated}"
            );
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_plug_field_patterns_require_literal_updates_and_identity_fallbacks() {
    let source = r##"
export let rewrite(value: String): String {
  if (value == "legacy") { "new" } else { value }
}
export let constant(value: String): String {
  if (value == "legacy") { "new" } else { "fallback" }
}
export let observed(value: String): String {
  if (value == "legacy") { console.log(value); "new" } else { value }
}
export let computed(value: String): String {
  if (value == "legacy") { "${value}!" } else { value }
}
export let observeMiss(value: String): String {
  if (value == "legacy") { "new" } else { console.log(value); value }
}
"##;
    let manifest = r#"[
      {"kind":"plug","module":"Temper.Demo.Replace","function":"rewrite","inputs":["host"],"update":"host"},
      {"kind":"plug","module":"Temper.Demo.Cross","function":"rewrite","inputs":["host"],"update":"method"},
      {"kind":"plug","module":"Temper.Demo.Constant","function":"constant","inputs":["host"],"update":"host"},
      {"kind":"plug","module":"Temper.Demo.Observed","function":"observed","inputs":["host"],"update":"host"},
      {"kind":"plug","module":"Temper.Demo.Computed","function":"computed","inputs":["host"],"update":"host"},
      {"kind":"plug","module":"Temper.Demo.Miss","function":"observeMiss","inputs":["host"],"update":"host"},
      {"kind":"plug","module":"Temper.Demo.Param","function":"rewrite","inputs":["body_params.host"],"update":"host"}
    ]"#;
    with_library(
        "elixir-plug-fields",
        &[
            ("rewrite.temper", source),
            ("elixir.bindings.json", manifest),
        ],
        |dir| {
            let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(status, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/bindings.ex"))
                    .unwrap();
            assert_eq!(
                text.matches(r#"%Plug.Conn{host: "legacy"}"#).count(),
                1,
                "{text}"
            );
            assert!(
                text.contains(
                    r#"def call(%Plug.Conn{host: "legacy"} = conn, []), do: %{conn | host: "new"}"#
                ),
                "{text}"
            );
            for generic in [
                "method: Temper.A.rewrite(conn.host)",
                "host: Temper.A.constant(conn.host)",
                "host: Temper.A.observed(conn.host)",
                "host: Temper.A.computed(conn.host)",
                "host: Temper.A.observe_miss(conn.host)",
                "host: Temper.A.rewrite(value)",
            ] {
                assert!(text.contains(generic), "{generic} missing in {text}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_recovered_continue_keeps_index_and_pre_failure_state() {
    let source = r#"
let sumParsed(xs: List<String>): Int {
  var total = 0;
  for (var i = 0; i < xs.length; ++i) {
    let x = xs[i];
    let n = x.toInt32() orelse continue;
    total += n;
  }
  for (let x of xs) {
    let m = x.toInt32() orelse do { continue };
    total += m * 10;
  }
  total
}
console.log("${sumParsed([])} ${sumParsed(["x", "y"])} ${sumParsed(["1", "x", "2"])} ${sumParsed(["x", "-1", "2", "y"])}");
class Reader(public var attempts: Int) {
  public parse(x: String): Int throws Bubble {
    attempts += 1;
    x.toInt32()
  }
}
let digits(xs: List<String>, reader: Reader): Int {
  var value = 0;
  for (let x of xs) {
    let digit = reader.parse(x) orelse continue;
    value = 10 * value + digit;
  }
  value
}
let reader = new Reader(0);
console.log("${digits(["x", "1", "y", "0", "3", "z"], reader)} ${reader.attempts}");
"#;
    with_library("elixir-parse-continue", &[("main.temper", source)], |dir| {
        let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(status, 0, "{out}{err}");
        let code =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        for redundant in ["n = nil", "m = nil", "digit = nil", "held = nil"] {
            assert!(!code.lines().any(|line| line.trim() == redundant), "{code}");
        }
        for backend in ["interp", "elixir"] {
            if backend == "elixir" && temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
                continue;
            }
            let output = Command::new(env!("CARGO_BIN_EXE_temper"))
                .env("TEMPER_STRICT_WARNINGS", "1")
                .args(["run", "-b", backend, "-w", dir, "--library", "a"])
                .output()
                .unwrap();
            assert!(
                output.status.success() && output.stderr.is_empty(),
                "{output:?}"
            );
            assert_eq!(
                String::from_utf8(output.stdout).unwrap(),
                "0 0 33 11\n103 6\n"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_post_tested_continue_preserves_labels_and_repeated_effects() {
    let source = r#"
export let postLoop(limit: Int): Int {
  var tests = 0;
  var entries = 0;
  var total = 0;
  do {
    entries += 1;
    if (entries == 4) { break; }
    if (entries == 1 || entries == 3) { continue; }
    total += entries;
  } while (tests++ < limit);
  entries * 100 + tests * 10 + total
}
export let jump(limit: Int): Int {
  var i = 0;
  var j = 0;
  outer: do {
    i += 1;
    if (i > 4) { break; }
    while (j < 4) {
      j += 1;
      continue outer;
    }
  } while (i < limit);
  i * 10 + j
}
test("a continue runs the condition once and a break skips it") {
  assert(postLoop(0) == 110);
  assert(postLoop(1) == 222);
  assert(postLoop(2) == 332);
  assert(postLoop(10) == 432);
  assert(jump(0) == 11);
  assert(jump(2) == 22);
}

export let once(n: Int): Int {
  var i = n;
  while (i++ < 3) {
    i += 2;
    break;
  }
  i
}
export let split(n: Int): Int {
  var i = n;
  outer: while (i < 3) {
    if (i == 1) {
      i += 4;
      break outer;
    } else {
      i += 8;
      break outer;
    }
  }
  i
}
test("a terminal loop evaluates its test and preserves state on both exits") {
  assert(split(1) == 5);
  assert(split(2) == 10);
  assert(split(3) == 3);
  assert(once(1) == 4);
  assert(once(3) == 4);
  assert(once(7) == 8);
}
"#;
    with_library("elixir-continue", &[("jump.temper", source)], |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(!text.contains(":temper_continue"), "{text}");
        assert!(!text.contains(":temper_break"), "{text}");
        // Only the two outer loops can repeat. A jump out of the inner
        // loop and an unconditional break need no recursive binding.
        assert!(!text.contains("temper_recur."), "{text}");
        assert!(text.contains("defp post_loop_step("), "{text}");
        assert!(text.contains("defp jump_loop("), "{text}");
        assert!(
            !text.contains("defp once_loop(") && !text.contains("defp split_loop("),
            "{text}"
        );
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 4 of 4\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_postfix_updates_run_at_each_loop_test() {
    let source = r#"
export let count(limit: Int): Int {
  var i = 0;
  var total = 0;
  while (i++ < limit) {
    if (i == 2) { continue; }
    total += i;
    if (i == 4) { break; }
  }
  total * 10 + i
}
export let postTest(limit: Int): Int {
  var i = 0;
  var total = 0;
  do {
    if (i == 7) { break; }
    total += i;
  } while (i++ < limit);
  total * 10 + i
}
export let guarded(enabled: Boolean): Int {
  var i = 0;
  var j = 0;
  var visits = 0;
  while (enabled && i++ < 2 && j++ < 3) {
    visits++;
    if (visits > 4) { break; }
  }
  i * 10 + j
}
export let converge(): Int {
  var lo = 0;
  var hi = 4;
  while (lo++ < hi--) {}
  lo * 10 + hi
}
test("loop updates include the failed condition but no test after break") {
  assert(count(0) == 1);
  assert(count(3) == 44);
  assert(count(9) == 84);
  assert(postTest(0) == 1);
  assert(postTest(2) == 33);
  assert(postTest(8) == 217);
  assert(converge() == 31);
  assert(guarded(false) == 0);
  assert(guarded(true) == 32);
}

let seen(log: StringBuilder, i: Int): Int { log.append("${i}"); i }
export let trace(log: StringBuilder): Int {
  var n = 3;
  while (seen(log, n--) > 0) {
    log.append("/");
  }
  n
}
test("shared writes and decrement occur on the final failed test") {
  let log = new StringBuilder();
  assert(trace(log) == -1);
  assert(log.toString() == "3/2/1/0");
}
"#;
    with_library(
        "elixir-loop-tests",
        &[("conditions.temper", source)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 4 of 4\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_postfix_field_updates_preserve_aliases_and_loop_exits() {
    let source = r#"
export class Counter(public var count: Int) {}
export let sumFields(p: Counter, q: Counter): Int {
  p.count++ + q.count++
}
test("same instance") {
  let p = new Counter(2);
  assert(sumFields(p, p) == 5);
  assert(p.count == 4);
}
export let gate(p: Counter, enabled: Boolean): Boolean {
  enabled && p.count++ == 0
}
export let until(p: Counter): Int {
  while (p.count++ < 3) {}
  p.count
}
test("separate instances and gated updates") {
  let p = new Counter(0);
  let q = new Counter(3);
  assert(!gate(p, false));
  assert(p.count == 0);
  assert(gate(p, true));
  assert(sumFields(p, q) == 4);
  assert(p.count == 2);
  assert(q.count == 4);
  assert(until(p) == 4);
}
export let reads(p: Counter): Int {
  p.count * 100 + p.count++ * 10 + p.count
}
test("earlier and later reads straddle a single write") {
  let p = new Counter(2);
  assert(reads(p) == 223);
  assert(p.count == 3);
}
"#;
    with_library(
        "elixir-field-updates",
        &[("fields.temper", source)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            let body = text.split_once("def sum_fields(state, p, q)").unwrap().1;
            let (_, after) = body.split_once("Counter.count(state, p,").unwrap();
            assert!(after.contains("Counter.count(state, q)"), "{text}");
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 6 of 6\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_value_blocks_recover_tests_and_labelled_jumps() {
    let source = include_str!("../../temper-be-elixir/examples/recovery/src/loops.temper");
    with_library(
        "elixir-loop-predicates",
        &[("loops.temper", source)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert!(text.contains("def probe(stop) do"), "{text}");
            assert!(text.contains("def jump(limit) do"), "{text}");
            assert!(!text.contains(":temper_break"), "{text}");
            assert!(!text.contains(":temper_continue"), "{text}");
            assert!(text.contains("{:continue, 1,"), "{text}");
            assert!(text.contains("{:break, 0,"), "{text}");
            let skip = text
                .split_once("def skip(")
                .unwrap()
                .1
                .split_once("\n  end")
                .unwrap()
                .0;
            assert!(skip.contains("skip_loop(i, stop)"), "{skip}");
            assert!(!skip.contains("i = skip_loop("), "{skip}");
            assert!(!text.contains("temper_recur."), "{text}");
            for clause in [
                "defp skip_loop(i, stop) when i < 5 do",
                "defp skip_loop(i, _), do: i",
                "defp jump_loop_2(bindings, _, _, _), do: {:ok, bindings}",
                "measure_loop({i, count}, text, byte_size(text))",
                "defp measure_loop({i, count}, text, byte_count_2) when i < byte_count_2 do",
                "defp shorten_loop({count, i, text}) do",
                "defp overwrite_loop({_, i}, n) when i < n do",
                "defp overwrite_loop(bindings, _), do: bindings",
            ] {
                assert!(text.contains(clause), "{clause} missing in {text}");
            }
            for name in ["probe_loop", "post_loop", "counted_loop", "gated_loop"] {
                let prefix = format!("defp {name}(");
                let head = text
                    .lines()
                    .find(|line| line.trim_start().starts_with(&prefix))
                    .unwrap();
                assert!(head.ends_with(" when not is_nil(running) do"), "{head}");
            }
            for name in ["scan_loop_2", "changing_items_loop", "until_rejected_loop"] {
                let prefix = format!("defp {name}(");
                let head = text
                    .lines()
                    .find(|line| line.trim_start().starts_with(&prefix))
                    .unwrap();
                assert!(!head.contains(" when "), "{head}");
            }
            assert!(
                text.contains("prefix_count_loop(i, items, accept, length(items))"),
                "{text}"
            );
            assert!(
                text.contains(
                    "defp prefix_count_loop(i, items, accept, item_count) when i < item_count do"
                ),
                "{text}"
            );
            assert!(
                text.contains("defp relay_loop_2({column, count, state}, log, row, stop)"),
                "{text}"
            );
            for tag in ["throw(", "catch", ":continue", ":break"] {
                assert!(!skip.contains(tag), "{skip}");
            }
            let reorder = text
                .split_once("def reorder(")
                .unwrap()
                .1
                .split_once("\n  end")
                .unwrap()
                .0;
            assert_eq!(reorder.matches(" = if ").count(), 1, "{reorder}");
            assert!(reorder.contains("{7, y}"), "{reorder}");
            assert!(reorder.contains("{x, 8}"), "{reorder}");
            if let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") {
                let trace = Command::new(elixir)
                    .current_dir(dir)
                    .args([
                        "-r",
                        "temper.out/elixir/a/lib/main.ex",
                        "-e",
                        r#"
                      check = fn x -> IO.write(x); x < 3 end
                      0 = Temper.A.prefix_count([], check)
                      2 = Temper.A.prefix_count([1, 2], check)
                      1 = Temper.A.prefix_count([2, 3, 1], check)
                      3 = Temper.A.until_rejected(check)
                      :raised = try do
                        Temper.A.prefix_count([1], fn _ -> raise "bad item" end)
                      rescue
                        RuntimeError -> :raised
                      end
                    "#,
                    ])
                    .output()
                    .unwrap();
                assert!(trace.status.success(), "{trace:?}");
                assert_eq!(trace.stdout, b"12230123");
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 32 of 32\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_value_blocks_recover_loop_writes() {
    let source = r#"
export let sum(values: List<Int>): Int {
  var i = 0;
  var total = 0;
  let result = do {
    while (i < values.length) {
      let d = values[i];
      i = i + 1;
      total = total + 12 / d;
    }
    1
  } orelse 0;
  total * 100 + i * 10 + result
}
test("a failed read keeps completed iterations and skips remaining entries") {
  assert(sum([]) == 1);
  assert(sum([3, 2]) == 1021);
  assert(sum([3, 2, 0, 1]) == 1030);
  assert(sum([0, 2]) == 10);
}

let check(log: StringBuilder, i: Int, stop: Int): Boolean throws Bubble {
  log.append("?");
  if (stop == i) { bubble() }
  i < 3
}
export let ordered(log: StringBuilder, stop: Int, divisor: Int): Int {
  var i = 0;
  var total = 0;
  let result = do {
    log.append("s");
    while (check(log, i, stop)) {
      log.append("b");
      i = i + 1;
      total = total + 12 / (divisor - i);
    }
    log.append("e");
    total
  } orelse do {
    log.append("x");
    i
  };
  result
}
test("failure stops further tests and runs recovery once") {
  let log = new StringBuilder();
  assert(ordered(log, 0, 4) == 0);
  assert(ordered(log, 2, 4) == 2);
  assert(ordered(log, 4, 2) == 2);
  assert(ordered(log, 4, 4) == 22);
  assert(log.toString() == "s?xs?b?b?xs?b?bxs?b?b?b?e");
}

export let post(log: StringBuilder, stop: Int, fail: Int): Int {
  var n = 0;
  let result = do {
    do {
      n = n + 1;
      let value = 12 / (fail - n);
      log.append("${value}");
    } while (check(log, n, stop));
    n
  } orelse (n + 10);
  result
}
test("post-test loops skip the condition after a failed body") {
  let log = new StringBuilder();
  assert(post(log, 4, 1) == 11);
  assert(post(log, 1, 4) == 11);
  assert(post(log, 4, 4) == 3);
  assert(log.toString() == "4?4?6?12?");
}

export let nested(stop: Int): Int {
  var row = 0;
  var total = 0;
  let value = do {
    while (row < 2) {
      row = row + 1;
      var col = 0;
      while (col < 2) {
        col = col + 1;
        total = total + 12 / (stop - row - col);
      }
    }
    1
  } orelse 0;
  row * 1000 + total * 10 + value
}
test("nested failures skip the remaining outer iterations") {
  assert(nested(3) == 1120);
  assert(nested(4) == 2300);
  assert(nested(5) == 2281);
}

export let jump(stop: Int): Int {
  var n = 0;
  var sum = 0;
  let ok = do {
    while (n < 5) {
      n = n + 1;
      if (n == 2) { continue; }
      if (n == 4) { break; }
      sum = sum + 12 / (stop - n);
    }
    1
  } orelse 0;
  n * 1000 + sum * 10 + ok
}
test("continue and break do not select the fallback") {
  assert(jump(5) == 4091);
  assert(jump(3) == 3060);
  assert(jump(1) == 1000);
}

export let tail(n: Int): Int {
  var i = 0;
  let value = do {
    while (i < 4) { i = i + 1; }
    12 / n
  } orelse i;
  i * 10 + value
}
test("a total loop commits before a fallible tail") {
  assert(tail(0) == 44);
  assert(tail(2) == 46);
}

export let early(limit: Int, divisor: Int): Int {
  var i = 0;
  let result = do {
    while (i < limit) {
      i = i + 1;
      if (i == 2) {
        return 12 / divisor;
      }
    }
    10
  } orelse 20;
  result + i
}
test("a successful return exits while a failed return expression recovers") {
  assert(early(1, 0) == 11);
  assert(early(3, 2) == 6);
  assert(early(3, 0) == 22);
}
"#;
    with_library(
        "elixir-loop-recovery",
        &[("expressions.temper", source)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            let tail = text
                .split_once("def tail(")
                .unwrap()
                .1
                .split_once("\n  end")
                .unwrap()
                .0;
            assert!(!tail.contains("running"), "{tail}");
            assert!(!text.contains("running = running"), "{text}");
            assert!(text.contains("def sum(values) do"), "{text}");
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 14 of 14\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_value_blocks_recover_conditional_writes() {
    let source = r#"
export let choose(flag: Boolean, a: Int, b: Int): Int {
  var n = 1;
  let value = do {
    if (flag) { n = 12 / a; } else { n = 2; }
    24 / b
  } orelse n;
  value * 10 + n
}
test("each branch contributes only completed writes") {
  assert(choose(true, 0, 3) == 11);
  assert(choose(true, 3, 0) == 44);
  assert(choose(false, 0, 0) == 22);
  assert(choose(false, 0, 3) == 82);
}

let read(log: StringBuilder, label: String, divisor: Int): Int throws Bubble {
  log.append(label);
  12 / divisor
}
export let nested(log: StringBuilder, a: Int, b: Int, c: Int): Int {
  var n = 1;
  var m = 0;
  let result = do {
    log.append(">");
    if (read(log, "a", a) > 3) {
      n = 2;
      if (read(log, "b", b) > 3) {
        m = read(log, "c", c);
        n = n + m;
      }
    } else {
      n = 3;
    }
    read(log, "d", c)
  } orelse do {
    log.append("!");
    n = n + 1;
    0
  };
  n * 100 + m * 10 + result
}
test("a failed condition skips both arms and a failed arm skips the tail") {
  let log = new StringBuilder();
  assert(nested(log, 0, 1, 1) == 200);
  assert(nested(log, 2, 0, 1) == 300);
  assert(nested(log, 2, 2, 0) == 300);
  assert(nested(log, 2, 2, 3) == 644);
  assert(nested(log, 2, 6, 3) == 204);
  assert(nested(log, 6, 0, 3) == 304);
  assert(log.toString() == ">a!>ab!>abc!>abcd>abd>ad");
}

export let sequential(first: Boolean, second: Boolean, divisor: Int): Int {
  var n = 0;
  let value = do {
    if (first) { n = 1; }
    if (second) { n = n + 2; }
    8 / divisor
  } orelse n;
  n * 10 + value
}
test("independent conditions share one tail") {
  assert(sequential(false, false, 0) == 0);
  assert(sequential(true, false, 0) == 11);
  assert(sequential(false, true, 0) == 22);
  assert(sequential(true, true, 2) == 34);
}

export let guarded(run: Boolean, write: Boolean, divisor: Int): Int {
  var n = 0;
  let ok = run && (do {
    if (write) { n = 10 / divisor; }
    n > 0
  } orelse do {
    n = 3;
    false
  });
  if (ok) { n + 10 } else { n }
}
test("a skipped recovery does not evaluate its condition or write") {
  assert(guarded(false, true, 0) == 0);
  assert(guarded(true, false, 0) == 0);
  assert(guarded(true, true, 0) == 3);
  assert(guarded(true, true, 2) == 15);
}

export class Counter(public var value: Int) {}
export let update(box: Counter, flag: Boolean, divisor: Int): Int {
  var n = 1;
  let value = do {
    if (flag) {
      let previous = box.value;
      n = previous + 1;
      box.value = n;
      box.value = 12 / divisor;
    }
    box.value
  } orelse do {
    n = n + 1;
    box.value
  };
  value * 10 + n
}
test("a failed final field store keeps earlier local and heap writes") {
  let box = new Counter(2);
  assert(update(box, true, 0) == 34);
  assert(box.value == 3);
  assert(update(box, false, 0) == 31);
  assert(update(box, true, 2) == 64);
  assert(box.value == 6);
}
export let repeated(stop: Int): Int {
  var n = 0;
  var last = 0;
  while (do {
    n = n + 1;
    if (n > 1) {
      last = 12 / (stop - n);
    }
    n < 4
  } orelse false) {}
  n * 100 + last
}
test("the final failed branch keeps the previous iteration's value") {
  assert(repeated(3) == 312);
  assert(repeated(6) == 406);
}
"#;
    with_library(
        "elixir-conditional-recovery",
        &[("expressions.temper", source)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            let sequential = text
                .split_once("def sequential(")
                .unwrap()
                .1
                .split_once("\n  end")
                .unwrap()
                .0;
            assert!(!sequential.contains("completed"), "{sequential}");
            assert!(text.contains("def choose(flag, a, b) do"), "{text}");
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 12 of 12\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_value_blocks_recover_generic_results() {
    let source = r#"
export let lookup<T>(items: Map<String, T>, key: String, fallback: T): Pair<Boolean, T> {
  var found = true;
  let value = items[key] orelse do {
    found = false;
    fallback
  };
  new Pair(found, value)
}
test("a present null remains a hit") {
  let items: Map<String, String?> = new Map<String, String?>([new Pair<String, String?>("a", null)]);
  let hit = lookup<String?>(items, "a", "fallback");
  let miss = lookup<String?>(items, "b", "fallback");
  assert(hit.key);
  assert(hit.value == null);
  assert(!miss.key);
  assert(miss.value == "fallback");
}

test("a false or zero value is a hit") {
  let flags = new Map<String, Boolean>([new Pair("x", false)]);
  let counts = new Map<String, Int>([new Pair("x", 0)]);
  assert(lookup<Boolean>(flags, "x", true).key);
  assert(!lookup<Boolean>(flags, "x", true).value);
  assert(lookup<Int>(counts, "x", 42).value == 0);
  assert(lookup<Int>(counts, "absent", 42).value == 42);
}

export let last<T>(items: Map<String, T>, seed: T): Pair<Boolean, T> {
  var current = seed;
  let ok = do {
    current = items["first"];
    current = items["second"];
    true
  } orelse false;
  new Pair(ok, current)
}
test("a generic intermediate write can contain null") {
  let items = new Map<String, String?>([new Pair<String, String?>("first", null)]);
  let result = last<String?>(items, "seed");
  assert(!result.key);
  assert(result.value == null);
  let numbers = new Map<String, Int>([new Pair("first", 3), new Pair("second", 4)]);
  assert(last<Int>(numbers, 0).key);
  assert(last<Int>(numbers, 0).value == 4);
}

let key(log: StringBuilder, fail: Boolean): String throws Bubble {
  log.append("k");
  if (fail) { bubble() } else { "x" }
}
export let computed<T>(items: Map<String, T>, log: StringBuilder, fail: Boolean, fallback: T): T {
  var missed = false;
  let value = items[key(log, fail)] orelse do {
    missed = true;
    fallback
  };
  if (missed) { log.append("m"); }
  value
}
test("a failing key stays inside the protected expression") {
  let items = new Map<String, Int>([new Pair("x", 4)]);
  let log = new StringBuilder();
  assert(computed<Int>(items, log, true, 5) == 5);
  assert(computed<Int>(items, log, false, 5) == 4);
  assert(log.toString() == "kmk");
}

let demand<T>(value: T, fail: Boolean): T throws Bubble {
  if (fail) { bubble() } else { value }
}
export let recover<T>(value: T, fail: Boolean, other: T): Pair<T, Boolean> {
  var ok = true;
  let result = demand<T>(value, fail) orelse do {
    ok = false;
    other
  };
  new Pair(result, ok)
}
test("generic calls distinguish a null success from a null fallback") {
  let success = recover<String?>(null, false, "unused");
  let failure = recover<String?>("ignored", true, null);
  assert(success.key == null);
  assert(success.value);
  assert(failure.key == null);
  assert(!failure.value);
}
"#;
    with_library(
        "elixir-generic-recovery",
        &[("expressions.temper", source)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            let lookup = text
                .split_once("def lookup(")
                .unwrap()
                .1
                .split_once("\n  end")
                .unwrap()
                .0;
            assert!(lookup.contains("case Map.fetch(items, key) do"), "{lookup}");
            assert!(
                !lookup.contains("try do") && !lookup.contains("temper_map_get"),
                "{lookup}"
            );
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 10 of 10\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_value_blocks_commit_only_completed_assignments() {
    let source = r#"
export let progress(a: Int, b: Int): Int {
  var count = 1;
  let result = do {
    count = 12 / a;
    24 / b
  } orelse count;
  result * 10 + count
}
test("only successful writes reach the fallback") {
  assert(progress(0, 0) == 11);
  assert(progress(2, 0) == 66);
  assert(progress(2, 3) == 86);
}

let read(log: StringBuilder, text: String, divisor: Int): Int throws Bubble {
  log.append(text);
  12 / divisor
}
export let many(log: StringBuilder, a: Int, b: Int, c: Int): Int {
  var n = 1;
  var m = 2;
  let value = do {
    n = n + 1;
    let base = read(log, "a", a);
    n = n + base;
    log.append("!");
    m = read(log, "b", b);
    n = n + m;
    read(log, "c", c)
  } orelse do {
    log.append("x");
    n = n + 1;
    0
  };
  n * 100 + m * 10 + value
}
test("a failure stops all later reads and runs the fallback once") {
  let log = new StringBuilder();
  assert(many(log, 0, 0, 0) == 320);
  assert(many(log, 3, 0, 0) == 720);
  assert(many(log, 3, 4, 0) == 1030);
  assert(many(log, 3, 4, 6) == 932);
  assert(log.toString() == "axa!bxa!bcxa!bc");
}

let maybe(mode: Int): String? throws Bubble {
  if (mode == 0) { bubble() } else if (mode == 1) { null } else { "ok" }
}
export let names(a: Int, b: Int): String {
  var saved: String? = "seed";
  let text = do {
    saved = maybe(a);
    maybe(b)
  } orelse saved;
  "${saved}/${text}"
}
test("successful null assignment survives the next failure") {
  assert(names(0, 2) == "seed/seed");
  assert(names(1, 0) == "null/null");
  assert(names(2, 0) == "ok/ok");
  assert(names(1, 2) == "null/ok");
}
export let again(): Int {
  var count = 0;
  var last = 0;
  while (do {
    count = count + 1;
    last = 12 / (3 - count);
    last > 0
  } orelse false) {}
  count * 100 + last
}
test("a failed loop test keeps the previous iteration's binding") {
  assert(again() == 312);
}

let resolve(a: Int, b: Int): Int throws Bubble {
  var n = 3;
  let result = do {
    n = 18 / a;
    n = n / b;
    n
  } orelse (10 / b);
  result * 100 + n
}
test("a failed fallback bubbles to its caller") {
  assert((resolve(0, 2) orelse -1) == 503);
  assert((resolve(2, 0) orelse -1) == -1);
  assert((resolve(2, 3) orelse -1) == 303);
}
let pack(x: Int, y: Int, z: Int): Int { x * 100 + y * 10 + z }
export let ordered(a: Int, b: Int): Int {
  var n = 2;
  pack(n, (do {
    n = 12 / a;
    n = 6 / b;
    n
  } orelse n), n)
}
test("arguments before and after a recovered expression see different bindings") {
  assert(ordered(0, 0) == 222);
  assert(ordered(3, 0) == 244);
  assert(ordered(3, 2) == 233);
}
"#;
    with_library(
        "elixir-protected-writes",
        &[("expressions.temper", source)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert!(text.contains("def progress(a, b) do"), "{text}");
            assert!(text.contains("def ordered(a, b) do"), "{text}");
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 12 of 12\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_value_blocks_distinguish_null_from_failure() {
    let source = r#"
let read(mode: Int): String? throws Bubble {
  if (mode == 0) { bubble() } else if (mode == 1) { null } else { "ok" }
}
export let nullable(mode: Int): String {
  var mark = "start";
  let result = read(mode) orelse do {
    mark = "miss";
    "fallback"
  };
  "${mark}/${result}"
}
test("successful null skips the fallback") {
  assert(nullable(0) == "miss/fallback");
  assert(nullable(1) == "start/null");
  assert(nullable(2) == "start/ok");
}

let logged(log: StringBuilder, mode: Int): String? throws Bubble {
  log.append("read");
  read(mode)
}
export let joined(log: StringBuilder, mode: Int): String {
  var count = 0;
  let text = do {
    count = count + 1;
    logged(log, mode)
  } orelse do {
    count = count + 1;
    log.append("miss");
    null
  };
  "${count}/${text}"
}
test("a fallback can itself return null and preserve writes") {
  let log = new StringBuilder();
  assert(joined(log, 1) == "1/null");
  assert(joined(log, 0) == "2/null");
  assert(joined(log, 2) == "1/ok");
  assert(log.toString() == "readreadmissread");
}

let words(fail: Boolean): List<String> throws Bubble {
  if (fail) { bubble() } else { [] }
}
export let many(fail: Boolean): Int {
  var n = 0;
  let items = words(fail) orelse do {
    n = n + 1;
    ["fallback"]
  };
  n * 10 + items.length
}
test("an empty list is still a successful result") {
  assert(many(false) == 0);
  assert(many(true) == 11);
}

export class RecoverySuccess(public var id: Int) {}
let entry(fail: Boolean, original: RecoverySuccess): RecoverySuccess throws Bubble {
  if (fail) { bubble() } else { original }
}
export let choose(fail: Boolean): Int {
  let original = new RecoverySuccess(4);
  var n = 0;
  let selected = entry(fail, original) orelse do {
    n = 1;
    new RecoverySuccess(4)
  };
  selected.id = 8;
  n * 10 + original.id
}
test("the success wrapper preserves object identity") {
  assert(choose(false) == 8);
  assert(choose(true) == 14);
}
export let nested(a: Int, b: Int): String {
  var n = 0;
  let result = read(a) orelse do {
    n = 1;
    read(b) orelse do {
      n = n + 1;
      "last"
    }
  };
  "${n}/${result}"
}
test("each nested fallback runs only for its own failure") {
  assert(nested(1, 0) == "0/null");
  assert(nested(0, 1) == "1/null");
  assert(nested(0, 0) == "2/last");
}
"#;
    with_library(
        "elixir-nullable-writes",
        &[("expressions.temper", source)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert!(text.contains("{:ok, read(mode)}"), "{text}");
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 10 of 10\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_value_blocks_recover_completed_writes() {
    let source = r#"
export let recover(n: Int, divisor: Int): Int {
  var count = n;
  let value = do {
    count = count + 1;
    12 / divisor
  } orelse do {
    count = count + 2;
    count
  };
  value * 10 + count
}
test("recovery") {
  assert(recover(3, 2) == 64);
  assert(recover(3, 0) == 66);
}
let observe(log: StringBuilder, value: Int): Int {
  log.append("${value}");
  value
}
let pack(a: Int, b: Int, c: Int): Int { a * 100 + b * 10 + c }
export let ordered(log: StringBuilder, divisor: Int): Int {
  var n = 1;
  pack(observe(log, n), (do {
    n = n + 1;
    observe(log, n);
    6 / divisor
  } orelse do {
    n = n + 2;
    observe(log, n)
  }), observe(log, n))
}
test("earlier reads and completed log writes survive a failure") {
  let log = new StringBuilder();
  assert(ordered(log, 2) == 132);
  assert(ordered(log, 0) == 144);
  assert(log.toString() == "1221244");
}
export let gated(enabled: Boolean, divisor: Int): Int {
  var n = 1;
  let ok = enabled && (do {
    n = n + 1;
    (4 / divisor) == 7
  } orelse do {
    n = n + 2;
    true
  });
  if (ok) { n } else { n + 10 }
}
test("false is a success and skipped expressions do not write") {
  assert(gated(false, 0) == 11);
  assert(gated(true, 1) == 12);
  assert(gated(true, 0) == 4);
}
export let repeated(): Int {
  var n = 0;
  while (do {
    n = n + 1;
    (4 / (3 - n)) > 0
  } orelse do {
    n = n + 4;
    false
  }) {}
  n
}
test("each loop test observes the recovered binding") {
  assert(repeated() == 7);
}
export let lazyFallback(divisor: Int): Int {
  var n = 1;
  let result = (8 / divisor) orelse n++;
  result * 10 + n
}
test("fallback increments only after failure") {
  assert(lazyFallback(2) == 41);
  assert(lazyFallback(0) == 12);
}
export class Box(public var value: Int) {}
export let update(box: Box, divisor: Int): Int {
  let value = do {
    box.value = box.value + 1;
    box.value = 10 / divisor;
    box.value
  } orelse do {
    box.value = box.value + 2;
    box.value
  };
  value * 10 + box.value
}
test("a failed store preserves the preceding write") {
  let box = new Box(1);
  assert(update(box, 0) == 44);
  assert(box.value == 4);
  assert(update(box, 2) == 55);
  assert(box.value == 5);
}
export let readPrefix(divisor: Int): Int {
  var n = 1;
  let value = do {
    let old = n;
    n = old + 2;
    n = n * 2;
    10 / divisor
  } orelse n;
  value * 10 + n
}
test("fallback reads the last completed binding without writing") {
  assert(readPrefix(0) == 66);
  assert(readPrefix(2) == 56);
}
let lookup(item: List<String>): String throws Bubble {
  if (item.length == 0) { bubble() } else { item[0] }
}
export let recoverText(item: List<String>): String {
  var mark = "start";
  let text = lookup(item) orelse do {
    mark = "miss";
    "fallback"
  };
  "${mark}/${text}"
}
test("empty strings are successful values") {
  assert(recoverText([""]) == "start/");
  assert(recoverText([]) == "miss/fallback");
}
"#;
    with_library(
        "elixir-recovery-writes",
        &[("expressions.temper", source)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert!(text.contains("def recover(n, divisor) do"), "{text}");
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 16 of 16\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_value_blocks_sequence_field_receivers() {
    let source = r#"
export class Counter(public var count: Int) {
  public store(x: Int): Int {
    var n = x;
    this.count = n++;
    n
  }
}
let pick(p: Counter, log: StringBuilder): Counter {
  log.append("P");
  p
}
let record(log: StringBuilder, n: Int): Int { log.append("${n}"); n }
let pack(a: Int, b: Int, c: Int): Int { a * 100 + b * 10 + c }
export let write(p: Counter, log: StringBuilder, flag: Boolean): Int {
  var n = 1;
  pack(record(log, p.count), if (flag) {
    pick(p, log).count = record(log, n++);
    record(log, p.count)
  } else { 0 }, record(log, n))
}
test("receiver before changing right operand") {
  let p = new Counter(3);
  let log = new StringBuilder();
  assert(write(p, log, true) == 312);
  assert(log.toString() == "3P112");
  assert(p.count == 1);
}
test("skipped receiver and value have no effects") {
  let p = new Counter(3);
  let log = new StringBuilder();
  assert(write(p, log, false) == 301);
  assert(log.toString() == "31");
  assert(p.count == 3);
}
export let switchTarget(p: Counter, q: Counter, flag: Boolean): Int {
  var target = p;
  let result = if (flag) {
    target.count = if (flag) { target = q; 7 } else { 0 };
    target.count
  } else { 0 };
  pack(p.count, q.count, result)
}
test("a rebind inside the value does not redirect the write") {
  let p = new Counter(2);
  let q = new Counter(4);
  assert(switchTarget(p, q, true) == 744);
  assert(p.count == 7);
  assert(q.count == 4);
}
export let direct(p: Counter, log: StringBuilder): Int {
  var n = 3;
  pick(p, log).count = record(log, n++);
  p.count * 10 + n
}
test("ordinary stores sequence the receiver before the right operand") {
  let p = new Counter(2);
  let log = new StringBuilder();
  assert(direct(p, log) == 34);
  assert(log.toString() == "P3");
}
export let increment(p: Counter, log: StringBuilder, enabled: Boolean): Boolean {
  enabled && pick(p, log).count++ == 2
}
test("postfix receiver evaluated once per selected path") {
  let p = new Counter(2);
  let log = new StringBuilder();
  assert(!increment(p, log, false));
  assert(increment(p, log, true));
  assert(p.count == 3);
  assert(log.toString() == "P");
}
test("method writes also sequence their right operand") {
  let p = new Counter(2);
  assert(p.store(8) == 9);
  assert(p.count == 8);
}
export let loopWrite(p: Counter, log: StringBuilder): Int {
  var checks = 0;
  while (if (checks < 2) {
    pick(p, log).count = record(log, p.count + 1);
    checks++;
    true
  } else { false }) {}
  p.count
}
test("a receiver in a loop test stays inside the repeated branch") {
  let p = new Counter(2);
  let log = new StringBuilder();
  assert(loopWrite(p, log) == 4);
  assert(log.toString() == "P3P4");
}
"#;
    with_library("elixir-receivers", &[("fields.temper", source)], |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        let write = text
            .split_once("def write(")
            .unwrap()
            .1
            .split_once("\n  end")
            .unwrap()
            .0;
        assert_eq!(write.matches("pick(state, p, log)").count(), 1, "{write}");
        assert!(write.contains("Counter.count(state, receiver,"), "{write}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 14 of 14\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_value_blocks_sequence_outer_writes() {
    let source = r#"
let pack(x: Int, y: Int, z: Int): Int { x * 100 + y * 10 + z }
export let choose(flag: Boolean): Int {
  var n = 1;
  pack(n, if (flag) { n = n + 1; n + 1 } else { n = 4; 5 }, n)
}
test("a branch update separates earlier and later arguments") {
  assert(choose(true) == 132);
  assert(choose(false) == 154);
}
export let nested(a: Boolean, b: Boolean): Int {
  var n = 2;
  let result = a && (if (b) {
    let old = n;
    n = n + 3;
    if (old == 2) { n = n + 4; true } else { false }
  } else { n = 0; false });
  if (result) { n } else { n + 10 }
}
export let loopCheck(): Int {
  var i = 0;
  var sum = 0;
  while (if (i < 3) { i = i + 1; true } else { i = i + 2; false }) {
    sum = sum + i;
  }
  sum * 10 + i
}
test("short-circuit and loop conditions preserve selected writes") {
  assert(nested(true, true) == 9);
  assert(nested(true, false) == 10);
  assert(nested(false, true) == 12);
  assert(loopCheck() == 65);
}
let record(log: StringBuilder, n: Int): Int { log.append("${n}"); n }
export let effects(flag: Boolean, log: StringBuilder): Int {
  var n = 1;
  let old = 8;
  let packed = pack(record(log, n), if (flag) {
    let old = record(log, n + 1);
    n = old + 1;
    record(log, n)
  } else {
    n = 4;
    record(log, n)
  }, record(log, n));
  packed + old
}
test("shadowing and eager effects") {
  let log = new StringBuilder();
  assert(effects(true, log) == 141);
  assert(effects(false, log) == 152);
  assert(log.toString() == "1233144");
}
export let direct(flag: Boolean): Int {
  var n = 1;
  var x = 2;
  x = if (flag) { n = n + x; n + x } else { x + 1 };
  x * 10 + n
}
test("assign directly after evaluating the selected branch") {
  assert(direct(true) == 53);
  assert(direct(false) == 31);
}
"#;
    with_library("elixir-value-blocks", &[("blocks.temper", source)], |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(text.contains("{n, selected} = if flag do"), "{text}");
        assert!(text.contains("{n, x} = if flag do"), "{text}");
        assert!(!text.contains("selected = nil"), "{text}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 8 of 8\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_postfix_updates_sequence_eager_arguments() {
    let source = r#"
let pack(a: Int, b: Int, c: Int, d: Int): Int { a * 1000 + b * 100 + c * 10 + d }
let observe(log: StringBuilder, x: Int): Int { log.append("${x}"); x }
export let check(log: StringBuilder, enabled: Boolean): Int {
  var n = 2;
  var value = 0;
  if (enabled) {
    value = pack(observe(log, n), n++, n--, n);
  }
  value * 10 + n
}
export let pair(): Int {
  var n = 2;
  let packed = pack(n, n++, n++, n);
  packed * 10 + n
}
test("postfix updates preserve operand order and branch scope") {
  let log = new StringBuilder();
  assert(check(log, false) == 2);
  assert(check(log, true) == 22322);
  assert(log.toString() == "2");
  assert(pair() == 22344);
}
"#;
    with_library("elixir-postfix", &[("postfix.temper", source)], |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        let branch = text.split_once("if enabled do").unwrap().1;
        let (before, after) = branch.split_once("observe(state, log, n)").unwrap();
        assert!(!before.contains("temper_wrap("), "{text}");
        let args = after.split_once("pack(").unwrap().0;
        assert_eq!(args.matches("temper_wrap(").count(), 2, "{text}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_postfix_updates_respect_short_circuiting() {
    let source = r#"
let observe(log: StringBuilder, x: Int): Int { log.append("${x}"); x }
export let gated(enabled: Boolean): Int {
  var i = 0;
  let hit = enabled && i++ == 0;
  if (hit) { i } else { i + 10 }
}
test("a skipped increment does not change the result or the counter") {
  assert(gated(false) == 10);
  assert(gated(true) == 1);
}
export let either(skip: Boolean, log: StringBuilder): Int {
  var i = 0;
  let hit = i++ == 0 && (skip || observe(log, i++) == 1);
  if (hit) { i } else { i + 10 }
}
test("short circuit observes effects only on the selected path") {
  let log = new StringBuilder();
  assert(either(true, log) == 1);
  assert(either(false, log) == 2);
  assert(log.toString() == "1");
}
"#;
    with_library(
        "elixir-short-circuit",
        &[("conditions.temper", source)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 4 of 4\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_named_loop_helpers_keep_receiver_scope_and_avoid_collisions() {
    let source = r#"
export let countLoop(i: Int, stop: Int): Int { i + stop }

export let count(stop: Int): Int {
  var i = 0;
  while (i < stop) { i += 1; }
  while (i < stop + 2) { i += 1; }
  i
}
export class Limit(public maximum: Int) {
  public advance(start: Int): Int {
    var i = start;
    while (i < this.maximum) { i += 1; }
    i
  }
}

export let remember(xs: List<Int>, stop: Int, offset: Int): Int {
  var total = 0;
  var i = 0;
  while (i < stop) {
    let ys = xs.map { (x: Int): Int => x + offset };
    total += ys[0];
    i += 1;
  }
  total
}

test("private loops preserve user names, receiver and callback scope") {
  assert(countLoop(2, 3) == 5);
  assert(count(4) == 6);
  assert(new Limit(3).advance(1) == 3);
  assert(new Limit(3).advance(5) == 5);
  assert(remember([2], 4, 1) == 12);
  assert(remember([2], 0, 1) == 0);
}
"#;
    with_library(
        "elixir-loop-helpers",
        &[("helpers.temper", source)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            for signature in [
                "def count_loop(i, stop)",
                "defp count_loop_2(i, stop)",
                "defp count_loop_3(i, stop)",
                "defp advance_loop(i, limit)",
                "defp remember_loop({total, i}, stop, xs, offset)",
            ] {
                assert!(text.contains(signature), "{signature} missing in {text}");
            }
            assert!(!text.contains("temper_recur."), "{text}");
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_discarded_assignments_keep_nested_loop_outputs() {
    let source = r#"
export let nested(enabled: Boolean, log: StringBuilder): Int {
  var count: Int;
  count = 1;
  do {
    var i = 0;
    while (i < 3) {
      if (enabled) {
        (count = count + i) orelse panic();
      }
      i += 1;
    }
    log.append("done");
  }
  count
}
test("outer state and selected assignments survive a nested loop") {
  let log = new StringBuilder();
  let yes = nested(true, log);
  let no = nested(false, log);
  assert(yes == 4);
  assert(no == 1);
  assert(log.toString() == "donedone");
}
"#;
    with_library(
        "elixir-discarded-assignment",
        &[("binding.temper", source)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert!(!text.contains("count = nil"), "{text}");
            assert!(text.contains("{count, _, state} = nested_loop("), "{text}");
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_ascii_comparison_requires_exact_loop_and_bounded_literal_targets() {
    let compare = r#"
let compare(text: String, pattern: String): Boolean {
  var i = String.begin;
  var j = String.begin;
  var ok = true;
  while (ok && pattern.hasIndex(j) && text.hasIndex(i)) {
    let c = text[i];
    let upper = if (c >= 97 && c <= 122) { c - 32 } else { c };
    ok = upper == pattern[j];
    i = text.next(i);
    j = pattern.next(j);
  }
  ok && !pattern.hasIndex(j) && !text.hasIndex(i)
}
"#;
    let mut source = format!(
        r#"{compare}
export let token(text: String): Boolean {{ compare(text, "AZ-9") }}
export let empty(text: String): Boolean {{ compare(text, "") }}
test("ASCII comparison checks both ends and ignores only ASCII case") {{
  assert(token("az-9"));
  assert(token("AZ-9"));
  assert(!token("az-"));
  assert(!token("az-90"));
  assert(!token("aZ_9"));
  assert(!token("é-9"));
  assert(!token("ＡZ-9"));
  assert(empty(""));
  assert(!empty("a"));
}}
"#
    );
    for (name, from, to) in [
        ("offset", "c - 32", "c - 31"),
        ("range", "c >= 97", "c >= 98"),
        ("tail", "!text.hasIndex(i)", "!text.hasIndex(j)"),
        ("advance", "i = text.next(i)", "i = text.next(j)"),
        ("observed", "let c =", "console.log(text); let c ="),
        ("dynamic", "", ""),
        ("unicode", "", ""),
        ("long", "", ""),
        ("escaped", "", ""),
    ] {
        source.push_str(&compare.replace("compare", name).replace(from, to));
        source.push_str(&format!(
            "export let use{name}(s: String): Boolean {{ {name}(s, \"A\") }}\n"
        ));
    }
    source.push_str(&format!(
        r#"
export let variable(x: String, y: String): Boolean {{ dynamic(x, y) }}
export let other(x: String): Boolean {{ unicode(x, "π") }}
export let wide(x: String): Boolean {{ long(x, "{}") }}
export let capture(): fn (String, String): Boolean {{ escaped }}
"#,
        "A".repeat(65)
    ));
    with_library("elixir-ascii", &[("ascii.temper", &source)], |dir| {
        let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert_eq!(text.matches("String.upcase(").count(), 1, "{text}");
        assert!(
            text.contains(
                "byte_size(text) == byte_size(pattern) and String.upcase(text, :ascii) === pattern"
            ),
            "{text}"
        );
        assert!(text.contains("IO.puts(text)"), "{text}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_body_parameter_guards_skip_only_effect_free_identity_branches() {
    let source = r#"
export let checked(value: String, host: String): String {
  if (host == "old") { console.log(value); value } else { host }
}
export let negated(host: String, value: String): String {
  if (host != "old") { host } else { value }
}
export let wrongInput(host: String, value: String): String {
  if (value == "old") { value } else { host }
}
export let wrongReturn(host: String, value: String): String {
  if (host == "old") { host } else { value }
}
export let noisy(host: String, value: String): String {
  if (host != "old") { console.log(value); host } else { value }
}
export let before(host: String, value: String): String {
  console.log(host);
  if (host != "old") { host } else { value }
}
"#;
    let manifest = r#"[
      {"kind":"plug","module":"Temper.Test.Hit","function":"checked","inputs":["body_params.item","host"],"update":"host"},
      {"kind":"plug","module":"Temper.Test.Not","function":"negated","inputs":["host","body_params.item"],"update":"host"},
      {"kind":"plug","module":"Temper.Test.Cross","function":"negated","inputs":["host","body_params.item"],"update":"method"},
      {"kind":"plug","module":"Temper.Test.Input","function":"wrongInput","inputs":["host","body_params.item"],"update":"host"},
      {"kind":"plug","module":"Temper.Test.Return","function":"wrongReturn","inputs":["host","body_params.item"],"update":"host"},
      {"kind":"plug","module":"Temper.Test.Noisy","function":"noisy","inputs":["host","body_params.item"],"update":"host"},
      {"kind":"plug","module":"Temper.Test.Before","function":"before","inputs":["host","body_params.item"],"update":"host"}
    ]"#;
    with_library(
        "elixir-plug-body-guards",
        &[
            ("guards.temper", source),
            ("elixir.bindings.json", manifest),
        ],
        |dir| {
            let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
            assert_eq!(code, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/bindings.ex"))
                    .unwrap();
            for (name, guarded) in [
                ("Hit", true),
                ("Not", true),
                ("Cross", false),
                ("Input", false),
                ("Return", false),
                ("Noisy", false),
                ("Before", false),
            ] {
                let module = text
                    .split_once(&format!("defmodule Temper.Test.{name} do"))
                    .unwrap()
                    .1
                    .split_once("\nend")
                    .unwrap()
                    .0;
                let prefix = if guarded {
                    r#"%Plug.Conn{host: "old", body_params:"#
                } else {
                    "%Plug.Conn{body_params:"
                };
                assert!(module.contains(prefix), "{name} {module}");
                assert!(
                    module.contains("if String.valid?(value)") && module.contains("Temper.A."),
                    "{module}"
                );
            }
            assert!(
                text.contains("Temper.A.checked(value, conn.host)"),
                "{text}"
            );
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_checks_connection_exception_owners_before_emitting_templates() {
    let manifest = r#"[
      {"kind":"connection_struct","module":"Temper.Conn","unfetched":"Temper.Marker",
       "errors":{"Plug.Conn.InvalidQueryError":"Temper.Failure"}},
      {"kind":"exception","module":"Temper.Failure","function":"failure"}
    ]"#;
    with_library(
        "elixir-connection-errors",
        &[
            (
                "failure.temper",
                r#"export let failure(): String { "invalid" }"#,
            ),
            ("elixir.bindings.json", manifest),
        ],
        |dir| {
            for (input, expected) in [
                (
                    manifest.to_owned(),
                    "requires an exception binding with status 400 in Temper.Failure",
                ),
                (
                    manifest.replace("InvalidQueryError", "OtherError"),
                    "unknown connection_struct exception Plug.Conn.OtherError",
                ),
                (
                    manifest.replacen("Temper.Failure", "Temper.Missing", 1),
                    "requires an exception binding with status 400 in Temper.Missing",
                ),
                // A message-only exception is accepted for header errors. Continue to
                // the independent validation of the incomplete connection module.
                (
                    manifest.replace("InvalidQueryError", "InvalidHeaderError"),
                    "connection_struct requires assign/3",
                ),
            ] {
                fs::write(Path::new(dir).join("elixir.bindings.json"), input).unwrap();
                let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
                assert_ne!(code, 0, "{expected}");
                assert!(
                    format!("{out}{err}").contains(expected),
                    "{expected}: {out}{err}"
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_plug_binding_contracts() {
    let config = r#"[{"kind":"plug","module":"Temper.Demo.Stop","function":"stop","inputs":["halted"],"update":"halted"}]"#;
    let valid = "export let stop(value: Boolean): Boolean { !value }";
    with_library(
        "elixir-plug-boundary",
        &[("stop.temper", valid), ("elixir.bindings.json", config)],
        |dir| {
            let build = || tempest(&["build", "-b", "elixir", "-w", dir]);
            let (code, out, err) = build();
            assert_eq!(code, 0, "{out}{err}");
            let path = Path::new(dir);
            let generated =
                fs::read_to_string(path.join("temper.out/elixir/a/lib/bindings.ex")).unwrap();
            assert!(generated.contains("@behaviour Plug"));
            assert!(generated.contains("%{conn | halted: Temper.A.stop(conn.halted)}"));
            for (manifest, source, message) in [
                (
                    config.replace("Temper.Demo.Stop", "Bad;code"),
                    valid,
                    "invalid, conflicting",
                ),
                (
                    config.replace("halted", "unknown"),
                    valid,
                    "unsupported Plug.Conn field",
                ),
                (
                    config.replace("halted", "method"),
                    valid,
                    "incompatible input type",
                ),
                (
                    config.replace("stop", "missing"),
                    valid,
                    "expected an exported",
                ),
                (
                    config.replace("halted\"]", "halted\",\"port\"]"),
                    valid,
                    "expected 1 inputs",
                ),
                (
                    config.to_owned(),
                    "export let stop(value: Boolean): String { value.toString() }",
                    "incompatible result type",
                ),
                (
                    config.to_owned(),
                    "export class Box(public var flag: Boolean) {}\nexport let stop(value: Boolean): Boolean { let b = new Box(value); read(b) }\nlet read(b: Box): Boolean { b.flag }",
                    "no mutable heap",
                ),
            ] {
                fs::write(path.join("elixir.bindings.json"), manifest).unwrap();
                fs::write(path.join("stop.temper"), source).unwrap();
                let (code, out, err) = build();
                assert_ne!(code, 0, "{message}");
                assert!(
                    format!("{out}{err}").contains(message),
                    "{message}: {out}{err}"
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_rejects_invalid_header_bindings() {
    let source = "export let count(headers: List<Pair<String, Int>>): Int { headers.length }";
    let valid = "export let count(headers: List<Pair<String, String>>): Int { headers.length }";
    let item = r#"{"kind":"conn","module":"Temper.Example.Conn","name":"count_headers","function":"count","inputs":["req_headers"]}"#;
    let prepend = r#"{"kind":"prepend_headers","module":"Temper.Example.Conn","function":"prependHeaders","field":"req_headers"}"#;
    let headers = include_str!("../../temper-be-elixir/examples/plug/src/headers.temper");
    let reversed = headers
        .replace("incoming.toListBuilder()", "current.toListBuilder()")
        .replace("addAll(current)", "addAll(incoming)");
    let put = prepend
        .replace("prepend_headers", "put_header")
        .replace("prependHeaders", "putHeader");
    let response = r#"{"kind":"response_header","module":"Temper.Example.Conn","function":"contentType","name":"put_resp_content_type","header":"content-type","default":"utf-8"}"#;
    let setter = put.replace("req_headers", "resp_headers");
    let checked = setter.replace(
        r#""field""#,
        r#""checks":{"key":"invalidHeaderKey","value":"invalidHeaderValue"},"field""#,
    );
    let duplicate = headers.replace(r#"key.indexOf(":")"#, r#"key.indexOf("\n")"#);
    let private = headers.replace("export let invalidHeaderValue", "let invalidHeaderValue");
    let update = put
        .replace("put_header", "update_header")
        .replace("putHeader", "updatedHeaderValue");
    let conflict = r#"{"kind":"conn","module":"Temper.Example.Conn","name":"merge_req_headers","function":"getHeader","inputs":["req_headers","arg"]}"#;
    let fake = "export let putHeader(headers: List<Pair<String, String>>, key: String, value: String): List<Pair<String, String>> { headers }";
    let repeated = headers.replace("addAll(current)", "addAll(incoming)");
    with_library("elixir-header-contracts", &[], |dir| {
        for (declaration, fields, expected) in [
            (
                headers,
                checked.replace("resp_headers", "req_headers"),
                "header checks require resp_headers",
            ),
            (
                headers,
                checked.replace("invalidHeaderKey", "invalidHeaderValue"),
                "search its argument for exactly",
            ),
            (
                duplicate.as_str(),
                checked.clone(),
                "search its argument for exactly",
            ),
            (
                private.as_str(),
                checked.clone(),
                "search its argument for exactly",
            ),
            (
                source,
                item.to_owned(),
                "requires List<Pair<String, String>>",
            ),
            (
                headers,
                prepend.replace("req_headers", "private"),
                "expected req_headers or resp_headers",
            ),
            (
                reversed.as_str(),
                prepend.to_owned(),
                "expected incoming ++ current",
            ),
            (
                repeated.as_str(),
                prepend.to_owned(),
                "expected incoming ++ current",
            ),
            (headers, response.to_owned(), "requires put_header"),
            (
                headers,
                format!("{put},{response}"),
                "requires put_header for resp_headers",
            ),
            (
                headers,
                response.replace("content-type", "X:bad"),
                "lowercase HTTP header token",
            ),
            (
                headers,
                response.replace("contentType", "putHeader"),
                "expected (String, String?)",
            ),
            (
                headers,
                format!(
                    "{setter},{response},{}",
                    conflict.replace("merge_req_headers", "put_resp_content_type")
                ),
                "put_resp_content_type/2",
            ),
            (headers, update.clone(), "requires put_header"),
            (
                headers,
                update.replace("updatedHeaderValue", "getHeader"),
                "String to String callback",
            ),
            (fake, put.clone(), "expected first-match replacement"),
            (headers, format!("{put},{conflict}"), "duplicate definition"),
            (valid, format!("{item},{item}"), "duplicate definition"),
            (
                valid,
                item.replace('}', r#","update":"req_headers"}"#),
                "update requires List<Pair<String, String>>",
            ),
            (
                valid,
                item.replace('}', r#","update":"halted"}"#),
                "halted update requires Boolean",
            ),
            (
                valid,
                item.replace('}', r#","update":"state"}"#),
                "unsupported connection update",
            ),
            (
                valid,
                item.replace("count_headers", "end"),
                "invalid Elixir function name",
            ),
            (
                valid,
                item.replace("req_headers", "arg"),
                "arg requires a String",
            ),
        ] {
            fs::write(Path::new(dir).join("headers.temper"), declaration).unwrap();
            fs::write(
                Path::new(dir).join("elixir.bindings.json"),
                format!("[{fields}]"),
            )
            .unwrap();
            let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
            assert_ne!(code, 0);
            assert!(
                format!("{out}{err}").contains(expected),
                "{expected}: {out}{err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_integer_bounds_stay_in_the_proving_arm() {
    let source = r#"
export let down(n: Int, retry: Boolean): Int {
  if (n <= 0) { 0 } else { if (retry) { n - 1 } else { n } }
}
export let up(w: Int64): Int64 { if (0i64 >= w) { 7i64 + w } else { w } }
export let edges(x: Int): Int {
  if (x < 2147483647) { x + 1 } else { x + 1 }
}
export let loose(y: Int): Int { if (y <= 2147483647) { y + 1 } else { y } }
export let dynamic(k: Int, step: Int): Int { if (k > 0) { k - step } else { k } }
export let changed(start: Int, replacement: Int): Int {
  var current = start;
  if (current > 0) {
    current = replacement;
    current - 1
  } else { current }
}
export let joined(j: Int): Int {
  var result = 0;
  if (j > 0) { result = j - 2; }
  result + (j - 3)
}
test("bounded and potentially overflowing offsets") {
  let min = 1 << 31;
  assert(down(1, true) == 0);
  assert(down(min, true) == 0);
  assert(up(0i64) == 7i64);
  assert(up(1i64 << 63) == (1i64 << 63) + 7i64);
  assert(edges(2147483646) == 2147483647);
  assert(edges(2147483647) == min);
  assert(loose(2147483647) == min);
  assert(dynamic(1, min) == min + 1);
  assert(changed(1, min) == 2147483647);
  assert(joined(min) == 2147483645);
}
"#;
    with_library("elixir-bounds", &[("bounds.temper", source)], |dir| {
        let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(status, 0, "{out}{err}");
        let code =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        for expr in ["(n - 1)", "(7 + w)", "(j - 2)"] {
            assert!(
                code.contains(expr) && !code.contains(&format!("temper_wrap({expr},")),
                "{code}"
            );
        }
        assert_eq!(
            code.matches("temper_wrap((x + 1), 32)").count(),
            1,
            "{code}"
        );
        for expr in ["y + 1", "k - step", "current - 1", "j - 3"] {
            assert!(
                code.contains(&format!("temper_wrap(({expr}), 32)")),
                "{code}"
            );
        }
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (status, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(status, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_literal_divisors_keep_only_required_checks() {
    let source = r#"
export let millis(n: Int64): Int64 { n / 1000i64 }
export let half(n: Int): Int { n / -2 }
export let negate(n: Int): Int { n / -1 }
export let negateWide(n: Int64): Int64 { n / -1i64 }
export let residue(n: Int): Int { n % 3 }
export let dynamic(n: Int, d: Int): Int { n / d orelse 99 }
test("signed division truncates and preserves fixed width") {
  assert(millis(-1999i64) == -1i64);
  assert(half((1 << 31)) == 1073741824);
  assert(negate((1 << 31)) == (1 << 31));
  assert(negateWide(1i64 << 63) == (1i64 << 63));
  assert(residue(-4) == -1);
  assert(dynamic(10, 0) == 99);
  assert(dynamic((1 << 31), -1) == (1 << 31));
}
"#;
    with_library("elixir-div", &[("div.temper", source)], |dir| {
        let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(status, 0, "{out}{err}");
        let code =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        for body in [
            "div(n, 1000)",
            "div(n, -2)",
            "rem(n, 3)",
            "temper_wrap(div(n, -1), 32)",
            "temper_wrap(div(n, -1), 64)",
        ] {
            assert!(code.contains(&format!("\n    {body}\n")), "{code}");
        }
        assert!(code.contains("div(n, d) rescue ArithmeticError"), "{code}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (status, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(status, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_comparisons_and_fixed_width_bits() {
    let source = r#"
export let compare(a: Float64, b: Float64): Int { a <=> b }
export let less(a: Float64, b: Float64): Boolean { a < b }
export let same(a: Float64, b: Float64): Boolean { a == b }
export let shift(a: Int64, n: Int): Int64 { a >>> n }
export let bits(a: Int, b: Int): Int { ((a & b) | (~a)) ^ b }
test("total ordering of finite floats") {
  assert(compare(-0.0, 0.0) == -1);
  assert(compare(0.0, -0.0) == 1);
  assert(compare(-0.0, -0.0) == 0);
  assert(less(-0.0, 0.0));
  assert(!same(-0.0, 0.0));
  assert(same(2.5, 2.5));
  assert((false <=> true) == -1);
}
test("shift distances wrap and results stay signed") {
  assert(shift(-1i64, 64) == -1i64);
  assert(shift(-1i64, -1) == 1i64);
  assert(shift(-1i64, 1) == 9223372036854775807i64);
  assert((-7 >> 1) == -4);
  assert((-1 >>> 32) == -1);
  assert((-1 >>> 1) == 2147483647);
  assert((1 << 33) == 2);
  assert((1 << 31) == -2147483648);
  assert((1i64 << 63) < 0i64);
  assert(bits(5, 3) == -8);
}
"#;
    with_library("elixir-bits", &[("ops.temper", source)], |dir| {
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 4 of 4\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_lists_join_and_reduce_in_source_order() {
    let source = r#"
export let digits(xs: List<Int>): Int {
  xs.reduce { (total: Int, digit: Int): Int => 10 * total + digit }
}
export let labels(xs: List<Int>, sep: String): String {
  xs.join(sep) { (n: Int): String => n.toString() }
}
test("reduce starts with the first element") {
  assert(digits([1, 2, 3]) == 123);
  assert(digits([7]) == 7);
}
test("join inserts separators only between items") {
  assert(labels([3, 2, 1], " / ") == "3 / 2 / 1");
  let empty: List<Int> = [];
  assert(labels(empty, "-") == "");
}
"#;
    with_library("elixir-join", &[("lists.temper", source)], |dir| {
        let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(
            text.contains("Enum.reduce(xs, fn digit, total ->"),
            "{text}"
        );
        assert!(text.contains("Enum.map_join(xs, sep, fn n ->"), "{text}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 4 of 4\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_function_interfaces_keep_native_closures_and_static_captures() {
    let source = r#"export @fun interface Transform<T>(input: T): T;
export let twice<T>(op: Transform<T>): Transform<T> {
  fn (x: T): T { op(op(x)) }
}
export let wrap(f: fn (Int): Int): Transform<Int> { f }
export let unwrap(f: Transform<Int>): fn (Int): Int { f }
export class Scaler {
  public static triple(n: Int): Int { n * 3 }
}
export class Pipeline(public step: Transform<Int>) {
  public run(x: Int): Int { step(x) }
}
export let pipeline(): Pipeline { new Pipeline(twice<Int>(Scaler.triple)) }
"#;
    let tests = r#"test("function values") {
  let add = wrap(fn (n: Int): Int { n + 1 });
  assert(unwrap(twice<Int>(add))(4) == 6);
  assert(pipeline().run(2) == 18);
}
"#;
    with_library(
        "elixir-fun-interface",
        &[("main.temper", source), ("check.test.temper", tests)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let root = Path::new(dir).join("temper.out/elixir/a");
            let text = fs::read_to_string(root.join("lib/main.ex")).unwrap();
            assert!(!text.contains("defprotocol"));
            assert!(text.contains("op.(op.(x))"));
            assert!(text.contains("Pipeline.new(twice(&Scaler.triple/1))"));
            let test = fs::read_to_string(root.join("test/main_test.exs")).unwrap();
            assert!(test.contains("alias Temper.A.Pipeline"), "{test}");
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_generator_steps_share_writes_and_stay_done() {
    let Some(_) = temper_be_testkit::tool("ELIXIR", "elixir") else {
        return;
    };
    let source = r#"let start(make: fn (): SafeGenerator<Int>): SafeGenerator<Int> { make() }
let steps(log: ListBuilder<Int>): SafeGenerator<Int> {
  start { (): GeneratorResult<Int> extends GeneratorFn =>
    log.add(10);
    yield(log.length);
    log.add(20);
    yield(log.length);
    log.add(30);
  }
}
let read(g: SafeGenerator<Int>): Int {
  let r = g.nextSafe();
  if (r is ValueResult<Int>) { r.value } else { -1 }
}
test("lazy steps see caller writes and exhaustion is permanent") {
  let log = new ListBuilder<Int>();
  let first = steps(log);
  let alias = first;
  let other = steps(log);
  assert(log.length == 0);
  assert(read(first) == 1);
  log.add(42);
  assert(read(other) == 3);
  assert(read(alias) == 4);
  assert(read(first) == -1);
  assert(read(alias) == -1);
  assert(read(other) == 6);
  assert(log.join(",") { (i: Int): String => i.toString() } == "10,42,10,20,30,20");
}
"#;
    with_library("elixir-generator", &[("main.temper", source)], |dir| {
        let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_counter_factories_preserve_shared_and_independent_writes() {
    let source = r#"@fun interface Counter(): Int;
let makeCounter(start: Int): Counter {
  var count = start;
  fn (): Int { count += 1; count }
}
class Button(public onPress: Counter) {
  public press(): Int { onPress() }
}
let invoke(f: Counter): Int { f() }
test("independent factories and aliases") {
  let first = makeCounter(10);
  let alias = first;
  let second = makeCounter(0);
  let button = new Button(first);
  first();
  assert(alias() == 12);
  assert(second() == 1);
  assert(button.press() == 13);
  assert(invoke(first) * 100 + first() == 1415);
}
test("shared writes") {
  var n = 0;
  let peek: Counter = fn (): Int { n };
  let next: Counter = fn (): Int { n += 1; n };
  n = 4;
  assert(peek() == 4);
  assert(n * 100 + next() == 405);
  assert(n == 5);
  assert(peek() == 5);
}
test("loop closures") {
  let fs = new ListBuilder<Counter>();
  for (var i = 0; i < 3; i += 1) {
    var k = i * 10;
    fs.add(fn (): Int { k += 1; k });
  }
  assert(fs[0]() == 1);
  assert(fs[2]() == 21);
  assert(fs[0]() == 2);
  assert(fs[1]() == 11);
}
@fun interface Change(delta: Int): Int;
test("siblings commit conditional writes before early returns") {
  var state = 4;
  let change: Change = fn (delta: Int): Int {
    if (delta < 0) { state = 0; return -1; }
    state += delta;
    state
  };
  let peek: Counter = fn (): Int { state };
  assert(change(3) == 7);
  assert(peek() == 7);
  assert(change(-2) == -1);
  assert(peek() == 0);
  assert(change(10) == 10);
  assert(state == 10);
}
test("join threads callback state and evaluates the separator once") {
  let step = makeCounter(0);
  let items: List<Int> = [1, 2, 3];
  let text = items.join("${step()}") { (item: Int): String => "${item}:${step()}" };
  assert(text == "1:212:313:4");
  let empty: List<Int> = [];
  let nothing = empty.join("${step()}") { (item: Int): String => "${item}:${step()}" };
  assert(nothing == "");
  assert(step() == 6);
}
@fun interface Setter(n: Int): Int;
test("a write-only capture still reserves the state name") {
  var state = 1;
  let set: Setter = fn (n: Int): Int { state = n; n };
  assert(set(6) == 6);
  assert(state == 6);
}
"#;
    with_library("elixir-counter", &[("main.temper", source)], |dir| {
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 12 of 12\n"), "{out}{err}");
        }
        // A plain reference also used as Counter still has arity zero.
        fs::write(
            Path::new(dir).join("main.temper"),
            r#"@fun interface Counter(): Int;
let makeCounter(start: Int): Counter {
  var count = start;
  fn (): Int { count += 1; count }
}
let one(): Int { 1 }
let call(c: Counter): Int { c() }
console.log("${call(makeCounter(3))} ${call(one)}");
"#,
        )
        .unwrap();
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_ne!(code, 0);
        assert!(
            format!("{out}{err}").contains("reassigned or recursive binding"),
            "{out}{err}"
        );
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_escaping_callbacks_capture_only_stable_values() {
    let source = r#"
export let offset(base: Int): fn (Int): Int {
  fn (n: Int): Int {
    if (n < 0) { return base; }
    base + n
  }
}
export let after(base: Int, n: Int): Int {
  let f = offset(base);
  f(n) + 1
}
test("return stays inside the callback") {
  assert(after(7, -3) == 8);
  assert(after(10, 4) == 15);
}
"#;
    with_library("elixir-closure", &[("closure.temper", source)], |dir| {
        let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(text.contains("fn n ->") && text.contains("f.(n)"), "{text}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
        fs::write(
            Path::new(dir).join("closure.temper"),
            r#"
export let changed(): Int {
  var base = 1;
  let f: fn (Int): Int = fn (n: Int): Int { n + base };
  base = 4;
  f(2)
}
test("captured binding observes later assignments") { assert(changed() == 6); }
"#,
        )
        .unwrap();
        let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp"]);
        assert_eq!(code, 0, "{out}{err}");
        let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_ne!(code, 0);
        assert!(
            format!("{out}{err}").contains("reassigned or recursive binding"),
            "{out}{err}"
        );
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_protocol_defaults_call_overrides_with_current_state() {
    let source = r#"let increment(n: Int): Int { n + 1 }
export interface Tick {
  public get value(): Int;
  public set value(n: Int): Void;
  public next(): Int { increment(value) }
  public step(): Int {
    value = next();
    value
  }
}
export class Counter(public var value: Int) extends Tick {}
export class Double(public var value: Int) extends Tick {
  public next(): Int { value + 2 }
}
export let run(obj: Tick): Int { obj.step() }
"#;
    let tests = r#"test("default calls override") {
  let c = new Counter(2);
  assert(run(c) == 3);
  assert(run(c) == 4);
  let d = new Double(2);
  assert(run(d) == 4);
  assert(d.value == 4);
}
"#;
    with_library(
        "elixir-protocol-default",
        &[("main.temper", source), ("a.test.temper", tests)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert_eq!(text.matches("defmodule Tick.Defaults do").count(), 1);
            assert!(text.contains("Tick.next(tick, state)"));
            assert!(text.contains("Tick.Defaults.next(state, receiver)"));
            assert!(text.contains("Double.next(state, receiver)"));
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_protocols_inherit_effects_and_identity_once_per_ancestor() {
    let source = r#"export interface Reader<T> { public get value(): T; }
export interface Left extends Reader<Int> {}
export interface Right extends Reader<Int> { public bump(): Void; }
export interface Both extends Left & Right {}
export class Box(public var value: Int) extends Both {
  public bump(): Void { value = value + 1; }
}
export let advance(obj: Both): Int {
  obj.bump();
  obj.value
}
export class Frozen(public value: Int) extends Left {}
export let same(a: Reader<Int>?, b: Reader<Int>?): Boolean { a == b }
"#;
    let tests = r#"test("diamond inheritance") {
  let box = new Box(4);
  assert(advance(box) == 5);
  assert(box.value == 5);
  let x = new Frozen(1);
  assert(same(x, x));
  assert(!same(x, new Frozen(1)));
}
"#;
    with_library(
        "elixir-protocol-diamond",
        &[("main.temper", source), ("a.test.temper", tests)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert_eq!(text.matches("defimpl Reader, for: Box do").count(), 1);
            assert!(!text.contains("defprotocol Both"));
            assert!(text.contains("Right.bump(obj, state)"));
            assert!(text.contains("Reader.value(obj, state)"));
            assert!(text.contains("%__MODULE__{temper_id: make_ref(), value: value}"));
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_protocol_cast_evaluates_the_operand_once() {
    let source = r#"
export interface Formatter { public format(key: String): String; }
class Label extends Formatter {
  public format(key: String): String { "label:${key}" }
}
let observe(x: AnyValue?): AnyValue? { console.log("once"); x }
export let accepts(value: AnyValue?): Boolean { value is Formatter }
export let attempt(value: AnyValue?): String {
  (observe(value) as Formatter).format("id") orelse "missing"
}
console.log("${accepts(new Label())} ${accepts(null)} ${accepts(42)}");
console.log(attempt(new Label()));
console.log(attempt(null));
"#;
    with_library("elixir-protocol-cast", &[("main.temper", source)], |dir| {
        for backend in ["interp", "elixir"] {
            if backend == "elixir" && temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
                continue;
            }
            let (code, out, err) = tempest(&["run", "-w", dir, "--library", "a", "-b", backend]);
            assert_eq!(code, 0, "{out}{err}");
            assert_eq!(out, "true false false\nonce\nlabel:id\nonce\nmissing\n");
            assert!(err.is_empty(), "{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_protocols_allow_exunit_implementations() {
    let source = r#"export interface Formatter { public format(key: String): String; }
export let render(value: Formatter): String { value.format("id") }
export let accepts(value: AnyValue?): Boolean { value is Formatter }
export let attempt(value: AnyValue?): String {
  (value as Formatter).format("id") orelse "missing"
}
"#;
    let tests = r#"interface TestFormatter extends Formatter {}
class Stub extends TestFormatter {
  public format(key: String): String { "test:${key}" }
}
test("test double") {
  assert(render(new Stub()) == "test:id");
  assert(accepts(new Stub()));
  assert(!accepts(null));
  assert(!accepts("stub"));
  assert(attempt(new Stub()) == "test:id");
  assert(attempt(null) == "missing");
  assert(attempt(42) == "missing");
}
"#;
    with_library(
        "elixir-protocol-double",
        &[("main.temper", source), ("a.test.temper", tests)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let root = Path::new(dir).join("temper.out/elixir/a");
            let mix = fs::read_to_string(root.join("mix.exs")).unwrap();
            assert!(mix.contains("consolidate_protocols: Mix.env() != :test"));
            let exunit = fs::read_to_string(root.join("test/main_test.exs")).unwrap();
            assert!(exunit.contains("defimpl Formatter, for: Stub do"));
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_protocols_preserve_receiver_order_and_mixed_effects() {
    let source = r#"export interface Step {
  public applyTo(delta: Int): Int;
}
export class Counter(public var count: Int) extends Step {
  public applyTo(delta: Int): Int {
    count = count + delta;
    count
  }
}
export class Offset(public base: Int) extends Step {
  public applyTo(delta: Int): Int { base + delta }
}
export let runStep(step: Step, delta: Int): Int {
  step.applyTo(delta)
}
export let touch(counter: Counter): Step {
  counter.applyTo(1);
  counter
}
export let ordered(counter: Counter): Int {
  touch(counter).applyTo(counter.applyTo(2))
}
export interface Readable {
  public get number(): Int;
}
export interface Writable {
  public get number(): Int;
  public set number(value: Int): Void;
}
export class Frozen(public number: Int) extends Readable {}
export class Cell(public var number: Int) extends Readable & Writable {}
export let bump(cell: Cell, writer: Writable): Int {
  let initial = cell.number;
  writer.number = initial + 1;
  cell.number
}
export let readNumber(obj: Readable): Int { obj.number }
"#;
    let tests = r#"test("mixed protocol") {
  let counter = new Counter(0);
  assert(ordered(counter) == 6);
  assert(counter.count == 6);
  assert(runStep(new Offset(7), 2) == 9);
  assert(runStep(counter, 1) == 7);
  assert(runStep(counter, 1) == 8);
  assert(counter.count == 8);
}
test("field overrides") {
  let cell = new Cell(1);
  assert(bump(cell, cell) == 2);
  assert(readNumber(cell) == 2);
  assert(readNumber(new Frozen(4)) == 4);
}
"#;
    with_library(
        "elixir-protocols",
        &[("main.temper", source), ("check.test.temper", tests)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            let mix =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/mix.exs")).unwrap();
            assert!(!mix.contains("consolidate_protocols"));
            assert!(text.contains("defprotocol Step do"));
            assert!(text.contains("def number(receiver, state), do: {receiver.number, state}"));
            assert!(text.contains(
                "def number(receiver, state, arg1), do: Cell.number(state, receiver, arg1)"
            ));
            assert!(text.contains("Writable.number(writer, state,"));
            assert!(text.contains("defimpl Step, for: Counter do"));
            assert!(text.contains(
                "def apply_to(receiver, state, arg1), do: Counter.apply_to(state, receiver, arg1)"
            ));
            assert!(text.contains(
                "def apply_to(receiver, state, arg1), do: {Offset.apply_to(receiver, arg1), state}"
            ));
            assert_eq!(text.matches("= touch(state, counter)").count(), 1);
            assert!(text.contains("Step.apply_to(touch, state, apply_to)"));
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 4 of 4\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_split_join_fuses_only_unshared_literal_identity_transforms() {
    let source = r#"
export let replacePairs(text: String, sep: String): String {
  text.split("aa").join(sep) { (part: String): String => part }
}
export let dynamic(text: String, pattern: String): String {
  text.split(pattern).join("-") { (part: String): String => part }
}
export let scalars(text: String): String {
  text.split("").join("-") { (part: String): String => part }
}
export let captured(text: String): String {
  text.split("/").join("-") { (part: String): String => text }
}
export let observed(text: String, visit: fn (String): Void): String {
  text.split("/").join("-") { (part: String): String =>
    visit(part);
    part
  }
}
export let shared(text: String): String {
  let parts = text.split("/");
  let joined = parts.join("-") { (part: String): String => part };
  "${joined}:${parts.length}"
}
export let mark(log: StringBuilder, word: String): String {
  log.append(word);
  word
}
export let ordered(log: StringBuilder): String {
  mark(log, "πaπ").split("π").join(mark(log, "!")) { (part: String): String => part }
}
test("replacement preserves empty segments, nonoverlap and source order") {
  assert(replacePairs("aaaaa", "π") == "ππa");
  assert(replacePairs("aaxaaaa", "-") == "-x--");
  assert(replacePairs("", "x") == "");
  assert(dynamic("x/y", "/") == "x-y");
  assert(dynamic("🐙π", "") == "🐙-π");
  assert(scalars("é") == "e-́");
  assert(captured("x/y") == "x/y-x/y");
  assert(shared("/x/") == "-x-:3");
  let log = new StringBuilder();
  let result = ordered(log);
  assert(result == "!a!");
  assert(log.toString() == "πaπ!");
}
"#;
    with_library("elixir-replacement", &[("replace.temper", source)], |dir| {
        let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(status, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert_eq!(text.matches(":binary.replace(").count(), 2, "{text}");
        assert!(
            text.contains(r#":binary.replace(text, "aa", sep, [:global])"#),
            "{text}"
        );
        assert_eq!(text.matches("Enum.map_join(").count(), 5, "{text}");
        assert!(text.contains("visit.(part)"), "{text}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (status, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(status, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_split_fuses_only_pure_nonempty_element_filters() {
    let source = r#"
export let parts(text: String, delimiter: String): List<String> {
  text.split(delimiter).filter { (part: String): Boolean => !part.isEmpty }
}
export let emptyParts(text: String): List<String> {
  text.split(",").filter { (part: String): Boolean => part.isEmpty }
}
export let captured(text: String): List<String> {
  text.split(",").filter { (part: String): Boolean => !text.isEmpty }
}
export let observed(text: String, visit: fn (String): Void): List<String> {
  text.split(",").filter { (part: String): Boolean =>
    visit(part);
    !part.isEmpty
  }
}
test("nonempty segments preserve whitespace, repeated delimiters and scalar splitting") {
  let words = parts("::x:::: ::π::", "::");
  assert(words.length == 3);
  assert(words[1] == " ");
  assert(words[2] == "π");
  assert(parts("é🐙", "").length == 3);
  assert(parts(",,", ",").length == 0);
  assert(parts("", ",").length == 0);
  assert(emptyParts(",x,,").length == 3);
  assert(captured(",x,,").length == 4);
}
"#;
    with_library("elixir-split", &[("split.temper", source)], |dir| {
        let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(status, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert_eq!(text.matches("[:global, :trim_all]").count(), 1, "{text}");
        assert_eq!(text.matches("Enum.filter(").count(), 3, "{text}");
        assert!(text.contains("visit.(part)"), "{text}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (status, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(status, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_literal_affix_requires_same_local_and_scalar_count() {
    let source = r#"
export let exact(s: String): Boolean { s.slice(s.step(s.end, -2), s.end) == "π🐙" }
export let wrongWidth(s: String): Boolean { s.slice(s.step(s.end, -6), s.end) == "π🐙" }
export let otherStart(s: String, t: String): Boolean { s.slice(s.step(t.end, -2), s.end) == "ab" }
export let otherEnd(s: String, t: String): Boolean { s.slice(s.step(s.end, -2), t.end) == "ab" }
export let otherStep(s: String, t: String): Boolean { s.slice(t.step(s.end, -2), s.end) == "ab" }
export let prefix(s: String): Boolean { s.slice(String.begin, s.step(String.begin, 2)) == "π🐙" }
export let wide(s: String): Boolean { s.slice(String.begin, s.step(String.begin, 6)) == "π🐙" }
export let shifted(s: String): Boolean { s.slice(String.begin, s.step(s.end, 2)) == "π🐙" }
export let mixed(s: String, t: String): Boolean { s.slice(String.begin, t.step(String.begin, 2)) == "ab" }
test("affix width is measured in scalars") {
  assert(prefix("π🐙ab"));
  assert(!prefix("π"));
  assert(!wide("π🐙ab"));
  assert(!shifted("π🐙ab"));
  assert(!mixed("ab", "a"));
  assert(exact("abπ🐙"));
  assert(!exact("🐙"));
  assert(!wrongWidth("abπ🐙"));
  assert(!otherStart("zzab", "zz"));
  assert(!otherEnd("zzab", "zz"));
  assert(!otherStep("zzab", "zz"));
}
"#;
    with_library("elixir-suffix", &[("suffix.temper", source)], |dir| {
        let (status, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(status, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert_eq!(text.matches("String.starts_with?(").count(), 1, "{text}");
        assert_eq!(text.matches("String.ends_with?(").count(), 1, "{text}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (status, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(status, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_callback_while_requires_one_update_from_the_current_value() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/body.temper");
    with_library("elixir-while", &[], |dir| {
        for variant in [
            source.replace("pending(current)", "pending(initial)"),
            source.replace("advance(current)", "advance(initial)"),
            source.replace("advance(current)", "advance(advance(current))"),
            source.replace(
                "current = advance(current);",
                "current = advance(current); break;",
            ),
        ] {
            fs::write(Path::new(dir).join("body.temper"), variant).unwrap();
            let (status, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
            assert_eq!(status, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert!(
                !text.contains("read_while(advance.(current), pending, advance)"),
                "{text}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_callback_fold_requires_exact_synchronous_iteration() {
    let source = r#"
let each(values: List<Float64>, f: fn (Float64): Void): Void {
  for (var i = 0; i < values.length; i += 1) { f(values[i]); }
}

export let total(values: List<Float64>): Float64 {
  var sum = 0.0;
  each(values) { x =>
    do {
      let part = x / 2.0;
      sum += part;
    } orelse panic();
  }
  sum
}

let visit(values: List<Int>, consume: fn (Int): Void): Void {
  for (var i = 0; i < values.length; i += 1) { consume(values[i]); }
}
export let digits(values: List<Int>): Int {
  var result = 7;
  visit(values) { x => result = result * 10 + x; }
  result
}
export let divide(values: List<Int>): Int {
  var result = 100;
  visit(values) { x =>
    do {
      let step = result / x;
      result = step;
    } orelse panic();
  }
  result
}
export let retain(values: List<Int>, f: fn (Int): Void): Void {
  visit(values, f);
}
test("sequential folds") {
  assert(total([]) == 0.0);
  assert(total([2.0, 3.0]) == 2.5);
  assert(digits([]) == 7);
  assert(digits([1,2,3]) == 7123);
  assert(divide([]) == 100);
  assert(divide([2,5]) == 10);
}
"#;
    with_library(
        "elixir-callback-reduction",
        &[("main.temper", source)],
        |dir| {
            let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(status, 0, "{out}{err}");
            let root = Path::new(dir);
            let path = root.join("temper.out/elixir/a/lib/main.ex");
            let code = fs::read_to_string(&path).unwrap();
            assert_eq!(code.matches("Enum.reduce(").count(), 3, "{code}");
            assert!(
                code.contains("Enum.reduce(values, 7, fn x, result ->"),
                "{code}"
            );
            assert!(!code.contains("defp each("), "{code}");
            assert!(code.contains("defp visit("), "{code}");
            if let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") {
                let output = Command::new(env!("CARGO_BIN_EXE_temper"))
                    .env("TEMPER_STRICT_WARNINGS", "1")
                    .args(["test", "-w", dir, "-b", "interp", "-b", "elixir"])
                    .output()
                    .unwrap();
                assert!(output.status.success(), "{output:?}");
                assert!(
                    String::from_utf8_lossy(&output.stdout).ends_with("Tests passed: 2 of 2\n"),
                    "{output:?}"
                );
                let probe = Command::new(elixir)
                    .arg("-r")
                    .arg(&path)
                    .arg("-e")
                    .arg(
                        r#"try do
                  Temper.A.divide([5, 0, 2])
                  raise "missed failure"
                rescue
                  e in RuntimeError -> "Temper panic" = Exception.message(e)
                end"#,
                    )
                    .output()
                    .unwrap();
                assert!(probe.status.success(), "{probe:?}");
            }
            // Copy propagation exposes the same direct callback invocation.
            let alias = source.replacen("f(values[i]);", "let saved = f; saved(values[i]);", 1);
            fs::write(root.join("main.temper"), alias).unwrap();
            let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(status, 0, "{out}{err}");
            assert_eq!(fs::read_to_string(&path).unwrap(), code);
            for wrong in [
                source.replacen("i = 0", "i = 1", 1),
                source.replacen("i += 1", "i += 2", 1),
                source.replacen("f(values[i]);", "f(values[i]); f(values[i]);", 1),
                source.replacen("f(values[i]);", "f(values[0]);", 1),
                source
                    .replace("var sum = 0.0;", "var sum = 0.0; var count = 0;")
                    .replace("sum += part;", "count += 1; sum += part;")
                    .replace("  sum\n", "  if (count == 0) { return 0.0; } sum\n"),
            ] {
                fs::write(root.join("main.temper"), &wrong).unwrap();
                let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
                assert!(
                    status != 0 && format!("{out}{err}").contains("capturing a reassigned"),
                    "{wrong}\n{out}{err}"
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_stopping_folds_require_an_immediate_break() {
    let source = r#"
export let prefix(xs: List<Int>, start: Int): Int {
  var sum = start;
  for (let value of xs) {
    if (value < 0) { break; }
    sum = sum + value;
  }
  sum
}
export let skip(xs: List<Int>, start: Int): Int {
  var sum = start;
  for (let value of xs) {
    if (value < 0) { continue; }
    sum = sum + value;
  }
  sum
}
test("break skips the remainder and continue skips one element") {
  assert(prefix([2, -1, 3], 5) == 7);
  assert(skip([2, -1, 3], 5) == 10);
}
"#;
    with_library("elixir-fold-stop", &[("fold.temper", source)], |dir| {
        let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_eq!(code, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert_eq!(text.matches("Enum.reduce_while(").count(), 1, "{text}");
        assert!(
            text.contains("Enum.reduce_while(xs, start, fn value, sum ->"),
            "{text}"
        );
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_integer_parsing_checks_the_entire_input_and_width() {
    let source = r#"
export let parsed(text: String, radix: Int): Int { text.toInt32(radix) orelse 42 }
export let wide(text: String): Int64 { text.toInt64() orelse 42i64 }
test("sign, whitespace and radix") {
  assert(parsed("  +aF  ", 16) == 175);
  assert(parsed(" -101 ", 2) == -5);
  assert(parsed("Z", 36) == 35);
  assert(parsed("12x", 10) == 42);
  assert(parsed("  ", 10) == 42);
  assert(parsed("-", 10) == 42);
  assert(parsed("2", 2) == 42);
  assert(parsed("1", 37) == 42);
}
test("signed integer limits") {
  assert(parsed("-2147483648", 10) == -2147483648);
  assert(parsed("2147483648", 10) == 42);
  assert(parsed("-2147483649", 10) == 42);
  assert(wide("9223372036854775807") == 9223372036854775807i64);
  assert(wide("-9223372036854775808") < 0i64);
  assert(wide("9223372036854775808") == 42i64);
}
"#;
    with_library("elixir-parse", &[("numbers.temper", source)], |dir| {
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 4 of 4\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_pipeline_requires_distinct_opaque_types_and_ordered_dispatch() {
    let binding = r#"{"kind":"plug_run","module":"Temper.Example","function":"dispatch"}"#;
    with_library("elixir-run", &[], |dir| {
        let manifest = Path::new(dir).join("elixir.bindings.json");
        fs::write(&manifest, format!("[{binding}]")).unwrap();
        for signature in [
            "<T>(x: T, items: List<T>, stop: fn (T): Boolean, call: fn (T, T): T)",
            "<T, S>(x: T, items: List<S>, stop: fn (S): Boolean, call: fn (T, S): T)",
            "<T, S>(x: T, items: List<S>, stop: fn (T): Boolean, call: fn (S, T): T)",
            "<T, S>(x: T, items: List<S>, stop: fn (T): Boolean, call: fn (T, S): S)",
        ] {
            fs::write(
                Path::new(dir).join("dispatch.temper"),
                format!("export let dispatch{signature}: T {{ x }}"),
            )
            .unwrap();
            let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
            assert_ne!(code, 0);
            assert!(
                format!("{out}{err}").contains("expected <T, S>"),
                "{out}{err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_float_special_values_parsing_and_tolerances() {
    let source = r#"
export let parsed(text: String): String {
  text.toFloat64().toString() orelse "invalid"
}
export let parseOrZero(text: String): Float64 {
  text.toFloat64() orelse 0.0
}
export let quotient(x: Float64, y: Float64): String {
  (x / y).toString() orelse "invalid"
}
export let rounded(n: Float64): String { n.round().toString() }
test("JSON grammar and non-finite values") {
  assert(parsed("  -2.5E+1  ") == "-25.0");
  assert(parsed("-0") == "-0.0");
  assert(parsed("-1e-400") == "-0.0");
  assert(parsed("1e400") == "Infinity");
  assert(parsed("-Infinity") == "-Infinity");
  assert(parsed("NaN") == "NaN");
  assert(parsed("01") == "invalid");
  assert(parsed("1e") == "invalid");
  assert(parsed("+3") == "invalid");
  assert(parsed(".2") == "invalid");
  assert(parsed("2.") == "invalid");
  assert(parsed("2x") == "invalid");
}
test("non-finite arithmetic, ordering and division by zero") {
  let inf = parseOrZero("Infinity");
  let nan = parseOrZero("NaN");
  assert(nan > inf);
  assert(nan == nan);
  assert(-inf < -1.0);
  assert((inf - inf).toString() == "NaN");
  assert((inf * 0.0).toString() == "NaN");
  assert(quotient(1.0, -inf) == "-0.0");
  assert(quotient(-1.0, 0.0) == "invalid");
  assert(quotient(inf, -0.0) == "invalid");
  assert(nan.toInt32Unsafe() == 0);
  assert(inf.toInt64Unsafe() == 9223372036854775807i64);
}
test("tolerances, signed zero, ties and domains") {
  let x = parseOrZero("1");
  assert(x.near(1.0000000001));
  assert(!x.near(1.01));
  assert(x.near(1.25, 0.0, 0.25));
  assert(x.near(1.25, 0.2));
  assert(rounded(-0.5) == "-0.0");
  assert(rounded(1.5) == "2.0");
  assert(rounded(2.5) == "2.0");
  assert(rounded(-3.5) == "-4.0");
  assert((-x).sqrt().toString() == "NaN");
  assert((x - x).log().toString() == "-Infinity");
  assert((x * 1.0e-16).log1p().near(1.0e-16));
  assert((x * 1.0e-16).expm1().near(1.0e-16));
}
"#;
    if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
        with_library(
            "elixir-float-special",
            &[("numbers.temper", source)],
            |dir| {
                let output = Command::new(env!("CARGO_BIN_EXE_temper"))
                    .env("TEMPER_STRICT_WARNINGS", "1")
                    .args(["test", "-w", dir, "-b", "interp", "-b", "elixir"])
                    .output()
                    .unwrap();
                let out = String::from_utf8_lossy(&output.stdout);
                let err = String::from_utf8_lossy(&output.stderr);
                assert!(output.status.success(), "{out}{err}");
                assert!(out.ends_with("Tests passed: 6 of 6\n"), "{out}{err}");
            },
        );
    }
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_finite_float_formatting_and_conversions() {
    let source = r#"
export let describe(n: Float64): String {
  "${n} ${n.sign()} ${n.toInt32Unsafe()}"
}
test("sign and saturating truncation") {
  assert(describe(-0.0) == "-0.0 -0.0 0");
  assert(describe(0.0) == "0.0 0.0 0");
  assert(describe(-12.75) == "-12.75 -1.0 -12");
  assert(describe(3.0e10) == "3.0e+10 1.0 2147483647");
  assert(describe(-3.0e10) == "-3.0e+10 -1.0 -2147483648");
}
test("shortest mantissas and notation boundaries") {
  assert(describe(1.0e-3) == "0.001 1.0 0");
  assert(describe(1.0e-4) == "1.0e-4 1.0 0");
  assert(describe(1.0e6) == "1000000.0 1.0 1000000");
  assert(describe(1.0e7) == "1.0e+7 1.0 10000000");
  assert(describe(1.25e8) == "1.25e+8 1.0 125000000");
  assert(describe(0.0012345678912345678) == "0.0012345678912345 1.0 0");
  assert(describe(614513489530017.2) == "6.145134895300173e+14 1.0 2147483647");
  assert(describe(-200933452390199.62) == "-2.0093345239019963e+14 -1.0 -2147483648");
  assert(describe(5.0e-324) == "4.9e-324 1.0 0");
}
"#;
    if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
        with_library(
            "elixir-float-conversion",
            &[("numbers.temper", source)],
            |dir| {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 4 of 4\n"), "{out}{err}");
            },
        );
    }
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_sort_compares_right_first_in_bottom_up_merge_order() {
    let source = r#"
export let ordered(items: List<Int>, compare: fn(Int, Int): Int): List<Int> {
  items.sorted(compare)
}
let compare(a: Int, b: Int): Int {
  console.log("${a}:${b}");
  a - b
}
let values = [4, 2, 2, 5, 3];
let result = ordered(values, compare);
console.log(result.join(",") { n => "${n}" });
let builder = values.toListBuilder();
builder.sort(compare);
console.log(builder.join(",") { n => "${n}" });
let none: List<Int> = [];
console.log(ordered(none, compare).length.toString());
console.log(ordered([8], compare)[0].toString());
"#;
    if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
        with_library("elixir-sort-trace", &[("sorting.temper", source)], |dir| {
            let trace = "2:4\n5:2\n2:2\n2:4\n5:4\n3:2\n3:2\n3:4\n2,2,3,4,5\n";
            for backend in ["interp", "elixir"] {
                let (code, out, err) =
                    tempest(&["run", "-w", dir, "--library", "a", "-b", backend]);
                assert_eq!(code, 0, "{out}{err}");
                assert_eq!(out, format!("{trace}{trace}0\n8\n"), "{backend}: {err}");
            }
        });
    }
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_collection_reads_sequence_without_rebinding_state() {
    let source = r#"
export let add(xs: ListBuilder<Int>): Int {
  xs.add(5);
  xs.length
}
export let combine(before: Int, after: Int): Int { before * 10 + after }
export let ordered(xs: ListBuilder<Int>): Int { combine(xs.length, add(xs)) }
export let clearLog(log: StringBuilder): Void { log.clear(); }
export let account(xs: ListBuilder<Int>, balances: MapBuilder<String, Int>, log: StringBuilder): Int {
  let before = xs.length;
  let amount = balances.getOr("fee", -1);
  let snapshot = log.toString();
  clearLog(log);
  balances.clear();
  xs.clear();
  before + amount + (if (snapshot == "done") { 1 } else { 0 })
}
export let missing(balances: MapBuilder<String, Int>): String {
  balances["fee"] = 4;
  "missing"
}
export let checked(balances: MapBuilder<String, Int>): Int {
  balances[missing(balances)] orelse balances.getOr("fee", -1)
}
export let visit(xs: ListBuilder<Int>, totals: MapBuilder<Int, Int>): Void {
  totals.forEach { key, value => console.log("${xs.length}:${key}=${value}"); }
}
test("read before argument mutation and observe changes on fallback") {
  let xs = [1].toListBuilder();
  let value = ordered(xs);
  let balances = new MapBuilder<String, Int>();
  let fee = checked(balances);
  let log = new StringBuilder();
  log.append("done");
  let result = account(xs, balances, log);
  assert(value == 12);
  assert(fee == 4);
  assert(result == 7);
  assert(log.toString() == "");
  assert(xs.isEmpty);
  assert(balances.length == 0);
}
test("native isolated read keeps a scalar") {
  let initial: Listed<Int> = [1, 2];
  let size = initial.length;
  assert(size == 2);
}
"#;
    with_library(
        "elixir-collection-reads",
        &[("reads.temper", source)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let root = Path::new(dir).join("temper.out/elixir/a");
            let text = fs::read_to_string(root.join("lib/main.ex")).unwrap();
            assert!(!text.contains("{_, state} = {nil,"), "{text}");
            for read in [
                "state = temper_list_insert(state, xs, [5], nil)",
                "state = temper_map_set(state, balances, \"fee\", 4)",
                "state = Elixir.Map.replace!(state, balances, {[], %{}})",
                "state = Elixir.Map.replace!(state, xs, {0, []})",
                "{nil, Elixir.Map.replace!(state, log, {0, []})}",
                "before = temper_list_size(state, xs)",
                "amount = Elixir.Map.get(temper_map_table(state, balances)",
                "snapshot = temper_builder_snapshot(state, log)",
                "{temper_list_size(state, xs), state}",
                "temper_map_visit(temper_map_view(state, totals), state, fn key, value, state ->",
            ] {
                assert!(text.contains(read), "{read} missing in {text}");
            }
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 4 of 4\n"), "{out}{err}");
                let exunit = fs::read_to_string(root.join("test/main_test.exs")).unwrap();
                assert!(
                    exunit.contains("size = temper_list_size(%{}, initial)"),
                    "{exunit}"
                );
            }
            fs::write(
                Path::new(dir).join("reads.temper"),
                r#"
export let escape(xs: ListBuilder<Int>): fn (): Int {
  fn (): Int { xs.length }
}
"#,
            )
            .unwrap();
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_ne!(code, 0);
            assert!(
                format!("{out}{err}").contains("function literal requiring mutable state"),
                "{out}{err}"
            );
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_list_builders_preserve_shared_state_and_snapshot_order() {
    let source = r#"
export let backwards<T>(items: List<T>): List<T> {
  let fresh = items.toListBuilder();
  fresh.reverse();
  fresh.toList()
}
export class Bag(public items: ListBuilder<Int>) {
  public add(n: Int): Void { items.add(n); }
}
export let first(items: Listed<Int>): Int { items.getOr(0, -1) }
export let at(items: Listed<Int>, i: Int): Int { items.getOr(i, -1) }
export let read(items: List<Int>): Int { items[0] }
test("mutable fields share changes, snapshots and copies stay independent") {
  let source = [1, 3];
  let reversed = backwards<Int>(source);
  assert(read(reversed) == 3);
  let b = source.toListBuilder();
  let bag = new Bag(b);
  b.add(2, 1);
  let snapshot = b.toList();
  let copy = b.toListBuilder();
  bag.add(4);
  bag.items[0] = 8;
  assert(first(b) == 8);
  assert(first(source) == 1);
  assert(b.length == 4);
  assert(snapshot.length == 3);
  assert(read(snapshot) == 1);
  assert(snapshot.getOr(-1, 42) == 42);
  assert(copy.removeLast() == 3);
  assert(copy.length == 2);
  assert(b[1] == 2);
  assert(b.removeLast() == 4);
  b.reverse();
  assert(b[0] == 3);
  b.clear();
  assert(bag.items.isEmpty);
  assert(first(b) == -1);
}
test("self insertion snapshots before mutation") {
  let b = new ListBuilder<Int>();
  b.add(1);
  b.add(2);
  b.addAll(b, 1);
  assert(b.length == 4);
  assert(b[1] == 1);
  assert(b[2] == 2);
  assert(at(b, -1) == -1);
  assert(at(b, 4) == -1);
  let middle = b.slice(1, 3);
  assert(middle[0] == 1);
  assert(middle[1] == 2);
}
export class Log() {
  private parts: ListBuilder<String> = new ListBuilder<String>();
  public record(s: String): Void { parts.add(s); }
  public text(): String { parts.join(",") { p => p } }
}
test("independent field allocation and callback snapshots") {
  let a = new Log();
  let b = new Log();
  a.record("first");
  a.record("second");
  assert(a.text() == "first,second");
  assert(b.text() == "");
}
test("splice clamps both bounds and snapshots aliased replacements") {
  let b = [1, 2, 3].toListBuilder();
  let removed = b.splice(-2, 1, b);
  assert(removed.length == 1);
  assert(removed[0] == 1);
  assert(b.length == 5);
  let rest = b.splice(2, 99);
  assert(rest.length == 3);
  assert(rest[0] == 3);
  let prefix = b.splice(null, null, [8]);
  assert(prefix.length == 2);
  assert(b[0] == 8);
  assert(b == b);
  assert(b != b.toListBuilder());
}
"#;
    with_library("elixir-shared-lists", &[("lists.temper", source)], |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        let generated =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(generated.contains("def first(state, items)"));
        assert!(generated.contains("def read(items)"));
        assert!(generated.contains("def backwards(items)"));
        assert!(generated.contains(":lists.reverse(items)"));
        assert!(generated.contains("def add(state, %__MODULE__{} = bag, n)"));
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 8 of 8\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_slice_clamps_bounds_before_list_concatenation() {
    let source = r#"
export let join(xs: List<Int>, ys: List<Int>): List<Int> {
  let builder = xs.toListBuilder();
  builder.addAll(ys);
  builder.toList()
}
export let section(xs: List<Int>, lo: Int, hi: Int): List<Int> { xs.slice(lo, hi) }
test("slice clamps both indices and a reversed range is empty") {
  let xs = [1, 2, 3];
  let result = join(section(xs, -2, 1), section(xs, 2, 20));
  assert(result.length == 2);
  assert(result[0] == 1);
  assert(result[1] == 3);
  assert(section(xs, 2, 1).length == 0);
  assert(section(xs, 1, -1).length == 0);
  assert(section(xs, 6, 7).length == 0);
  assert(xs.length == 3);
}
"#;
    with_library("elixir-list-slice", &[("slice.temper", source)], |dir| {
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
        fs::write(
            Path::new(dir).join("elixir.bindings.json"),
            r#"[{"kind":"plug_forward","module":"Temper.Test","function":"section"}]"#,
        )
        .unwrap();
        let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
        assert_ne!(code, 0);
        assert!(
            format!("{out}{err}").contains("expected three List<String>"),
            "{out}{err}"
        );
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_pipeline_specialization_requires_the_exact_callback_order() {
    let manifest = r#"[{"kind":"plug_run","module":"Temper.Example","function":"dispatch"}]"#;
    let source = r#"
export let dispatch<T, S>(start: T, items: List<S>, done: fn (T): Boolean, applyStep: fn (T, S): T): T {
  var value = start;
  for (let item of items) {
    if (!done(value)) { break; }
    value = applyStep(value, item);
  }
  value
}
"#;
    with_library(
        "elixir-custom-pipeline",
        &[
            ("elixir.bindings.json", manifest),
            ("custom.temper", source),
        ],
        |dir| {
            let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
            assert_eq!(code, 0, "{out}{err}");
            let lib = Path::new(dir).join("temper.out/elixir/a/lib");
            let host = fs::read_to_string(lib.join("bindings.ex")).unwrap();
            assert!(host.contains("Temper.A.dispatch(conn, steps,"), "{host}");
            assert!(!host.contains("defp run_steps("), "{host}");
            if let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") {
                let result = Command::new(elixir)
                    .current_dir(lib)
                    .args([
                        "-e",
                        r#"
defmodule Plug.Conn do
  defstruct halted: false
end
Code.require_file("main.ex")
Code.require_file("bindings.ex")
conn = struct(Plug.Conn)
^conn = Temper.Example.run(conn, [fn _ -> raise "ignored inverted condition" end])
"#,
                    ])
                    .output()
                    .unwrap();
                assert!(
                    result.status.success(),
                    "{}",
                    String::from_utf8_lossy(&result.stderr)
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_mix_uses_library_metadata_without_unneeded_dependencies() {
    let config = "    export let name = \"sample-lib\";\n    export let version = \"1.2.0\";\n";
    with_library(
        "elixir-mix",
        &[
            ("config.temper.md", config),
            ("value.temper", "export let answer(): Int { 42 }"),
        ],
        |dir| {
            let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
            assert_eq!(code, 0, "{out}{err}");
            let root = Path::new(dir).join("temper.out/elixir/sample-lib");
            let project = fs::read_to_string(root.join("mix.exs")).unwrap();
            for field in ["app: :temper_sample_lib", "version: \"1.2.0\"", "deps: []"] {
                assert!(project.contains(field), "{project}");
            }
            assert_eq!(
                fs::read_to_string(root.join("test/test_helper.exs")).unwrap(),
                "ExUnit.start()\n"
            );
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_mix_sibling_versions_follow_package_configuration() {
    with_library(
        "elixir-packaged-siblings",
        &[
            (
                "lib/config.temper.md",
                "    export let name = \"web-label\";\n    export let version = \"2.1.3\";\n",
            ),
            ("lib/value.temper", "export let label(): String { \"ok\" }"),
            (
                "main.temper",
                r#"let { label } = import("web-label"); export let render(): String { label() }"#,
            ),
        ],
        |dir| {
            let root = Path::new(dir);
            let package = root.join("elixir.package.json");
            let build = || {
                let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
                assert_eq!(code, 0, "{out}{err}");
                fs::read_to_string(root.join("temper.out/elixir/a/mix.exs")).unwrap()
            };
            let local = build();
            assert!(
                local.contains(r#"{:temper_web_label, path: "../web-label"}"#),
                "{local}"
            );
            fs::write(&package, r#"{"description":"Local demo","licenses":["LicenseRef-Test"],"links":{"Test":"https://example.invalid"}}"#).unwrap();
            let packaged = build();
            assert!(
                packaged.contains(r#"{:temper_web_label, "2.1.3"}"#),
                "{packaged}"
            );
            assert!(!packaged.contains("path:"), "{packaged}");
            fs::write(&package, "{}").unwrap();
            let (code, _, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
            assert!(code != 0 && err.contains("elixir.package.json"), "{err}");
            fs::remove_file(package).unwrap();
            assert_eq!(build(), local);
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_map_bindings_require_proven_operations() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/maps.temper");
    // Only break the entry-list fold. The separate map overlay must
    // remain translatable so we reach the binding contract check.
    let discarded = source.replacen(
        "setEntry<K, V>(current, entry.key, entry.value)",
        "current",
        1,
    );
    for (name, body, function, field, expected) in [
        (
            "discard",
            discarded.as_str(),
            "mergeEntries",
            "private",
            "unmodified entry fold",
        ),
        ("field", source, "setEntry", "params", "assigns or private"),
        (
            "concrete",
            "export let update(source: Map<String, Int>, key: String, value: Int): Map<String, Int> { source }",
            "update",
            "assigns",
            "generic Map<K, V>",
        ),
    ] {
        with_library(
            &format!("elixir-map-{name}"),
            &[("maps.temper", body)],
            |dir| {
                fs::write(Path::new(dir).join("elixir.bindings.json"),format!(r#"[{{"kind":"conn_map","module":"Temper.Example","function":"{function}","field":"{field}"}}]"#)).unwrap();
                let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
                assert!(
                    code != 0 && format!("{out}{err}").contains(expected),
                    "{name}: {out}{err}"
                );
            },
        );
    }
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_map_default_requires_matching_lookup_and_insertion() {
    let maps = include_str!("../../temper-be-elixir/examples/plug/src/maps.temper");
    let source = r#"
export let other(source: Map<String, String>, key: String, value: String): Map<String, String> {
  if (source.has(value)) { source } else { setEntry<String, String>(source, key, value) }
}
export let recursive(source: Map<String, String>, key: String, value: String): Map<String, String> {
  if (source.has(key)) { source } else { recursive(source, key, value) }
}
test("different guard keys preserve the update") {
  let initial = new Map([new Pair("a", "old")]);
  assert(other(initial, "a", "new")["a"] == "new");
  assert(!other(initial, "b", "a").has("b"));
}
"#;
    with_library(
        "elixir-map-default",
        &[("maps.temper", maps), ("other.temper", source)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert_eq!(text.matches("Map.put_new(").count(), 1, "{text}");
            assert!(text.contains("Map.has_key?(source, value)"), "{text}");
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_map_delete_requires_the_same_guard_and_key() {
    let source = r#"
export let drop(source: Map<String, String>, key: String): Map<String, String> {
  let result = source.toMapBuilder();
  if (source.has(key)) { result.remove(key) orelse panic(); }
  result.toMap()
}
"#;
    for (name, body) in [
        ("guard", source.replace("has(key)", r#"has("other")"#)),
        ("key", source.replace("remove(key)", r#"remove("other")"#)),
        (
            "absent",
            source.replace(
                "if (source.has(key)) { result.remove(key) orelse panic(); }",
                "result.remove(key) orelse panic();",
            ),
        ),
    ] {
        with_library(
            &format!("elixir-delete-{name}"),
            &[("maps.temper", &body)],
            |dir| {
                let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
                assert!(
                    code != 0 && format!("{out}{err}").contains("Mapped.toMapBuilder"),
                    "{name}: {out}{err}"
                );
            },
        );
    }
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_map_constructor_projections_preserve_insertion_order() {
    let source = r#"
export let entries(pairs: List<Pair<String, Int>>): List<Pair<String, Int>> {
  new Map(pairs).toList()
}
export let labels(pairs: List<Pair<String, Int>>): String {
  new Map(pairs).keys().join(",") { k => k }
}
export let digits(pairs: List<Pair<String, Int>>): String {
  new Map(pairs).values().join(",") { v => v.toString() }
}
export let fromCallback(make: fn (): List<Pair<String, Int>>): List<Pair<String, Int>> {
  new Map(make()).toList()
}
export let preserve(pairs: List<Pair<String, Int>>): Map<String, Int> {
  let lookup = new Map(pairs);
  let getFirst: fn (): String = fn (): String { lookup.keys()[0] };
  if (getFirst() != "z" || lookup.values()[0] != 3) { panic(); }
  if (lookup.toList()[1].key != "a" || lookup.getOr("z", -1) != 3) { panic(); }
  lookup
}
export let plain(pairs: List<Pair<String, Int>>): Int {
  let table = new Map(pairs);
  table.getOr("z", -1)
}
test("first position and final value survive duplicate keys") {
  let pairs = [new Pair("z", 1), new Pair("a", 2), new Pair("z", 3)];
  let projected = entries(pairs);
  let table = new Map(pairs);
  assert(table.toList()[0].value == 3);
  assert(preserve(pairs).getOr("a", 0) == 2);
  assert(plain(pairs) == 3);
  assert(labels(pairs) == "z,a");
  assert(digits(pairs) == "3,2");
  assert(fromCallback(fn (): List<Pair<String, Int>> { pairs })[0].value == 3);
  assert(projected.length == 2);
  assert(projected[0].key == "z");
  assert(projected[0].value == 3);
  assert(projected[1].key == "a");
  assert(projected[1].value == 2);
  assert(new Map(pairs).keys().join(",") { k => k } == "z,a");
  assert(new Map(pairs).values().join(",") { v => v.toString() } == "3,2");
  assert(new Map<String, Int>([]).toList().isEmpty);
  assert(new Map<String, Int?>([new Pair<String, Int?>("x", null)]).values()[0] == null);
}
"#;
    with_library(
        "elixir-map-projections",
        &[("order.temper", source)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert_eq!(text.matches("make.()").count(), 1, "{text}");
            assert!(
                text.contains("lookup = temper_ordered_map(pairs)")
                    && text.contains("table = Map.new(pairs)"),
                "{text}"
            );
            assert!(
                !text.contains("temper_items(") && !text.contains("Map.to_list("),
                "{text}"
            );
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_map_callbacks_visit_once_in_first_insertion_order() {
    let source = r#"
let load(): List<Pair<String, Int>> {
  console.log("load");
  [new Pair("z", 1), new Pair("a", 2), new Pair("z", 3)]
}
let render(key: String, value: Int): String { "${key}=${value}" }
let lookup = new Map(load());
let values = lookup.toListWith { (key, value): String =>
  if (key == "z") { return "first"; }
  render(key, value)
};
console.log(values.join(",") { s => s });
lookup.forEach { key, value => console.log(render(key, value)); }
let direct = new Map(load()).toListWith(render);
console.log(direct.join(",") { s => s });
new Map<String, Int>([]).forEach { k, v => console.log("unexpected"); }
"#;
    with_library("elixir-map-callbacks", &[("order.temper", source)], |dir| {
        for backend in ["interp", "elixir"] {
            if backend == "elixir" && temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
                continue;
            }
            let (code, out, err) = tempest(&["run", "-w", dir, "--library", "a", "-b", backend]);
            assert_eq!(code, 0, "{backend}: {out}{err}");
            assert_eq!(
                out, "load\nfirst,a=2\nz=3\na=2\nload\nz=3,a=2\n",
                "{backend}: {err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_private_map_traversal_requires_proven_direct_inputs() {
    let source = r#"
let first(m: Map<String, Int>): String { m.keys()[0] }
export let read(pairs: List<Pair<String, Int>>): String {
  let table = new Map(pairs);
  first(table)
}
test("private calls preserve source order") {
  assert(read([new Pair("z", 1), new Pair("a", 2)]) == "z");
}
"#;
    with_library("elixir-map-argument", &[("order.temper", source)], |dir| {
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
        for (extra, reason) in [
            (
                "export let unknown(m: Map<String, Int>): String { first(m) }",
                "ordered map argument",
            ),
            (
                "export let callback(): fn (Map<String, Int>): String { first }",
                "Mapped.keys",
            ),
        ] {
            fs::write(
                Path::new(dir).join("order.temper"),
                format!("{source}\n{extra}"),
            )
            .unwrap();
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_ne!(code, 0);
            assert!(format!("{out}{err}").contains(reason), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_deque_preserves_shared_state_and_panics() {
    let source = r#"
let rotate(q: Deque<Int?>): Void { q.add(q.removeFirst()); }
test("nullable FIFO elements, aliasing and independent handles") {
  let q = new Deque<Int?>();
  let other = new Deque<Int?>();
  let alias = q;
  q.add(7);
  alias.add(null);
  q.add(3);
  rotate(alias);
  assert(alias.removeFirst() == null);
  assert(q.removeFirst() == 3);
  assert(!alias.isEmpty);
  assert(other.isEmpty);
  assert(alias.removeFirst() == 7);
  assert(q.isEmpty);
}
"#;
    with_library("elixir-deque", &[("main.temper", source)], |dir| {
        if temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
            return;
        }
        let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        fs::write(
            Path::new(dir).join("main.temper"),
            r#"let q = new Deque<Int>(); console.log("${q.removeFirst()}");"#,
        )
        .unwrap();
        for backend in ["interp", "elixir"] {
            let (code, out, err) = tempest(&["run", "-w", dir, "--library", "a", "-b", backend]);
            assert_ne!(code, 0, "{backend}: {out}{err}");
            assert!(
                format!("{out}{err}").contains("removeFirst on an empty Deque"),
                "{backend}: {out}{err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_myers_diff_avoids_unused_branch_and_loop_bindings() {
    let library =
        include_str!("../../temper-funtests/cases/algos/myers-diff/myers-diff-lib.temper.md");
    let main = include_str!("../../temper-funtests/cases/algos/myers-diff/myers-diff.temper.md");
    with_library(
        "elixir-myers",
        &[
            ("myers-diff-lib.temper.md", library),
            ("myers-diff.temper.md", main),
        ],
        |dir| {
            if temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
                return;
            }
            let (code, out, err) = tempest(&["run", "-w", dir, "--library", "a", "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            assert_eq!(out, " Hello,\n-World!\n+Cosmos!\n\n");
            assert!(!err.contains("warning:"), "{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert!(!text.contains("items = nil"), "{text}");
            assert!(
                text.contains("{_, _, _, _, state} = ") && !text.contains("temper_recur."),
                "{text}"
            );
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_bits_preserves_shared_state_and_panics() {
    let source = r#"
test("bit vector aliases grow across word boundaries and clear independently") {
  let bits = new DenseBitVector(-1);
  let other = new DenseBitVector(2);
  let alias = bits;
  assert(!bits.get(-1));
  assert(!bits.get(63));
  alias.set(0, true);
  bits.set(31, true);
  bits.set(32, true);
  bits.set(65, true);
  bits.set(4096, false);
  assert(!other.get(0));
  assert(alias.get(0) && alias.get(31) && alias.get(32) && alias.get(65));
  alias.set(31, false);
  assert(bits.get(0) && !bits.get(31));
  bits.set(32, false);
  assert(!alias.get(32) && bits.get(65));
}
"#;
    with_library("elixir-bits", &[("main.temper", source)], |dir| {
        if temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
            return;
        }
        let (code, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        fs::write(
            Path::new(dir).join("main.temper"),
            r#"let bits = new DenseBitVector(1);
bits.set(32, true);
bits.set(32, false);
bits.set(80, false);
bits.set(-1, true);"#,
        )
        .unwrap();
        for backend in ["interp", "elixir"] {
            let (code, out, err) = tempest(&["run", "-w", dir, "--library", "a", "-b", backend]);
            assert_ne!(code, 0, "{backend}: {out}{err}");
            assert!(
                format!("{out}{err}").contains("index -1 out of bounds for length 33"),
                "{backend}: {out}{err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_module_lists_require_literal_elements() {
    let source = r#"
let extras = [1, 2];
export let sizeWith<T>(items: List<T>): Int { items.length + extras.length }
console.log("${sizeWith(["a"])} ${sizeWith([1,2,3])}");
"#;
    with_library("elixir-module-lists", &[("main.temper", source)], |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        let root = Path::new(dir);
        let text = fs::read_to_string(root.join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(
            text.contains("defp extras(), do: [1, 2]") && text.contains("def size_with(items)"),
            "{text}"
        );
        for backend in ["interp", "elixir"] {
            if backend == "elixir" && temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
                continue;
            }
            let (code, out, err) = tempest(&["run", "-w", dir, "--library", "a", "-b", backend]);
            assert_eq!(code, 0, "{out}{err}");
            assert_eq!(out, "3 5\n");
        }
        let computed = source.replace(
            "let extras = [1, 2];",
            r#"let item(): Int { console.log("once"); 1 }
let extras = [item(), 2];"#,
        );
        fs::write(root.join("main.temper"), computed).unwrap();
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert!(
            code != 0 && format!("{out}{err}").contains("non-literal or mutable module binding"),
            "{out}{err}"
        );
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_module_lists_reject_effectful_and_identity_sensitive_elements() {
    let source = r#"
class Point(public x: Int) {}
let points = [new Point(1)];
let first(): Point { points[0] }
console.log(first().x.toString());
"#;
    with_library("elixir-list-points", &[("main.temper", source)], |dir| {
        let build = || tempest(&["build", "-w", dir, "-b", "elixir"]);
        let (code, out, err) = build();
        assert_eq!(code, 0, "{out}{err}");
        for invalid in [
            source.replace("new Point(1)", "new Point(read())")
                + r#"let read(): Int { console.log("once"); 1 }"#,
            format!(
                "{source}\nlet same(a: Point?, b: Point?): Boolean {{ a == b }}\nconsole.log(same(first(), first()).toString());"
            ),
        ] {
            fs::write(Path::new(dir).join("main.temper"), invalid).unwrap();
            let (code, out, err) = build();
            assert!(
                code != 0
                    && format!("{out}{err}").contains("non-literal or mutable module binding"),
                "{out}{err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_private_module_slots_preserve_order_and_lifetime() {
    let source = r#"
var ticks = 0;
let tick(): Int { ticks += 1; ticks }
let peek(): Int { ticks }
let relay(n: Int): Int { if (n == 0) { tick() } else { relay(n - 1) } }
let advance(flag: Boolean): Boolean { flag && tick() > 0 }
let spin(): Int {
  var i = 0;
  while (i < 3 && tick() < tick()) { i += 1; }
  i
}
console.log("${ticks + tick()} ${tick() + ticks}");
console.log("${peek()} ${relay(2)} ${peek()}");
console.log("${advance(false)} ${peek()} ${advance(true)} ${peek()}");
console.log("${spin()} ${peek()}");
let fail(n: Int): Int throws Bubble {
  ticks += 1;
  100 / n
}
let recover(n: Int): Int { fail(n) orelse ticks }
console.log("${recover(0)} ${peek()} ${recover(2)} ${peek()}");
let choose(x: Int = tick()): Int { x }
let missing(): Int? { ticks += 2; null }
console.log("${choose()} ${choose(99)} ${peek()} ${choose(missing())} ${peek()}");
var message = "Hi!";
var repeat = false;
let changeMessage(): Boolean { message = "Namaste!"; repeat }
let changeRepeat(): String { repeat = true; message }
console.log("${changeMessage()} ${changeRepeat()} ${changeMessage()}");
"#;
    with_library("elixir-private-slots", &[("main.temper", source)], |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        let path = Path::new(dir).join("temper.out/elixir/a/lib/main.ex");
        let text = fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("defp tick(state)") && text.contains("%{state | ticks:"),
            "{text}"
        );
        let expected =
            "1 4\n2 3 3\nfalse 3 true 4\n3 10\n11 11 50 12\n13 99 13 16 16\nfalse Namaste! true\n";
        let (code, out, err) = tempest(&["run", "-w", dir, "--library", "a", "-b", "interp"]);
        assert_eq!(code, 0, "{out}{err}");
        assert_eq!(out, expected);
        if let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") {
            let result = Command::new(elixir)
                .arg("-r")
                .arg(path)
                .arg("-e")
                .arg("Temper.A.temper_main(); Temper.A.temper_main()")
                .output()
                .unwrap();
            assert!(
                result.status.success() && result.stderr.is_empty(),
                "{result:?}"
            );
            assert_eq!(
                String::from_utf8(result.stdout).unwrap(),
                expected.repeat(2)
            );
        }
        for invalid in [
            source.replace(
                "var ticks = 0;",
                "export var ticks = initial(); let initial(): Int { console.log(\"once\"); 0 }",
            ),
            format!("{source}\nexport let leak(): fn (): Int {{ tick }}"),
        ] {
            fs::write(Path::new(dir).join("main.temper"), &invalid).unwrap();
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert!(
                code != 0
                    && format!("{out}{err}").contains("non-literal or mutable module binding"),
                "{invalid}\n{out}{err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_public_module_slots_return_independent_snapshots() {
    let source = r#"
export var total = 10;
export var label = "orders";
var count = 0;
let bump(): Int { count += 1; total += count; count }
export let report(): Int { bump(); total }
export let choose(n: Int = bump()): Int { n }
export let relay(n: Int): Int { if (n == 0) { bump() } else { relay(n - 1) } }
export let tick(): Void { total += 1; }
export let pure(n: Int): Int { n + 1 }
console.log("${report()} ${report()}");
"#;
    with_library("elixir-public-slots", &[("main.temper", source)], |dir| {
        let (code, out, err) = tempest(&["run", "-w", dir, "--library", "a", "-b", "interp"]);
        assert_eq!(code, 0, "{out}{err}");
        assert_eq!(out, "11 13\n");
        let (code, _, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{err}");
        let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") else {
            return;
        };
        let result = Command::new(elixir)
            .current_dir(dir)
            .args([
                "-r",
                "temper.out/elixir/a/lib/main.ex",
                "-e",
                r#"
alias Temper.A
initial = A.temper_main()
"orders" = A.label(initial)
13 = A.total(initial)
{16, next} = A.report(initial)
{3, ^next} = A.choose(initial)
{3, ^next} = A.relay(initial, 5)
{42, ^initial} = A.choose(initial, 42)
42 = A.pure(41)
{nil, ticked} = A.tick(next)
17 = A.total(ticked)
16 = A.total(next)
13 = A.total(initial)
tasks = for n <- 1..8, do: Task.async(fn ->
  Enum.reduce(1..n, initial, fn _, state ->
    {nil, updated} = A.tick(state)
    updated
  end) |> A.total()
end)
[14, 15, 16, 17, 18, 19, 20, 21] = Task.await_many(tasks)
^initial = A.temper_main()
"#,
            ])
            .output()
            .unwrap();
        assert!(
            result.status.success() && result.stderr.is_empty(),
            "{result:?}"
        );
        assert_eq!(String::from_utf8(result.stdout).unwrap(), out.repeat(2));
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_module_inputs_forward_handles_across_recursive_calls() {
    let source = r#"
let counts = new MapBuilder<String, Int>();
let log = new StringBuilder();
let bump(key: String): Int throws Bubble {
  log.append(key);
  counts[key] += 1;
  counts[key]
}
let forward(counts: String, n: Int): Int {
  if (n == 0) { bump(counts) orelse -1 } else { forward(counts, n - 1) }
}
counts["k"] = 4;
console.log("${forward("k", 2)} ${forward("z", 1)} ${forward("k", 0)}");
console.log("${log.toString()} ${counts["k"] orelse -1}");
"#;
    with_library(
        "elixir-module-inputs",
        &[("capture.temper", source)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert!(
                text.contains("defp bump(state, key, counts, log)"),
                "{text}"
            );
            assert!(
                text.contains("defp forward(state, counts, n, counts2, log)"),
                "{text}"
            );
            assert!(text.contains("bump(state, counts, counts2, log)"), "{text}");
            for backend in ["interp", "elixir"] {
                if backend == "elixir" && temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
                    continue;
                }
                let (code, out, err) =
                    tempest(&["run", "-w", dir, "--library", "a", "-b", backend]);
                assert_eq!(code, 0, "{backend}: {out}{err}");
                assert_eq!(out, "5 -1 6\nkzk 6\n", "{backend}: {err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_module_inputs_require_a_closed_call_graph() {
    let source = r#"
let items = new ListBuilder<Int>();
let size(): Int { items.length }
let relay(): Int { size() }
console.log("${relay()}");
"#;
    let indirect = r#"
let items = new ListBuilder<Int>();
let size(): Int { items.length }
let use(f: fn (): Int): Int { f() }
console.log("${use(size)}");
"#;
    with_library("elixir-input-escape", &[], |dir| {
        for invalid in [
            source.replace("let relay", "export let relay"),
            source.replace("let items", "var items"),
            indirect.to_owned(),
            indirect.replace("use(size)", "use(fn (): Int { size() })"),
        ] {
            fs::write(Path::new(dir).join("capture.temper"), &invalid).unwrap();
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_ne!(code, 0, "{invalid}");
            assert!(
                format!("{out}{err}").contains("non-literal or mutable module binding"),
                "{invalid}: {out}{err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_widened_constants_do_not_replay_initializers() {
    let source = r#"
export let flag: AnyValue = false;
export let count: Int? = 42;
"#;
    with_library("elixir-widened", &[("main.temper", source)], |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(text.contains("def flag(), do: false"), "{text}");
        assert!(text.contains("def count(), do: 42"), "{text}");
        let computed = r#"
let next(): Int { console.log("once"); 42 }
export let count: AnyValue = next();
"#;
        fs::write(Path::new(dir).join("main.temper"), computed).unwrap();
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_ne!(code, 0);
        assert!(format!("{out}{err}").contains("non-literal or mutable module binding"));
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_module_map_constants_require_literal_entries() {
    let source = r#"
let statuses = new Map([new Pair(404, "missing"), new Pair(200, "OK"), new Pair(404, "absent")]);
export let label(code: Int): String { statuses.getOr(code, "unknown") }
export let codes(): String { statuses.keys().join(",") { k => k.toString() } }
test("lookup keeps last value and traversal keeps first position") {
  assert(label(404) == "absent");
  assert(codes() == "404,200");
}
"#;
    with_library(
        "elixir-map-constants",
        &[("status.temper", source)],
        |dir| {
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
            }
            let file = Path::new(dir).join("status.temper");
            fs::write(
                file,
                format!(
                    "let init(): String {{ console.log(\"once\"); \"OK\" }}\n{}",
                    source.replace(r#""OK""#, "init()")
                ),
            )
            .unwrap();
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_ne!(code, 0);
            assert!(
                format!("{out}{err}").contains("non-literal or mutable module binding"),
                "{out}{err}"
            );
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_unused_module_initializers_keep_effects_without_bindings() {
    let source = r#"
let record(value: Int): Int { console.log("record ${value}"); value }
let unused = record(1);
var unusedVar = record(2);
let items = new MapBuilder<Int, Int>();
items[1] = 3;
var discarded = items.remove(1) orelse -1;
console.log("size ${items.length}");
"#;
    with_library("elixir-unused-init", &[("effects.temper", source)], |dir| {
        for backend in ["interp", "elixir"] {
            if backend == "elixir" && temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
                continue;
            }
            let (code, out, err) = tempest(&["run", "-w", dir, "--library", "a", "-b", backend]);
            assert_eq!(code, 0, "{backend}: {out}{err}");
            assert_eq!(out, "record 1\nrecord 2\nsize 0\n", "{backend}: {err}");
            assert!(!err.contains("unused"), "{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_map_callbacks_snapshot_the_source_and_carry_live_state() {
    let source = r#"
let items = new MapBuilder<String, Int>();
items["z"] = 1;
items["a"] = 2;
items.forEach { key, value =>
  if (key == "z") { items["a"] = 9; }
  console.log("${key}=${value} now=${items.getOr(key, -1)}");
}
let digits = items.toListWith { (key, value): Int =>
  items["a"] = items.getOr("a", 0) + 1;
  if (key == "z") { return value; }
  items.getOr(key, 0)
};
console.log(digits.join(",") { d => d.toString() });
console.log("${items.getOr("a",0)}");
let frozen = items.toMap();
frozen.forEach { key, value => items[key] = value + 1; }
console.log("${items.getOr("a", 0)} frozen=${frozen.getOr("a", 0)}");
"#;
    with_library("elixir-map-visit", &[("visit.temper", source)], |dir| {
        for backend in ["interp", "elixir"] {
            if backend == "elixir" && temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
                continue;
            }
            let (code, out, err) = tempest(&["run", "-w", dir, "--library", "a", "-b", backend]);
            assert_eq!(code, 0, "{backend}: {out}{err}");
            assert_eq!(
                out, "z=1 now=1\na=2 now=9\n1,11\n11\n12 frozen=11\n",
                "{backend}: {err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_shared_map_builders_preserve_order_aliases_and_snapshots() {
    let source = r#"
let read(values: Mapped<String, Int>): String {
  values.toList().join(",") { entry => "${entry.key}=${entry.value}" }
}
let builder = new MapBuilder<String, Int>();
builder["z"] = 1;
builder["a"] = 2;
let other = builder;
other["z"] = 3;
console.log(read(builder));
let snapshot = builder.toMap();
console.log("removed ${builder.remove("z") orelse -1}");
console.log("missing ${other.remove("z") orelse -1}");
other["z"] = 4;
console.log(read(builder));
console.log(read(snapshot));
let copy = other.toMapBuilder();
builder.clear();
console.log("cleared [${read(other)}]");
console.log(read(copy));
let mapped: Mapped<String, Int> = new Map([new Pair("b", 2), new Pair("a", 1)]);
console.log("${mapped.keys()[0]} ${read(mapped)}");
let view: Mapped<String, Int> = copy;
console.log("${view.getOr("a", -1)} ${view.length} ${view.has("z")} ${view["q"] orelse -1}");
let native = new Map([new Pair("c", 1), new Pair("a", 99)]);
let derived = native.toMapBuilder();
derived["a"] = 2;
console.log(read(derived));
console.log("${native.getOr("a", -1)}");
let nullable = new MapBuilder<Int, String?>();
nullable[1] = null;
console.log("${nullable.has(1)} ${nullable.remove(1) orelse "missing"} ${nullable.has(1)}");
"#;
    with_library(
        "elixir-map-builders",
        &[("builder.temper", source)],
        |dir| {
            for backend in ["interp", "elixir"] {
                if backend == "elixir" && temper_be_testkit::tool("ELIXIR", "elixir").is_none() {
                    continue;
                }
                let (code, out, err) =
                    tempest(&["run", "-w", dir, "--library", "a", "-b", backend]);
                assert_eq!(code, 0, "{backend}: {out}{err}");
                assert_eq!(
                    out,
                    "z=3,a=2\nremoved 3\nmissing -1\na=2,z=4\nz=3,a=2\ncleared []\na=2,z=4\nb b=2,a=1\n2 2 true -1\nc=1,a=2\n99\ntrue null false\n",
                    "{backend}: {err}"
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_map_queries() {
    with_library(
        "elixir-map-queries",
        &[(
            "maps.test.temper",
            r#"
test("missing, duplicate and null entries") {
  let entries = new Map([new Pair(1, "first"), new Pair(1, "last")]);
  assert(entries.length == 1);
  assert(entries[1] == "last");
  assert((entries[2] orelse "missing") == "missing");
  let nullable = new Map<Int, String?>([new Pair<Int, String?>(1, null)]);
  assert(nullable.has(1));
  assert(nullable.getOr(1, "default") == null);
  assert(nullable.getOr(2, "default") == "default");
}
"#,
        )],
        |dir| {
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
            }
        },
    );
    for (name, source, reason) in [
        (
            "identity",
            "export let same(a: Map<String, Int>, b: Map<String, Int>): Boolean { a == b }",
            "== by identity",
        ),
        (
            "reassigned",
            r#"export let replace(other: Map<String, Int>): Listed<String> {
              var local = new Map<String, Int>([]);
              if (other.length > 0) { local = other; }
              local.keys()
            }"#,
            "Mapped.keys",
        ),
        (
            "ordered-fold",
            r#"export let keys(a: Map<String, String>, entries: Map<String, String>): Map<String, String> {
              entries.toList().reduceFrom(a) { (acc: Map<String, String>, entry: Pair<String, String>): Map<String, String> =>
                new Map([entry])
              }
            }"#,
            "Mapped.toList",
        ),
        (
            "order",
            "export let keys(a: Map<String, Int>): Listed<String> { a.keys() }",
            "Mapped.keys",
        ),
    ] {
        with_library(
            &format!("elixir-map-{name}"),
            &[("maps.temper", source)],
            |dir| {
                let (code, out, err) = tempest(&["build", "-b", "elixir", "-w", dir]);
                assert!(
                    code != 0 && format!("{out}{err}").contains(reason),
                    "{name}: {out}{err}"
                );
            },
        );
    }
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_list_head_patterns_require_same_local_and_zero_index() {
    let source = r#"
export let choose(xs: List<Int>, first: Int): Int {
  if (0 == xs.length) { first } else { xs[0] }
}
export let applyFirst(xs: List<Int>, first: fn (Int): Int): Int {
  if (xs.isEmpty) { 0 } else { first(xs[0]) }
}
export let exactlyOne(xs: List<Int>, f: fn (Int): Int): Int {
  if (1 == xs.length) { f(xs[0]) } else { 17 }
}
export let oneOrNone(xs: List<Int>, f: fn (Int): Int): Int {
  if (xs.length != 1) { 23 } else { f(xs[0]) }
}
export let orZero(xs: List<Int>): Int {
  if (!xs.isEmpty) { xs[0] } else { 0 }
}
export let two(xs: List<Int>): Int {
  if (xs.length == 2) { xs[0] } else { 19 }
}
export let useHead(xs: List<Int>, f: fn (Int): Int): Int {
  if (xs.isEmpty) { 17 } else {
    let head = xs[0];
    let result = f(head);
    result + head
  }
}
export let other(xs: List<Int>, ys: List<Int>): Int {
  if (xs.length == 0) { 0 } else { ys[0] }
}
export let second(xs: List<Int>): Int {
  if (xs.length == 0) { 0 } else { xs[1] }
}
export let extra(xs: List<Int>, f: fn (Int): Int): Int {
  if (xs.length == 0) { 0 } else { f(99); xs[0] }
}
"#;
    let tests = r#"
test("list heads preserve fallbacks, callback names and order") {
  let twice: fn (Int): Int = fn (n: Int): Int { n * 2 };
  assert(choose([], 7) == 7);
  assert(choose([1, 2], 7) == 1);
  assert(applyFirst([], twice) == 0);
  assert(exactlyOne([], twice) == 17);
  assert(exactlyOne([4], twice) == 8);
  assert(exactlyOne([4, 3], fn (n: Int): Int { panic() }) == 17);
  assert(oneOrNone([], twice) == 23);
  assert(oneOrNone([4], twice) == 8);
  assert(oneOrNone([4, 3], fn (n: Int): Int { panic() }) == 23);
  assert(orZero([]) == 0);
  assert(orZero([7, 8]) == 7);
  assert(two([5]) == 19);
  assert(two([5, 6]) == 5);
  assert(useHead([], fn (n: Int): Int { panic() }) == 17);
  assert(useHead([4, 3], twice) == 12);
  assert(applyFirst([4, 3], twice) == 8);
  assert(other([1], [3]) == 3);
  assert(second([1, 2]) == 2);
  assert(extra([4], twice) == 4);
}
"#;
    with_library(
        "elixir-head",
        &[("list.temper", source), ("list.test.temper", tests)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert_eq!(text.matches("case xs do").count(), 6, "{text}");
            for fragment in [
                "[first] -> f.(first)",
                "_ -> 17",
                "[head | _] ->",
                "result = f.(head)",
                "[first_2 | _] -> first_2",
                "[first_2 | _] -> first.(first_2)",
                "temper_at(ys, 0)",
                "temper_at(xs, 1)",
                "f.(99)",
                "temper_at(xs, 0)",
            ] {
                assert!(text.contains(fragment), "{fragment}: {text}");
            }
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_private_folds_preserve_order_width_and_fallback_effects() {
    let source = r#"
export let digits(xs: List<Int>, seed: Int): Int {
  var acc = seed;
  xs.filter { (x): Boolean => acc = acc * 10 + x; false };
  acc
}
export let nested(rows: List<List<Int>>, seed: Int): Int {
  var acc = seed;
  for (let row of rows) { for (let x of row) { acc = acc * 10 + x; } }
  acc
}
export let positive(xs: List<Int>, fallback: Int): Int {
  for (let x of xs) { if (x > 0) { return x; } }
  fallback
}
export let delayed(xs: List<Int>, fallback: fn (): Int): Int {
  for (let x of xs) { if (x > 0) { return x; } }
  fallback()
}
"#;
    let tests = r#"
test("private folds and first match") {
  assert(digits([], 7) == 7);
  assert(digits([1, 2, 3], 4) == 4123);
  assert(digits([8], 214748364) == -2147483647 - 1);
  assert(nested([[1, 2], [], [3]], 4) == 4123);
  assert(nested([], 5) == 5);
  assert(positive([-1, 5, 6], 99) == 5);
  assert(positive([], 99) == 99);
  let missing: fn (): Int = fn (): Int { 42 };
  assert(delayed([5, 6], missing) == 5);
  assert(delayed([], missing) == 42);
}
"#;
    with_library(
        "elixir-folds",
        &[("folds.temper", source), ("folds.test.temper", tests)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert_eq!(text.matches("Enum.reduce(").count(), 3, "{text}");
            assert_eq!(text.matches("Enum.find(").count(), 1, "{text}");
            assert!(text.contains("Enum.find(xs, fallback, fn"), "{text}");
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
            }
            for invalid in [
                source.replace("false };", "x > 0 };"),
                source
                    .replace("xs.filter", "let kept = xs.filter")
                    .replacen("  acc\n}", "  acc + kept.length\n}", 1),
            ] {
                fs::write(Path::new(dir).join("folds.temper"), invalid).unwrap();
                let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
                assert!(
                    code != 0 && format!("{out}{err}").contains("callback requiring mutable state"),
                    "{out}{err}"
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_index_of_begin_recognizes_only_default_start_prefixes() {
    let source = r#"
export let starts(text: String, part: String): Boolean { text.indexOf(part) == String.begin }
export let reversed(text: String, part: String): Boolean { String.begin == text.indexOf(part) }
export let later(text: String, part: String): Boolean { text.indexOf(part, text.end) == String.begin }
export let atEnd(text: String, part: String): Boolean { text.indexOf(part) == text.end }
test("empty and multibyte prefixes") {
  assert(starts("", ""));
  assert(starts("π", ""));
  assert(reversed("π🐙", "π"));
  assert(!starts("xπ", "π"));
  assert(!starts("π", "π🐙"));
  assert(!later("π", "π"));
  assert(!later("π", ""));
  assert(!atEnd("π", "π"));
}
"#;
    with_library("elixir-index-prefix", &[("prefix.temper", source)], |dir| {
        let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(status, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert_eq!(
            text.matches("String.starts_with?(text, part)").count(),
            2,
            "{text}"
        );
        assert!(
            text.contains("temper_search(text, part, byte_size(text))"),
            "{text}"
        );
        assert!(text.contains("temper_search(text, part, 0)"), "{text}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (status, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(status, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_list_length_bounds_inspect_only_immutable_list_prefixes() {
    let mut source = String::new();
    let mut tests = String::from("test(\"list boundaries\") {\n");
    for (i, (expr, empty)) in [
        ("xs.length == 0", true),
        ("0 == xs.length", true),
        ("xs.length <= 0", true),
        ("0 >= xs.length", true),
        ("xs.length < 1", true),
        ("1 > xs.length", true),
        ("xs.length > 0", false),
        ("0 < xs.length", false),
        ("xs.length >= 1", false),
        ("1 <= xs.length", false),
    ]
    .iter()
    .enumerate()
    {
        source.push_str(&format!(
            "export let bound{i}(xs: List<Int>): Boolean {{ {expr} }}\n"
        ));
        tests.push_str(&format!("assert(bound{i}([]) == {empty}); assert(bound{i}([3]) == {}); assert(bound{i}([3,4]) == {});\n", !empty,!empty));
    }
    for (i, (expr, expected)) in [
        ("xs.length == 1", [false, true, false, false]),
        ("1 == xs.length", [false, true, false, false]),
        ("xs.length > 1", [false, false, true, true]),
        ("1 < xs.length", [false, false, true, true]),
        ("xs.length >= 2", [false, false, true, true]),
        ("2 <= xs.length", [false, false, true, true]),
        ("xs.length <= 1", [true, true, false, false]),
        ("1 >= xs.length", [true, true, false, false]),
        ("xs.length < 2", [true, true, false, false]),
        ("2 > xs.length", [true, true, false, false]),
    ]
    .into_iter()
    .enumerate()
    {
        source.push_str(&format!(
            "export let prefix{i}(xs: List<Int>): Boolean {{ {expr} }}\n"
        ));
        for (values, answer) in ["[]", "[1]", "[1,2]", "[1,2,3]"].into_iter().zip(expected) {
            tests.push_str(&format!("assert(prefix{i}({values}) == {answer});\n"));
        }
    }
    source.push_str(
        r#"
export let longer(xs: List<Int>): Boolean { xs.length > 2 }
export let invoke(get: fn (): List<Int>): Boolean { get().length == 0 }
export let builderEmpty(xs: ListBuilder<Int>): Boolean { xs.length == 0 }
"#,
    );
    tests.push_str(
        r#"
  assert(!longer([1,2]));
  assert(longer([1,2,3]));
  assert(!invoke(fn (): List<Int> { [1] }));
  let xs = new ListBuilder<Int>();
  assert(builderEmpty(xs));
  xs.add(1);
  assert(!builderEmpty(xs));
}
"#,
    );
    with_library(
        "elixir-empty-list",
        &[("bounds.temper", &source), ("bounds.test.temper", &tests)],
        |dir| {
            let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(status, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert_eq!(text.matches("xs === []").count(), 6, "{text}");
            assert_eq!(text.matches("xs !== []").count(), 4, "{text}");
            assert_eq!(text.matches("match?([_], xs)").count(), 2, "{text}");
            assert_eq!(text.matches("match?([_, _ | _], xs)").count(), 8, "{text}");
            assert!(text.contains("length(xs) > 2"), "{text}");
            assert!(text.contains("length(get.())"), "{text}");
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (status, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(status, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_prefix_loops_require_pure_default_searches_and_immediate_returns() {
    let source = r#"
export let accepts(text: String, prefixes: List<String>): Boolean {
  for (let prefix of prefixes) {
    if (text.indexOf(prefix) == String.begin) { return true; }
  }
  false
}

export let either(parts: List<String>, prefix: String): Boolean {
  for (let part of parts) {
    if (part == "all" || String.begin == part.indexOf(prefix)) { return true; }
  }
  false
}

export let literal(parts: List<String>): Boolean {
  for (let part of parts) {
    if (part != "π" && part.indexOf("π") == String.begin) { return true; }
  }
  false
}

export let explicit(text: String, prefixes: List<String>): Boolean {
  for (let prefix of prefixes) {
    if (text.indexOf(prefix, text.end) == String.begin) { return true; }
  }
  false
}

export let inspected(text: String, prefixes: List<String>, visit: fn (String): String): Boolean {
  for (let prefix of prefixes) {
    if (text.indexOf(visit(prefix)) == String.begin) { return true; }
  }
  false
}

export let changed(text: String, prefixes: List<String>): Boolean {
  var current = text;
  for (let prefix of prefixes) {
    current = "x${current}";
    if (current.indexOf(prefix) == String.begin) { return true; }
  }
  false
}

test("prefix scans preserve empty, Unicode, reversed and offset semantics") {
  let none: List<String> = [];
  assert(!accepts("π", none));
  assert(accepts("", [""]));
  assert(accepts("π🐙", ["🐙", "π"]));
  assert(!accepts("xπ", ["π", "π🐙"]));
  assert(either(["a", "π🐙"], "π"));
  assert(either(["all"], "π"));
  assert(!literal(["π", "xπ"]));
  assert(literal(["π", "π🐙"]));
  assert(!explicit("π", ["π", ""]));
}

test("prefix scans stop at the first match and preserve mutations") {
  let observe: fn (String): String = fn (part: String): String {
    if (part == "b") { panic(); }
    part
  };
  assert(inspected("abc", ["z", "a", "b"], observe));
  assert(!inspected("abc", ["z"], observe));
  assert(changed("a", ["a", "xxa"]));
}
"#;
    with_library("elixir-prefix-loop", &[("prefix.temper", source)], |dir| {
        let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(status, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        let body = |name: &str| {
            text.split_once(&format!("def {name}("))
                .unwrap()
                .1
                .split_once("\n  end")
                .unwrap()
                .0
        };
        for name in ["accepts", "either", "literal"] {
            let code = body(name);
            assert!(
                code.contains("Enum.any?(") && code.contains("String.starts_with?("),
                "{code}"
            );
            assert!(
                !code.contains("temper_at(") && !code.contains("throw("),
                "{code}"
            );
        }
        for name in ["explicit", "inspected", "changed"] {
            let code = body(name);
            assert!(!code.contains("Enum.any?("), "{code}");
        }
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (status, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(status, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 4 of 4\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_literal_search_requires_nonempty_needle_and_default_start() {
    let source =
        r#"export let contains(text: String): Boolean { text.indexOf("東京") is StringIndex }"#;
    with_library("elixir-search", &[("search.temper", source)], |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(
            text.contains(r#":binary.match(text, "東京") != :nomatch"#),
            "{text}"
        );
        for (changed, call) in [
            (source.replace("東京", ""), r#"temper_search(text, "", 0)"#),
            (
                source.replace("東京\"", "東京\", text.end"),
                r#"temper_search(text, "東京", byte_size(text))"#,
            ),
        ] {
            fs::write(Path::new(dir).join("search.temper"), changed).unwrap();
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let generated =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert!(generated.contains(call), "{generated}");
            assert!(
                !generated.contains(r#":binary.match(text, "東京")"#),
                "{generated}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_guard_tails_keep_branch_work_and_condition_state_lazy() {
    let source = r#"
let check(log: StringBuilder, hit: Boolean): Boolean {
  log.append("?");
  hit
}
export let run(log: StringBuilder, first: Boolean, later: Boolean, third: Boolean): String {
  if (first) {
    log.append("early");
    return log.toString();
  }
  if (check(log, later)) { return log.toString(); }
  if (third) { log.append("third"); return log.toString(); }
  log.append("last");
  log.toString()
}
export let remaining(n: Int): Int {
  if (n < 0) { return 0; }
  if (n == 0) { return 1; }
  let x = n + 1;
  x * 2
}
test("only reached tests and selected continuations update the heap") {
  let log = new StringBuilder();
  assert(run(log, true, true, true) == "early");
  assert(run(log, false, true, true) == "early?");
  assert(run(log, false, false, true) == "early??third");
  assert(run(log, false, false, false) == "early??third?last");
  assert(log.toString() == "early??third?last");
  assert(remaining(-1) == 0);
  assert(remaining(0) == 1);
  assert(remaining(3) == 8);
}
"#;
    with_library("elixir-guard-tail", &[("guard.temper", source)], |dir| {
        let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(status, 0, "{out}{err}");
        let text =
            fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(
            !text.contains(":temper_return") && text.contains("cond do"),
            "{text}"
        );
        let missed = text
            .split_once("if first do")
            .unwrap()
            .1
            .split_once("else")
            .unwrap()
            .1;
        assert!(missed.contains("check(state, log, later)"), "{text}");
        if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
            let (status, out, err) = tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
            assert_eq!(status, 0, "{out}{err}");
            assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_return_guards_select_lazily_without_throwing() {
    let source = r#"
export let choose(a: Boolean, b: Boolean, pick: fn (Int): Int): Int {
  if (a && b) { pick(1) } else if (a || b) { pick(2) } else { pick(3) }
}
export let select(first: Boolean, later: fn (): Boolean): Int {
  if (first) { return 1; }
  if (later()) { return 2; }
  3
}
export let maybe(first: Boolean, later: fn (): Boolean, value: Boolean): Boolean? {
  if (first) { return value; }
  if (later()) { return null; }
  false
}
"#;
    let checks = r#"
test("later conditions run only on fallthrough") {
  let one(n: Int): Int { if (n == 1) { n } else { panic() } }
  let two(n: Int): Int { if (n == 2) { n } else { panic() } }
  let three(n: Int): Int { if (n == 3) { n } else { panic() } }
  assert(choose(true, true, one) == 1);
  assert(choose(false, true, two) == 2);
  assert(choose(true, false, two) == 2);
  assert(choose(false, false, three) == 3);
  let skipped: fn (): Boolean = fn (): Boolean { console.log("should never run"); false };
  assert(maybe(true, skipped, false) == false);
  assert(maybe(true, skipped, true) == true);
  assert(maybe(false, fn (): Boolean { true }, false) == null);
  assert(maybe(false, fn (): Boolean { false }, true) == false);
  assert(select(true, skipped) == 1);
  assert(select(false, fn (): Boolean { true }) == 2);
  assert(select(false, fn (): Boolean { false }) == 3);
}
"#;
    with_library(
        "elixir-return-guards",
        &[("guards.temper", source), ("guards.test.temper", checks)],
        |dir| {
            let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(status, 0, "{out}{err}");
            let generated =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert!(
                generated.contains("cond do")
                    && generated.contains("(a and b) -> pick.(1)")
                    && generated.contains("(a or b) -> pick.(2)")
                    && generated.contains("true -> pick.(3)")
                    && generated.contains("first -> value")
                    && generated.contains("later.() -> nil")
                    && generated.contains("true -> false")
                    && generated.contains("later.() -> 2")
                    && !generated.contains(":temper_return"),
                "{generated}"
            );
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (status, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(status, 0, "{out}{err}");
                assert!(
                    !format!("{out}{err}").contains("should never run"),
                    "{out}{err}"
                );
                assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_legacy_query_pair_requires_opaque_values_without_plug() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/query_pair.temper");
    let binding = r#"{"kind":"query_pair","module":"Temper.Query","function":"decodePair"}"#;
    with_library("elixir-query-pair", &[], |dir| {
        let path = Path::new(dir);
        let build = |code: &str, manifest: &str| {
            fs::write(path.join("pair.temper"), code).unwrap();
            fs::write(path.join("elixir.bindings.json"), format!("[{manifest}]")).unwrap();
            tempest(&["build", "-w", dir, "-b", "elixir"])
        };
        let (status, out, err) = build(source, binding);
        assert_eq!(status, 0, "{out}{err}");
        let root = path.join("temper.out/elixir/a");
        assert!(
            fs::read_to_string(root.join("mix.exs"))
                .unwrap()
                .contains("deps: []")
        );
        if let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") {
            let output = std::process::Command::new(elixir)
                .current_dir(root)
                .args([
                    "-r",
                    "lib/main.ex",
                    "-r",
                    "lib/bindings.ex",
                    "-e",
                    r#"false = Code.ensure_loaded?(Plug.Conn.Query)
                       decode = fn pair, acc -> apply(Temper.Query, :decode_pair, [pair, acc]) end
                       %{"a" => [1, 2]} = Enum.reduce([{"a[]", 2}, {"a[]", 1}], %{}, decode)
                       %{"a" => nil} = decode.({"a[x]", 2}, %{"a" => nil})"#,
                ])
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        let (status, out, err) = build(source, &format!("{binding},{binding}"));
        assert!(
            status != 0 && format!("{out}{err}").contains("duplicate definition"),
            "{out}{err}"
        );
        let (status, out, err) = build(
            &source.replace(
                "T, String): Pair<Boolean, T>",
                "AnyValue, String): Pair<Boolean, T>",
            ),
            binding,
        );
        assert!(
            status != 0 && format!("{out}{err}").contains("expected a query pair decoder"),
            "{out}{err}"
        );
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_query_encoder_requires_opaque_entries_and_fragments_without_plug() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/query.temper");
    let source = &source[source.find("export let queryFields").unwrap()..];
    let binding = r#"{"kind":"query_encoder","module":"Temper.Query","function":"queryFields"}"#;
    with_library("elixir-query-encoder", &[], |dir| {
        let path = Path::new(dir);
        let build = |code: &str, manifest: &str| {
            fs::write(path.join("fields.temper"), code).unwrap();
            fs::write(path.join("elixir.bindings.json"), format!("[{manifest}]")).unwrap();
            tempest(&["build", "-w", dir, "-b", "elixir"])
        };
        let (status, out, err) = build(source, binding);
        assert_eq!(status, 0, "{out}{err}");
        let mix = fs::read_to_string(path.join("temper.out/elixir/a/mix.exs")).unwrap();
        assert!(mix.contains("deps: []"), "{mix}");
        if let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") {
            let result = std::process::Command::new(elixir)
                .current_dir(path.join("temper.out/elixir/a"))
                .args([
                    "-r",
                    "lib/main.ex",
                    "-r",
                    "lib/bindings.ex",
                    "-e",
                    r#"false = Code.ensure_loaded?(Plug.Conn.Query)
                       "a[]=1&a[]=2&b[c]=%26" = Temper.Query.encode(a: [1, 2], b: %{c: "&"})"#,
                ])
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
        }
        let (status, out, err) = build(source, &format!("{binding},{binding}"));
        assert!(
            status != 0 && format!("{out}{err}").contains("duplicate definition"),
            "{out}{err}"
        );
        for code in [
            source
                .replace("<E, I>", "<E>")
                .replace("encode: fn (String, E): I,", "encode: fn (String, E): E,")
                .replace("(entry: E): I =>", "(entry: E): E =>")
                .replace("List<I>", "List<E>"),
            source.replace("name: fn (E): String?", "name: fn (E): String"),
            source
                .replace("omit: fn (E): Boolean", "omit: fn (E): Int")
                .replace("!omit(entry)", "omit(entry) == 0"),
            source
                .replace("encode: fn (String, E)", "encode: fn (E, String)")
                .replace("encode(field, entry)", "encode(entry, field)"),
        ] {
            let (status, out, err) = build(&code, binding);
            assert!(
                status != 0 && format!("{out}{err}").contains("expected a generic query encoder"),
                "{out}{err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_query_bindings_check_decoder_ownership_and_opaque_types() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/query.temper");
    let maps = include_str!("../../temper-be-elixir/examples/plug/src/maps.temper");
    let decoder = r#"{"kind":"query_decoder","module":"Temper.Query","function":"queryPairs","path":"queryPath","groups":"queryGroups"}"#;
    let fetch = r#"{"kind":"fetch_query","module":"Temper.Conn","function":"queryParams","query_module":"Temper.Query"}"#;
    with_library("elixir-query-contract", &[("maps.temper", maps)], |dir| {
        let reject = |code: &str, bindings: &str, reason: &str| {
            fs::write(Path::new(dir).join("query.temper"), code).unwrap();
            fs::write(
                Path::new(dir).join("elixir.bindings.json"),
                format!("[{bindings}]"),
            )
            .unwrap();
            let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert!(
                status != 0 && format!("{out}{err}").contains(reason),
                "{reason}: {out}{err}"
            );
        };
        let validator =
            r#"{"kind":"utf8_validator","module":"Temper.Query","function":"invalidUtf8Message"}"#;
        let shared = decoder.replace(r#""path":"#, r#""validator":"Temper.Query","path":"#);
        reject(source, &shared, "validator must name a utf8_validator");
        reject(
            source,
            &validator.replace("invalidUtf8Message", "queryPath"),
            "expected UTF-8 diagnostic",
        );
        reject(
            source,
            &format!("{decoder},{validator}"),
            "duplicate definition",
        );
        let finished = shared.replace(r#""path":"#, r#""finish":"queryFinish","path":"#);
        reject(
            source,
            &format!(
                "{},{}",
                finished.replace("queryFinish", "queryGroups"),
                validator
            ),
            "expected a generic query finalizer",
        );
        let inserted = finished.replace("queryGroups", "queryInsert");
        reject(
            &source.replace(
                "exists: fn (D, G): Boolean, open: fn (D, G): D",
                "open: fn (D, G): D, exists: fn (D, G): Boolean",
            ),
            &format!("{inserted},{validator}"),
            "expected a generic query group fold",
        );
        fs::write(Path::new(dir).join("query.temper"), source).unwrap();
        for (manifest, private, insert) in [
            (decoder.to_owned(), true, false),
            (format!("{finished},{validator}"), false, false),
            (format!("{inserted},{validator}"), false, true),
        ] {
            fs::write(
                Path::new(dir).join("elixir.bindings.json"),
                format!("[{manifest}]"),
            )
            .unwrap();
            let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(status, 0, "{out}{err}");
            let lib = Path::new(dir).join("temper.out/elixir/a/lib");
            let code = fs::read_to_string(lib.join("bindings.ex")).unwrap();
            assert_eq!(code.contains("Temper.A.query_insert("), insert);
            assert_eq!(code.contains("Temper.A.query_finish("), !private);
            assert_eq!(code.contains("defp validate_utf8!"), private);
            assert!(!code.contains("Temper.Query.validate_utf8!"));
            if let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") {
                let result = Command::new(elixir).current_dir(lib).args(["-r","main.ex","-r","bindings.ex","-e",r#"
                %{"a" => ["1", "2"], "k" => "last"} =
                  Temper.Query.decode("a[]=1&k=x&a[]=2&k=last", [], ArgumentError)
                %{"a" => "seed"} = Temper.Query.decode("a[]=1", [{"a", "seed"}], ArgumentError)
                %{"a" => %{nil => %{"x" => "1"}, "b" => "2"}} =
                  Temper.Query.decode("a[][x]=1&a[b]=2", [], ArgumentError)
                %{"x" => <<226,130>>} = Temper.Query.decode("x=%E2%82", [], ArgumentError, false)
                try do
                  Temper.Query.decode("x=%E2%82", [], ArgumentError)
                  raise "missing error"
                rescue
                  e in ArgumentError -> "invalid UTF-8 on urlencoded params, got byte 226" = Exception.message(e)
                end
                "#]).output().unwrap();
                assert!(
                    result.status.success(),
                    "{}",
                    String::from_utf8_lossy(&result.stderr)
                );
            }
        }
        reject(source, fetch, "query_module must name a query_decoder");
        let both = format!("{fetch},{decoder}");
        reject(
            source,
            &both.replace(
                r#""query_module":"#,
                r#""length_error":"queryParams","query_module":"#,
            ),
            "expected a query length check",
        );
        reject(
            source,
            &both.replace(
                "query_module\":\"Temper.Query",
                "query_module\":\"Temper.Other",
            ),
            "query_module must name a query_decoder",
        );
        reject(
            source,
            &both.replace("queryPairs", "queryParams"),
            "expected a generic query fold",
        );
        reject(
            source,
            &both.replace("queryParams", "overlayMap"),
            "expected a generic query merge",
        );
        reject(
            source,
            &both.replace("queryGroups", "queryPairs"),
            "expected a generic query group fold",
        );
        for path in ["queryPairs", "queryParams", "missing", "prependQueryRoot"] {
            reject(
                source,
                &both.replace("queryPath", path),
                "expected an exported query path",
            );
        }
        reject(
            &source.replace("export let queryPath", "let queryPath"),
            &both,
            "expected an exported query path",
        );
        for repeat in [fetch, decoder] {
            reject(source, &format!("{both},{repeat}"), "duplicate definition");
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_callback_state_guard_uses_the_selected_temper_predicate() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/callbacks.temper");
    let config = r#"[{"kind":"run_before_send","module":"Temper.Example","function":"runCallbacks","states":"isPrepared"}]"#;
    with_library(
        "elixir-callback-states",
        &[("elixir.bindings.json", config)],
        |dir| {
            let root = Path::new(dir);
            let restricted =
                source.replace(r#" || state == "set_file" || state == "set_chunked""#, "");
            fs::write(root.join("callbacks.temper"), &restricted).unwrap();
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let generated =
                fs::read_to_string(root.join("temper.out/elixir/a/lib/bindings.ex")).unwrap();
            assert!(generated.contains(
                "Temper.A.run_callbacks(private[:before_send] || [], %{conn | state: state})"
            ));
            assert!(generated.contains("when state in [:set] do"), "{generated}");
            for bad in [
                r#"state == "other""#,
                "isUnsent(state)",
                "console.log(state); true",
            ] {
                let invalid = restricted.replace(
                    "Boolean {\n  state == \"set\"\n}",
                    &format!("Boolean {{\n  {bad}\n}}"),
                );
                fs::write(root.join("callbacks.temper"), invalid).unwrap();
                let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
                assert!(
                    code != 0 && format!("{out}{err}").contains("literal Plug states"),
                    "{out}{err}"
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_cookie_overflow_requires_a_proven_wire_byte_bound() {
    let callbacks = include_str!("../../temper-be-elixir/examples/plug/src/callbacks.temper");
    let config = r#"[{"kind":"send_resp","module":"Temper.Example","function":"sendResponse","cookie_overflow":"overflow"}]"#;
    with_library(
        "elixir-cookie-limit",
        &[
            ("elixir.bindings.json", config),
            ("callbacks.temper", callbacks),
        ],
        |dir| {
            let root = Path::new(dir);
            let build = |ty: &str, expr: &str| {
                fs::write(
                    root.join("limit.temper"),
                    format!("export let overflow(n: {ty}): Boolean {{ {expr} }}"),
                )
                .unwrap();
                tempest(&["build", "-w", dir, "-b", "elixir"])
            };
            for (expr, limit) in [
                ("n > 0i64", 0i64),
                ("n >= 8193i64", 8192),
                ("257i64 < n", 257),
                ("4294967297i64 <= n", 4294967296),
            ] {
                let (code, out, err) = build("Int64", expr);
                assert_eq!(code, 0, "{expr}: {out}{err}");
                let generated =
                    fs::read_to_string(root.join("temper.out/elixir/a/lib/bindings.ex")).unwrap();
                assert!(
                    generated.contains(&format!("when byte_size(cookie) > {limit} do")),
                    "{generated}"
                );
                assert!(
                    generated.contains(&format!("exceeds maximum size of {limit} bytes")),
                    "{generated}"
                );
                assert!(
                    !generated.contains("4096") && !generated.contains("Temper.A.overflow("),
                    "{generated}"
                );
            }
            for expr in [
                "n < 4096i64",
                "n >= 0i64",
                "n == 4096i64",
                "n + 1i64 > 12i64",
                "console.log(\"checked\"); n > 1i64",
            ] {
                let (code, out, err) = build("Int64", expr);
                assert!(
                    code != 0
                        && format!("{out}{err}").contains("direct comparison of encoded bytes"),
                    "{expr}: {out}{err}"
                );
            }
            let (code, out, err) = build("Int", "n > 4096");
            assert!(
                code != 0 && format!("{out}{err}").contains("cookie overflow predicate (Int64)"),
                "{out}{err}"
            );
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_literal_choices_use_heads_only_for_distinct_work_free_branches() {
    let source = r#"
export let choose(key: String, left: Int, right: Int, miss: Int): Int {
  if (key == "á") { left } else if (key == "b") { right } else { miss }
}
export let repeated(key: String, left: Int, right: Int, miss: Int): Int {
  if (key == "a") { left } else if (key == "a") { right } else { miss }
}
export let changed(key: String, left: Int, right: Int, miss: Int): Int {
  if (key == "a") { left + 1 } else if (key == "b") { right } else { miss }
}
test("string choice keeps order and fallback") {
  assert(choose("á", 1, 2, 3) == 1);
  assert(choose("b", 1, 2, 3) == 2);
  assert(choose("B", 1, 2, 3) == 3);
  assert(repeated("a", 1, 2, 3) == 1);
  assert(changed("a", 1, 2, 3) == 2);
}
"#;
    with_library(
        "elixir-string-choice",
        &[("choice.temper", source)],
        |dir| {
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            for expected in [
                r#"def choose(key, left, _, _) when key === "á", do: left"#,
                r#"def choose(key, _, right, _) when key === "b", do: right"#,
                "def choose(_, _, _, miss), do: miss",
                "def repeated(key, left, right, miss) do",
                "def changed(key, left, right, miss) do",
            ] {
                assert!(text.contains(expected), "{text}");
            }
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_chunk_policy_proves_recursive_order_and_lazy_delivery() {
    let transport = include_str!("../../temper-be-elixir/examples/plug/src/transport.temper");
    let callbacks = include_str!("../../temper-be-elixir/examples/plug/src/callbacks.temper");
    let legacy = r#"[{"kind":"send_resp","module":"Temper.Example","function":"sendResponse"}]"#;
    let policy = r#","chunk":{"empty":"emptyData","send":"sendChunk"}"#;
    let binding = legacy.replace("}]", &format!("{policy}}}]"));
    with_library("elixir-chunk", &[("callbacks.temper", callbacks)], |dir| {
        let root = Path::new(dir);
        let build = |source: &str, manifest: &str| {
            fs::write(root.join("transport.temper"), source).unwrap();
            fs::write(root.join("elixir.bindings.json"), manifest).unwrap();
            tempest(&["build", "-w", dir, "-b", "elixir"])
        };
        let emitted =
            || fs::read_to_string(root.join("temper.out/elixir/a/lib/bindings.ex")).unwrap();
        let (code, out, err) = build(transport, &binding);
        assert_eq!(code, 0, "{out}{err}");
        let generated = emitted();
        assert!(generated.contains("empty_iodata?(head) and empty_iodata?(rest)"));
        assert!(!generated.contains(".empty_data("));
        assert!(!generated.contains(".send_chunk("));
        let (code, out, err) = build(transport, legacy);
        assert_eq!(code, 0, "{out}{err}");
        assert_eq!(generated, emitted());

        let replies = binding.replace(r#""send":"sendChunk""#, r#""send":"sendChunk","reply":{"function":"chunkReply","accepted":"ChunkAccepted","updated":"ChunkUpdated","failed":"ChunkFailed"}"#);
        let (code, out, err) = build(transport, &replies);
        assert_eq!(code, 0, "{out}{err}");
        let native = emitted();
        let case = native
            .split_once("case adapter.chunk(payload, data) do")
            .unwrap()
            .1;
        assert_eq!(native.matches("adapter.chunk(payload, data)").count(), 1);
        assert!(
            case.find("{:ok, body, next}").unwrap() < case.find("{:error, _} = error").unwrap()
        );
        assert!(!native.contains("ChunkAccepted") && !native.contains(".chunk_reply("));
        let portable = fs::read_to_string(root.join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(portable.contains("def chunk_reply(%ChunkAccepted{}, keep, _, _)"));
        assert!(portable.contains("def chunk_reply(%ChunkUpdated{}, _, advance, _)"));
        assert!(portable.contains("def chunk_reply(%ChunkFailed{}, _, _, fail)"));

        // The native case follows variant declaration order, independently
        // of how the source spells the conditional.
        let reordered = transport
            .replace("class ChunkUpdated()", "class Temp()")
            .replace("class ChunkFailed()", "class ChunkUpdated()")
            .replace("class Temp()", "class ChunkFailed()");
        let (code, out, err) = build(&reordered, &replies);
        assert_eq!(code, 0, "{out}{err}");
        assert_eq!(generated, emitted());
        for (source, manifest, reason) in [
            (
                transport.replace("advance()", "keep()"),
                replies.clone(),
                "does not match",
            ),
            (
                transport.replace("advance()", "keep(); advance()"),
                replies.clone(),
                "invoking one action",
            ),
            (
                format!("{transport}\nexport class Extra() extends ChunkReply {{}}"),
                replies.clone(),
                "does not match",
            ),
            (
                transport.to_owned(),
                replies.replace("ChunkUpdated", "ChunkFailed"),
                "does not match",
            ),
            (
                transport.to_owned(),
                replies.replace("chunkReply", "sendChunk"),
                "generic chunk reply",
            ),
        ] {
            let (code, out, err) = build(&source, &manifest);
            assert!(
                code != 0 && format!("{out}{err}").contains(reason),
                "{reason}: {out}{err}"
            );
        }

        // The host's empty cases and nonempty cons pattern are disjoint.
        let swapped = transport
            .replace(
                "empty(data)) {\n    true\n  } else if (cons(data)",
                "cons(data)",
            )
            .replace(
                "} else { false }",
                "} else if (empty(data)) { true } else { false }",
            );
        let (code, out, err) = build(&swapped, &binding);
        assert_eq!(code, 0, "{out}{err}");
        let swapped = emitted();
        assert!(
            swapped.find("defp empty_iodata?([head").unwrap()
                < swapped.find("defp empty_iodata?([])").unwrap()
        );

        for (from, to, reason) in [
            ("first(data)", "rest(data)", "head-first"),
            ("rest(data)", "first(data)", "head-first"),
            ("&& emptyData", "|| emptyData", "head-first"),
            (
                "empty, cons, first, rest)",
                "cons, empty, first, rest)",
                "head-first",
            ),
            ("} else { false }", "} else { true }", "head-first"),
            (
                "if (empty(data))",
                "console.log(\"extra\"); if (empty(data))",
                "head-first",
            ),
            (
                "if (empty) { unchanged }",
                "if (empty) { write(data) }",
                "lazy chunk",
            ),
            ("else { write(data) }", "else { unchanged }", "lazy chunk"),
        ] {
            let invalid = transport.replace(from, to);
            assert_ne!(invalid, transport);
            let (code, out, err) = build(&invalid, &binding);
            assert!(
                code != 0 && format!("{out}{err}").contains(reason),
                "{from}: {out}{err}"
            );
        }
        for (name, reason) in [
            ("emptyData", "generic iodata"),
            ("sendChunk", "generic chunk"),
        ] {
            let (code, out, err) = build(transport, &binding.replace(name, "responsePayload"));
            assert!(
                code != 0 && format!("{out}{err}").contains(reason),
                "{out}{err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_cookie_headers_require_an_enumerable_only_fold() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/callbacks.temper");
    let binding = r#"[{"kind":"send_resp","module":"Temper.Example","function":"sendResponse","cookie_headers":"cookieHeaders"}]"#;
    with_library("elixir-cookie-fold", &[], |dir| {
        let root = Path::new(dir);
        let build = |source: &str, binding: &str| {
            fs::write(root.join("callbacks.temper"), source).unwrap();
            fs::write(root.join("elixir.bindings.json"), binding).unwrap();
            tempest(&["build", "-w", dir, "-b", "elixir"])
        };
        let emitted =
            || fs::read_to_string(root.join("temper.out/elixir/a/lib/bindings.ex")).unwrap();
        let (code, out, err) = build(source, binding);
        assert_eq!(code, 0, "{out}{err}");
        assert!(emitted().contains(
            ".cookie_headers(ready.resp_cookies, ready.resp_headers, &encode_cookie!/2)"
        ));
        let portable = fs::read_to_string(root.join("temper.out/elixir/a/lib/main.ex")).unwrap();
        assert!(portable.contains("@compile {:inline, [prepend: 2]}"));
        assert!(!portable.contains("[register_before_send: 2]"));
        assert!(portable.contains("Enum.reduce(cookies, headers,"));
        assert!(!portable.contains("Enum.to_list(cookies)"));
        let legacy = binding.replace(r#","cookie_headers":"cookieHeaders""#, "");
        let (code, out, err) = build(source, &legacy);
        assert_eq!(code, 0, "{out}{err}");
        assert!(emitted().contains("Enum.reduce(ready.resp_cookies,"));
        let (code, out, err) = build(source, &binding.replace("cookieHeaders", "sendAction"));
        assert!(
            code != 0 && format!("{out}{err}").contains("expected generic cookie entries"),
            "{out}{err}"
        );
        for invalid in [
            source.replace("encode(entry.key", "encode(cookies[0].key"),
            source.replace(
                "cookies.reduceFrom(headers)",
                "cookies.reduceFrom([new Pair(\"x\", \"y\")])",
            ),
        ] {
            let (code, out, err) = build(&invalid, binding);
            assert!(
                code != 0 && format!("{out}{err}").contains("expected a direct cookie fold"),
                "{out}{err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_response_state_policy_checks_opaque_inputs_and_callback_shape() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/callbacks.temper");
    with_library("elixir-state-error", &[], |dir| {
        let root = Path::new(dir);
        let build = |source: &str, binding: &str| {
            fs::write(root.join("callbacks.temper"), source).unwrap();
            fs::write(root.join("elixir.bindings.json"), binding).unwrap();
            tempest(&["build", "-w", dir, "-b", "elixir"])
        };
        let emitted =
            || fs::read_to_string(root.join("temper.out/elixir/a/lib/bindings.ex")).unwrap();
        for (kind, function, args) in [
            ("send_resp", "sendResponse", "expected, ready.state"),
            ("run_before_send", "runCallbacks", "state, result.state"),
        ] {
            let binding = format!(
                r#"[{{"kind":"{kind}","module":"Temper.Example","function":"{function}","state_error":"responseStateError"}}]"#
            );
            let (code, out, err) = build(source, &binding);
            assert_eq!(code, 0, "{out}{err}");
            let generated = emitted();
            assert!(generated.contains(&format!(
                "Temper.A.response_state_error({args}, &Kernel.===/2)"
            )));
            assert!(!generated.contains("cannot send/change response"));
            let legacy = binding.replace(r#","state_error":"responseStateError""#, "");
            let (code, out, err) = build(source, &legacy);
            assert_eq!(code, 0, "{out}{err}");
            assert!(emitted().contains("cannot send/change response"));

            for signature in [
                "(expected: T, actual: T, same: fn (T): Boolean): String? { null }",
                "(expected: T, actual: String, same: fn (T, T): Boolean): String? { null }",
                r#"(expected: T, actual: T, same: fn (T, T): Boolean): String { "error" }"#,
            ] {
                let invalid = format!("{source}\nexport let bad<T>{signature}\n");
                let (code, out, err) =
                    build(&invalid, &binding.replace("responseStateError", "bad"));
                assert_ne!(code, 0);
                assert!(
                    format!("{out}{err}").contains("expected state_error policy"),
                    "{out}{err}"
                );
            }
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_compiles_delivery_modes_only_for_matching_adapter_contracts() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/callbacks.temper");
    let binding = r#"[{"kind":"send_resp","module":"Temper.Example","function":"sendResponse","delivery":"deliveryMode"}]"#;
    with_library("elixir-delivery", &[], |dir| {
        let root = Path::new(dir);
        let build = |source: &str, binding: &str| {
            fs::write(root.join("callbacks.temper"), source).unwrap();
            fs::write(root.join("elixir.bindings.json"), binding).unwrap();
            tempest(&["build", "-w", dir, "-b", "elixir"])
        };
        let emitted =
            || fs::read_to_string(root.join("temper.out/elixir/a/lib/bindings.ex")).unwrap();
        let (code, out, err) = build(source, binding);
        assert_eq!(code, 0, "{out}{err}");
        let original = emitted();
        assert!(!original.contains("delivery_mode("));
        let legacy = binding.replace(r#","delivery":"deliveryMode""#, "");
        let (code, out, err) = build(source, &legacy);
        assert_eq!(code, 0, "{out}{err}");
        assert_eq!(original, emitted());

        // Check that clause ordering comes from the Temper body.
        let chunk = "state == \"set_chunked\") {\n    chunked";
        let file = "state == \"set_file\") {\n    file";
        let reordered = source
            .replace(chunk, "SWAP")
            .replace(file, chunk)
            .replace("SWAP", file);
        let (code, out, err) = build(&reordered, binding);
        assert_eq!(code, 0, "{out}{err}");
        let changed = emitted();
        let dispatch = changed.split_once("case expected do").unwrap().1;
        assert!(dispatch.find(":set_file ->").unwrap() < dispatch.find(":set_chunked ->").unwrap());
        assert!(dispatch.contains(
            "{:file, adapter.send_file(payload, ready.status, headers, path, offset, length)}"
        ));

        for (from, to, reason) in [
            (
                "else { invalid }",
                "else { response }",
                "reject unrecognized states",
            ),
            ("    chunked\n", "    file\n", "does not match its adapter"),
            (file, chunk, "unique delivery states"),
            (
                "    response\n",
                "    console.log(state); response\n",
                "literal state comparisons",
            ),
            (
                " else if (state == \"set_file\") {\n    file\n  }",
                "",
                "cover all three",
            ),
            ("invalid: T", "invalid: Int", "expected delivery selector"),
        ] {
            let mut invalid = source.replacen(from, to, 1);
            if from == "invalid: T" {
                invalid = invalid.replace("else { invalid }", "else { response }");
            }
            let (code, out, err) = build(&invalid, binding);
            assert!(
                code != 0 && format!("{out}{err}").contains(reason),
                "{from}: {out}{err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_send_action_compiles_only_proven_state_selections() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/callbacks.temper");
    let binding = r#"[{"kind":"send_resp","module":"Temper.Example","function":"sendResponse","action":"sendAction"}]"#;
    with_library("elixir-send-action", &[], |dir| {
        let root = Path::new(dir);
        fs::write(root.join("elixir.bindings.json"), binding).unwrap();
        let build = |source: &str| {
            fs::write(root.join("callbacks.temper"), source).unwrap();
            tempest(&["build", "-w", dir, "-b", "elixir"])
        };
        let changed = source.replacen(r#"state == "unset""#, r#"state == "upgraded""#, 1);
        let (status, out, err) = build(&changed);
        assert_eq!(status, 0, "{out}{err}");
        let text = fs::read_to_string(root.join("temper.out/elixir/a/lib/bindings.ex")).unwrap();
        assert!(
            text.contains("def send_resp(%Plug.Conn{state: :upgraded}), do: raise(ArgumentError"),
            "{text}"
        );
        assert!(
            text.contains(
                "def send_resp(%Plug.Conn{state: :set} = conn), do: deliver_response(conn)"
            ),
            "{text}"
        );
        assert!(
            !text.contains("send_action(") && !text.contains("send_resp(%Plug.Conn{state: :unset}"),
            "{text}"
        );

        for (from, to, reason) in [
            ("missing: T", "missing: Int", "expected send action"),
            (
                "    missing",
                "    deliver",
                "can only deliver a set response",
            ),
            (
                "else { sent }",
                "else { deliver }",
                "can only deliver a set response",
            ),
            (r#""unset""#, r#""set""#, "unique literal Plug states"),
            (r#""unset""#, r#""unknown""#, "unique literal Plug states"),
            (
                "    missing",
                "    console.log(state); missing",
                "expected literal state comparisons",
            ),
        ] {
            let mut invalid = source.replacen(from, to, 1);
            if from == "missing: T" {
                invalid = invalid.replacen("    missing", "    sent", 1);
            }
            let (status, out, err) = build(&invalid);
            assert!(
                status != 0 && format!("{out}{err}").contains(reason),
                "{to}: {out}{err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_multipart_builder_checks_generic_iodata_and_otp_dependencies() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/multipart_builder.temper");
    let manifest = r#"[{"kind":"multipart_builder","module":"Temper.Encode","function":"multipartFrame","boundary":"multipartBoundary"}]"#;
    with_library(
        "elixir-multipart-builder",
        &[("elixir.bindings.json", manifest)],
        |dir| {
            let root = Path::new(dir);
            let build = |src: &str| {
                fs::write(root.join("builder.temper"), src).unwrap();
                tempest(&["build", "-b", "elixir", "-w", dir])
            };
            let (code, out, err) = build(source);
            assert_eq!(code, 0, "{out}{err}");
            let project = root.join("temper.out/elixir/a");
            let mix = fs::read_to_string(project.join("mix.exs")).unwrap();
            assert!(mix.contains("deps: []") && mix.contains(":crypto"));
            let generated = fs::read_to_string(project.join("lib/bindings.ex")).unwrap();
            assert!(generated.contains("Temper.A.multipart_frame("));
            assert!(!generated.contains(":plug_multipart"));
            for (invalid, expected) in [
                (
                    source
                        .replace("fn (Int): String", "fn (Int64): String")
                        .replace("(48)", "(48i64)"),
                    "expected multipart boundary policy",
                ),
                (
                    source
                        .replace("fn (List<List<T>>, T): T", "fn (List<List<T>>, Boolean): T")
                        .replace("nest(rows, newline)", "nest(rows, first)"),
                    "expected multipart frame policy",
                ),
            ] {
                let (code, out, err) = build(&invalid);
                assert!(
                    code != 0 && format!("{out}{err}").contains(expected),
                    "{out}{err}"
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_multipart_headers_require_checked_search_and_result_callbacks() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/multipart_headers.temper");
    let manifest =
        r#"[{"kind":"multipart_headers","module":"Temper.Scan","function":"multipartHeaders"}]"#;
    with_library(
        "elixir-multipart-headers",
        &[("elixir.bindings.json", manifest)],
        |dir| {
            let root = Path::new(dir);
            let build = |src: &str| {
                fs::write(root.join("scan.temper"), src).unwrap();
                tempest(&["build", "-b", "elixir", "-w", dir])
            };
            let (code, out, err) = build(source);
            assert_eq!(code, 0, "{out}{err}");
            let project = root.join("temper.out/elixir/a");
            assert!(
                fs::read_to_string(project.join("mix.exs"))
                    .unwrap()
                    .contains("deps: []")
            );
            let generated = fs::read_to_string(project.join("lib/bindings.ex")).unwrap();
            assert!(generated.contains("Temper.A.multipart_headers("));
            assert!(!generated.contains(":plug_multipart"));
            for invalid in [
                source.replace("Int64", "Int").replace("i64", ""),
                source.replace("find: fn (): Int64?", "find: fn (): Int64"),
                source
                    .replace("parse: fn (Int64): T", "parse: fn (Int64, Boolean): T")
                    .replace("parse(width)", "parse(width, true)")
                    .replace("parse(after)", "parse(after, false)"),
            ] {
                let (code, out, err) = build(&invalid);
                assert!(
                    code != 0 && format!("{out}{err}").contains("expected multipart header policy"),
                    "{out}{err}"
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_multipart_body_preserves_wide_offsets_without_plug() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/multipart_body.temper");
    let manifest =
        r#"[{"kind":"multipart_body","module":"Temper.Scan","function":"multipartBody"}]"#;
    with_library(
        "elixir-multipart-body",
        &[("elixir.bindings.json", manifest)],
        |dir| {
            let root = Path::new(dir);
            let build = |src: &str| {
                fs::write(root.join("scanner.temper"), src).unwrap();
                tempest(&["build", "-b", "elixir", "-w", dir])
            };
            let (code, out, err) = build(source);
            assert_eq!(code, 0, "{out}{err}");
            let project = root.join("temper.out/elixir/a");
            let mix = fs::read_to_string(project.join("mix.exs")).unwrap();
            assert!(mix.contains("deps: []"), "{mix}");
            let generated = fs::read_to_string(project.join("lib/bindings.ex")).unwrap();
            assert!(generated.contains("@compile {:inline, scan_body: 8}"));
            assert!(generated.contains("from = ((size - width) - 3)"));
            assert!(!generated.contains("temper_wrap("));
            assert!(!generated.contains(":plug_multipart"));
            let public = fs::read_to_string(project.join("lib/main.ex")).unwrap();
            assert!(public.contains("temper_wrap((size - width), 64)"));
            // Specialize the supplied body, including changes to its arithmetic.
            let (code, out, err) = build(&source.replace("3i64", "5i64"));
            assert_eq!(code, 0, "{out}{err}");
            let generated = fs::read_to_string(project.join("lib/bindings.ex")).unwrap();
            assert!(generated.contains("from = ((size - width) - 5)"));
            // A possibly overflowing intermediate cannot be cancelled, and
            // dependencies outside the binding must stay in the root module.
            for changed in [
                source.replace(
                    "size - width",
                    "size + 9223372036854775807i64 - 9223372036854775807i64 - width",
                ),
                format!(
                    "let extra(): Int64 {{ 3i64 }}\n{}",
                    source.replace("3i64", "extra()")
                ),
            ] {
                let (code, out, err) = build(&changed);
                assert_eq!(code, 0, "{out}{err}");
                let generated = fs::read_to_string(project.join("lib/bindings.ex")).unwrap();
                assert!(
                    generated.contains("Temper.A.multipart_body("),
                    "{generated}"
                );
                assert!(!generated.contains("defp scan_body("));
            }
            for wrong in [
                source.replace("Int64", "Int").replace("i64", ""),
                source.replace("findBoundary: fn (): Int64?", "findBoundary: fn (): Int64"),
                source
                    .replace(
                        "split: fn (Int64, Boolean)",
                        "split: fn (Int64, Boolean, Int64)",
                    )
                    .replace("hit, true)", "hit, true, size)")
                    .replace("partial, false)", "partial, false, size)"),
            ] {
                let (code, out, err) = build(&wrong);
                assert!(
                    code != 0 && format!("{out}{err}").contains("expected multipart body policy"),
                    "{out}{err}"
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_optional_delegate_checks_failure_policy_and_default_exports() {
    let binding = r#"{"kind":"optional_delegate","module":"Temper.Facade","function":"missing","target":"Example.Host","name":"open","params":["path","opts"],"default_options":true}"#;
    let source = r#"export let missing(): Pair<String, String> { new Pair("warning", "missing") }"#;
    with_library("elixir-optional", &[], |dir| {
        let root = Path::new(dir);
        let build = |src: &str, manifest: &str| {
            fs::write(root.join("optional.temper"), src).unwrap();
            fs::write(root.join("elixir.bindings.json"), format!("[{manifest}]")).unwrap();
            tempest(&["build", "-b", "elixir", "-w", dir])
        };
        let (code, out, err) = build(source, binding);
        assert_eq!(code, 0, "{out}{err}");
        let project = root.join("temper.out/elixir/a");
        let mix = fs::read_to_string(project.join("mix.exs")).unwrap();
        assert!(mix.contains("deps: []"), "{mix}");
        let generated = fs::read_to_string(project.join("lib/bindings.ex")).unwrap();
        assert!(generated.contains(r"def open(path, opts \\ [])"));
        assert!(generated.contains("Example.Host.open(path, opts)"));
        assert!(!generated.contains("@deprecated"));
        let short = binding
            .replace(r#""path","opts""#, r#""path""#)
            .replace("true", "false");
        for (invalid, message) in [
            (
                binding.replace("Example.Host", "Temper.Facade"),
                "external Elixir module",
            ),
            (
                binding.replace("Example.Host", "Bad.Host()"),
                "external Elixir module",
            ),
            (
                binding.replace("open", "end"),
                "invalid Elixir function name",
            ),
            (
                binding.replace("opts", "path"),
                "duplicate optional delegate parameter",
            ),
            (
                binding.replace(r#""path","opts""#, ""),
                "missing final options",
            ),
            (format!("{short},{binding}"), "duplicate definition"),
            (format!("{binding},{short}"), "duplicate definition"),
        ] {
            let (code, out, err) = build(source, &invalid);
            assert!(
                code != 0 && format!("{out}{err}").contains(message),
                "{out}{err}"
            );
        }
        for invalid in [
            "export let missing(): String { \"missing\" }",
            "export let missing(): Pair<String, Int> { new Pair(\"warning\", 1) }",
            "export let missing(reason: String): Pair<String, String> { new Pair(reason, reason) }",
        ] {
            let (code, out, err) = build(invalid, binding);
            assert!(
                code != 0 && format!("{out}{err}").contains("optional dependency failure policy"),
                "{out}{err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_legacy_mime_requires_a_typed_policy_and_only_mime() {
    let binding = r#"{"kind":"legacy_mime","module":"Temper.Legacy","function":"validMime"}"#;
    let source = include_str!("../../temper-be-elixir/examples/plug/src/mime.temper");
    with_library("elixir-mime", &[], |dir| {
        let root = Path::new(dir);
        let build = |src: &str, manifest: &str| {
            fs::write(root.join("mime.temper"), src).unwrap();
            fs::write(root.join("elixir.bindings.json"), format!("[{manifest}]")).unwrap();
            tempest(&["build", "-b", "elixir", "-w", dir])
        };
        let (code, out, err) = build(source, binding);
        assert_eq!(code, 0, "{out}{err}");
        let project = root.join("temper.out/elixir/a");
        let mix = fs::read_to_string(project.join("mix.exs")).unwrap();
        assert!(mix.contains("{:mime,") && !mix.contains("{:plug,"), "{mix}");
        let generated = fs::read_to_string(project.join("lib/bindings.ex")).unwrap();
        assert!(generated.contains("Temper.A.valid_mime(MIME.extensions(type))"));
        for invalid in [
            source.replace("List<String>", "List<Int>"),
            source.replace("List<String>", "String"),
            source
                .replace("Boolean", "Int")
                .replace("!extensions.isEmpty", "extensions.length"),
        ] {
            let (code, out, err) = build(&invalid, binding);
            assert!(
                code != 0 && format!("{out}{err}").contains("expected MIME validity policy"),
                "{out}{err}"
            );
        }
        let (code, out, err) = build(source, &format!("{binding},{binding}"));
        assert!(
            code != 0 && format!("{out}{err}").contains("duplicate definition"),
            "{out}{err}"
        );
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_push_and_task_bindings_require_checked_policies() {
    let callbacks = include_str!("../../temper-be-elixir/examples/plug/src/callbacks.temper");
    let maps = include_str!("../../temper-be-elixir/examples/plug/src/maps.temper");
    let push = r#"{"kind":"server_push","module":"Temper.Example","function":"pushAction"}"#;
    let tasks = r#"{"kind":"conn_map","module":"Temper.Example","function":"setEntry","field":"assigns","tasks":true}"#;
    with_library(
        "elixir-conn-compat",
        &[("callbacks.temper", callbacks), ("maps.temper", maps)],
        |dir| {
            let build = |manifest: &str| {
                fs::write(
                    Path::new(dir).join("elixir.bindings.json"),
                    format!("[{manifest}]"),
                )
                .unwrap();
                tempest(&["build", "-b", "elixir", "-w", dir])
            };
            let project = Path::new(dir).join("temper.out/elixir/a");
            let (code, out, err) = build(&tasks.replace("true", "false"));
            assert_eq!(code, 0, "{out}{err}");
            assert!(
                !fs::read_to_string(project.join("lib/bindings.ex"))
                    .unwrap()
                    .contains("async_assign")
            );
            let (code, out, err) = build(&format!("{tasks},{push}"));
            assert_eq!(code, 0, "{out}{err}");
            let source = fs::read_to_string(project.join("lib/bindings.ex")).unwrap();
            assert!(source.contains("Temper.A.push_action(state in @unsent"));
            assert!(source.contains("assign(conn, key, Task.async(fun))"));
            assert!(source.contains("assign(conn, key, Task.await(task, timeout))"));
            assert!(
                fs::read_to_string(project.join("mix.exs"))
                    .unwrap()
                    .contains("{:mime,")
            );
            for (bad, reason) in [
                (
                    tasks.replace("assigns", "private"),
                    "tasks requires an assigns insertion",
                ),
                (
                    tasks.replace("setEntry", "mergeEntries"),
                    "tasks requires an assigns insertion",
                ),
                (
                    push.replace("pushAction", "informAction"),
                    "expected push policy",
                ),
                (format!("{push},{push}"), "duplicate definition"),
            ] {
                let (code, out, err) = build(&bad);
                assert!(
                    code != 0 && format!("{out}{err}").contains(reason),
                    "{bad}: {out}{err}"
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_inform_checks_opaque_actions_sender_and_all_arities() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/callbacks.temper");
    let inform = r#"{"kind":"inform","module":"Temper.Example","function":"informAction"}"#;
    let send = r#"{"kind":"send_resp","module":"Temper.Example","function":"sendResponse"}"#;
    with_library("elixir-inform", &[], |dir| {
        let reject = |code: &str, bindings: &str, reason: &str| {
            fs::write(Path::new(dir).join("callbacks.temper"), code).unwrap();
            fs::write(
                Path::new(dir).join("elixir.bindings.json"),
                format!("[{bindings}]"),
            )
            .unwrap();
            let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert!(
                status != 0 && format!("{out}{err}").contains(reason),
                "{reason}: {out}{err}"
            );
        };
        reject(source, inform, "inform requires send_resp");
        reject(
            source,
            &format!(
                "{inform},{}",
                send.replace("Temper.Example", "Temper.Other")
            ),
            "inform requires send_resp",
        );
        let bindings = format!("{inform},{send}");
        reject(
            &source
                .replace("invalid: T, alreadySent: T", "invalid: Int, alreadySent: T")
                .replace("return invalid;", "return required;"),
            &bindings,
            "expected an inform selector",
        );
        reject(
            source,
            &format!("{bindings},{inform}"),
            "duplicate definition",
        );
        for (name, arity) in [("inform", 2), ("dispatch_inform", 4)] {
            let inputs = vec![r#""arg""#; arity - 1].join(",");
            let params = (1..arity)
                .map(|i| format!("a{i}: String"))
                .collect::<Vec<_>>()
                .join(", ");
            let code = format!("{source}\nexport let other({params}): String {{ a1 }}");
            let extra = format!(
                r#"{{"kind":"conn","module":"Temper.Example","function":"other","name":"{name}","inputs":[{inputs}]}}"#
            );
            reject(
                &code,
                &format!("{bindings},{extra}"),
                &format!("{name}/{arity}"),
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_file_delivery_requires_a_proven_nul_check_and_matching_sender() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/callbacks.temper");
    let file = r#"{"kind":"send_file","module":"Temper.Example","function":"invalidFilePath"}"#;
    let send = r#"{"kind":"send_resp","module":"Temper.Example","function":"sendResponse"}"#;
    with_library("elixir-file-contract", &[], |dir| {
        let build = |code: &str, bindings: &str, diagnostic: &str| {
            fs::write(Path::new(dir).join("callbacks.temper"), code).unwrap();
            fs::write(
                Path::new(dir).join("elixir.bindings.json"),
                format!("[{bindings}]"),
            )
            .unwrap();
            let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert!(
                status != 0 && format!("{out}{err}").contains(diagnostic),
                "{out}{err}"
            );
        };
        build(source, file, "send_file requires send_resp");
        build(
            source,
            &format!("{file},{}", send.replace("Temper.Example", "Temper.Other")),
            "send_file requires send_resp",
        );
        let bindings = format!("{file},{send}");
        build(
            &source.replace(r"\u{0}", "x"),
            &bindings,
            "direct NUL search",
        );
        build(
            &source.replace("path.indexOf", r#""constant".indexOf"#),
            &bindings,
            "direct NUL search",
        );
        for arity in 3..=5 {
            let inputs = vec![r#""arg""#; arity - 1].join(",");
            let params = (1..arity)
                .map(|i| format!("a{i}: String"))
                .collect::<Vec<_>>()
                .join(", ");
            let code = format!("{source}\nexport let other({params}): String {{ a1 }}");
            let extra = format!(
                r#"{{"kind":"conn","module":"Temper.Example","function":"other","name":"send_file","inputs":[{inputs}]}}"#
            );
            build(
                &code,
                &format!("{bindings},{extra}"),
                &format!("send_file/{arity}"),
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_adapter_bindings_check_nested_functional_interfaces() {
    let named = r#"export @fun interface Update<C, S>(state: S): C;
export @fun interface Advance<C, S>(conn: C, state: S): C;
export @fun interface Read<C, S, O, R>(state: S, options: O, update: Update<C, S>): R;
export let readBody<C, S, O, R>(
  conn: C, state: S, options: O, read: Read<C, S, O, R>, advance: Advance<C, S>,
): R {
  let update: Update<C, S> = fn (next: S): C { advance(conn, next) };
  read(state, options, update)
}
"#;
    let binding = r#"[{"kind":"read_body","module":"Temper.Conn","function":"readBody"}]"#;
    with_library(
        "elixir-nested-callback",
        &[("elixir.bindings.json", binding)],
        |dir| {
            let path = Path::new(dir);
            let build = |source: &str| {
                fs::write(path.join("body.temper"), source).unwrap();
                tempest(&["build", "-w", dir, "-b", "elixir"])
            };
            let lib = path.join("temper.out/elixir/a/lib");
            let mut generated = Vec::new();
            for source in [
                named.to_owned(),
                named
                    .replace(
                        "read: Read<C, S, O, R>",
                        "read: fn (S, O, update: fn (S): C): R",
                    )
                    .replace("advance: Advance<C, S>", "advance: fn (C, S): C")
                    .replace("let update: Update<C, S>", "let update: fn (S): C"),
            ] {
                let (status, out, err) = build(&source);
                assert_eq!(status, 0, "{out}{err}");
                generated.push((
                    fs::read_to_string(lib.join("main.ex")).unwrap(),
                    fs::read_to_string(lib.join("bindings.ex")).unwrap(),
                ));
            }
            assert_eq!(generated[0], generated[1]);
            assert!(
                generated[0]
                    .1
                    .contains("adapter.read_req_body(state, opts)")
            );
            // The body still invokes the continuation exactly once, but its
            // result is no longer the opaque connection required by the host.
            let widened = named
                .replace("update: Update<C, S>", "update: Update<AnyValue, S>")
                .replace("fn (next: S): C", "fn (next: S): AnyValue");
            let (status, out, err) = build(&widened);
            assert!(
                status != 0 && format!("{out}{err}").contains("expected opaque connection"),
                "{out}{err}"
            );
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_upgrade_requires_a_fresh_payload_and_single_dispatch() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/body.temper");
    let binding =
        r#"{"kind":"upgrade_adapter","module":"Temper.Conn","function":"upgradeAdapter"}"#;
    let call = "upgrade(state, protocol, args, update)";
    with_library("elixir-upgrade", &[], |dir| {
        let path = Path::new(dir);
        let build = |code: &str, manifest: &str| {
            fs::write(path.join("body.temper"), code).unwrap();
            fs::write(path.join("elixir.bindings.json"), format!("[{manifest}]")).unwrap();
            tempest(&["build", "-w", dir, "-b", "elixir"])
        };
        let (status, out, err) = build(source, binding);
        assert_eq!(status, 0, "{out}{err}");
        let generated =
            fs::read_to_string(path.join("temper.out/elixir/a/lib/bindings.ex")).unwrap();
        assert!(
            generated.contains("@unsent [:unset, :set, :set_chunked, :set_file]"),
            "{generated}"
        );
        for (code, manifest, reason) in [
            (
                source.replace("advance(conn, next)", "advance(conn, state)"),
                binding.to_owned(),
                "expected one upgrade",
            ),
            (
                source.replace(call, &format!("{call}; {call}")),
                binding.to_owned(),
                "expected one upgrade",
            ),
            (
                source.replace(call, "conn"),
                binding.to_owned(),
                "expected one upgrade",
            ),
            (
                source
                    .replace("protocol: P, args: A,\n", "protocol: P, args: P,\n")
                    .replace(
                        "upgrade: AdapterUpgrade<C, S, P, A>",
                        "upgrade: AdapterUpgrade<C, S, P, P>",
                    ),
                binding.to_owned(),
                "expected opaque connection",
            ),
            (
                source.to_owned(),
                format!("{binding},{binding}"),
                "duplicate definition",
            ),
        ] {
            let (status, out, err) = build(&code, &manifest);
            assert!(
                status != 0 && format!("{out}{err}").contains(reason),
                "{reason}: {out}{err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_adapter_queries_require_a_single_opaque_call() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/body.temper");
    let binding = r#"{"kind":"adapter_query","module":"Temper.Conn","function":"queryAdapter","callback":"get_peer_data"}"#;
    with_library("elixir-query", &[], |dir| {
        let path = Path::new(dir);
        fs::write(path.join("elixir.bindings.json"), format!("[{binding}]")).unwrap();
        for code in [
            source.to_owned(),
            source.replace("query: AdapterQuery<S, R>", "query: fn (S): R"),
        ] {
            fs::write(path.join("body.temper"), code).unwrap();
            let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(status, 0, "{out}{err}");
            let lib = path.join("temper.out/elixir/a/lib");
            let main = fs::read_to_string(lib.join("main.ex")).unwrap();
            let bindings = fs::read_to_string(lib.join("bindings.ex")).unwrap();
            assert!(main.contains("query.(state)"));
            assert!(!main.contains("defprotocol AdapterQuery"));
            assert!(bindings.contains("adapter.get_peer_data(state)"));
        }
        for (code, manifest, reason) in [
            (
                source.replace("query(state)", "query(state); query(state)"),
                binding.to_owned(),
                "expected a single query",
            ),
            (
                source.replace(
                    "<S, R>(state: S, query: AdapterQuery<S, R>",
                    "<R>(state: Int, query: AdapterQuery<Int, R>",
                ),
                binding.to_owned(),
                "expected a single query",
            ),
            (
                source.to_owned(),
                binding.replace("get_peer_data", "send_resp"),
                "expected a Plug metadata callback",
            ),
            (
                source.to_owned(),
                format!("{binding},{binding}"),
                "duplicate definition",
            ),
        ] {
            fs::write(Path::new(dir).join("body.temper"), code).unwrap();
            fs::write(
                Path::new(dir).join("elixir.bindings.json"),
                format!("[{manifest}]"),
            )
            .unwrap();
            let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert!(
                status != 0 && format!("{out}{err}").contains(reason),
                "{reason}: {out}{err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_parser_read_errors_require_matching_exception_bindings() {
    with_library(
        "elixir-parser-errors",
        &[
            (
                "body.temper",
                include_str!("../../temper-be-elixir/examples/plug/src/body.temper"),
            ),
            (
                "maps.temper",
                include_str!("../../temper-be-elixir/examples/plug/src/maps.temper"),
            ),
            (
                "query.temper",
                include_str!("../../temper-be-elixir/examples/plug/src/query.temper"),
            ),
            (
                "parsers.temper",
                include_str!("../../temper-be-elixir/examples/plug/src/parsers.temper"),
            ),
            (
                "exceptions.temper",
                include_str!("../../temper-be-elixir/examples/plug/src/exceptions.temper"),
            ),
        ],
        |dir| {
            let root = Path::new(dir);
            let build = |manifest: &serde_json::Value| {
                fs::write(root.join("elixir.bindings.json"), manifest.to_string()).unwrap();
                tempest(&["build", "-b", "elixir", "-w", dir])
            };
            let mut manifest = serde_json::json!([
                {"kind":"form_parser","module":"Temper.Form","function":"parseForm","connection":"Temper.Conn","query_module":"Temper.Query"},
                {"kind":"json_parser","module":"Temper.Json","function":"jsonParams","accepts":"acceptsJson","connection":"Temper.Conn"},
                {"kind":"read_body","module":"Temper.Conn","function":"readBody"},
                {"kind":"query_decoder","module":"Temper.Query","function":"queryPairs","path":"queryPath","groups":"queryGroups"},
                {"kind":"exception","module":"Temper.ConnectionFailure","function":"badRequestErrorDefaults"},
                {"kind":"exception","module":"Temper.Slow","function":"timeoutErrorDefaults"},
                {"kind":"exception","module":"Temper.Cause","function":"malformedRequest","render":{"field":"exception","status":400}},
                {"kind":"exception","module":"Temper.Media","function":"unsupportedMedia","render":{"field":"media_type","status":415}},
                {"kind":"exception","module":"Temper.Plain","function":"notSentErrorDefaults"}
            ]);
            let file = root.join("temper.out/elixir/a/lib/bindings.ex");
            for (field, value, diagnostic) in [
                (
                    "parse_error",
                    "Temper.ConnectionFailure",
                    "exception renderer with status 400",
                ),
                (
                    "parse_error",
                    "Temper.Media",
                    "exception renderer with status 400",
                ),
                (
                    "parse_error",
                    "Temper.Missing",
                    "exception renderer with status 400",
                ),
            ] {
                let mut bad = manifest.clone();
                bad[1][field] = value.into();
                let (code, out, err) = build(&bad);
                assert!(
                    code != 0 && format!("{out}{err}").contains(diagnostic),
                    "{out}{err}"
                );
            }
            let mut wrong_shape = manifest.clone();
            wrong_shape[0]["bad_encoding"] = "Temper.Cause".into();
            let (code, out, err) = build(&wrong_shape);
            assert!(
                code != 0 && format!("{out}{err}").contains("exception binding with status 400"),
                "{out}{err}"
            );
            manifest[1]["parse_error"] = "Temper.Cause".into();
            for (pointer, value, diagnostic) in [
                (
                    "/6/render/status",
                    serde_json::json!(415),
                    "exception renderer with status 400",
                ),
                ("/6/render/status", serde_json::json!(99), "renderer status"),
                (
                    "/6/function",
                    serde_json::json!("unsupportedMedia"),
                    "exception renderer with 2",
                ),
                (
                    "/7/function",
                    serde_json::json!("malformedRequest"),
                    "media_type renderer with 1",
                ),
                (
                    "/7/render/field",
                    serde_json::json!("bogus"),
                    "unknown variant",
                ),
            ] {
                let mut bad = manifest.clone();
                *bad.pointer_mut(pointer).unwrap() = value;
                let (code, out, err) = build(&bad);
                assert!(
                    code != 0 && format!("{out}{err}").contains(diagnostic),
                    "{out}{err}"
                );
            }
            manifest[0]["bad_encoding"] = "Temper.Slow".into();
            let (code, out, err) = build(&manifest);
            assert!(
                code != 0 && format!("{out}{err}").contains("status 400"),
                "{out}{err}"
            );
            manifest[0]["bad_encoding"] = "Temper.ConnectionFailure".into();
            let (code, out, err) = build(&manifest);
            assert_eq!(code, 0, "{out}{err}");
            let original = fs::read_to_string(&file).unwrap();
            assert!(original.contains("raise Plug.TimeoutError"));
            assert!(original.contains("raise(Plug.BadRequestError)"));
            let mut portable = manifest.clone();
            for i in [0, 1] {
                portable[i]["read_failure"] = "jsonParams".into();
                let (code, out, err) = build(&portable);
                assert!(
                    code != 0 && format!("{out}{err}").contains("expected read failure policy"),
                    "{out}{err}"
                );
                portable[i]["read_failure"] = "readFailure".into();
            }
            let (code, out, err) = build(&portable);
            assert_eq!(code, 0, "{out}{err}");
            let generated = fs::read_to_string(&file).unwrap();
            assert_eq!(
                generated.matches("read_failure(reason, :timeout, Plug.TimeoutError, Plug.BadRequestError, &Kernel.===/2)").count(),
                2
            );
            for i in [0, 1] {
                manifest[i]["read_errors"] = serde_json::json!({"bad_request":"Temper.ConnectionFailure","timeout":"Temper.Slow"});
                for (field, value, diagnostic) in [
                    ("bad_request", "Temper.Slow", "status 400"),
                    ("timeout", "Temper.Missing", "status 408"),
                    ("timeout", "Temper.Plain", "status 408"),
                    ("timeout", "Temper.Conn", "status 408"),
                ] {
                    let mut bad = manifest.clone();
                    bad[i]["read_errors"][field] = value.into();
                    let (code, out, err) = build(&bad);
                    assert!(
                        code != 0 && format!("{out}{err}").contains(diagnostic),
                        "{out}{err}"
                    );
                }
            }
            let (code, out, err) = build(&manifest);
            assert_eq!(code, 0, "{out}{err}");
            assert_eq!(
                fs::read_to_string(file).unwrap(),
                original
                    .replace("Plug.Parsers.ParseError", "Temper.Cause")
                    .replace("Plug.Parsers.BadEncodingError", "Temper.ConnectionFailure")
                    .replace("Plug.TimeoutError", "Temper.Slow")
                    .replace("Plug.BadRequestError", "Temper.ConnectionFailure")
            );
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_form_parser_requires_exact_lazy_dispatch_and_checked_dependencies() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/body.temper");
    let query = include_str!("../../temper-be-elixir/examples/plug/src/query.temper");
    let maps = include_str!("../../temper-be-elixir/examples/plug/src/maps.temper");
    let decoder = r#"{"kind":"query_decoder","module":"Temper.Query","function":"queryPairs","path":"queryPath","groups":"queryGroups"}"#;
    let read = r#"{"kind":"read_body","module":"Temper.Conn","function":"readBody"}"#;
    let parser = r#"{"kind":"form_parser","module":"Temper.Parser","function":"parseForm","connection":"Temper.Conn","query_module":"Temper.Query"}"#;
    with_library(
        "elixir-form",
        &[("maps.temper", maps), ("query.temper", query)],
        |dir| {
            let path = Path::new(dir);
            let build = |code: &str, bindings: &str| {
                fs::write(path.join("body.temper"), code).unwrap();
                fs::write(path.join("elixir.bindings.json"), format!("[{bindings}]")).unwrap();
                tempest(&["build", "-w", dir, "-b", "elixir"])
            };
            let bindings = format!("{parser},{decoder},{read}");
            for (manifest, diagnostic) in [
                (format!("{parser},{decoder}"), "requires read_body"),
                (format!("{parser},{read}"), "requires query_decoder"),
                (format!("{bindings},{parser}"), "duplicate definition"),
                (
                    format!(
                        "{parser},{decoder},{}",
                        read.replace("Temper.Conn", "Temper.Other")
                    ),
                    "requires read_body",
                ),
                (
                    format!(
                        "{parser},{read},{}",
                        decoder.replace("Temper.Query", "Temper.Other")
                    ),
                    "requires query_decoder",
                ),
            ] {
                let (code, out, err) = build(source, &manifest);
                assert!(
                    code != 0 && format!("{out}{err}").contains(diagnostic),
                    "{out}{err}"
                );
            }
            for invalid in [
                source.replace(" && ", " || "),
                source.replace("subtype ==", "mediaType =="),
                source.replace("read()", "read(); read()"),
                source.replace("    unhandled", "    read()"),
                source.replace("x-www-form-urlencoded", "json"),
            ] {
                let (code, out, err) = build(&invalid, &bindings);
                assert!(
                    code != 0 && format!("{out}{err}").contains("exact form media type dispatch"),
                    "{out}{err}"
                );
            }
            let alternate = source.replace("x-www-form-urlencoded", "json");
            let (code, out, err) = build(&alternate, &format!("{decoder},{read}"));
            assert_eq!(code, 0, "{out}{err}");
            let text = fs::read_to_string(path.join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert!(
                text.contains(r#"def parse_form("application", "json", read, _), do: read.()"#),
                "{text}"
            );
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_shared_adapter_reply_requires_complete_lazy_dispatch() {
    let body = include_str!("../../temper-be-elixir/examples/plug/src/body.temper");
    let reply = serde_json::json!({
        "function": "adapterReply", "advanced": "AdapterAdvanced", "rejected": "AdapterRejected"
    });
    with_library("elixir-adapter-reply", &[], |dir| {
        let path = Path::new(dir);
        let build = |code: &str, manifest: &serde_json::Value| {
            fs::write(path.join("body.temper"), code).unwrap();
            fs::write(path.join("elixir.bindings.json"), manifest.to_string()).unwrap();
            tempest(&["build", "-w", dir, "-b", "elixir"])
        };
        let emitted =
            || fs::read_to_string(path.join("temper.out/elixir/a/lib/bindings.ex")).unwrap();
        for (kind, function, operation, success, failure) in [
            (
                "read_body",
                "readBody",
                "adapter.read_req_body(state, opts)",
                "{tag, data, next}",
                "{:error, _} = error",
            ),
            (
                "upgrade_adapter",
                "upgradeAdapter",
                "adapter.upgrade(payload, protocol, args)",
                "{:ok, next}",
                "{:error, :not_supported}",
            ),
        ] {
            let mut manifest =
                serde_json::json!([{"kind":kind,"module":"Temper.Conn","function":function}]);
            let (code, out, err) = build(body, &manifest);
            assert_eq!(code, 0, "{out}{err}");
            let legacy = emitted();
            manifest[0]["reply"] = reply.clone();
            let (code, out, err) = build(body, &manifest);
            assert_eq!(code, 0, "{out}{err}");
            assert_eq!(legacy, emitted());
            assert_eq!(legacy.matches(operation).count(), 1);
            assert!(!legacy.contains(".adapter_reply("));
            let swapped = body
                .replace("class AdapterAdvanced()", "class Temp()")
                .replace("class AdapterRejected()", "class AdapterAdvanced()")
                .replace("class Temp()", "class AdapterRejected()");
            let (code, out, err) = build(&swapped, &manifest);
            assert_eq!(code, 0, "{out}{err}");
            let changed = emitted();
            assert!(changed.find(failure).unwrap() < changed.find(success).unwrap());

            for (invalid, reason) in [
                (
                    body.replace("{ commit() }", "{ reject() }"),
                    "does not match",
                ),
                (
                    body.replace("{ reject() }", "{ commit(); reject() }"),
                    "invoking one action",
                ),
                (
                    format!("{body}\nexport class Other() extends AdapterReply {{}}"),
                    "does not match",
                ),
                (
                    body.replace("reply: AdapterReply", "reply: AdapterReply?"),
                    "sealed adapter reply",
                ),
            ] {
                let (code, out, err) = build(&invalid, &manifest);
                assert!(
                    code != 0 && format!("{out}{err}").contains(reason),
                    "{kind} {reason}: {out}{err}"
                );
            }
            manifest[0]["reply"]["function"] = "readBody".into();
            let (code, out, err) = build(body, &manifest);
            assert!(
                code != 0 && format!("{out}{err}").contains("generic adapter reply"),
                "{out}{err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_body_reader_requires_one_call_and_fresh_state() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/body.temper");
    let binding = r#"{"kind":"read_body","module":"Temper.Conn","function":"readBody"}"#;
    let call = "read(state, options, update)";
    with_library("elixir-body", &[], |dir| {
        for (code, manifest, reason) in [
            (
                source.replace("advance(conn, next)", "advance(conn, state)"),
                binding.to_owned(),
                "expected one read",
            ),
            (
                source.replace(call, &format!("{call}; {call}")),
                binding.to_owned(),
                "expected one read",
            ),
            (
                source.replace("advance(conn, next)", "conn"),
                binding.to_owned(),
                "expected one read",
            ),
            (
                source
                    .replace("state: S, options: O,\n", "state: S, options: S,\n")
                    .replace(
                        "read: BodyReader<C, S, O, R>",
                        "read: BodyReader<C, S, S, R>",
                    ),
                binding.to_owned(),
                "expected opaque connection",
            ),
            (
                source.to_owned(),
                format!("{binding},{binding}"),
                "duplicate definition",
            ),
        ] {
            fs::write(Path::new(dir).join("body.temper"), code).unwrap();
            fs::write(
                Path::new(dir).join("elixir.bindings.json"),
                format!("[{manifest}]"),
            )
            .unwrap();
            let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert!(
                status != 0 && format!("{out}{err}").contains(reason),
                "{reason}: {out}{err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_boolean_clauses_only_split_complete_parameter_decisions() {
    let source = r#"
export let choose(a: Boolean, b: Boolean, fallback: fn (): Boolean): Boolean {
  if (!a) { fallback() } else if (b) { a } else { b }
}
export let effect(a: Boolean, b: fn (): Boolean): Boolean {
  if (a) { true } else if (b()) { true } else { false }
}
export let repeated(a: Boolean, b: Boolean): Boolean {
  if (a) { b } else if (a) { true } else { false }
}
export let prefix(a: Boolean, b: Boolean, observe: fn (): Boolean): Boolean {
  let saved = observe();
  if (a) { saved } else if (b) { a } else { b }
}
test("only the selected callback runs and tested arguments stay in scope") {
  let never: fn (): Boolean = fn (): Boolean { panic() };
  let yes: fn (): Boolean = fn (): Boolean { true };
  assert(choose(true, true, never));
  assert(!choose(true, false, never));
  assert(choose(false, false, yes));
  assert(choose(false, true, yes));
  assert(effect(true, never));
  assert(effect(false, yes));
  assert(!repeated(false, true));
  assert(prefix(true, false, yes));
}
"#;
    with_library(
        "elixir-boolean-clauses",
        &[("choose.temper", source)],
        |dir| {
            let (status, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(status, 0, "{out}{err}");
            let code =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            for pattern in [
                "choose(false, _, fallback)",
                "choose(true = a, true, _)",
                "choose(true, false = b, _)",
            ] {
                assert!(code.contains(pattern), "{code}");
            }
            for name in ["effect", "repeated", "prefix"] {
                assert_eq!(code.matches(&format!("def {name}(")).count(), 1, "{code}");
            }
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (status, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(status, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_error_handlers_check_policy_types_and_generated_dependencies() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/handler.temper");
    let callbacks = include_str!("../../temper-be-elixir/examples/plug/src/callbacks.temper");
    let wrapper = include_str!("../../temper-be-elixir/examples/plug/src/wrapper.temper");
    let handler = r#"{"kind":"error_handler","module":"Temper.Errors","function":"errorResponse","connection":"Temper.Conn","wrapper":"Temper.Failure"}"#;
    let send = r#"{"kind":"send_resp","module":"Temper.Conn","function":"sendResponse"}"#;
    let wrap = r#"{"kind":"exception_wrapper","module":"Temper.Failure","function":"exceptionForReraise"}"#;
    with_library(
        "elixir-error-handler",
        &[
            ("handler.temper", source),
            ("callbacks.temper", callbacks),
            ("wrapper.temper", wrapper),
        ],
        |dir| {
            let root = Path::new(dir);
            let build = |manifest: &str| {
                fs::write(root.join("elixir.bindings.json"), format!("[{manifest}]")).unwrap();
                tempest(&["build", "-w", dir, "-b", "elixir"])
            };
            let manifest = format!("{handler},{wrap},{send}");
            let (status, out, err) = build(&manifest);
            assert_eq!(status, 0, "{out}{err}");
            let code =
                fs::read_to_string(root.join("temper.out/elixir/a/lib/bindings.ex")).unwrap();
            for hook in [
                "Temper.A.error_response(",
                "Temper.Conn.send_resp(",
                "Temper.Conn.put_status(",
                "wrapped in [Temper.Failure, Plug.Conn.WrapperError]",
            ] {
                assert!(code.contains(hook), "{code}");
            }
            for (invalid, reason) in [
                (format!("{handler},{wrap}"), "requires put_status/2"),
                (format!("{send},{handler}"), "requires exception_wrapper"),
                (
                    manifest.replace(handler, &handler.replace("Temper.Failure", "bad")),
                    "invalid error handler",
                ),
                (format!("{manifest},{handler}"), "duplicate definition"),
            ] {
                let (status, out, err) = build(&invalid);
                assert!(
                    status != 0 && format!("{out}{err}").contains(reason),
                    "{reason}: {out}{err}"
                );
            }
            assert!(code.contains("&Plug.Exception.status/1"));
            assert!(!code.contains("@fallback_to_any"));
            fs::write(
                root.join("status.temper"),
                include_str!("../../temper-be-elixir/examples/plug/src/status.temper"),
            )
            .unwrap();
            let status_binding =
                r#"{"kind":"status","module":"Temper.Codes","function":"statuses"}"#;
            let config = r#""protocol":{"module":"Temper.Fault","function":"exceptionStatus","status":"Temper.Codes"}"#;
            let configured = manifest.replacen('{', &format!("{{{config},"), 1);
            let full = format!("{configured},{status_binding}");
            let (status, out, err) = build(&full);
            assert_eq!(status, 0, "{out}{err}");
            let code =
                fs::read_to_string(root.join("temper.out/elixir/a/lib/bindings.ex")).unwrap();
            for expected in [
                "defprotocol Temper.Fault do",
                "@fallback_to_any true",
                "defimpl Temper.Fault, for: Any",
                "&Temper.Fault.status/1",
                "Temper.Codes.code(",
                "Temper.A.exception_status(",
            ] {
                assert!(code.contains(expected), "{code}");
            }
            for (invalid, reason) in [
                (configured, "requires status binding"),
                (
                    full.replace("Temper.Fault", "Other.Exception"),
                    "conflicting exception protocol",
                ),
                (
                    full.replace("Temper.Fault", "Temper.Conn"),
                    "conflicting exception protocol",
                ),
                (
                    full.replace("Temper.Codes", "Temper.Fault.Any"),
                    "conflicting exception protocol",
                ),
                (
                    full.replace("exceptionStatus", "errorResponse"),
                    "expected exception status selector",
                ),
            ] {
                let (status, out, err) = build(&invalid);
                assert!(
                    status != 0 && format!("{out}{err}").contains(reason),
                    "{reason}: {out}{err}"
                );
            }
            let signature = source.split_once(" {\n").unwrap().0;
            for invalid in [
                signature.replace("fn (): R", "fn (T): R"),
                signature.replace("fn (R): Int", "fn (T): Int"),
                signature.replace("fn (Int, R): T", "fn (R, Int): T"),
                signature.replace("initial: T", "initial: R"),
                signature.replace("sent: Boolean", "sent: Int"),
            ] {
                fs::write(
                    root.join("handler.temper"),
                    format!("{invalid} {{ panic() }}"),
                )
                .unwrap();
                let (status, out, err) = build(&manifest);
                assert!(
                    status != 0
                        && format!("{out}{err}").contains("expected error response selector"),
                    "{invalid}: {out}{err}"
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_exception_wrappers_require_distinct_opaque_terms_and_no_plug() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/wrapper.temper");
    let binding = r#"{"kind":"exception_wrapper","module":"Temper.Failure","function":"exceptionForReraise"}"#;
    with_library(
        "elixir-exception-wrapper",
        &[("wrapper.temper", source)],
        |dir| {
            let root = Path::new(dir);
            let build = |manifest: &str| {
                fs::write(root.join("elixir.bindings.json"), format!("[{manifest}]")).unwrap();
                tempest(&["build", "-w", dir, "-b", "elixir"])
            };
            let (status, out, err) = build(binding);
            assert_eq!(status, 0, "{out}{err}");
            let project = root.join("temper.out/elixir/a");
            let mix = fs::read_to_string(project.join("mix.exs")).unwrap();
            assert!(mix.contains("deps: []"), "{mix}");
            if let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") {
                let output = std::process::Command::new(elixir)
                    .current_dir(project)
                    .args([
                        "-r",
                        "lib/main.ex",
                        "-r",
                        "lib/bindings.ex",
                        "-e",
                        r#"
defmodule Example do
  def check do
    stack = [{Example, :go, 1, []}]
    try do
      Temper.Failure.reraise(:original, :error, :badarg, stack)
      raise "expected exception"
    rescue
      e in Temper.Failure ->
        :original = e.conn
        :badarg = e.reason
        ^stack = __STACKTRACE__
        ^stack = e.stack
    end
  end
end
Example.check()
"#,
                    ])
                    .output()
                    .unwrap();
                assert!(
                    output.status.success(),
                    "{}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }
            let (status, out, err) = build(&format!("{binding},{binding}"));
            assert!(
                status != 0 && format!("{out}{err}").contains("duplicate definition"),
                "{out}{err}"
            );
            let signature = source.split_once(" {\n").unwrap().0;
            for invalid in [
                signature.replace("stack: S", "stack: R"),
                signature.replace("fn (R): S", "fn (R): R"),
                signature.replace("fn (R, S): R", "fn (S, R): R"),
                signature.replace("Pair<R, S>", "Pair<S, R>"),
                signature.replace("wrapped: Boolean", "wrapped: Int"),
            ] {
                fs::write(
                    root.join("wrapper.temper"),
                    format!("{invalid} {{ panic() }}"),
                )
                .unwrap();
                let (status, out, err) = build(binding);
                assert!(
                    status != 0 && format!("{out}{err}").contains("expected exception selector"),
                    "{invalid}: {out}{err}"
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_telemetry_checks_nested_callbacks_and_dependencies() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/telemetry.temper");
    let callbacks = include_str!("../../temper-be-elixir/examples/plug/src/callbacks.temper");
    let formatter = include_str!("../../temper-be-elixir/examples/plug/src/logger.temper");
    let logger = r#"{"kind":"logger","module":"Temper.Logging","function":"instrument","connection":"Temper.Conn","response":"logResponse"}"#;
    let telemetry = r#"{"kind":"telemetry","module":"Temper.Events","function":"instrument","connection":"Temper.Conn"}"#;
    let register =
        r#"{"kind":"before_send","module":"Temper.Conn","function":"registerBeforeSend"}"#;
    with_library(
        "elixir-telemetry",
        &[
            ("events.temper", source),
            ("callbacks.temper", callbacks),
            ("logger.temper", formatter),
        ],
        |dir| {
            let root = Path::new(dir);
            let build = |manifest: &str| {
                fs::write(root.join("elixir.bindings.json"), format!("[{manifest}]")).unwrap();
                tempest(&["build", "-w", dir, "-b", "elixir"])
            };
            let mix = || fs::read_to_string(root.join("temper.out/elixir/a/mix.exs")).unwrap();
            let (status, out, err) = build(register);
            assert_eq!(status, 0, "{out}{err}");
            assert!(!mix().contains(":telemetry"));
            let logging = format!("{register},{logger}");
            let (status, out, err) = build(&logging);
            assert_eq!(status, 0, "{out}{err}");
            assert!(!mix().contains(":telemetry"));
            for (invalid, reason) in [
                (
                    logging.replace("logResponse", "logDuration"),
                    "expected logger response formatter",
                ),
                (logger.to_string(), "requires register_before_send/2"),
                (
                    logging.replace("instrument", "logResponse"),
                    "expected opaque logger",
                ),
            ] {
                let (status, out, err) = build(&invalid);
                assert!(
                    status != 0 && format!("{out}{err}").contains(reason),
                    "{reason}: {out}{err}"
                );
            }
            let manifest = format!("{register},{telemetry}");
            let (status, out, err) = build(&manifest);
            assert_eq!(status, 0, "{out}{err}");
            assert!(mix().contains(":telemetry"));
            let (status, out, err) = build(telemetry);
            assert!(
                status != 0 && format!("{out}{err}").contains("requires register_before_send/2"),
                "{out}{err}"
            );
            let signature = source.split_once("): C {").unwrap().0;
            for invalid in [
                signature.replace("callback: fn (C): C", "callback: fn (C): T"),
                signature.replace("callback: fn (C): C", "callback: fn (T): C"),
                signature.replace("stop: fn (C, T)", "stop: fn (C, C)"),
                signature.replace("start: fn (C): T", "start: fn (C): Int"),
            ] {
                fs::write(
                    root.join("events.temper"),
                    format!("{invalid}): C {{ conn }}"),
                )
                .unwrap();
                let (status, out, err) = build(&manifest);
                assert!(
                    status != 0 && format!("{out}{err}").contains("expected opaque telemetry"),
                    "{invalid}: {out}{err}"
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_rewrite_checks_selectors_and_connection_ownership() {
    let rewrite = r#"{"kind":"rewrite_on","module":"Temper.Rewrite","connection":"Temper.Conn","function":"rewriteOn","header":"rewriteHeader","scheme":"rewriteScheme"}"#;
    let get = r#"{"kind":"conn","module":"Temper.Conn","function":"getHeader","name":"get_req_header","inputs":["req_headers","arg"]}"#;
    with_library(
        "elixir-rewrite",
        &[
            (
                "rewrite.temper",
                include_str!("../../temper-be-elixir/examples/plug/src/rewrite.temper"),
            ),
            (
                "headers.temper",
                include_str!("../../temper-be-elixir/examples/plug/src/headers.temper"),
            ),
        ],
        |dir| {
            let root = Path::new(dir);
            let build = |manifest: &str| {
                fs::write(root.join("elixir.bindings.json"), format!("[{manifest}]")).unwrap();
                tempest(&["build", "-w", dir, "-b", "elixir"])
            };
            let manifest = format!("{rewrite},{get}");
            let (status, out, err) = build(&manifest);
            assert_eq!(status, 0, "{out}{err}");
            let lib = root.join("temper.out/elixir/a/lib");
            let text = fs::read_to_string(lib.join("main.ex")).unwrap();
            assert!(
                text.contains("Enum.reduce(rules, conn, &apply_rule.(&2, &1))"),
                "{text}"
            );
            let selector = text
                .split_once("def rewrite_header(")
                .unwrap()
                .1
                .split_once("\n  end")
                .unwrap()
                .0;
            assert!(
                selector.contains("[value] ->")
                    && !selector.contains("length(values)")
                    && !selector.contains("temper_at(values"),
                "{selector}"
            );
            let bindings = fs::read_to_string(lib.join("bindings.ex")).unwrap();
            for function in ["rewrite_on", "rewrite_header", "rewrite_scheme"] {
                assert!(
                    bindings.contains(&format!("Temper.A.{function}(")),
                    "{bindings}"
                );
            }
            for (invalid, reason) in [
                (
                    manifest.replace("rewriteOn", "rewriteHeader"),
                    "rewrite fold",
                ),
                (
                    manifest.replace("rewriteHeader", "rewriteScheme"),
                    "rewrite header selector",
                ),
                (
                    manifest.replace("rewriteScheme", "rewriteHeader"),
                    "rewrite scheme selector",
                ),
                (
                    manifest.replace(rewrite, &rewrite.replace("Temper.Conn", "bad")),
                    "invalid rewrite connection",
                ),
                (
                    manifest.replace("req_headers", "resp_headers"),
                    "request header lookup",
                ),
                (rewrite.to_string(), "requires get_req_header/2"),
                (format!("{manifest},{rewrite}"), "duplicate definition"),
            ] {
                let (status, out, err) = build(&invalid);
                assert!(
                    status != 0 && format!("{out}{err}").contains(reason),
                    "{reason}: {out}{err}"
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_request_id_checks_callback_and_connection_ownership() {
    let middleware = include_str!("../../temper-be-elixir/examples/plug/src/middleware.temper");
    let headers = include_str!("../../temper-be-elixir/examples/plug/src/headers.temper");
    let maps = include_str!("../../temper-be-elixir/examples/plug/src/maps.temper");
    let request = r#"{"kind":"request_id","module":"Temper.Trace","function":"traceRequest","connection":"Temper.Conn"}"#;
    let get = r#"{"kind":"conn","module":"Temper.Conn","function":"getHeader","name":"get_req_header","inputs":["req_headers","arg"]}"#;
    let assign =
        r#"{"kind":"conn_map","module":"Temper.Conn","function":"setEntry","field":"assigns"}"#;
    let put = r#"{"kind":"put_header","module":"Temper.Conn","function":"putHeader","field":"resp_headers"}"#;
    with_library(
        "elixir-request-id",
        &[
            ("middleware.temper", middleware),
            ("headers.temper", headers),
            ("maps.temper", maps),
        ],
        |dir| {
            let root = Path::new(dir);
            let build = |manifest: &str| {
                fs::write(root.join("elixir.bindings.json"), format!("[{manifest}]")).unwrap();
                tempest(&["build", "-w", dir, "-b", "elixir"])
            };
            let manifest = format!("{request},{get},{assign},{put}");
            let (status, out, err) = build(&manifest);
            assert_eq!(status, 0, "{out}{err}");
            let lib = root.join("temper.out/elixir/a/lib");
            let text = fs::read_to_string(lib.join("main.ex")).unwrap();
            let selector = text
                .split_once("def request_id(")
                .unwrap()
                .1
                .split_once("\n  end")
                .unwrap()
                .0;
            assert!(
                selector.contains("[first | _] ->") && !selector.contains("length(values)"),
                "{selector}"
            );
            let bindings = fs::read_to_string(lib.join("bindings.ex")).unwrap();
            for fragment in [
                "Temper.A.trace_request(",
                "assignment || nil, &byte_size/1, &generate_request_id/0",
                "&Temper.Conn.assign/3",
                "&Temper.Conn.put_resp_header(&1, header, &2)",
            ] {
                assert!(bindings.contains(fragment), "{bindings}");
            }
            // The policy must keep its connection and assignment key
            // independent even when both callbacks have the correct arity.
            let wrong = r#"
export let wrongKey<C, K>(
    conn: C, values: List<String>, assignment: K?,
    size: fn (String): Int, fresh: fn (): String, log: fn (String): Void,
    assign: fn (C, String, String): C, put: fn (C, String): C,
): C { conn }
"#;
            fs::write(root.join("wrong.temper"), wrong).unwrap();
            for (invalid, reason) in [
                (
                    manifest.replace("traceRequest", "wrongKey"),
                    "expected request ID policy",
                ),
                (
                    manifest.replace("traceRequest", "requestId"),
                    "expected request ID policy",
                ),
                (
                    manifest.replace("Temper.Conn", "bad"),
                    "invalid request ID connection",
                ),
                (
                    manifest.replace(get, &get.replace("req_headers", "resp_headers")),
                    "request header lookup",
                ),
                (
                    manifest.replace(get, &get.replace("Temper.Conn", "Temper.Other")),
                    "requires get_req_header/2",
                ),
                (
                    manifest.replace(assign, &assign.replace("assigns", "private")),
                    "requires assign/3",
                ),
                (
                    manifest.replace(put, &put.replace("resp_headers", "req_headers")),
                    "requires put_resp_header/3",
                ),
                (format!("{manifest},{request}"), "duplicate definition"),
            ] {
                let (status, out, err) = build(&invalid);
                assert!(
                    status != 0 && format!("{out}{err}").contains(reason),
                    "{reason}: {out}{err}"
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_upload_validates_policies_and_only_supervises_opted_in_services() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/uploads.temper");
    let upload = r#"{"kind":"upload","module":"Temper.Files","function":"reserveUpload","transfer":"transferUpload"}"#;
    with_library("elixir-upload", &[("uploads.temper", source)], |dir| {
        let root = Path::new(dir);
        let build = |manifest: &str| {
            fs::write(root.join("elixir.bindings.json"), format!("[{manifest}]")).unwrap();
            tempest(&["build", "-w", dir, "-b", "elixir"])
        };
        let (status, out, err) = build("");
        assert_eq!(status, 0, "{out}{err}");
        let project = root.join("temper.out/elixir/a");
        assert!(!project.join("lib/application.ex").exists());
        assert!(
            !fs::read_to_string(project.join("mix.exs"))
                .unwrap()
                .contains("mod:")
        );
        let (status, out, err) = build(upload);
        assert_eq!(status, 0, "{out}{err}");
        let mix = fs::read_to_string(project.join("mix.exs")).unwrap();
        assert!(
            mix.contains("[:logger, :crypto]")
                && mix.contains("mod: {TemperMix.A.Application, []}")
        );
        let supervisor = fs::read_to_string(project.join("lib/application.ex")).unwrap();
        assert!(
            supervisor.contains("Supervisor.start_link([Temper.Files], strategy: :one_for_one)")
        );
        let code = fs::read_to_string(project.join("lib/bindings.ex")).unwrap();
        assert!(code.contains("defstruct [:path, :content_type, :filename]"));
        assert!(code.contains("def give_away(%__MODULE__{path: path}"));
        assert!(code.contains("Temper.A.reserve_upload("));
        assert!(code.contains("Temper.A.transfer_upload("));
        assert!(!code.contains("Plug.Upload.random_file"));
        let app = r#"{"kind":"plug_application","module":"Temper.Site","keys":"Temper.Keys"}"#;
        let (status, out, err) = build(&format!("{app},{upload}"));
        assert_eq!(status, 0, "{out}{err}");
        let mix = fs::read_to_string(project.join("mix.exs")).unwrap();
        assert!(mix.contains("mod: {Temper.Site, []}"));
        let supervisor = fs::read_to_string(project.join("lib/application.ex")).unwrap();
        assert!(supervisor.contains("defmodule Temper.Site do"));
        assert!(supervisor.contains(":ets.new(Temper.Keys,"));
        assert!(supervisor.contains("name: __MODULE__"));
        let replacement = r#"{"kind":"plug_application","module":"Plug.Application","keys":"Plug.Keys","replace_plug":true}"#;
        let connection = r#"{"kind":"connection_struct","module":"Plug.Conn","unfetched":"Plug.Conn.Unfetched"}"#;
        for (invalid, reason) in [
            (
                replacement.to_owned(),
                "requires Plug.Application, Plug.Keys and a native Plug.Conn",
            ),
            (
                format!("{replacement},{connection}"),
                "requires Plug and Plug.Conn.Adapter providers",
            ),
            (
                format!("{replacement},{connection}")
                    .replace(r#""unfetched":"#, r#""optional_plug":true,"unfetched":"#),
                "without optional_plug",
            ),
            (app.to_owned(), "requires an upload binding"),
            (
                format!("{app},{app},{upload}"),
                "duplicate plug_application",
            ),
            (
                format!("{app},{upload}").replace("Temper.Site", "Temper.Files"),
                "conflicting plug_application",
            ),
            (
                format!("{app},{upload}").replace("Temper.Keys", "Plug.Keys"),
                "conflicting plug_application",
            ),
            (
                format!("{app},{upload}").replace("Temper.Keys", "Temper.Site"),
                "conflicting plug_application",
            ),
        ] {
            let (status, out, err) = build(&invalid);
            assert!(
                status != 0 && format!("{out}{err}").contains(reason),
                "{out}{err}"
            );
        }
        fs::write(
            root.join("exceptions.temper"),
            include_str!("../../temper-be-elixir/examples/plug/src/exceptions.temper"),
        )
        .unwrap();
        let custom = upload.replacen('{', r#"{"upload_error":"Temper.StorageError","#, 1);
        let exception = r#"{"kind":"exception","module":"Temper.StorageError","function":"uploadErrorDefaults"}"#;
        let (status, out, err) = build(&format!("{upload},{exception}"));
        assert_eq!(status, 0, "{out}{err}");
        let baseline = fs::read_to_string(project.join("lib/bindings.ex")).unwrap();
        let (status, out, err) = build(&format!("{custom},{exception}"));
        assert_eq!(status, 0, "{out}{err}");
        assert_eq!(
            fs::read_to_string(project.join("lib/bindings.ex")).unwrap(),
            baseline.replace("Plug.UploadError", "Temper.StorageError")
        );
        for (invalid, reason) in [
            (custom.clone(), "without a status"),
            (
                format!(
                    "{custom},{}",
                    exception.replace("uploadErrorDefaults", "badEncodingErrorDefaults")
                ),
                "without a status",
            ),
            (
                upload.replace("reserveUpload", "transferUpload"),
                "expected upload reservation",
            ),
            (
                upload.replace("transferUpload", "reserveUpload"),
                "expected upload transfer",
            ),
            (format!("{upload},{upload}"), "duplicate definition"),
            (
                upload.replace("Temper.Files", "Plug.Upload"),
                "invalid, conflicting or duplicate module",
            ),
        ] {
            let (status, out, err) = build(&invalid);
            assert!(
                status != 0 && format!("{out}{err}").contains(reason),
                "{reason}: {out}{err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_cookie_store_checks_payload_and_mode_callbacks() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/store.temper");
    let invalid = r#"
export let wrongDecoder<C, R, T>(profiles: List<C>, read: fn (C): R,
    accepted: fn (R): Boolean, decode: fn (C): T, missing: fn (): T): T { missing() }
export let wrongFallback<C, R, T>(profiles: List<C>, read: fn (C): R,
    accepted: fn (R): Boolean, decode: fn (R): T, missing: fn (R): T): T { panic() }
export let wrongPayload<B, R>(encode: fn (): B, mode: fn (): Boolean,
    sign: fn (B): R, encrypt: fn (R): R): R { sign(encode()) }
export let eagerMode<B, R>(encode: fn (): B, mode: Boolean,
    sign: fn (B): R, encrypt: fn (B): R): R { sign(encode()) }
"#;
    let store = r#"[{"kind":"cookie_store","module":"Temper.Store","function":"readStoredCookie","write":"serializeCookie"}]"#;
    with_library(
        "elixir-cookie-store",
        &[("store.temper", source), ("invalid.temper", invalid)],
        |dir| {
            let root = Path::new(dir);
            for reader in ["readDecodedCookie", "wrongDecoder", "wrongFallback"] {
                fs::write(
                    root.join("elixir.bindings.json"),
                    store.replace("readStoredCookie", reader),
                )
                .unwrap();
                let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
                if reader == "readDecodedCookie" {
                    assert_eq!(code, 0, "{out}{err}");
                    let text =
                        fs::read_to_string(root.join("temper.out/elixir/a/lib/main.ex")).unwrap();
                    let body = text
                        .split_once("def read_decoded_cookie(")
                        .unwrap()
                        .1
                        .split_once("\n  end")
                        .unwrap()
                        .0;
                    for item in [
                        "Enum.find_value(",
                        "{:ok, decode.(result)}",
                        "nil -> missing.()",
                    ] {
                        assert!(body.contains(item), "{body}");
                    }
                    assert!(!body.contains(":temper_return"), "{body}");
                } else {
                    assert!(
                        code != 0 && format!("{out}{err}").contains("expected cookie reader"),
                        "{out}{err}"
                    );
                }
            }
            for (name, call) in [
                ("serializeCookie", Some("Temper.A.serialize_cookie(")),
                ("writeStoredCookie", Some("Temper.A.write_stored_cookie(")),
                ("wrongPayload", None),
                ("eagerMode", None),
            ] {
                fs::write(
                    root.join("elixir.bindings.json"),
                    store.replace("serializeCookie", name),
                )
                .unwrap();
                let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
                if let Some(call) = call {
                    assert_eq!(code, 0, "{out}{err}");
                    let text = fs::read_to_string(root.join("temper.out/elixir/a/lib/bindings.ex"))
                        .unwrap();
                    assert!(text.contains(call), "{text}");
                } else {
                    assert!(
                        code != 0 && format!("{out}{err}").contains("expected cookie writer"),
                        "{out}{err}"
                    );
                }
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_ets_store_validates_policy_callbacks_and_declares_crypto() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/ets.temper");
    let store = r#"{"kind":"ets_store","module":"Temper.Store","function":"reserveRecord","load":"loadRecord"}"#;
    with_library("elixir-ets", &[("ets.temper", source)], |dir| {
        let root = Path::new(dir);
        let build = |manifest: &str| {
            fs::write(root.join("elixir.bindings.json"), format!("[{manifest}]")).unwrap();
            tempest(&["build", "-w", dir, "-b", "elixir"])
        };
        let (status, out, err) = build(store);
        assert_eq!(status, 0, "{out}{err}");
        let project = root.join("temper.out/elixir/a");
        let mix = fs::read_to_string(project.join("mix.exs")).unwrap();
        assert!(mix.contains("[:logger, :crypto]"), "{mix}");
        let code = fs::read_to_string(project.join("lib/bindings.ex")).unwrap();
        for hook in [
            "Temper.A.reserve_record(",
            "Temper.A.load_record(",
            "@behaviour Plug.Session.Store",
        ] {
            assert!(code.contains(hook), "{code}");
        }
        let library = fs::read_to_string(project.join("lib/main.ex")).unwrap();
        assert!(
            library.contains(r"def load_record(record, missing, touch \\ nil)"),
            "{library}"
        );
        let writer = store.replace(
            r#""load":"loadRecord""#,
            r#""load":"loadRecord","save":"saveRecord""#,
        );
        let (status, out, err) = build(&writer);
        assert_eq!(status, 0, "{out}{err}");
        let code = fs::read_to_string(project.join("lib/bindings.ex")).unwrap();
        assert!(code.contains("Temper.A.save_record("), "{code}");
        assert!(
            code.contains("fn -> put_new(data, table, 100) end"),
            "{code}"
        );

        // A different limit must reach the raw OTP failure through the callback.
        let counted = writer.replace("reserveRecord", "reserveCounted");
        fs::write(
            root.join("ets.temper"),
            source.replace("attempts >= 100", "attempts >= 3"),
        )
        .unwrap();
        let (status, out, err) = build(&counted);
        assert_eq!(status, 0, "{out}{err}");
        let code = fs::read_to_string(project.join("lib/bindings.ex")).unwrap();
        assert!(
            code.contains("fn attempts -> put_new(data, table, attempts) end"),
            "{code}"
        );
        if let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") {
            let script = r#"
defmodule Plug.Session.Store do
  @callback init(term()) :: term()
  @callback get(term(), term(), term()) :: term()
  @callback put(term(), term(), term(), term()) :: term()
  @callback delete(term(), term(), term()) :: term()
end
Code.require_file("lib/bindings.ex")
table = :ets.new(:occupied, [:private, keypos: 2])
:ets.insert(table, {:original, :data, 0})
try do
  Temper.Store.put(nil, nil, :data, table)
  raise "expected collision"
catch
  :error, :function_clause ->
    [{Temper.Store, :put_new, [:data, ^table, 3], _} | _] = __STACKTRACE__
end
[{:original, :data, 0}] = :ets.tab2list(table)
"#;
            let result = Command::new(elixir)
                .current_dir(&project)
                .args(["-r", "lib/main.ex", "-e", script])
                .output()
                .unwrap();
            assert!(
                result.status.success() && result.stderr.is_empty(),
                "{result:?}"
            );
        }
        let wrong = source
            .replace("exhausted: fn (Int): T", "exhausted: fn (String): T")
            .replace("exhausted(attempts)", r#"exhausted("full")"#)
            .replace("fn (attempts: Int): T", "fn (attempts: String): T");
        fs::write(root.join("ets.temper"), wrong).unwrap();
        let (status, out, err) = build(&counted);
        assert!(
            status != 0 && format!("{out}{err}").contains("expected opaque record reservation"),
            "{out}{err}"
        );
        let required = source
            .replace(" = skipTouch", "")
            .replace("let skipTouch(): Void {}", "");
        fs::write(root.join("ets.temper"), &required).unwrap();
        let (status, out, err) = build(store);
        assert_eq!(status, 0, "{out}{err}");
        for (invalid, reason) in [
            (
                writer.replace("saveRecord", "reserveRecord"),
                "generic record writer",
            ),
            (
                writer.replace("saveRecord", "missing"),
                "expected an exported top-level function",
            ),
            (
                store.replace("reserveRecord", "loadRecord"),
                "expected opaque record reservation",
            ),
            (
                store.replace("loadRecord", "reserveRecord"),
                "expected nullable record lookup",
            ),
            (format!("{store},{store}"), "duplicate definition"),
        ] {
            let (status, out, err) = build(&invalid);
            assert!(
                status != 0 && format!("{out}{err}").contains(reason),
                "{reason}: {out}{err}"
            );
        }
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_test_transport_checks_both_policies_and_callback_ownership() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/transport.temper");
    let transport = r#"{"kind":"test_transport","module":"Temper.Transport","function":"responsePayload","read":"readSegment"}"#;
    with_library(
        "elixir-test-transport",
        &[("transport.temper", source)],
        |dir| {
            let root = Path::new(dir);
            let build = |manifest: &str| {
                fs::write(root.join("elixir.bindings.json"), format!("[{manifest}]")).unwrap();
                tempest(&["build", "-w", dir, "-b", "elixir"])
            };
            let (status, out, err) = build(transport);
            assert_eq!(status, 0, "{out}{err}");
            let code =
                fs::read_to_string(root.join("temper.out/elixir/a/lib/bindings.ex")).unwrap();
            for expected in [
                "@behaviour Plug.Conn.Adapter",
                "Temper.A.read_segment(",
                "Temper.A.response_payload(",
            ] {
                assert!(code.contains(expected), "{code}");
            }
            assert!(!code.contains("Plug.Adapters.Test.Conn"), "{code}");
            for (invalid, reason) in [
                (
                    transport.replace("responsePayload", "readSegment"),
                    "expected lazy response payload",
                ),
                (
                    transport.replace("readSegment", "responsePayload"),
                    "expected segment reader",
                ),
                (format!("{transport},{transport}"), "duplicate definition"),
            ] {
                let (status, out, err) = build(&invalid);
                assert!(
                    status != 0 && format!("{out}{err}").contains(reason),
                    "{reason}: {out}{err}"
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_adapter_conn_requires_nullable_query_and_opaque_constructor() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/adapter.temper");
    let binding =
        r#"[{"kind":"adapter_conn","module":"Temper.Adapter","function":"buildRequest"}]"#;
    with_library(
        "elixir-adapter-conn",
        &[("adapter.temper", source)],
        |dir| {
            let root = Path::new(dir);
            fs::write(root.join("elixir.bindings.json"), binding).unwrap();
            let build = || tempest(&["build", "-w", dir, "-b", "elixir"]);
            let (status, out, err) = build();
            assert_eq!(status, 0, "{out}{err}");
            let code =
                fs::read_to_string(root.join("temper.out/elixir/a/lib/bindings.ex")).unwrap();
            assert!(
                code.contains("Temper.A.build_request(path, query,"),
                "{code}"
            );
            assert!(!code.contains("Plug.Conn.Adapter.conn("), "{code}");
            for signature in [
                "<C>(path: String, query: String, build: fn (List<String>, String): C): C",
                "<C>(path: String, query: String?, build: fn (List<Int>, String): C): C",
                "<C>(path: String, query: String?, build: fn (String, List<String>): C): C",
                "<C>(path: String, query: String?, build: fn (List<String>, String): String): C",
                "(path: String, query: String?, build: fn (List<String>, String): Int): Int",
            ] {
                fs::write(
                    root.join("adapter.temper"),
                    format!("export let buildRequest{signature} {{ panic() }}"),
                )
                .unwrap();
                let (status, out, err) = build();
                assert!(
                    status != 0 && format!("{out}{err}").contains("expected request builder"),
                    "{signature}: {out}{err}"
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_module_resolver_checks_namespace_and_expansion_without_plug() {
    let source = include_str!("../../temper-be-elixir/examples/plug/src/store.temper");
    let sessions = include_str!("../../temper-be-elixir/examples/plug/src/sessions.temper");
    let resolver = r#"{"kind":"module_resolver","module":"Temper.Store","namespace":"Example.Stores","function":"resolveStore"}"#;
    let middleware = r#"{"kind":"plug_session","module":"Temper.Session","function":"commitSession","connection":"Temper.Conn","resolver":"Temper.Store"}"#;
    with_library(
        "elixir-resolver",
        &[
            ("store.temper", source),
            ("sessions.temper", sessions),
            (
                "maps.temper",
                include_str!("../../temper-be-elixir/examples/plug/src/maps.temper"),
            ),
        ],
        |dir| {
            let root = Path::new(dir);
            let build = |manifest: &str| {
                fs::write(root.join("elixir.bindings.json"), format!("[{manifest}]")).unwrap();
                tempest(&["build", "-w", dir, "-b", "elixir"])
            };
            let (status, out, err) = build(resolver);
            assert_eq!(status, 0, "{out}{err}");
            let project = root.join("temper.out/elixir/a");
            let mix = fs::read_to_string(project.join("mix.exs")).unwrap();
            assert!(!mix.contains(":plug"), "{mix}");
            let code = fs::read_to_string(project.join("lib/bindings.ex")).unwrap();
            assert!(!code.contains("@callback"), "{code}");
            assert!(code.contains("Module.concat(Example.Stores,"), "{code}");
            assert!(code.contains("Temper.A.resolve_store("), "{code}");
            for (invalid, reason) in [
                (
                    resolver.replace("Example.Stores", "Example.bad"),
                    "invalid resolver namespace",
                ),
                (
                    resolver.replace("resolveStore", "commitSession"),
                    "expected module resolver",
                ),
                (
                    middleware.to_owned(),
                    "plug_session requires module_resolver",
                ),
                (
                    middleware.replace("Temper.Store", "invalid"),
                    "invalid session resolver",
                ),
                (
                    format!("{resolver},{middleware}"),
                    "module_resolver for Plug.Session",
                ),
            ] {
                let (status, out, err) = build(&invalid);
                assert!(
                    status != 0 && format!("{out}{err}").contains(reason),
                    "{reason}: {out}{err}"
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_session_bindings_check_metadata_callback_and_cookie_dependency() {
    let sessions = include_str!("../../temper-be-elixir/examples/plug/src/sessions.temper");
    let maps = include_str!("../../temper-be-elixir/examples/plug/src/maps.temper");
    let binding = r#"[{"kind":"conn_session","module":"Temper.Example","function":"storeSession","action":"sessionAction"}]"#;
    let middleware = r#"[{"kind":"plug_session","module":"Temper.Session","function":"commitSession","connection":"Temper.Conn"}]"#;
    let legacy = r#"
export let ignoreMap<K extends MapKey<K>, V>(source: Map<K, V>, key: K, fallback: V): V {
    fallback
}
export let wrongKey<V>(source: Map<String, V>, key: String, fallback: V): V {
    source.getOr("constant", fallback)
}
export let legacy<T>(original: T, hasId: Boolean, drop: Boolean, renew: Boolean,
    remove: fn (): Void, expire: fn (): T, save: fn (Boolean): T): T { original }
export let confused<T, I>(original: T, id: I, absent: I, hasId: Boolean,
    write: Boolean, drop: Boolean, renew: Boolean, remove: fn (I): Void,
    expire: fn (): T, save: fn (T): T): T { original }
"#;
    with_library(
        "elixir-sessions",
        &[
            ("sessions.temper", sessions),
            ("maps.temper", maps),
            ("contracts.temper", legacy),
        ],
        |dir| {
            let loader = middleware.replace(
                r#""connection":"Temper.Conn""#,
                r#""connection":"Temper.Conn","load":"loadSession""#,
            );
            let store_lookup = loader.replace(
                r#""load":"loadSession""#,
                r#""load":"loadSession","get":"getEntry""#,
            );
            let entries = binding.replace(
                r#""action":"sessionAction""#,
                r#""action":"sessionAction","entries":{"put":"setEntry","delete":"removeEntry"}"#,
            );
            let lookup = entries.replace(
                r#""put":"setEntry""#,
                r#""get":"getEntry","put":"setEntry""#,
            );
            let resolver = binding.replace(
                r#""action":"sessionAction""#,
                r#""action":"sessionAction","resolve":"resolveSession""#,
            );
            for (manifest, reason) in [
                (
                    store_lookup.replace("getEntry", "ignoreMap"),
                    "generic session map lookup",
                ),
                (
                    store_lookup.replace("getEntry", "missing"),
                    "expected an exported top-level function",
                ),
                (store_lookup, "plug_session requires put_private/3"),
                (
                    lookup.replace("getEntry", "ignoreMap"),
                    "generic session map lookup",
                ),
                (
                    lookup.replace("getEntry", "wrongKey"),
                    "generic session map lookup",
                ),
                (
                    lookup.replace("getEntry", "missing"),
                    "expected an exported top-level function",
                ),
                (lookup, "conn_session requires fetch_cookies"),
                (
                    resolver.replace("resolveSession", "missing"),
                    "expected an exported top-level function",
                ),
                (
                    resolver.replace("resolveSession", "sessionAction"),
                    "expected session resolver",
                ),
                (resolver, "conn_session requires fetch_cookies"),
                (
                    entries.replace("setEntry", "setDefault"),
                    "generic session map update",
                ),
                (
                    entries.replace("removeEntry", "setEntry"),
                    "generic session map update",
                ),
                (
                    entries.replace("removeEntry", "missing"),
                    "expected an exported top-level function",
                ),
                (entries, "conn_session requires fetch_cookies"),
                (
                    loader.replace("loadSession", "absentLoader"),
                    "expected an exported top-level function",
                ),
                (
                    loader.replace("loadSession", "storeSession"),
                    "expected generic session loader",
                ),
                (loader, "plug_session requires put_private/3"),
                (
                    middleware.replace("commitSession", "legacy"),
                    "plug_session requires put_private/3",
                ),
                (
                    middleware.replace("commitSession", "confused"),
                    "generic session commit",
                ),
                (
                    middleware.replace("commitSession", "sessionAction"),
                    "generic session commit",
                ),
                (
                    middleware.replace("Temper.Conn", "invalid"),
                    "invalid session connection module",
                ),
                (
                    middleware.replace(
                        r#""connection":"Temper.Conn""#,
                        r#""connection":"Temper.Conn","ets":"Temper.Missing""#,
                    ),
                    "plug_session requires ets_store",
                ),
                (
                    middleware.replace(
                        r#""connection":"Temper.Conn""#,
                        r#""connection":"Temper.Conn","ets":"bad""#,
                    ),
                    "invalid ETS store module",
                ),
                (middleware.to_owned(), "plug_session requires put_private/3"),
                (
                    binding.replace("storeSession", "setEntry"),
                    "generic session metadata",
                ),
                (
                    binding.replace("sessionAction", "missing"),
                    "missing session action",
                ),
                (
                    binding.replace("sessionAction", "storeSession"),
                    "exported session selector",
                ),
                (binding.to_owned(), "conn_session requires fetch_cookies"),
            ] {
                fs::write(Path::new(dir).join("elixir.bindings.json"), manifest).unwrap();
                let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
                assert!(
                    code != 0 && format!("{out}{err}").contains(reason),
                    "{reason}: {out}{err}"
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_cookie_readers_require_lazy_names_and_matching_reply_types() {
    let cookies = include_str!("../../temper-be-elixir/examples/plug/src/cookies.temper");
    let fetch = r#"[{"kind":"fetch_cookies","module":"Temper.Example.Conn","function":"requestCookies","response":"responseCookies","values":"resolveCookies"}]"#;
    with_library(
        "elixir-cookie-readers",
        &[
            ("cookies.temper", cookies),
            (
                "maps.temper",
                include_str!("../../temper-be-elixir/examples/plug/src/maps.temper"),
            ),
        ],
        |dir| {
            let root = Path::new(dir);
            let manifest = root.join("elixir.bindings.json");
            for (reader, call) in [
                ("readCookieValues", "Temper.A.read_cookie_values("),
                ("resolveCookies", "Temper.A.resolve_cookies("),
            ] {
                fs::write(&manifest, fetch.replace("resolveCookies", reader)).unwrap();
                let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                let text =
                    fs::read_to_string(root.join("temper.out/elixir/a/lib/bindings.ex")).unwrap();
                assert!(text.contains(call), "{text}");
            }
            let signature = r#"export let wrong<V, R>(
                cookies: Map<String, V>, signed: fn (): List<String>, encrypted: fn (): List<String>,
                lookup: fn (String): String?, verify: fn (String, String): R, decrypt: fn (String, String): R,
                accepted: fn (R): Boolean, payload: fn (R): V,
            ): Map<String, V> { cookies }"#;
            fs::write(&manifest, fetch.replace("resolveCookies", "wrong")).unwrap();
            for (from, to) in [
                ("signed: fn (): List<String>", "signed: List<String>"),
                (
                    "encrypted: fn (): List<String>",
                    "encrypted: fn (): List<Int>",
                ),
                (
                    "decrypt: fn (String, String): R",
                    "decrypt: fn (String, String): V",
                ),
                (
                    "verify: fn (String, String): R",
                    "verify: fn (String, String): R throws Bubble",
                ),
                (
                    "lookup: fn (String): String?",
                    "lookup: fn (String): String",
                ),
                ("payload: fn (R): V", "payload: fn (R): R"),
            ] {
                fs::write(
                    root.join("cookies.temper"),
                    format!("{cookies}\n{}", signature.replace(from, to)),
                )
                .unwrap();
                let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
                assert_ne!(code, 0, "{out}{err}");
                assert!(
                    format!("{out}{err}").contains("expected a cookie fold"),
                    "{out}{err}"
                );
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_cookie_binding_checks_both_formatters_and_sender_dependency() {
    let cookies = include_str!("../../temper-be-elixir/examples/plug/src/cookies.temper");
    let callbacks = include_str!("../../temper-be-elixir/examples/plug/src/callbacks.temper");
    let binding = r#"{"kind":"cookie_encoder","module":"Temper.Example.Cookies","function":"encodeCookie","expiry":"cookieExpiry"}"#;
    let sender = r#"{"kind":"send_resp","module":"Temper.Example.Conn","function":"sendResponse","cookie_module":"Temper.Example.Missing"}"#;
    let write =
        r#"{"kind":"response_cookie","module":"Temper.Example.Conn","function":"cookieOptions"}"#;
    let fetch = r#"{"kind":"fetch_cookies","module":"Temper.Example.Conn","function":"requestCookies","response":"responseCookies","values":"readCookieValues"}"#;
    let decoder = r#"{"kind":"binary_map","module":"Temper.Example.Cookies","function":"decodeCookies","name":"decode"}"#;
    with_library(
        "elixir-cookie",
        &[
            ("callbacks.temper", callbacks),
            ("cookies.temper", cookies),
            (
                "maps.temper",
                include_str!("../../temper-be-elixir/examples/plug/src/maps.temper"),
            ),
        ],
        |dir| {
            let policy = write.replace(
                r#""cookieOptions""#,
                r#""cookieOptions","wire":"cookieWire""#,
            );
            let update = |manifest: &str| {
                manifest.replace(
                    r#""cookieOptions""#,
                    r#""cookieOptions","update":"updateCookies""#,
                )
            };
            let both = update(&policy);
            let update_only = update(write);
            let root = Path::new(dir);
            for (manifest, expected, commits) in [
                (write, false, false),
                (policy.as_str(), true, false),
                (update_only.as_str(), false, true),
                (both.as_str(), true, true),
            ] {
                fs::write(root.join("elixir.bindings.json"), format!("[{manifest}]")).unwrap();
                let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                let code =
                    fs::read_to_string(root.join("temper.out/elixir/a/lib/bindings.ex")).unwrap();
                assert_eq!(code.contains("Temper.A.update_cookies("), commits, "{code}");
                assert_eq!(
                    code.contains("Map.put(conn.resp_cookies"),
                    !commits,
                    "{code}"
                );
                assert_eq!(code.contains("Temper.A.cookie_wire("), expected, "{code}");
                assert_eq!(
                    code.contains("cookie value must be a binary"),
                    !expected,
                    "{code}"
                );
            }
            for (needle, replacement) in [
                ("encrypted: fn (): T", "encrypted: fn (): T throws Bubble"),
                ("invalid: fn (String): T", "invalid: fn (AnyValue): T"),
            ] {
                fs::write(
                    root.join("cookies.temper"),
                    cookies.replace(needle, replacement),
                )
                .unwrap();
                let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
                assert_ne!(code, 0, "{out}{err}");
                assert!(
                    format!("{out}{err}").contains("expected generic cookie wire policy"),
                    "{out}{err}"
                );
            }
            // The response attributes must never become visible payloads.
            // Reject even a close match when the loader or either nullable
            // result changes the connection contract.
            let signature = r#"export let wrong<A, V>(
                response: Map<String, A>, key: String, attrs: A, writable: Boolean,
                fetched: Boolean, load: fn (): Map<String, V>, deleting: Boolean, value: V,
            ): Pair<Map<String, A>, Map<String, V>?>? { panic() }"#;
            fs::write(
                root.join("elixir.bindings.json"),
                format!("[{}]", both.replace("updateCookies", "wrong")),
            )
            .unwrap();
            for (from, to) in [
                ("load: fn (): Map<String, V>", "load: fn (): Map<String, A>"),
                ("Map<String, V>?>?", "Map<String, V>>?"),
                ("Map<String, V>?>?", "Map<String, V>?>"),
                ("attrs: A", "attrs: V"),
            ] {
                fs::write(
                    root.join("cookies.temper"),
                    format!("{cookies}\n{}", signature.replace(from, to)),
                )
                .unwrap();
                let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
                assert_ne!(code, 0, "{out}{err}");
                assert!(
                    format!("{out}{err}").contains("expected generic cookie update"),
                    "{out}{err}"
                );
            }
            fs::write(root.join("cookies.temper"), cookies).unwrap();
            for (manifest, reason) in [
                (
                    write.replace("cookieOptions", "mergeEntries"),
                    "expected generic cookie options",
                ),
                (
                    write.replace("cookieOptions", "decodeCookies"),
                    "expected generic cookie options",
                ),
                (
                    policy.replace("cookieWire", "cookieOptions"),
                    "expected generic cookie wire policy",
                ),
                (format!("{write},{write}"), "duplicate definition"),
                (
                    fetch.replace("requestCookies", "decodeCookies"),
                    "expected (List<String>): Map<String, String>",
                ),
                (
                    fetch.replace("responseCookies", "missing"),
                    "missing response cookie overlay",
                ),
                (
                    fetch.replace("responseCookies", "requestCookies"),
                    "expected exported response cookie overlay",
                ),
                (
                    fetch.replace("readCookieValues", "requestCookies"),
                    "expected a cookie fold",
                ),
                (format!("{fetch},{fetch}"), "duplicate definition"),
                (
                    decoder.replace("decodeCookies", "encodeCookie"),
                    "expected (String): Map<String, String>",
                ),
                (
                    decoder.replace("decodeCookies", "invalidFilePath"),
                    "expected (String): Map<String, String>",
                ),
                (
                    decoder.replace(r#""decode""#, r#""end""#),
                    "invalid Elixir function name",
                ),
                (format!("{decoder},{decoder}"), "duplicate definition"),
                (
                    binding.replace("cookieExpiry", "missing"),
                    "missing cookie expiry formatter",
                ),
                (
                    binding.replace("cookieExpiry", "encodeCookie"),
                    "expected exported cookie expiry formatter",
                ),
                (
                    binding.replace("encodeCookie", "cookieExpiry"),
                    "expected cookie strings",
                ),
                (
                    format!("{binding},{sender}"),
                    "cookie_module must name a cookie_encoder binding",
                ),
                (format!("{binding},{binding}"), "duplicate definition"),
            ] {
                fs::write(
                    Path::new(dir).join("elixir.bindings.json"),
                    format!("[{manifest}]"),
                )
                .unwrap();
                let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
                assert!(
                    code != 0 && format!("{out}{err}").contains(reason),
                    "{reason}: {out}{err}"
                );
            }
            fs::write(
                Path::new(dir).join("elixir.bindings.json"),
                format!("[{binding},{decoder}]"),
            )
            .unwrap();
            let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
            assert_eq!(code, 0, "{out}{err}");
            let mix =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/mix.exs")).unwrap();
            assert!(mix.contains("deps: []"), "{mix}");
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_string_chains_preserve_shared_prefixes_and_callback_order() {
    let source = r#"
export let escaped(): String { "a\r\nb\t#{literal}" }
export let formatted(a: String, b: String, c: String): String {
  let prefix = "${a}:${b}";
  "${a}:${b} ${c} ${prefix}"
}
export let effects(f: fn (String): String, a: String): String {
  "${f("one")}:${a} ${f("two")}!${a}"
}
"#;
    with_library("elixir-chain", &[("chain.temper", source)], |dir| {
        let (code, out, err) = tempest(&["build", "-w", dir, "-b", "elixir"]);
        assert_eq!(code, 0, "{out}{err}");
        let path = Path::new(dir).join("temper.out/elixir/a/lib/main.ex");
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains(r#""a\r\nb\t\#{literal}""#), "{text}");
        assert!(
            text.contains(r#"(prefix <> " " <> c <> " " <> prefix)"#),
            "{text}"
        );
        let Some(elixir) = temper_be_testkit::tool("ELIXIR", "elixir") else {
            return;
        };
        let result = std::process::Command::new(elixir)
            .arg("-r")
            .arg(path)
            .args([
                "-e",
                r#"
"a:b c a:b" = Temper.A.formatted("a", "b", "c")
record = fn value -> send(self(), value); value end
"one:x two!x" = Temper.A.effects(record, "x")
for expected <- ["one", "two"] do
  receive do
    actual -> ^expected = actual
  after
    0 -> raise "missing callback"
  end
end
receive do
  _ -> raise "repeated callback"
after
  0 -> :ok
end
"#,
            ])
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    });
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_foreign_string_indices_align_to_complete_scalars() {
    let source = r#"
export let fromOffset(text: String, other: String): String {
  text.slice(other.end, text.end)
}
export let afterOffset(text: String, other: String): String {
  text.slice(text.next(other.end), text.end)
}
export let beforeOffset(text: String, other: String): String {
  text.slice(String.begin, text.prev(other.end))
}
export let codeAt(text: String, other: String): Int {
  text[other.end]
}
"#;
    let checks = r#"
test("counts use scalar boundaries, not graphemes or bytes") {
  let text = "a😀e\u{301}";
  assert(text.countBetween(String.begin, text.end) == 4);
  assert(text.countBetween("aa".end, "aaaa".end) == 0);
  assert(text.countBetween(text.end, String.begin) == 0);
  assert(text.hasAtLeast(String.begin, text.end, 4));
  assert(!text.hasAtLeast(String.begin, text.end, 5));
  assert(text.hasAtLeast(text.end, String.begin, -1));
  assert(text.step(text.end, -1000000) == String.begin);
  assert(text.step(String.begin, 1000000) == text.end);
  assert(text.step("aa".end, 0) == "aa".end);
}
test("search rounds forward and preserves none distinctly from zero") {
  let text = "a😀b";
  assert(text.indexOf("a") == String.begin);
  assert(text.indexOf("😀", "aa".end) == StringIndex.none);
  assert(text.indexOf("b", "aa".end) == "12345".end);
  assert(text.indexOf("", "aa".end) == "12345".end);
  assert(text.indexOf("", "oversize".end) == "oversize".end);
  assert(text.indexOf("b", "oversize".end) is NoStringIndex);
  assert(text.indexOf("a", text.end) is NoStringIndex);
  assert((text.indexOf("x") as StringIndex orelse text.end) == text.end);
  assert((text.indexOf("😀") as StringIndex orelse panic()) == "a".end);
  assert((text.indexOf("a") as StringIndex orelse panic()) == String.begin);
  assert((text.indexOf("a", "a".end) as StringIndex orelse text.end) == text.end);
}
test("invalid scalars and radices bubble") {
  assert((String.fromCodePoint(-1) orelse "bad") == "bad");
  assert((String.fromCodePoints([65, 0xD800]) orelse "bad") == "bad");
  assert(String.fromCodePoints([65, 0x1f600]) == "A😀");
  let number = -255;
  assert(number.toString(16) == "-ff");
  assert((number.toString(37) orelse "bad") == "bad");
}
test("indices from another string align and clamp") {
  let text = "a😀b";
  assert(fromOffset(text, "ab") == "😀b");
  assert(fromOffset(text, "abc") == "😀b");
  assert(fromOffset(text, "abcd") == "😀b");
  assert(fromOffset(text, "abcdefg") == "");
  assert(afterOffset(text, "abc") == "b");
  assert(beforeOffset(text, "abcd") == "a");
  assert(beforeOffset(text, "abcdefgh") == "a😀");
  assert(codeAt(text, "abc") == 128512);
}
"#;
    with_library(
        "elixir-indices",
        &[("indices.temper", source), ("indices.test.temper", checks)],
        |dir| {
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
            }
        },
    );
}

#[cfg(feature = "elixir")]
#[test]
fn elixir_listed_callback_needs_proven_list_arguments_at_every_use() {
    let source = r#"
let invoke(f: fn (Int, Listed<String>): String): String {
  let left = f(1, ["a"]);
  let right = f(2, ["b", "c"]);
  "${left}${right}"
}
export let words(): String {
  invoke { (n: Int, parts: Listed<String>): String =>
    "${n}${parts.join(",") { word => word }}"
  }
}
test("join immutable arguments in a Listed callback") {
  assert(words() == "1a2b,c");
}
"#;
    with_library(
        "elixir-listed-callback",
        &[("words.temper", source)],
        |dir| {
            let build = |source: &str| {
                fs::write(Path::new(dir).join("words.temper"), source).unwrap();
                tempest(&["build", "-w", dir, "-b", "elixir"])
            };
            let (code, out, err) = build(source);
            assert_eq!(code, 0, "{out}{err}");
            let text =
                fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex")).unwrap();
            assert!(
                text.contains("Enum.map_join(parts,")
                    && !text.contains("temper_items(")
                    && text.contains("def words()"),
                "{text}"
            );
            if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                let (code, out, err) =
                    tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                assert_eq!(code, 0, "{out}{err}");
                assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
            }
            // A private slot with a closed set of producers can now thread
            // the heap. Mixed inputs must not take the immutable fast path.
            for changed in [
                source.replace(r#"f(2, ["b", "c"])"#, r#"f(2, ["b", "c"].toListBuilder())"#),
                source.replace(
                    r#"let right = f(2, ["b", "c"])"#,
                    r#"let indirect = f; let right = indirect(2, ["b", "c"].toListBuilder())"#,
                ),
            ] {
                let (code, out, err) = build(&changed);
                assert_eq!(code, 0, "{out}{err}");
                let text =
                    fs::read_to_string(Path::new(dir).join("temper.out/elixir/a/lib/main.ex"))
                        .unwrap();
                assert!(
                    text.contains("temper_items(state, parts)")
                        && text.contains("def words(state)"),
                    "{text}"
                );
                if temper_be_testkit::tool("ELIXIR", "elixir").is_some() {
                    let (code, out, err) =
                        tempest(&["test", "-w", dir, "-b", "interp", "-b", "elixir"]);
                    assert_eq!(code, 0, "{out}{err}");
                    assert!(out.ends_with("Tests passed: 2 of 2\n"), "{out}{err}");
                }
            }
        },
    );
}
