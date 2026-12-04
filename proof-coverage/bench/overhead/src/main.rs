//! `overhead`: measures the Overhead_Ratio of each crate of a Benchmark_Set
//! (task 26.1, Requirement 22.1). See README.md.
//!
//! ```text
//! overhead [--config FILE] [--verus-cov PATH] [--out FILE]
//! ```
//!
//! Exit codes: 0 every ratio defined and below 10; 1 a defined ratio of 10
//! or more; 2 an undefined ratio (and none over the threshold); 3 the
//! harness could not run.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use verus_cov_overhead::{
    BenchmarkSet, MEASURED_RUNS, ProcessRunner, Results, THRESHOLD, find_on_path, find_z3, run_set,
    table, tool_versions,
};

struct Args {
    config: PathBuf,
    verus_cov: Option<PathBuf>,
    out: Option<PathBuf>,
}

const USAGE: &str = "usage: overhead [--config FILE] [--verus-cov PATH] [--out FILE]";

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        config: Path::new(env!("CARGO_MANIFEST_DIR")).join("benchmark_set.json"),
        verus_cov: None,
        out: None,
    };
    let mut it = std::env::args_os().skip(1);
    while let Some(a) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .map(PathBuf::from)
                .ok_or_else(|| format!("{name} needs a value\n{USAGE}"))
        };
        match a.to_str() {
            Some("--config") => args.config = value("--config")?,
            Some("--verus-cov") => args.verus_cov = Some(value("--verus-cov")?),
            Some("--out") => args.out = Some(value("--out")?),
            Some("-h" | "--help") => return Err(USAGE.into()),
            _ => return Err(format!("unrecognized argument {a:?}\n{USAGE}")),
        }
    }
    Ok(args)
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("overhead: {message}");
            ExitCode::from(3)
        }
    }
}

fn run() -> Result<u8, String> {
    let args = parse_args()?;
    let path = std::env::var_os("PATH");
    let text = std::fs::read_to_string(&args.config)
        .map_err(|e| format!("cannot read {}: {e}", args.config.display()))?;
    let base = args.config.parent().unwrap_or(Path::new("."));
    let set = BenchmarkSet::parse(&text, base).map_err(|e| e.to_string())?;

    // Both sides use the `verus` on the search path: the one `verus-cov`'s
    // preflight finds, so all runs use the same Verus (Overhead_Ratio).
    let verus =
        find_on_path("verus", path.as_deref()).ok_or("no `verus` on the search path (PATH)")?;
    let verus_cov = match args.verus_cov {
        Some(p) => p,
        None => find_on_path("verus-cov", path.as_deref()).ok_or(
            "no `verus-cov` on the search path; give --verus-cov PATH \
             (e.g. target/release/verus-cov after cargo build --release -p verus-cov-cli)",
        )?,
    };
    // The runs start in each crate's working copy, so a relative path would
    // not name the binary there.
    let verus_cov = std::fs::canonicalize(&verus_cov)
        .map_err(|e| format!("cannot find {}: {e}", verus_cov.display()))?;
    let z3 = find_z3(
        &verus,
        std::env::var_os("VERUS_Z3_PATH").as_deref(),
        path.as_deref(),
    );
    let tools = tool_versions(&verus, z3.as_deref());
    eprintln!(
        "overhead: verus {} ({}{}), z3 {}",
        tools.verus_version,
        tools.verus_path.display(),
        if tools.verus_patched { ", patched" } else { "" },
        tools.z3_version.as_deref().unwrap_or("unknown"),
    );

    let scratch = std::env::temp_dir().join(format!("verus-cov-overhead-{}", std::process::id()));
    let mut runner = ProcessRunner::new(verus_cov.clone(), verus, scratch.clone());
    for k in &set.crates {
        runner
            .prepare(k)
            .map_err(|e| format!("cannot copy {}: {e}", k.dir.display()))?;
    }
    let (crates, verdict) = run_set(&mut runner, &set, MEASURED_RUNS);
    let _ = std::fs::remove_dir_all(&scratch);

    print!("{}", table(&crates));
    println!(
        "verdict: {verdict:?} (threshold {THRESHOLD}, {MEASURED_RUNS} measured runs per side)"
    );
    if let Some(out) = &args.out {
        let results = Results {
            tools,
            verus_cov,
            os: std::env::consts::OS.into(),
            arch: std::env::consts::ARCH.into(),
            logical_cpus: std::thread::available_parallelism().ok().map(|n| n.get()),
            measured_runs_per_side: MEASURED_RUNS,
            threshold: THRESHOLD,
            crates,
            verdict,
        };
        let json = serde_json::to_string_pretty(&results).map_err(|e| e.to_string())?;
        std::fs::write(out, json + "\n")
            .map_err(|e| format!("cannot write {}: {e}", out.display()))?;
    }
    Ok(u8::try_from(verdict.exit_code()).expect("0 to 2"))
}
