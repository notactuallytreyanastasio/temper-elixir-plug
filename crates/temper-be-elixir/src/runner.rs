//! Bridge native ExUnit results to the CLI's standard JUnit reader.
use std::path::Path;
use std::process::Command;
use temper_tmpl::tools::{junit_file, output, strict_warnings, tool, tool_output};
use temper_tmpl::{TestResults, Tested};

pub(super) fn test(dir: &Path, library: &Tested, _: &[Tested]) -> TestResults {
    let here = dir.join(&library.name);
    let report = here.join("test-results.xml");
    match std::fs::remove_file(&report) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("{}: {e}", report.display())),
    }
    let run = output(
        Command::new(tool("ELIXIR", "elixir"))
            .current_dir(here)
            .args(["-e", include_str!("runner.exs")]),
        "elixir",
    )?;
    let results = junit_file(&report, &run, str::to_owned)?;
    // The common tally checks for missing or unexpected tests. A non-zero
    // exit with no matching test failure indicates a runner error instead.
    if !run.status.success() && results.iter().all(|(_, cause)| cause.is_none()) {
        return Err(format!(
            "ExUnit failed ({})\n{}",
            run.status,
            tool_output(&run)
        ));
    }
    if strict_warnings() && String::from_utf8_lossy(&run.stderr).contains("warning:") {
        return Err(format!("Elixir emitted warnings\n{}", tool_output(&run)));
    }
    Ok(results)
}
