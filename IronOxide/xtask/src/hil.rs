//! The HIL builds and the HIL_Rig (tasks 3.1 and 7.1; Verification_Plan
//! section 11). A HIL build is the declaration variant `nrf52840` of an
//! Application with the `debug-port` and `quiet` features (the access
//! port stays open across resets; the Tasks' semihosting prints are
//! silent): the P1 demo for the target board and the stimulus Application
//! (`apps/hil-stimulus`, policy `hil-stimulus = true`) for the stimulus
//! board. Each is its own cargo invocation (rsk-entry binds one
//! Application per build) and never the Flight_Build binary; the
//! Build_Manifest records their hashes (`hil_binaries`), which the rig's
//! read-back check compares against (R48.4).
//!
//! The rig itself (`hil-rig.toml`, `rsk-hil`) selects every board by
//! serial. Without the file, a single attached probe is used, as before
//! the rig existed.

use std::path::{Path, PathBuf};

use rsk_hil::config::Rig;

use crate::cmd::Cmd;
use crate::diag::{Report, Rule};
use crate::manifest::Binary;
use crate::sandbox::Sandbox;
use crate::workspace::Workspace;

/// probe-rs's chip name for the DK's part (the rig file names it too).
pub const CHIP: &str = "nRF52840_xxAA";
/// The declaration variant and the features of a HIL build.
pub const VARIANT: &str = "nrf52840";
pub const FEATURES: &str = "nrf52840,debug-port,quiet,trace-ram,trace-pins";
/// The lean HIL build (task 19.2, R34.7): the records without the trace
/// ring and the trace pins, to measure what the instrumentation costs.
pub const FEATURES_LEAN: &str = "nrf52840,debug-port,quiet,trace-ram,record-only";

/// The Flight_Build as the rig can run it (2026-11-16): the board, and the
/// two features the rig cannot do without: `debug-port` (one register
/// write at boot; without it the access port locks at the first reset and
/// the board must be erased to be flashed again) and `quiet` (the Tasks'
/// debug prints, which need a host). No trace ring, no trace pins, no
/// record: nothing of the Kernel's instrumentation is compiled.
pub const FEATURES_FLIGHT: &str = "nrf52840,debug-port,quiet";

pub fn features_for(lean: bool) -> &'static str {
    if lean { FEATURES_LEAN } else { FEATURES }
}
/// The board's time base and CPU clock (the Target table), for the trace
/// and the release-timing record.
pub const TICK_HZ: u64 = 16_000_000;
pub const CPU_HZ: u64 = 64_000_000;

/// The measurement configurations of the P1 demo (tasks 7.3 and 7.5):
/// the declaration variant, the bin feature that selects it, the
/// operating duration in seconds, and whether it is the stress
/// configuration (the storm and the misbehaving Partitions). The job
/// builds every one so that the Build_Manifest lists their hashes and the
/// Kernel_Timing_Parameter records the rig measures on them are fresh for
/// the Analyzer (task 19.3, R33.4).
pub struct Measurement {
    pub variant: &'static str,
    pub feature: &'static str,
    pub duration_secs: u64,
    pub stress: bool,
    /// The kind of run: `release-timing`, `stress`, or `measure` (the
    /// plain configuration of task 19.4, no injection).
    pub kind: &'static str,
}

pub const MEASUREMENTS: &[Measurement] = &[
    Measurement { variant: "nrf52840_timing_short", feature: "timing-short", duration_secs: 3 * 60, stress: false, kind: "release-timing" },
    Measurement { variant: "nrf52840_timing", feature: "timing", duration_secs: 61 * 60, stress: false, kind: "release-timing" },
    Measurement { variant: "nrf52840_stress_short", feature: "stress-short", duration_secs: 3 * 60, stress: true, kind: "stress" },
    Measurement { variant: "nrf52840_stress", feature: "stress", duration_secs: 61 * 60, stress: true, kind: "stress" },
    Measurement { variant: "nrf52840_measure", feature: "plain-measure", duration_secs: 3 * 60, stress: false, kind: "measure" },
    // The Kernel coverage configuration (task 19.5): the plain measurement
    // configuration on the enlarged-Kernel Target, run only as a coverage
    // build (`cargo xtask hil --coverage --kernel`); no timing record.
    Measurement { variant: "nrf52840_coverage", feature: "coverage-kernel", duration_secs: 3 * 60, stress: false, kind: "coverage-kernel" },
];

/// The committed Kernel coverage report (`docs/hil/coverage_kernel_<variant>.json`, task 19.5).
pub fn kernel_coverage_record_path(root: &Path, variant: &str) -> PathBuf {
    root.join("docs").join("hil").join(format!("coverage_kernel_{variant}.json"))
}

/// The Kernel crates the Kernel coverage build instruments (crate names).
pub const KERNEL_COVERAGE_CRATES: &[&str] = &["rsk_kernel", "rsk_logic", "rsk_entry", "rsk_system"];

/// The per-Task counters the P1 demo's safe state reports: all 0 when no
/// Task was released (the boot-check suite, task 7.2).
pub const COUNTERS: &[&str] = &["control", "sensor", "log", "pulse", "echo", "filter", "sampler"];

/// Further configurations whose Kernel_Timing_Parameter records the job
/// takes (task 19.3): built for the Build_Manifest like the measurement
/// configurations, each `(variant, bin feature)`. The cycle configuration
/// measures Δ_entry and the entry kinds (section 11.11).
pub const RECORD_VARIANTS: &[(&str, &str)] = &[("nrf52840_cycles", "cycles"), ("nrf52840_cycles_fpu", "cycles-fpu"), ("nrf52840_response", "response")];

/// The margin `m` of R34.6 applied to a measured Kernel_Timing_Parameter,
/// in percent (Verification_Plan 11.5; ORQ-13).
pub const MARGIN_PERCENT: u64 = 25;

/// The compiler flag of a rig binary declared `no-jump-tables` in the
/// policy (`policy::CratePolicy::no_jump_tables`), as Cargo's encoded form.
pub const NO_JUMP_TABLES_FLAG: &str = "-Cjump-tables=no";

/// The margin of the two stress configurations (the user's decision of
/// 2026-12-04, Verification_Plan 11.5): at 25 % their measured terms put
/// Σ E_j/T_j at 101 % once the second-entry term was added, so the Analyzer
/// computed no WCRT for the rig's step to hold the observed responses
/// against. Since 2026-12-11 (the user's decision) the measure
/// configuration has it too: with the records of 2026-12-10 and the
/// Δ_dispatch that goes with Δ_hm (R29.3) it stood at 104 % at 25 %. Every
/// other configuration keeps `MARGIN_PERCENT`.
pub const STRESS_MARGIN_PERCENT: u64 = 15;

/// The margin `m` of R34.6 for a measurement configuration.
pub fn margin_percent(variant: &str) -> u64 {
    match variant {
        "nrf52840_stress" | "nrf52840_stress_short" | "nrf52840_measure" => STRESS_MARGIN_PERCENT,
        _ => MARGIN_PERCENT,
    }
}

/// A kept Kernel_Timing_Parameter record restated at `margin`: every
/// measured parameter whose bound is its own observed maximum with another
/// margin gets the bound of that maximum with this one, so that folding a
/// new run into a record written before the configuration's margin changed
/// does not keep the old margin's bounds.
pub fn rebase_timing(kept: &mut rsk_model::KernelTiming, margin: u64) {
    for p in kept.parameters.iter_mut() {
        if let Some(m) = p.measured.as_mut() {
            if m.margin_percent != margin && p.cycles == rsk_hil::kernel_timing::bound(m.max_observed, m.margin_percent) {
                p.cycles = rsk_hil::kernel_timing::bound(m.max_observed, margin);
                m.margin_percent = margin;
            }
        }
    }
}

/// `rebase_timing` for a kept set of WCET_Records.
pub fn rebase_wcet(kept: &mut rsk_model::WcetSet, margin: u64) {
    for r in kept.records.iter_mut() {
        if let Some(m) = r.measured.as_mut() {
            if m.margin_percent != margin && r.wcet_cycles == rsk_hil::kernel_timing::bound(m.max_observed, m.margin_percent) {
                r.wcet_cycles = rsk_hil::kernel_timing::bound(m.max_observed, margin);
                m.margin_percent = margin;
            }
        }
    }
}

/// The committed Kernel_Timing_Parameter record of a measurement
/// configuration (`docs/hil/kernel_timing_<variant>.json`).
pub fn timing_record_path(root: &Path, variant: &str) -> PathBuf {
    root.join("docs").join("hil").join(format!("kernel_timing_{variant}.json"))
}

/// The committed WCET_Records of a measurement configuration
/// (`docs/hil/wcet_<variant>.json`, task 19.1).
pub fn wcet_record_path(root: &Path, variant: &str) -> PathBuf {
    root.join("docs").join("hil").join(format!("wcet_{variant}.json"))
}

/// The coverage build (task 19.2, R34.4; Verification_Plan 11.13): the
/// Partition crates compiled with `-C instrument-coverage` and branch
/// counters by this toolchain (the pinned 1.95.0 has neither the branch
/// option nor a way to drop the profiler runtime; the instrumented
/// bodies are the same source under the same inputs, and the build is a
/// measurement aid, never a measured binary), the counters in each
/// Partition's RAM (`__rsk_cov_table`), read by the rig after the run.
pub const COVERAGE_TOOLCHAIN: &str = "nightly-2026-09-17";

/// The committed branch-coverage report of a measurement configuration
/// (`docs/hil/coverage_<variant>.json`).
pub fn coverage_record_path(root: &Path, variant: &str) -> PathBuf {
    root.join("docs").join("hil").join(format!("coverage_{variant}.json"))
}

/// The Partition crates of `bin`'s Application: `(package name, crate
/// name, source file)`, the Flight crates under its directory that are
/// not the declaration or the system crate.
pub fn partition_crates(ws: &Workspace, bin: &str) -> Vec<(String, String, PathBuf)> {
    let Some(app_dir) = ws.packages.values().find(|p| p.name == bin).and_then(|p| p.dir.parent().map(Path::to_path_buf)) else { return vec![] };
    let mut out: Vec<(String, String, PathBuf)> = ws
        .policy
        .crates
        .iter()
        .filter(|(_, policy)| policy.flight && !policy.declaration && !policy.kernel)
        .filter_map(|(name, _)| ws.packages.values().find(|p| &p.name == name))
        .filter(|p| p.dir.starts_with(&app_dir) && p.name != bin && !p.name.ends_with("-system") && p.dir.join("src").join("lib.rs").is_file())
        .map(|p| (p.name.clone(), p.name.replace('-', "_"), p.dir.join("src").join("lib.rs")))
        .collect();
    out.sort();
    out
}

/// Builds the coverage build of `bin` with `features` (which name the
/// configuration and `coverage`): the coverage toolchain with a rustc
/// wrapper that instruments the Partition crates alone.
pub fn coverage_build(ws: &Workspace, bin: &str, features: &str, target_dir: &Path, kernel: bool, report: &mut Report) -> Option<HilBuild> {
    coverage_build_with(ws, bin, features, target_dir, kernel, &[], report)
}

/// As [`coverage_build`], with further crates instrumented (`extra`, by
/// crate name as rustc is given it): the library crates whose functions
/// are instantiated in a Partition (the PACEMAKER experiment's `pm_core`
/// and `pm_hw`, docs/pacemaker task 9.9).
pub fn coverage_build_with(ws: &Workspace, bin: &str, features: &str, target_dir: &Path, kernel: bool, extra: &[&str], report: &mut Report) -> Option<HilBuild> {
    let crates = partition_crates(ws, bin);
    if crates.is_empty() {
        report.error(Rule::Step, None, format!("no Partition crate of `{bin}` to instrument"));
        return None;
    }
    let _ = std::fs::create_dir_all(target_dir);
    let wrapper = target_dir.join("rustc-wrapper.sh");
    let mut names: Vec<String> = crates.iter().map(|(_, k, _)| k.clone()).collect();
    if kernel {
        names.extend(KERNEL_COVERAGE_CRATES.iter().map(|k| k.to_string()));
    }
    names.extend(extra.iter().map(|k| k.to_string()));
    let cases: Vec<String> = names.iter().map(|k| format!("*\" --crate-name {k} \"*")).collect();
    // Legacy symbol mangling for every crate: the Link_Checker (R37) reads
    // the Task entries by their legacy names, which the pinned toolchain
    // emits and the nightly does not by default. The gate of the `coverage`
    // attribute goes to every crate too: rsk-kernel uses it under its
    // `coverage` feature whether or not it is instrumented itself.
    let script = format!(
        "#!/bin/sh\n# The coverage build's RUSTC_WRAPPER (cargo xtask hil --coverage): the Partition crates (and, for the Kernel coverage build, the Kernel crates) are instrumented; every crate keeps the legacy symbol mangling the Link_Checker reads.\nrustc=\"$1\"; shift\ncase \" $* \" in\n  {})\n    exec \"$rustc\" \"$@\" -Z unstable-options -C symbol-mangling-version=legacy -C instrument-coverage -Z no-profiler-runtime -Z coverage-options=branch -Z crate-attr=feature\\(coverage_attribute\\) ;;\n  *) exec \"$rustc\" \"$@\" -Z unstable-options -C symbol-mangling-version=legacy -Z crate-attr=feature\\(coverage_attribute\\) ;;\nesac\n",
        cases.join("|")
    );
    if let Err(e) = std::fs::write(&wrapper, script) {
        report.error(Rule::Step, None, format!("cannot write {}: {e}", wrapper.display()));
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755));
    }
    // A feature written `package/feature` is another workspace package's
    // (a Partition crate's probe, audit of 2026-12-03): Cargo then wants
    // that package named and every feature qualified.
    let others: Vec<&str> = features.split(',').filter_map(|f| f.split_once('/').map(|(p, _)| p)).collect();
    let qualified: String = if others.is_empty() {
        features.to_string()
    } else {
        features.split(',').map(|f| if f.contains('/') { f.to_string() } else { format!("{bin}/{f}") }).collect::<Vec<_>>().join(",")
    };
    let mut cmd = Cmd::cargo_frozen("build").args(["--quiet", "-p", bin]);
    for p in &others {
        cmd = cmd.args(["-p", p]);
    }
    let cmd = cmd
        .args(["--release", "--target", &ws.policy.target, "--no-default-features", "--features", &qualified, "--manifest-path"])
        .arg(ws.root.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(target_dir)
        .env("RUSTUP_TOOLCHAIN", COVERAGE_TOOLCHAIN)
        .env("RUSTC_WRAPPER", &wrapper);
    let command = format!("RUSTUP_TOOLCHAIN={COVERAGE_TOOLCHAIN} RUSTC_WRAPPER={} {}", wrapper.display(), cmd.display());
    match cmd.output(None) {
        Ok(o) if o.status.success() => {}
        Ok(o) => {
            report.error(Rule::Step, None, format!("coverage build of `{bin}` failed:\n{}", String::from_utf8_lossy(&o.stderr)));
            return None;
        }
        Err(e) => {
            report.error(Rule::Step, None, format!("cannot run cargo: {e}"));
            return None;
        }
    }
    let elf = target_dir.join(&ws.policy.target).join("release").join(bin);
    if !link_check(ws, bin, features, &elf, report) {
        return None;
    }
    match Binary::of(bin, &format!("{bin} ({VARIANT}, {features}; coverage build, {COVERAGE_TOOLCHAIN})"), &elf) {
        Ok(binary) => Some(HilBuild { bin: bin.to_string(), elf, command, binary }),
        Err(e) => {
            report.error(Rule::Step, None, format!("coverage build of `{bin}`: {e}"));
            None
        }
    }
}

/// The coverage toolchain's `llvm-profdata` and `llvm-cov`.
pub fn coverage_tools(report: &mut Report) -> Option<rsk_hil::coverage::Tools> {
    let out = |args: &[&str]| std::process::Command::new("rustc").arg(format!("+{COVERAGE_TOOLCHAIN}")).args(args).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).to_string());
    let Some(sysroot) = out(&["--print", "sysroot"]) else {
        report.error(Rule::Step, None, format!("the coverage toolchain `{COVERAGE_TOOLCHAIN}` is not installed (rustup toolchain install {COVERAGE_TOOLCHAIN}; rustup component add llvm-tools; rustup target add {})", "thumbv7em-none-eabihf"));
        return None;
    };
    let host = out(&["-vV"]).and_then(|t| t.lines().find_map(|l| l.strip_prefix("host: ").map(str::to_string))).unwrap_or_default();
    let bin = PathBuf::from(sysroot.trim()).join("lib").join("rustlib").join(host.trim()).join("bin");
    let tools = rsk_hil::coverage::Tools { profdata: bin.join("llvm-profdata"), cov: bin.join("llvm-cov") };
    if !tools.profdata.is_file() || !tools.cov.is_file() {
        report.error(Rule::Step, None, format!("no llvm-profdata and llvm-cov under {} (rustup component add llvm-tools --toolchain {COVERAGE_TOOLCHAIN})", bin.display()));
        return None;
    }
    Some(tools)
}

/// The committed loop-iteration report of a measurement configuration
/// (`docs/hil/loop_iterations_<variant>.json`, task 19.2; R34.9, R35.4).
pub fn loop_record_path(root: &Path, variant: &str) -> PathBuf {
    root.join("docs").join("hil").join(format!("loop_iterations_{variant}.json"))
}

/// The Profile_Lint's `rsk-loop-bounds/1` export of `bin`'s Application
/// crates (R35.3), written to `out` for the rig's loop report (task
/// 19.2): the lint over the Partition crates of the Application, as the
/// job runs it over every crate (`verify::profile_lint`).
pub fn loop_bounds_export(ws: &Workspace, bin: &str, out: &Path, report: &mut Report) -> Option<PathBuf> {
    let app_dir = ws.packages.values().find(|p| p.name == bin).and_then(|p| p.dir.parent().map(Path::to_path_buf))?;
    let mut cmd = Cmd::cargo_frozen("run")
        .args(["--quiet", "-p", "rsk-lint", "--manifest-path"])
        .arg(ws.root.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(ws.root.join("target"))
        .arg("--")
        .arg("--root")
        .arg(&ws.root)
        .arg("--profile")
        .arg(ws.root.join("profile").join("profile.toml"))
        .arg("--core-subset")
        .arg(ws.root.join("profile").join("core_subset.toml"))
        .arg("--out")
        .arg(out);
    let mut apps = 0;
    for (name, policy) in &ws.policy.crates {
        let Some(pkg) = ws.packages.values().find(|p| &p.name == name) else { continue };
        if !policy.kernel && (policy.flight || policy.declaration) && pkg.dir.starts_with(&app_dir) {
            cmd = cmd.arg("--app").arg(&pkg.dir);
            apps += 1;
        }
    }
    if apps == 0 {
        return None;
    }
    match cmd.output(None) {
        Ok(o) if o.status.success() && out.is_file() => Some(out.to_path_buf()),
        Ok(o) => {
            report.error(Rule::Step, None, format!("the Profile_Lint's loop-bound export of `{bin}` failed:\n{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)));
            None
        }
        Err(e) => {
            report.error(Rule::Step, None, format!("cannot run rsk-lint: {e}"));
            None
        }
    }
}

/// The binary hashes a Build_Manifest lists (`binaries` and `hil_binaries`).
fn manifest_hashes(manifest: &serde_json::Value) -> Vec<String> {
    let mut hashes: Vec<String> = Vec::new();
    for key in ["binaries", "hil_binaries"] {
        for b in manifest.get(key).and_then(|b| b.as_array()).into_iter().flatten() {
            if let Some(h) = b.get("hash").and_then(|h| h.as_str()) {
                hashes.push(h.to_string());
            }
        }
    }
    hashes
}

/// The committed Kernel_Timing_Parameter records whose binary the
/// Build_Manifest lists (`binaries` or `hil_binaries`): fresh for the
/// Analyzer (R33.4). The second list names the stale ones with their
/// hashes.
pub fn fresh_timing_records(root: &Path, manifest: &serde_json::Value) -> (Vec<PathBuf>, Vec<String>) {
    let hashes = manifest_hashes(manifest);
    let mut fresh = Vec::new();
    let mut stale = Vec::new();
    let variants = MEASUREMENTS.iter().map(|m| m.variant).chain(RECORD_VARIANTS.iter().map(|(v, _)| *v));
    for variant in variants {
        let path = timing_record_path(root, variant);
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        match rsk_model::read_kernel_timing(&text) {
            Ok(t) if hashes.contains(&t.binary_hash) => fresh.push(path),
            Ok(t) => stale.push(format!("{} ({}: not a binary of this manifest)", path.display(), t.binary_hash)),
            Err(e) => stale.push(format!("{} (not a Kernel_Timing_Parameter record: {e})", path.display())),
        }
    }
    (fresh, stale)
}

/// The Generated_Config checksums of the HIL builds the Kernel_Timing
/// records `records` were measured on, as the Build_Manifest gives them:
/// what `--measured-on` names when a record of another configuration is
/// passed to the Analyzer on purpose (the cycle test's Δ_entry; since
/// 2026-12-21 the Analyzer refuses such a record unless it is named,
/// audit of 2026-12-20, M9).
pub fn measured_on_of(manifest: &serde_json::Value, records: &[PathBuf]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for r in records {
        let Some(hash) = std::fs::read_to_string(r).ok().and_then(|t| rsk_model::read_kernel_timing(&t).ok()).map(|t| t.binary_hash) else { continue };
        let checksum = manifest
            .get("hil_binaries")
            .and_then(|b| b.as_array())
            .into_iter()
            .flatten()
            .find(|b| b.get("hash").and_then(|h| h.as_str()) == Some(hash.as_str()))
            .and_then(|b| b.get("config_checksum"))
            .and_then(|c| c.as_str());
        if let Some(c) = checksum {
            if !out.iter().any(|o| o == c) {
                out.push(c.to_string());
            }
        }
    }
    out
}

/// The committed WCET_Record set of `variant` when every record's binary
/// the Build_Manifest lists (task 19.1, R33.4), else why not.
pub fn fresh_wcet_records(root: &Path, manifest: &serde_json::Value, variant: &str) -> Result<Option<PathBuf>, String> {
    let hashes = manifest_hashes(manifest);
    let path = wcet_record_path(root, variant);
    let Ok(text) = std::fs::read_to_string(&path) else { return Ok(None) };
    match rsk_model::read_wcet_set(&text) {
        Ok(w) => match w.records.iter().find(|r| !hashes.contains(&r.binary_hash)) {
            None => Ok(Some(path)),
            Some(r) => Err(format!("{} ({}: not a binary of this manifest)", path.display(), r.binary_hash)),
        },
        Err(e) => Err(format!("{} (not a WCET_Record set: {e})", path.display())),
    }
}

/// The rig description at the workspace root, if there is one.
pub fn rig(root: &Path) -> Option<Result<Rig, String>> {
    let path = root.join(rsk_hil::config::FILE);
    path.is_file().then(|| Rig::load(&path))
}

/// The probe-rs installation and the probe it sees (the rig-less case).
pub struct Probe {
    pub version: String,
    pub probe: String,
}

/// Finds `probe-rs` and one attached debug probe: the rig's target by
/// serial when a rig is described, otherwise the only probe attached.
pub fn probe(rig: Option<&Rig>) -> Option<Probe> {
    let version = rsk_hil::probes::version().ok()?;
    let list = rsk_hil::probes::list().ok()?;
    let probe = match rig {
        Some(rig) => list.iter().find(|p| p.id == rig.target.serial)?,
        None if list.len() == 1 => &list[0],
        None => return None,
    };
    Some(Probe { version, probe: format!("{} ({})", probe.id, probe.name) })
}

/// Where `cargo xtask hil` builds (its own target directory: a different
/// feature set from the job's Flight_Build).
pub fn target_dir(root: &Path) -> PathBuf {
    root.join("target").join("xtask-hil")
}

/// One HIL build.
pub struct HilBuild {
    pub bin: String,
    pub elf: PathBuf,
    pub command: String,
    pub binary: Binary,
}

/// Builds the HIL variant of `bin` for the Target under `target_dir`.
pub fn build(ws: &Workspace, bin: &str, target_dir: &Path, sandbox: Option<&Sandbox>, report: &mut Report) -> Option<HilBuild> {
    build_with(ws, bin, FEATURES, target_dir, sandbox, report)
}

/// The HIL build of `bin` with `features` (the release-timing
/// configurations add `timing` or `timing-short`, task 7.3).
pub fn build_with(ws: &Workspace, bin: &str, features: &str, target_dir: &Path, sandbox: Option<&Sandbox>, report: &mut Report) -> Option<HilBuild> {
    build_inner(ws, bin, features, target_dir, sandbox, report, true)
}

/// A witness build (a probe that breaks a rule on purpose, such as the
/// stacking-fault probe's dynamic stack pointer): built as `build_with`
/// but not put to the Link_Checker, whose refusal is the expected one.
/// Never used for a record or by the verification job.
pub fn build_witness(ws: &Workspace, bin: &str, features: &str, target_dir: &Path, report: &mut Report) -> Option<HilBuild> {
    build_inner(ws, bin, features, target_dir, None, report, false)
}

fn build_inner(ws: &Workspace, bin: &str, features: &str, target_dir: &Path, sandbox: Option<&Sandbox>, report: &mut Report, check: bool) -> Option<HilBuild> {
    // A feature written `package/feature` is another workspace package's
    // (a Partition crate's probe, audit of 2026-12-03): Cargo then wants
    // that package named and every feature qualified.
    let others: Vec<&str> = features.split(',').filter_map(|f| f.split_once('/').map(|(p, _)| p)).collect();
    let qualified: String = if others.is_empty() {
        features.to_string()
    } else {
        features.split(',').map(|f| if f.contains('/') { f.to_string() } else { format!("{bin}/{f}") }).collect::<Vec<_>>().join(",")
    };
    // A helper Application of the rig declared `no-jump-tables` (policy):
    // the one flag, in a target directory of its own so that the flag does
    // not rebuild the other rig binaries' dependencies in turn.
    let no_tables = ws.policy.crates.get(bin).is_some_and(|c| c.no_jump_tables);
    let own_dir = target_dir.join("no-jump-tables");
    let target_dir: &Path = if no_tables { &own_dir } else { target_dir };
    let mut cmd = Cmd::cargo_frozen("build").args(["--quiet", "-p", bin]);
    for p in &others {
        cmd = cmd.args(["-p", p]);
    }
    let mut cmd = cmd
        .args(["--release", "--target", &ws.policy.target, "--no-default-features", "--features", &qualified, "--manifest-path"])
        .arg(ws.root.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(target_dir);
    if no_tables {
        cmd = cmd.env("CARGO_ENCODED_RUSTFLAGS", NO_JUMP_TABLES_FLAG);
    }
    let command = if no_tables { format!("CARGO_ENCODED_RUSTFLAGS={NO_JUMP_TABLES_FLAG} {}", cmd.display()) } else { cmd.display() };
    match cmd.output(sandbox) {
        Ok(o) if o.status.success() => {}
        Ok(o) => {
            report.error(Rule::Step, None, format!("HIL build of `{bin}` failed:\n{}", String::from_utf8_lossy(&o.stderr)));
            return None;
        }
        Err(e) => {
            report.error(Rule::Step, None, format!("cannot run cargo: {e}"));
            return None;
        }
    }
    let elf = target_dir.join(&ws.policy.target).join("release").join(bin);
    if check && !link_check(ws, bin, features, &elf, report) {
        return None;
    }
    let flags = if no_tables { "; -C jump-tables=no" } else { "" };
    match Binary::of(bin, &format!("{bin} ({VARIANT}, {features}{flags})"), &elf) {
        Ok(binary) => Some(HilBuild { bin: bin.to_string(), elf, command, binary }),
        Err(e) => {
            report.error(Rule::Step, None, format!("HIL build of `{bin}`: {e}"));
            None
        }
    }
}

/// The Link_Checker (R37) on a HIL build: its no-init records (the trace
/// ring, the event mirror, the release-timing record) occupy Kernel RAM
/// beside the Kernel's data and bss, and the MSP must keep its worst case
/// above them (a 1,024-entry mirror beside the record of task 19.1 left it
/// 776 bytes and the Kernel crashed within a second, 2026-11-02). The
/// Task_Model is the declaration variant's (`gen-<variant>/`, the variant
/// named by the last feature of a measurement build, else `gen-nrf52840/`);
/// a binary without one (the stimulus Application) is not checked.
fn link_check(ws: &Workspace, bin: &str, features: &str, elf: &Path, report: &mut Report) -> bool {
    let Some(app_dir) = ws.packages.values().find(|p| p.name == bin).and_then(|p| p.dir.parent().map(Path::to_path_buf)) else { return true };
    let variant = link_variant(bin, features);
    let model = app_dir.join(format!("gen-{variant}")).join("task_model.json");
    let Ok(model_text) = std::fs::read_to_string(&model) else { return true };
    let Ok(bytes) = std::fs::read(elf) else { return true };
    match rsk_link::check_probed(&bytes, &model_text, &fetch_probes(features)) {
        Ok(result) => {
            for v in &result.violations {
                report.error(Rule::Step, None, format!("Link_Checker on the HIL build `{bin}` ({features}): [{}] {}", v.rule, v.message));
            }
            if let Some(k) = result.regions.iter().find(|r| r.name == "kernel") {
                report.note(format!("Link_Checker on the HIL build `{bin}` ({features}): Kernel MSP worst case {} of {} bytes available", k.bound, k.available));
            }
            result.violations.is_empty()
        }
        Err(e) => {
            report.error(Rule::Step, None, format!("Link_Checker on the HIL build `{bin}`: {e}"));
            false
        }
    }
}

/// The pulse generator's features that select a declaration variant of
/// their own, the more specific first (`rig-stop` builds with `rig`).
pub const PACEMAKER_VARIANTS: &[(&str, &str)] = &[("rig-stop", "nrf52840_rig_stop"), ("rig", "nrf52840_rig"), ("coverage", "nrf52840_coverage"), ("measure", "nrf52840_measure"), ("sweep", "nrf52840_sweep")];

/// The declaration variant a HIL build of `bin` with `features` is made
/// from: the pulse generator's own table for it (until 2026-12-21 its
/// builds were all checked against `gen-nrf52840`, whose checksums,
/// operating duration and, for the coverage build, layout are another
/// variant's; audit of 2026-12-20, M9), else the demo's.
pub fn link_variant(bin: &str, features: &str) -> String {
    let has = |name: &str| features.split(',').any(|f| f == name);
    if bin == crate::pm_measure::BIN {
        return PACEMAKER_VARIANTS.iter().find(|(f, _)| has(f)).map(|(_, v)| v.to_string()).unwrap_or_else(|| VARIANT.to_string());
    }
    features
        .split(',')
        .find_map(|f| MEASUREMENTS.iter().find(|m| m.feature == f).map(|m| m.variant.to_string()))
        .or_else(|| has("response").then(|| format!("{VARIANT}_response")))
        .or_else(|| has("isolation").then(|| format!("{VARIANT}_isolation")))
        .or_else(|| has("cycles-fpu").then(|| format!("{VARIANT}_cycles_fpu")))
        .or_else(|| has("cycles").then(|| format!("{VARIANT}_cycles")))
        .unwrap_or_else(|| VARIANT.to_string())
}

/// The fetch probes the Link_Checker is told of for a HIL build with these
/// features: the isolation suite's matrix walker for the `isolation`
/// configuration (HW-09: its fetch at an address outside the Partition's
/// view is refused by the MPU and has no callee), none for any other
/// build. Until 2026-11-18 that call passed PR-18 only because one word of
/// the Kernel's data happened to equal a function address.
pub fn fetch_probes(features: &str) -> Vec<String> {
    if features.split(',').any(|f| f == "isolation") {
        vec![rsk_link::ISOLATION_FETCH_PROBE.to_string()]
    } else {
        Vec::new()
    }
}

/// The stack regions of the HIL build `elf` of `bin` in the declaration
/// variant `variant`, each with the Link_Checker's bound for that binary
/// (`rsk_link::check`): the Partitions' stacks below `_p<N>_stack_top` in
/// the Task_Model's Partition order, and the Kernel's main stack below
/// `_stack_start`, each as long as the Link_Checker counts available.
pub fn stack_regions(ws: &Workspace, bin: &str, variant: &str, elf: &Path) -> Result<Vec<rsk_hil::stack::Region>, String> {
    let app_dir = ws.packages.values().find(|p| p.name == bin).and_then(|p| p.dir.parent().map(Path::to_path_buf)).ok_or_else(|| format!("no package `{bin}`"))?;
    let model = app_dir.join(format!("gen-{variant}")).join("task_model.json");
    let model_text = std::fs::read_to_string(&model).map_err(|e| format!("cannot read {}: {e}", model.display()))?;
    let bytes = std::fs::read(elf).map_err(|e| format!("cannot read {}: {e}", elf.display()))?;
    let probes = if variant.ends_with("_isolation") { vec![rsk_link::ISOLATION_FETCH_PROBE.to_string()] } else { Vec::new() };
    let result = rsk_link::check_probed(&bytes, &model_text, &probes)?;
    // A Partition's stack is the first `stack` bytes of its RAM region (the
    // generated link.x: `_p<N>_stack_top = ORIGIN(P<N>RAM) + stack`; the
    // symbol is provided and not kept in the binary, so the origin is read
    // from the generated memory map the binary was linked with).
    let memory = app_dir.join(format!("gen-{variant}")).join("memory.x");
    let memory_text = std::fs::read_to_string(&memory).map_err(|e| format!("cannot read {}: {e}", memory.display()))?;
    let origin = |region: &str| -> Option<u32> {
        let line = memory_text.lines().find(|l| l.split_whitespace().next() == Some(region))?;
        let value = line.split("ORIGIN =").nth(1)?.split(',').next()?.trim();
        u32::from_str_radix(value.strip_prefix("0x")?, 16).ok()
    };
    let mut out = Vec::new();
    let mut partition = 0usize;
    for r in &result.regions {
        let available = u32::try_from(r.available).map_err(|_| format!("region `{}`: {} bytes available", r.name, r.available))?;
        let top = if r.kind == "msp" {
            rsk_hil::board::Target::symbol_value(elf, "_stack_start")?.ok_or_else(|| format!("the binary has no symbol `_stack_start` for the stack region `{}`", r.name))?
        } else {
            partition += 1;
            let region = format!("P{}RAM", partition - 1);
            origin(&region).ok_or_else(|| format!("{}: no region `{region}` for the stack region `{}`", memory.display(), r.name))? + available
        };
        let bound = u32::try_from(r.bound).map_err(|_| format!("region `{}`: a bound of {} bytes", r.name, r.bound))?;
        // The Kernel's region begins where its data and bss end, not on a
        // word boundary by necessity: the paint starts at the next word.
        let base = (top.checked_sub(available).ok_or_else(|| format!("region `{}`: {available} bytes below {top:#x}", r.name))? + 3) & !3;
        out.push(rsk_hil::stack::Region { name: r.name.clone(), base, top, bound });
    }
    Ok(out)
}

/// The Task_Model of a declaration variant of `bin`'s Application
/// (`gen-<variant>/task_model.json`), when generated.
pub fn task_model(ws: &Workspace, bin: &str, variant: &str) -> Option<rsk_model::task_model::TaskModel> {
    let app_dir = ws.packages.values().find(|p| p.name == bin).and_then(|p| p.dir.parent().map(Path::to_path_buf))?;
    let text = std::fs::read_to_string(app_dir.join(format!("gen-{variant}")).join("task_model.json")).ok()?;
    rsk_model::read_task_model(&text).ok()
}

/// Every HIL build of the workspace: the QEMU spikes' Applications for the
/// target board and the stimulus binaries for the stimulus board.
pub fn build_all(ws: &Workspace, target_dir: &Path, sandbox: Option<&Sandbox>, report: &mut Report) -> Vec<HilBuild> {
    let bins: Vec<String> = ws.policy.qemu_spikes().chain(ws.policy.hil_stimulus()).map(str::to_string).collect();
    let mut builds: Vec<HilBuild> = bins.iter().filter_map(|bin| build(ws, bin, target_dir, sandbox, report)).collect();
    // The measurement configurations of the spike Applications (task
    // 19.3): built in their own directories, as `cargo xtask hil` builds
    // them, so that their hashes are those of the measured binaries.
    for bin in ws.policy.qemu_spikes() {
        for (variant, feature) in MEASUREMENTS.iter().map(|m| (m.variant, m.feature)).chain(RECORD_VARIANTS.iter().copied()) {
            let features = format!("{FEATURES},{feature}");
            if let Some(b) = build_with(ws, bin, &features, &target_dir.join(variant), sandbox, report) {
                builds.push(b);
            }
        }
    }
    builds
}

/// The outcome of one run on the board.
pub struct Run {
    pub ok: bool,
    pub seconds: f64,
    pub log: String,
    pub command: String,
}

/// Flashes and runs `elf` on the board `serial`; the console is the log.
pub fn run_elf(elf: &Path, serial: &str, timeout_secs: u64) -> Run {
    let r = rsk_hil::board::Target { chip: CHIP, serial }.run(elf, timeout_secs);
    Run { ok: r.ok, seconds: r.seconds, log: r.log, command: r.command }
}

/// The spike run for one built binary on the rig's target (or the only
/// probe): run, judge.
pub fn run_build(build: &HilBuild, serial: &str, timeout_secs: u64) -> Run {
    let mut run = run_elf(&build.elf, serial, timeout_secs);
    run.command = format!("{}; {}", build.command, run.command);
    run
}

/// The serial the spike runs on: the rig's target, or the only probe.
pub fn target_serial(rig: Option<&Rig>) -> Option<String> {
    match rig {
        Some(rig) => Some(rig.target.serial.clone()),
        None => {
            let list = rsk_hil::probes::list().ok()?;
            (list.len() == 1).then(|| list[0].id.clone())
        }
    }
}

#[cfg(test)]
mod link_variant_tests {
    use super::*;

    #[test]
    fn a_hil_build_is_checked_against_its_own_declaration_variant() {
        let pm = crate::pm_measure::BIN;
        assert_eq!(link_variant(pm, "nrf52840,trace-ram"), "nrf52840");
        assert_eq!(link_variant(pm, "nrf52840,measure,inject"), "nrf52840_measure");
        assert_eq!(link_variant(pm, "nrf52840,coverage"), "nrf52840_coverage");
        assert_eq!(link_variant(pm, "nrf52840,rig"), "nrf52840_rig");
        assert_eq!(link_variant(pm, "nrf52840,rig,rig-stop"), "nrf52840_rig_stop");
        assert_eq!(link_variant(pm, "nrf52840,sweep"), "nrf52840_sweep");
        // The demo's mapping is as it was.
        assert_eq!(link_variant("p1-demo", "nrf52840,trace-ram"), "nrf52840");
        assert_eq!(link_variant("p1-demo", "nrf52840,timing-short"), "nrf52840_timing_short");
        assert_eq!(link_variant("p1-demo", "nrf52840,plain-measure,measure"), "nrf52840_measure");
        assert_eq!(link_variant("p1-demo", "nrf52840,isolation"), "nrf52840_isolation");
        assert_eq!(link_variant("p1-demo", "nrf52840,cycles-fpu,cycles"), "nrf52840_cycles_fpu");
        assert_eq!(link_variant("p1-demo", "nrf52840,measure"), "nrf52840");
    }

    #[test]
    fn every_pacemaker_variant_named_has_a_generated_model() {
        let apps = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("apps").join("pacemaker");
        for (_, v) in PACEMAKER_VARIANTS {
            assert!(apps.join(format!("gen-{v}")).join("task_model.json").is_file(), "{v}");
        }
    }
}
