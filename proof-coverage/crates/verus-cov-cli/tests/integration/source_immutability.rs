//! Task 25.11: no run changes a Source_File of the Target_Crate
//! (Requirements 1.8, 1.9, 1.13).
//!
//! Each case snapshots every file of a fixture copy, runs the binary, and
//! checks that every file is byte-identical afterwards and that nothing was
//! created but the report a successful or failed verification writes. The
//! cases cover the Success, Verification_Failure, Usage_Error and
//! Report_Write_Failure exit statuses, with output paths that name a
//! Source_File (`src/lib.rs`, also spelled `./src/lib.rs`), a missing
//! directory, and a directory.
//!
//! The Verification_Failure cases use `tests/fixtures/failing` when it
//! exists, and otherwise a copy of `verified_basic` with one function that
//! does not verify written into its `src/lib.rs` before the snapshot.

use crate::harness::{Fixture, Snapshot, Tools, fixtures_dir, require_tools};
use std::path::Path;
use verus_cov_cli::exit::ExitStatus;
use verus_cov_model::defaults::REPORT_OUTPUT_PATH;

/// A function appended to `verified_basic`'s root file to make it fail.
const FAILING_FUNCTION: &str = "
verus! {

/// Does not verify: the ensures clause is false for x == 0.
pub fn fails_on_zero(x: u32) -> (r: u32)
    ensures
        r > 0,
{
    x
}

} // verus!
";

/// A copy of a crate that does not verify.
fn failing_copy() -> Fixture {
    if fixtures_dir().join("failing").is_dir() {
        return Fixture::copy("failing");
    }
    let fixture = Fixture::copy("verified_basic");
    let lib = fixture.join("src/lib.rs");
    let mut text = std::fs::read_to_string(&lib).expect("the root file");
    text.push_str(FAILING_FUNCTION);
    std::fs::write(&lib, text).expect("the failing root file");
    fixture
}

/// The Verus_Arguments for a fixture copy: its root file as a library.
fn lib_args(fixture: &Fixture) -> Vec<String> {
    assert!(fixture.join("src/lib.rs").is_file(), "no src/lib.rs");
    vec!["src/lib.rs".into(), "--crate-type=lib".into()]
}

/// A snapshot without the report file `replaced`, which a run may rewrite.
fn without(mut s: Snapshot, replaced: Option<&Path>) -> Snapshot {
    if let Some(p) = replaced {
        s.files.remove(p);
    }
    s
}

/// Runs `options` in `fixture`, checks the exit status, and checks that no
/// file but `allowed_new` was created and none changed, apart from an earlier
/// report `replaced` that the run may rewrite.
fn run_and_check(
    tools: &Tools,
    fixture: &Fixture,
    what: &str,
    options: &[&str],
    status: ExitStatus,
    allowed_new: &[&Path],
    replaced: Option<&Path>,
) {
    let before = without(fixture.snapshot(), replaced);
    let out = fixture
        .run(tools)
        .options(options.iter().copied())
        .verus_args(lib_args(fixture))
        .output();
    assert_eq!(
        out.code,
        Some(status.code()),
        "{what}: expected {status:?}\n--- stdout\n{}\n--- stderr\n{}",
        out.stdout,
        out.stderr
    );
    let after = without(fixture.snapshot(), replaced);
    before.assert_unchanged(&after, allowed_new);
    eprintln!("{what}: {status:?}, sources unchanged");
}

#[test]
fn success_changes_no_source_file() {
    let tools = require_tools!();
    let fixture = Fixture::copy("verified_basic");
    run_and_check(
        &tools,
        &fixture,
        "success, default output",
        &[],
        ExitStatus::Success,
        &[Path::new(REPORT_OUTPUT_PATH)],
        None,
    );
    // A second run over the report the first one left.
    run_and_check(
        &tools,
        &fixture,
        "success, report overwritten",
        &[],
        ExitStatus::Success,
        &[],
        Some(Path::new(REPORT_OUTPUT_PATH)),
    );
}

#[test]
fn verification_failure_changes_no_source_file() {
    let tools = require_tools!();
    let fixture = failing_copy();
    run_and_check(
        &tools,
        &fixture,
        "verification failure, default output",
        &[],
        ExitStatus::VerificationFailure,
        &[Path::new(REPORT_OUTPUT_PATH)],
        None,
    );
    // An output path naming the root file: the report is not written there,
    // and Verification_Failure takes precedence over the write failure (2.8).
    run_and_check(
        &tools,
        &failing_copy(),
        "verification failure, output names src/lib.rs",
        &["--verus-cov-output=src/lib.rs"],
        ExitStatus::VerificationFailure,
        &[],
        None,
    );
}

#[test]
fn usage_errors_change_no_source_file() {
    let tools = require_tools!();
    let fixture = Fixture::copy("verified_basic");
    for (what, options) in [
        ("an unknown option", &["--verus-cov-nonsense=1"][..]),
        ("a malformed seed", &["--verus-cov-seed=abc"][..]),
        (
            "a malformed option and an output naming src/lib.rs",
            &[
                "--verus-cov-output=src/lib.rs",
                "--verus-cov-shrinking=maybe",
            ][..],
        ),
    ] {
        run_and_check(
            &tools,
            &fixture,
            what,
            options,
            ExitStatus::UsageError,
            &[],
            None,
        );
    }
}

#[test]
fn report_write_failures_change_no_source_file() {
    let tools = require_tools!();
    let fixture = Fixture::copy("verified_basic");
    for (what, output) in [
        ("output names src/lib.rs", "src/lib.rs"),
        ("output names ./src/lib.rs", "./src/lib.rs"),
        ("output in a missing directory", "missing/report.json"),
        ("output names a directory", "src"),
    ] {
        run_and_check(
            &tools,
            &fixture,
            what,
            &[&format!("--verus-cov-output={output}")],
            ExitStatus::ReportWriteFailure,
            &[],
            None,
        );
    }
}
