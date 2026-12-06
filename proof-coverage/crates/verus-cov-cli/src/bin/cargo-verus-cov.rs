//! `cargo verus-cov`: Verus_Cov on one package of a Cargo workspace
//! (Requirement 24), or on every Verus package of it (Requirement 27). See
//! `verus_cov_cli::cargo` for what it works out.
//!
//! ```text
//! cargo verus-cov -p <package> [--bin <name>] [-F <features>]
//!                 [--no-default-features] [--track]
//!                 [--manifest-path <Cargo.toml>] [--target-dir <dir>]
//!                 [-- <verus-cov options and further Verus arguments>]
//! cargo verus-cov --workspace [--workspace-output <file>]
//!                 [--manifest-path <Cargo.toml>] [--target-dir <dir>]
//!                 [-- <verus-cov options and further Verus arguments>]
//! ```
//!
//! `--track` makes the package's run track the workspace's Verus packages
//! it depends on: which of their functions' ensures clauses its proofs use
//! goes to an External_Uses file beside the report. `--workspace` runs
//! every Verus package of the workspace that way, one after another, each
//! with its default target and features and its report in its own
//! directory, and then writes the Workspace_Summary
//! (`verus_cov_cli::workspace`) to `verus-cov-workspace.json` in the
//! workspace root and prints it. With `--workspace-report-dir <dir>` the
//! reports (`<package>.json`) and the summary go to that directory, and
//! nothing is written in the workspace. A package whose run fails is named
//! in the summary and left out of it; the exit code is then that run's.
//!
//! Needs the patched Verus roots (`primary-patch/build.sh`, and
//! `build-nostd-root.sh` for a package whose vstd has no `std`): the std
//! root is `VERUS_COV_ROOT`, else the directory of `VERUS_COV_PATCHED_VERUS`
//! (`.tools/env.sh` sets it); the others are `<root>-nostd` and
//! `<root>-alloc`, or `VERUS_COV_NOSTD_ROOT` and `VERUS_COV_ALLOC_ROOT`.
//! `VERUS_Z3_PATH` is passed on. Everything it builds goes under
//! `<target-dir>/verus-cov/`; it writes nothing else, and `cargo` runs with
//! `--locked`.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use verus_cov_cli::args::OptionName;
use verus_cov_cli::cargo::{
    CrateType, Metadata, Plan, PlanError, VerusCrate, VstdRoot, cargo_env, plan,
};
use verus_cov_cli::workspace::{self, WORKSPACE_SUMMARY_FILE};
use verus_cov_model::defaults::{ARGUMENT_SEPARATOR, REPORT_OUTPUT_PATH};
use verus_cov_model::sidecar::TRACK_ENV;

const USAGE: &str = "usage: cargo verus-cov -p <package> [--bin <name>] [-F <features>] \
                     [--no-default-features] [--track] [--manifest-path <Cargo.toml>] \
                     [--target-dir <dir>] [-- <verus-cov arguments>]\n       \
                     cargo verus-cov --workspace [--workspace-output <file>] \
                     [--workspace-report-dir <dir>] \
                     [--manifest-path <Cargo.toml>] [--target-dir <dir>] \
                     [-- <verus-cov arguments>]";

struct Args {
    /// Empty with `--workspace`.
    package: String,
    track: bool,
    workspace: bool,
    workspace_output: Option<PathBuf>,
    /// With `--workspace`: the reports go here, one `<package>.json` each,
    /// and the summary too, instead of into the packages' directories.
    workspace_report_dir: Option<PathBuf>,
    bin: Option<String>,
    features: Vec<String>,
    no_default_features: bool,
    manifest_path: Option<PathBuf>,
    target_dir: Option<PathBuf>,
    rest: Vec<OsString>,
}

fn parse(mut argv: Vec<OsString>) -> Result<Args, String> {
    // `cargo verus-cov …` runs `cargo-verus-cov verus-cov …`.
    if argv.first().is_some_and(|a| a == "verus-cov") {
        argv.remove(0);
    }
    let mut it = argv.into_iter();
    let (mut package, mut bin, mut features, mut ndf, mut manifest, mut target_dir) =
        (None, None, Vec::new(), false, None, None);
    let (mut track, mut workspace, mut workspace_output) = (false, false, None);
    let mut workspace_report_dir = None;
    let mut rest = Vec::new();
    while let Some(a) = it.next() {
        let s = a.to_string_lossy().into_owned();
        let mut value = |name: &str| -> Result<String, String> {
            match s.split_once('=') {
                Some((_, v)) if s.starts_with("--") => Ok(v.to_string()),
                _ => it
                    .next()
                    .map(|v| v.to_string_lossy().into_owned())
                    .ok_or(format!("{name} needs a value\n{USAGE}")),
            }
        };
        match s.split('=').next().unwrap_or("") {
            "-p" | "--package" => package = Some(value("--package")?),
            "--bin" => bin = Some(value("--bin")?),
            "-F" | "--features" => features.extend(
                value("--features")?
                    .split([',', ' '])
                    .filter(|f| !f.is_empty())
                    .map(str::to_string),
            ),
            "--no-default-features" => ndf = true,
            "--track" => track = true,
            "--workspace" => workspace = true,
            "--workspace-output" => {
                workspace_output = Some(PathBuf::from(value("--workspace-output")?))
            }
            "--workspace-report-dir" => {
                workspace_report_dir = Some(PathBuf::from(value("--workspace-report-dir")?))
            }
            "--manifest-path" => manifest = Some(PathBuf::from(value("--manifest-path")?)),
            "--target-dir" => target_dir = Some(PathBuf::from(value("--target-dir")?)),
            "-h" | "--help" => return Err(USAGE.to_string()),
            "--" => {
                rest.extend(it.by_ref());
                break;
            }
            _ => return Err(format!("unexpected argument {s}\n{USAGE}")),
        }
    }
    if workspace {
        if package.is_some() || bin.is_some() || !features.is_empty() || ndf {
            return Err(format!(
                "--workspace runs every Verus package with its default target and features: \
                 it takes no -p, --bin, -F or --no-default-features\n{USAGE}"
            ));
        }
        // Every package writes its report in its own directory.
        let output = OptionName::Output.flag();
        if rest
            .iter()
            .take_while(|a| *a != ARGUMENT_SEPARATOR)
            .any(|a| a.to_string_lossy().starts_with(&output))
        {
            return Err(format!(
                "--workspace names each package's report itself (see \
                 --workspace-report-dir): it takes no {output}\n{USAGE}"
            ));
        }
    } else if workspace_output.is_some() || workspace_report_dir.is_some() {
        return Err(format!(
            "--workspace-output and --workspace-report-dir need --workspace\n{USAGE}"
        ));
    }
    let package = match package {
        Some(p) => p,
        None if workspace => String::new(),
        None => {
            return Err(format!(
                "name the package with -p, or give --workspace\n{USAGE}"
            ));
        }
    };
    Ok(Args {
        package,
        track,
        workspace,
        workspace_output,
        workspace_report_dir,
        bin,
        features,
        no_default_features: ndf,
        manifest_path: manifest,
        target_dir,
        rest,
    })
}

#[derive(Deserialize)]
struct WorkspaceDirs {
    target_directory: PathBuf,
    workspace_root: PathBuf,
}

/// A `compiler-artifact` or `build-script-executed` message of
/// `--message-format=json`.
#[derive(Deserialize)]
struct Message {
    reason: String,
    #[serde(default)]
    package_id: String,
    #[serde(default)]
    filenames: Vec<PathBuf>,
    #[serde(default)]
    cfgs: Vec<String>,
    #[serde(default)]
    env: Vec<(String, String)>,
    #[serde(default)]
    out_dir: Option<PathBuf>,
}

/// What a package's build script told Cargo to pass to its compilation.
#[derive(Default)]
struct BuildScript {
    cfgs: Vec<String>,
    env: Vec<(String, String)>,
    out_dir: Option<PathBuf>,
}

impl BuildScript {
    fn vars(&self) -> Vec<(String, OsString)> {
        let mut v: Vec<(String, OsString)> = self
            .env
            .iter()
            .map(|(k, x)| (k.clone(), x.into()))
            .collect();
        if let Some(d) = &self.out_dir {
            v.push(("OUT_DIR".into(), d.into()));
        }
        v
    }
}

/// Exit codes, the same as `verus-cov`'s: 2 a usage error (arguments, or a
/// package the wrapper cannot run on), 3 a build step failed, 4 the patched
/// Verus root it needs is missing.
const USAGE_ERROR: u8 = 2;
const BUILD_ERROR: u8 = 3;
const UNSUPPORTED: u8 = 4;

fn fail(code: u8, msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("cargo-verus-cov: {msg}");
    ExitCode::from(code)
}

fn roots() -> Result<(PathBuf, PathBuf, PathBuf), String> {
    let std_root = std::env::var_os("VERUS_COV_ROOT")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("VERUS_COV_PATCHED_VERUS")
                .map(PathBuf::from)
                .and_then(|v| v.parent().map(Path::to_owned))
        })
        .ok_or("set VERUS_COV_ROOT or VERUS_COV_PATCHED_VERUS (source .tools/env.sh)")?;
    let sibling = |suffix: &str, var: &str| {
        std::env::var_os(var).map(PathBuf::from).unwrap_or_else(|| {
            let mut s = std_root.clone().into_os_string();
            s.push(suffix);
            PathBuf::from(s)
        })
    };
    let nostd = sibling("-nostd", "VERUS_COV_NOSTD_ROOT");
    let alloc = sibling("-alloc", "VERUS_COV_ALLOC_ROOT");
    Ok((std_root, nostd, alloc))
}

fn with_path(root: &Path) -> OsString {
    let mut paths = vec![root.to_owned()];
    if let Some(p) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&p));
    }
    std::env::join_paths(paths).unwrap_or_default()
}

/// The `--cfg`, `-L`, `--extern` and `--import` arguments of one crate:
/// its features and its build script's cfgs among them.
fn crate_args(
    c: &VerusCrate,
    plan: &Plan,
    artifacts: &BTreeMap<String, Vec<PathBuf>>,
    build: Option<&BuildScript>,
    deps_dir: &Path,
    export_dir: &Path,
) -> Result<Vec<OsString>, String> {
    let mut out: Vec<OsString> = vec![
        format!("--crate-type={}", c.crate_type.as_str()).into(),
        format!("--crate-name={}", c.crate_name).into(),
        format!("--edition={}", c.edition).into(),
    ];
    let cfgs = build.map(|b| b.cfgs.as_slice()).unwrap_or_default();
    for f in c.features.iter().chain(cfgs) {
        out.push("--cfg".into());
        out.push(f.into());
    }
    for d in [deps_dir, export_dir] {
        let mut l = OsString::from("dependency=");
        l.push(d);
        out.push("-L".into());
        out.push(l);
    }
    for (name, pkg) in &c.deps {
        if plan.verus_packages.contains(pkg) {
            let dep = plan
                .crates
                .iter()
                .find(|x| &x.id == pkg)
                .ok_or(format!("internal: no plan entry for {pkg}"))?;
            let mut e = OsString::from(format!("{name}="));
            e.push(export_dir.join(format!("lib{}.rlib", dep.crate_name)));
            let mut i = OsString::from(format!("{name}="));
            i.push(export_dir.join(format!("{}.vir", dep.crate_name)));
            out.extend(["--extern".into(), e, "--import".into(), i]);
        } else {
            let files = artifacts.get(pkg).cloned().unwrap_or_default();
            let pick = ["rmeta", "rlib", "dylib", "so", "dll"]
                .iter()
                .find_map(|ext| {
                    files
                        .iter()
                        .find(|f| f.extension().is_some_and(|e| e == *ext))
                });
            let Some(file) = pick else {
                return Err(format!(
                    "cargo verus check gave no library artifact for {pkg} (dependency {name} of {})",
                    c.package
                ));
            };
            let mut e = OsString::from(format!("{name}="));
            e.push(file);
            out.extend(["--extern".into(), e]);
        }
    }
    Ok(out)
}

fn main() -> ExitCode {
    let args = match parse(std::env::args_os().skip(1).collect()) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(USAGE_ERROR);
        }
    };
    let (std_root, nostd_root, alloc_root) = match roots() {
        Ok(r) => r,
        Err(e) => return fail(UNSUPPORTED, e),
    };
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());

    // 1. cargo metadata.
    let mut cmd = Command::new(&cargo);
    cmd.args(["metadata", "--format-version", "1", "--locked"]);
    if let Some(m) = &args.manifest_path {
        cmd.arg("--manifest-path").arg(m);
    }
    let out = match cmd.stderr(Stdio::inherit()).output() {
        Ok(o) if o.status.success() => o.stdout,
        Ok(_) => return fail(BUILD_ERROR, "cargo metadata failed"),
        Err(e) => return fail(BUILD_ERROR, format!("cannot run cargo: {e}")),
    };
    let (meta, dirs): (Metadata, WorkspaceDirs) =
        match (serde_json::from_slice(&out), serde_json::from_slice(&out)) {
            (Ok(m), Ok(d)) => (m, d),
            (Err(e), _) | (_, Err(e)) => {
                return fail(BUILD_ERROR, format!("cannot read cargo metadata: {e}"));
            }
        };
    if args.workspace {
        return run_workspace(&args, &meta, &dirs.workspace_root);
    }
    let plan = match plan(
        &meta,
        &args.package,
        &args.features,
        args.no_default_features,
        args.bin.as_deref(),
    ) {
        Ok(p) => p,
        Err(e) => return fail(USAGE_ERROR, e),
    };
    let (root, root_name) = match plan.root {
        VstdRoot::Std => (std_root.clone(), "std"),
        VstdRoot::NoStd => (nostd_root, "nostd"),
        VstdRoot::Alloc => (alloc_root, "alloc"),
    };
    if !root.join("verus").is_file() {
        let how = match plan.root {
            VstdRoot::Std => "primary-patch/build.sh",
            VstdRoot::NoStd => "primary-patch/build-nostd-root.sh",
            VstdRoot::Alloc => "primary-patch/build-nostd-root.sh --alloc",
        };
        return fail(
            UNSUPPORTED,
            format!(
                "package {} takes vstd {}; it needs the patched Verus root {}, which `{how}` builds",
                args.package,
                match plan.root {
                    VstdRoot::Std => "with std",
                    VstdRoot::NoStd => "without std and alloc",
                    VstdRoot::Alloc => "with alloc and without std",
                },
                root.display()
            ),
        );
    }
    let work = args
        .target_dir
        .clone()
        .unwrap_or(dirs.target_directory)
        .join("verus-cov");
    let check_dir = work.join("check");
    let export_dir = work.join(format!("export-{root_name}"));
    if let Err(e) = std::fs::create_dir_all(&export_dir) {
        return fail(
            BUILD_ERROR,
            format!("cannot create {}: {e}", export_dir.display()),
        );
    }

    // 2. The other dependencies: cargo verus check into a private target
    //    directory, with the std root (the roots share one toolchain).
    eprintln!(
        "cargo-verus-cov: building the dependencies of {}",
        args.package
    );
    // `cargo verus` wants the options it reads itself (package, target
    // directory, manifest, features) before the ones it only passes on.
    let mut cmd = Command::new(std_root.join("cargo-verus"));
    cmd.args(["verus", "check", "-p"])
        .arg(&args.package)
        .arg("--target-dir")
        .arg(&check_dir);
    if let Some(m) = &args.manifest_path {
        cmd.arg("--manifest-path").arg(m);
    }
    if !args.features.is_empty() {
        cmd.arg("--features").arg(args.features.join(","));
    }
    if args.no_default_features {
        cmd.arg("--no-default-features");
    }
    cmd.args(["--locked", "--message-format=json"])
        .env("PATH", with_path(&std_root))
        .env_remove(verus_cov_model::sidecar::SIDECAR_DIR_ENV);
    cmd.args(["--", "--no-verify"]);
    let out = match cmd.stderr(Stdio::inherit()).output() {
        Ok(o) => o,
        Err(e) => return fail(BUILD_ERROR, format!("cannot run cargo-verus: {e}")),
    };
    if !out.status.success() {
        return fail(BUILD_ERROR, "cargo verus check failed; fix the build first");
    }
    let mut artifacts: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    let mut builds: BTreeMap<String, BuildScript> = BTreeMap::new();
    for line in out.stdout.split(|b| *b == b'\n') {
        let Ok(m) = serde_json::from_slice::<Message>(line) else {
            continue;
        };
        match m.reason.as_str() {
            "compiler-artifact" => artifacts
                .entry(m.package_id)
                .or_default()
                .extend(m.filenames),
            "build-script-executed" => {
                builds.insert(
                    m.package_id,
                    BuildScript {
                        cfgs: m.cfgs,
                        env: m.env,
                        out_dir: m.out_dir,
                    },
                );
            }
            _ => {}
        }
    }
    let deps_dir = check_dir.join("debug").join("deps");

    // 3. Export the Verus dependencies with the chosen root.
    let z3 = std::env::var_os("VERUS_Z3_PATH");
    let (target, deps) = plan.crates.split_last().expect("the target is in the plan");
    for c in deps {
        eprintln!("cargo-verus-cov: exporting {} for Verus", c.package);
        let build = builds.get(&c.id);
        let extra = match crate_args(c, &plan, &artifacts, build, &deps_dir, &export_dir) {
            Ok(a) => a,
            Err(e) => return fail(BUILD_ERROR, e),
        };
        let mut cmd = Command::new(root.join("verus"));
        cmd.arg(&c.src_path)
            .args(&extra)
            .arg("--no-verify")
            .arg("--compile")
            .arg("--export")
            .arg(export_dir.join(format!("{}.vir", c.crate_name)))
            .arg("--out-dir")
            .arg(&export_dir)
            .current_dir(&c.dir)
            .env("PATH", with_path(&root))
            .env_remove(verus_cov_model::sidecar::SIDECAR_DIR_ENV)
            .envs(cargo_env(&c.package, &c.crate_name, &c.version, &c.dir))
            .envs(build.map(BuildScript::vars).unwrap_or_default());
        if let Some(z) = &z3 {
            cmd.env("VERUS_Z3_PATH", z);
        }
        match cmd.status() {
            Ok(s) if s.success() => {}
            Ok(_) => return fail(BUILD_ERROR, format!("exporting {} failed", c.package)),
            Err(e) => return fail(BUILD_ERROR, format!("cannot run verus: {e}")),
        }
    }

    // 4. verus-cov on the target, in its directory.
    let build = builds.get(&target.id);
    let extra = match crate_args(target, &plan, &artifacts, build, &deps_dir, &export_dir) {
        Ok(a) => a,
        Err(e) => return fail(BUILD_ERROR, e),
    };
    let src = target
        .src_path
        .strip_prefix(&target.dir)
        .map(Path::to_owned)
        .unwrap_or(target.src_path.clone());
    let verus_cov = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("verus-cov")))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("verus-cov"));
    // Requirement 27: the workspace's Verus packages the target depends on.
    let tracked: Vec<&str> = deps
        .iter()
        .filter(|c| args.track && meta.workspace_members.contains(&c.id))
        .map(|c| c.crate_name.as_str())
        .collect();
    let mut cmd = Command::new(&verus_cov);
    if tracked.is_empty() {
        cmd.env_remove(TRACK_ENV);
    } else {
        cmd.env(TRACK_ENV, tracked.join(","));
    }
    cmd.arg(&src)
        .args(&extra)
        .args(&args.rest)
        .current_dir(&target.dir)
        .env("PATH", with_path(&root))
        .envs(cargo_env(
            &target.package,
            &target.crate_name,
            &target.version,
            &target.dir,
        ))
        .envs(build.map(BuildScript::vars).unwrap_or_default());
    if target.crate_type == CrateType::Bin {
        cmd.env("CARGO_BIN_NAME", &target.target_name);
    }
    match cmd.status() {
        Ok(s) => ExitCode::from(s.code().unwrap_or(1).clamp(0, 255) as u8),
        Err(e) => fail(
            BUILD_ERROR,
            format!("cannot run {}: {e}", verus_cov.display()),
        ),
    }
}

/// `--workspace`: this program once per Verus package of the workspace,
/// with `--track`, then the Workspace_Summary (Requirement 27).
fn run_workspace(args: &Args, meta: &Metadata, workspace_root: &Path) -> ExitCode {
    // The Verus packages, by name; each with the Verus packages of the
    // workspace it depends on.
    let mut members: Vec<(&str, PathBuf, bool)> = Vec::new();
    for p in meta
        .packages
        .iter()
        .filter(|p| meta.workspace_members.contains(&p.id))
    {
        match plan(meta, &p.name, &[], false, None) {
            Ok(plan) => {
                let (_, deps) = plan.crates.split_last().expect("the target is in the plan");
                let tracks = deps.iter().any(|c| meta.workspace_members.contains(&c.id));
                members.push((&p.name, p.dir().to_owned(), tracks));
            }
            // Not a Verus package, or no single target to run on.
            Err(PlanError::NotVerus(_)) | Err(PlanError::NoTarget(_)) => {}
            Err(e) => return fail(USAGE_ERROR, e),
        }
    }
    members.sort();
    if members.is_empty() {
        return fail(USAGE_ERROR, "the workspace has no Verus package");
    }
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => return fail(BUILD_ERROR, format!("cannot find this program: {e}")),
    };
    // Where each package's report goes.
    let report_dir = match &args.workspace_report_dir {
        Some(d) => match std::fs::create_dir_all(d).and_then(|()| d.canonicalize()) {
            Ok(d) => Some(d),
            Err(e) => return fail(USAGE_ERROR, format!("cannot use {}: {e}", d.display())),
        },
        None => None,
    };
    let report_of = |name: &str, dir: &Path| match &report_dir {
        Some(d) => d.join(format!("{name}.json")),
        None => dir.join(REPORT_OUTPUT_PATH),
    };
    let mut failed = None;
    let mut failed_packages: Vec<String> = Vec::new();
    for (name, dir, _) in &members {
        eprintln!("cargo-verus-cov: package {name}");
        let mut cmd = Command::new(&exe);
        cmd.args(["verus-cov", "-p", name, "--track"]);
        if let Some(m) = &args.manifest_path {
            cmd.arg("--manifest-path").arg(m);
        }
        if let Some(t) = &args.target_dir {
            cmd.arg("--target-dir").arg(t);
        }
        cmd.arg("--");
        if report_dir.is_some() {
            let mut o = OsString::from(format!("{}=", OptionName::Output.flag()));
            o.push(report_of(name, dir));
            cmd.arg(o);
        }
        cmd.args(&args.rest);
        match cmd.status() {
            Ok(s) if s.success() => {}
            Ok(s) => {
                eprintln!("cargo-verus-cov: package {name} did not finish with success");
                failed.get_or_insert(s.code().unwrap_or(1).clamp(1, 255) as u8);
                failed_packages.push(name.to_string());
            }
            Err(e) => return fail(BUILD_ERROR, format!("cannot run {}: {e}", exe.display())),
        }
    }
    // The summary is of the packages whose runs succeeded; the others are
    // named in it, and the exit code is the first failing run's.
    let mut runs = Vec::new();
    for (name, dir, tracks) in &members {
        if failed_packages.iter().any(|f| f == name) {
            continue;
        }
        match workspace::load(name, &report_of(name, dir), *tracks) {
            Ok(r) => runs.push(r),
            Err(e) => return fail(BUILD_ERROR, e),
        }
    }
    let mut summary = workspace::merge(&runs);
    summary.failed_packages = failed_packages;
    let path = args.workspace_output.clone().unwrap_or_else(|| {
        report_dir
            .as_deref()
            .unwrap_or(workspace_root)
            .join(WORKSPACE_SUMMARY_FILE)
    });
    let written = serde_json::to_vec_pretty(&summary)
        .map_err(|e| e.to_string())
        .and_then(|mut bytes| {
            bytes.push(b'\n');
            verus_cov_report::atomic::write_atomic(&path, &bytes).map_err(|e| e.to_string())
        });
    if let Err(e) = written {
        return fail(BUILD_ERROR, format!("cannot write {}: {e}", path.display()));
    }
    print!("{}", workspace::text(&summary));
    println!("\nWorkspace summary written to {}", path.display());
    match failed {
        Some(code) => ExitCode::from(code),
        None => ExitCode::SUCCESS,
    }
}
