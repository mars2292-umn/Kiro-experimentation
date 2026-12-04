//! The `verus-cov` binary: the pipeline with the real tools
//! (`verus_cov_cli::pipeline`).

use std::ffi::OsString;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::ExitCode;
use verus_cov_cli::exit::ExitStatus;
use verus_cov_cli::pipeline::{self, Context};
use verus_cov_cli::tools::SystemTools;

fn main() -> ExitCode {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    let ctx = match Context::system() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("verus-cov: internal error: cannot read the current directory: {e}");
            return ExitStatus::InternalError.into();
        }
    };
    let tools = SystemTools::from_process();
    // A panic is an error no other status covers (Requirement 1.10); the
    // panic message is already on standard error.
    let status = catch_unwind(AssertUnwindSafe(|| {
        pipeline::run(
            &argv,
            &tools,
            &ctx,
            &mut std::io::stdout().lock(),
            &mut std::io::stderr().lock(),
        )
    }))
    .unwrap_or_else(|_| {
        eprintln!("verus-cov: internal error: the run stopped on a panic");
        ExitStatus::InternalError
    });
    status.into()
}
