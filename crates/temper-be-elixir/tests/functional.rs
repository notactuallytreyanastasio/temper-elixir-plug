//! Run the same mandatory functional cases as the other Tempest backends.
use std::{path::Path, process::Command};
use temper_be_testkit as kit;

#[test]
fn shared_functional_cases() {
    kit::with_stack(|| {
        let Some(elixir) = kit::tool("ELIXIR", "elixir") else {
            return kit::missing("elixir");
        };
        let mut failures = vec![];
        for case in kit::functional_cases("elixir", &[]) {
            let p = kit::program(&case);
            let files = match temper_be_elixir::translate(&p) {
                Ok(files) => files,
                Err(e) => {
                    failures.push(format!("{}: {e}", case.key));
                    continue;
                }
            };
            let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(&case.key);
            kit::write_files(
                &dir,
                files.iter().map(|f| (f.path.as_str(), f.text.as_str())),
            );
            let out = Command::new(&elixir)
                .current_dir(dir.join(&p.library.name))
                .arg("run.exs")
                .output()
                .unwrap();
            kit::check_case(&mut failures, &case.key, &out, &case);
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    });
}
