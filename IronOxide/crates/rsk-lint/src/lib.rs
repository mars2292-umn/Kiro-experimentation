//! rsk-lint, the Profile_Lint (task 11.1): the source-level checks of the
//! restrictions whose enforcement lists LN, over the Kernel crates, the
//! Application crates, and the code the Generator emits (R2.2).
//!
//! Each violation names the PR identifier and the source span (R3.2). The
//! checks:
//!
//! - PR-09: no `async` function, `async` block, or `.await` (R20).
//! - PR-16: every `for`, `while`, and `loop` has a Loop_Bound_Annotation
//!   (`#[rsk::bounds('label = N)]` on the enclosing function, R35.1) or an
//!   iteration count derivable from compile-time constants: a `for` over a
//!   range of constants, or a `while` whose condition conjoins `i < N` with
//!   a constant `N`; inside `verus!` a loop carries `decreases` (R35.2);
//!   a bound is an integer constant or an expression over compile-time and
//!   Generated_Config constants (R35.5); every annotation is exported with
//!   its location and function (R35.3). A `loop {}` after a diverging call,
//!   the idle loop (`loop { wait_for_interrupt() }`, R7.6), and the
//!   safe-state loop (`loop { safe_state_idle() }`, ORQ-31) are the
//!   non-terminating loops the Profile admits, reported as such. In
//!   Application code (audit of 2026-12-22, H10) such a loop is admitted
//!   only in a function that returns `!`, a system crate's safe state, and
//!   a function that is to return names no function of the Application
//!   that returns `!`: a Task body holds no loop without an end and
//!   reaches none of the Application's.
//! - PR-21: every explicit `core::` path (a `use` or an inline path) maps
//!   to a Core_Subset item of the file's scope (R57.2). Items the prelude
//!   brings in without a path, and methods resolved by type, are outside
//!   the source lint; the Link_Checker's symbol mapping covers them
//!   (R57.3).
//! - R3.4: no attribute lowers a Profile_Lint lint below error, and no
//!   compiler flag of the workspace configuration, the environment, or a
//!   `[lints]` table does.
//! - PR-05: no `static mut` and no interior-mutable static outside the
//!   Kernel. PR-17: no direct recursion. PR-18: no `dyn` type and no
//!   function-pointer type in Partition code.
//!
//! Dylint, which the design named, is a nightly-only tool that is not
//! vendored (R58.1); the lint parses the source with the vendored `syn`
//! instead. It is a verification aid (TQL-5) backed by the Link_Checker's
//! binary checks and the compiler (design.md, Profile_Lint).
#![forbid(unsafe_code)]

pub mod cfg;
pub mod config;
pub mod core_subset;
pub mod follow;
pub mod lints;
pub mod profile_version;
pub mod verus;

use std::path::{Path, PathBuf};

/// Which code a file is (R2.2; the scopes of the Core_Subset).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Kernel,
    KernelUnsafe,
    Application,
    /// Code the Generator emitted (an Application scope for PR-21; exempt
    /// from PR-18, which admits function pointers in generated tables).
    Generated,
}

impl Scope {
    pub fn core_scope(self) -> &'static str {
        match self {
            Scope::Kernel => "kernel",
            Scope::KernelUnsafe => "kernel-unsafe",
            Scope::Application | Scope::Generated => "application",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub rule: &'static str,
    pub file: String,
    pub line: usize,
    pub message: String,
}

/// One loop of the covered code (R35.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopRecord {
    pub file: String,
    pub line: usize,
    pub function: String,
    pub label: Option<String>,
    /// `annotated`, `derived`, `verus`, or `exempt`.
    pub kind: &'static str,
    pub bound: Option<String>,
    /// R35.2: the App_Prover's statement of the bound on the loop itself
    /// (a Creusot `variant` whose constant equals `bound`), when present.
    pub proof: Option<String>,
}

#[derive(Default)]
pub struct Options {
    pub kernel_dirs: Vec<PathBuf>,
    /// Path prefixes (files or directories) of the Kernel_Unsafe_Module.
    pub unsafe_paths: Vec<PathBuf>,
    pub app_dirs: Vec<PathBuf>,
    pub gen_dirs: Vec<PathBuf>,
    pub root: Option<PathBuf>,
    pub profile_toml: String,
    pub core_subset_toml: String,
    pub task_model_json: Option<String>,
    /// Single files with an explicit scope (`kernel`, `kernel-unsafe`,
    /// `application`, `generated`): the conformance cases.
    pub files: Vec<(Scope, PathBuf)>,
}

#[derive(Default, Debug)]
pub struct Report {
    pub findings: Vec<Finding>,
    pub loops: Vec<LoopRecord>,
    pub notes: Vec<String>,
    pub files: usize,
}

impl Report {
    /// `rsk-loop-bounds/1`: every loop with its bound (R35.3) and, since
    /// 2026-11-06, its `proof` (the App_Prover variant of R35.2, or null).
    pub fn export(&self) -> String {
        let loops: Vec<serde_json::Value> = self
            .loops
            .iter()
            .map(|l| serde_json::json!({ "file": l.file, "line": l.line, "function": l.function, "label": l.label, "kind": l.kind, "bound": l.bound, "proof": l.proof }))
            .collect();
        let v = serde_json::json!({
            "schema": "rsk-loop-bounds/1",
            "profile_version": profile_version::PROFILE_VERSION,
            "loops": loops,
            "violations": self.findings.iter().map(|f| serde_json::json!({ "rule": f.rule, "file": f.file, "line": f.line, "message": f.message })).collect::<Vec<_>>(),
        });
        serde_json::to_string_pretty(&v).unwrap_or_default() + "\n"
    }

    pub fn summary(&self) -> String {
        let annotated = self.loops.iter().filter(|l| l.kind == "annotated").count();
        let derived = self.loops.iter().filter(|l| l.kind == "derived").count();
        let verus = self.loops.iter().filter(|l| l.kind == "verus").count();
        let exempt = self.loops.iter().filter(|l| l.kind == "exempt").count();
        let proven = self.loops.iter().filter(|l| l.proof.is_some()).count();
        if self.findings.is_empty() {
            format!("{} files, {} loops bounded ({annotated} annotated, {derived} derived from constants, {verus} by `decreases`, {exempt} non-terminating by design; {proven} with an App_Prover variant equal to the bound, R35.2), no violation", self.files, self.loops.len())
        } else {
            format!("{} files, {} violation(s)", self.files, self.findings.len())
        }
    }
}

/// The Rust sources under the crate directory `dir`. Cargo's own
/// directories beside `src` (`target`, `tests`, `benches`, `examples`) are
/// not Flight_Build code and are skipped, at the crate's top level only.
///
/// The audit of 2026-12-20, H9: until then a directory of one of those
/// names, or named `gen`, was skipped at any depth, so a module
/// `src/tests/` or `src/gen/` of a Kernel or Application crate, which is
/// compiled into the Flight_Build like any other, was never read.
fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    sources_at(dir, true, out);
}

fn sources_at(dir: &Path, top: bool, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if p.is_dir() {
            if !(top && matches!(name, "target" | "tests" | "benches" | "examples")) {
                sources_at(&p, false, out);
            }
        } else if name.ends_with(".rs") {
            out.push(p);
        }
    }
}

/// The audit of 2026-12-20, H9: the files that the files of `work` bring
/// in as code by `include!` or `#[path]` are added to `work`, in the scope
/// of the file that names them, and so are the modules such a file
/// declares, and what those bring in in turn. Where the file cannot be
/// found (the argument of `include!` is not one string literal, a `#[path]`
/// stands inside a braced group, or no such file exists), that is a
/// finding: code of the Flight_Build that the lint cannot read. Returns
/// how many files were added.
fn follow_brought_in(work: &mut Vec<(PathBuf, Scope)>, excluded: &[PathBuf], root: Option<&Path>, report: &mut Report) -> usize {
    let same = |a: &Path, b: &Path| a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y);
    let given = work.len();
    let mut k = 0;
    while k < work.len() {
        let (path, scope) = work[k].clone();
        let outside = k >= given;
        k += 1;
        if excluded.iter().any(|e| path == *e || path.starts_with(e)) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let name = display(root, &path);
        for b in follow::brought_in(&text, outside) {
            let mut cannot = |why: String| report.findings.push(Finding { rule: "R3.2", file: name.clone(), line: b.line, message: format!("`{}` brings in code the Profile_Lint cannot read: {why}", b.how) });
            let Some(target) = &b.target else {
                cannot("its argument is not one string literal".into());
                continue;
            };
            let candidates: Vec<PathBuf> = match b.how {
                "mod" => {
                    let base = match path.file_name().and_then(|n| n.to_str()) {
                        Some("mod.rs") | Some("lib.rs") | Some("main.rs") => dir.clone(),
                        _ => path.with_extension(""),
                    };
                    vec![base.join(format!("{target}.rs")), base.join(target).join("mod.rs")]
                }
                _ => vec![dir.join(target)],
            };
            if b.nested && b.how != "include!" {
                cannot(format!("the declaration of `{target}` stands inside a braced group, so its directory is not the file's"));
                continue;
            }
            match candidates.iter().find(|c| c.is_file()) {
                Some(found) => {
                    if !work.iter().any(|(w, _)| same(w, found)) {
                        work.push((tidy(found), scope));
                    }
                }
                None => cannot(format!("no file `{}`", candidates[0].display())),
            }
        }
    }
    work.len() - given
}

/// `p` without its `.` and `x/..` components (as written; links are not
/// resolved).
fn tidy(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir if matches!(out.components().next_back(), Some(std::path::Component::Normal(_))) => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

fn display(root: Option<&Path>, p: &Path) -> String {
    match root.and_then(|r| p.strip_prefix(r).ok()) {
        Some(rel) => rel.display().to_string(),
        None => p.display().to_string(),
    }
}

/// Runs every check over the given crates and configuration.
pub fn run(opts: &Options) -> Result<Report, String> {
    let items = core_subset::parse(&opts.core_subset_toml)?;
    let mut report = Report::default();
    let root = opts.root.as_deref();
    let mut work: Vec<(PathBuf, Scope)> = Vec::new();
    for d in &opts.kernel_dirs {
        let mut files = Vec::new();
        sources(d, &mut files);
        for f in files {
            let unsafe_ = opts.unsafe_paths.iter().any(|u| f.starts_with(u) || f.with_extension("") == *u);
            work.push((f, if unsafe_ { Scope::KernelUnsafe } else { Scope::Kernel }));
        }
    }
    for d in &opts.app_dirs {
        let mut files = Vec::new();
        sources(d, &mut files);
        work.extend(files.into_iter().map(|f| (f, Scope::Application)));
    }
    for d in &opts.gen_dirs {
        let Ok(entries) = std::fs::read_dir(d) else { continue };
        let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "rs")).collect();
        files.sort();
        work.extend(files.into_iter().map(|f| (f, Scope::Generated)));
    }
    // A file whose `mod x;` declaration is gated off for the Flight_Build
    // (`cfg(test)`, `cfg(kani)`, host-only) is outside the lint, with
    // everything under it.
    let mut excluded: Vec<PathBuf> = Vec::new();
    for (path, _) in &work {
        let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        if let Ok(file) = syn::parse_file(&text) {
            for m in lints::gated_modules(&file) {
                let base = match path.file_name().and_then(|n| n.to_str()) {
                    Some("mod.rs") | Some("lib.rs") | Some("main.rs") => path.parent().map(Path::to_path_buf),
                    _ => Some(path.with_extension("")),
                };
                if let Some(base) = base {
                    excluded.push(base.join(format!("{m}.rs")));
                    excluded.push(base.join(&m));
                }
            }
        }
    }
    let mut skipped = 0;
    for (scope, path) in &opts.files {
        work.push((path.clone(), *scope));
    }
    let followed = follow_brought_in(&mut work, &excluded, root, &mut report);
    if followed > 0 {
        report.notes.push(format!("{followed} files outside the directories given are brought in by `include!`, `#[path]` or a module of such a file, and are linted in the scope of the file that names them"));
    }
    // Audit of 2026-12-22, H10: the functions of the Application that
    // return `!`, over every Application and generated file of the run, so
    // that one named from another file or crate is known where it is
    // named. A file that does not parse is reported by the pass below.
    let mut never: Vec<String> = Vec::new();
    for (path, scope) in &work {
        if !matches!(scope, Scope::Application | Scope::Generated) || excluded.iter().any(|e| path == e || path.starts_with(e)) {
            continue;
        }
        let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        if let Ok(file) = syn::parse_file(&text) {
            never.extend(lints::never_fns(&file));
        }
    }
    never.sort();
    never.dedup();
    for (path, scope) in &work {
        if excluded.iter().any(|e| path == e || path.starts_with(e)) {
            skipped += 1;
            continue;
        }
        let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let name = display(root, path);
        lint_source_with(&name, &text, *scope, &items, &never, &mut report)?;
        report.files += 1;
    }
    if skipped > 0 {
        report.notes.push(format!("{skipped} files are declared under a `mod` that the Flight_Build's cfg excludes (test, kani, host-only) and are not linted"));
    }
    if let Some(root) = root {
        config::check_workspace(root, &work.iter().map(|(p, _)| p.clone()).collect::<Vec<_>>(), &mut report);
    }
    config::check_environment(&mut report);
    if let Some(model) = &opts.task_model_json {
        check_profile_version(model, &mut report);
    }
    let scopes = |s: Scope| work.iter().filter(|(_, x)| *x == s).count();
    report.notes.push(format!(
        "Profile {} ({}): {} Kernel files ({} in the Kernel_Unsafe_Module), {} Application files, {} generated files",
        profile_version::PROFILE_VERSION,
        profile_version::PROFILE_DEFAULT_VARIANT,
        scopes(Scope::Kernel) + scopes(Scope::KernelUnsafe),
        scopes(Scope::KernelUnsafe),
        scopes(Scope::Application),
        scopes(Scope::Generated)
    ));
    Ok(report)
}

/// Lints one source text (the unit the fixtures exercise).
pub fn lint_source(name: &str, text: &str, scope: Scope, items: &[core_subset::Item], report: &mut Report) -> Result<(), String> {
    lint_source_with(name, text, scope, items, &[], report)
}

/// As `lint_source`, with the names of the functions of the run's other
/// Application files that return `!` (`lints::never_fns`).
pub fn lint_source_with(name: &str, text: &str, scope: Scope, items: &[core_subset::Item], never: &[String], report: &mut Report) -> Result<(), String> {
    let file = syn::parse_file(text).map_err(|e| format!("{name}: cannot parse: {e} (line {})", e.span().start().line))?;
    let mut linter = lints::Linter::new(name, scope, items).with_never(never);
    linter.run(&file);
    report.findings.extend(linter.findings);
    report.loops.extend(linter.loops);
    Ok(())
}

/// R3.5: the Profile version the lint implements is the Task_Model's.
fn check_profile_version(model_json: &str, report: &mut Report) {
    let found = serde_json::from_str::<serde_json::Value>(model_json)
        .ok()
        .and_then(|v| v.get("profile").and_then(|p| p.get("version")).and_then(|x| x.as_str().map(String::from)));
    match found {
        Some(v) if v == profile_version::PROFILE_VERSION => {}
        Some(v) => report.findings.push(Finding { rule: "R3.5", file: "task_model.json".into(), line: 0, message: format!("the Task_Model records Profile {v}; this Profile_Lint implements Profile {}", profile_version::PROFILE_VERSION) }),
        None => report.findings.push(Finding { rule: "R3.5", file: "task_model.json".into(), line: 0, message: "the Task_Model records no Profile version".into() }),
    }
}

#[cfg(test)]
mod source_tests {
    use super::*;

    /// The audit of 2026-12-20, H9: only Cargo's directories at the crate's
    /// top level are skipped; a module directory of the same name under
    /// `src`, and one named `gen`, are read.
    #[test]
    fn only_the_crates_top_level_cargo_directories_are_skipped() {
        let root = std::env::temp_dir().join(format!("rsk-lint-sources-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let files = [
            "src/lib.rs",
            "src/tests/hidden.rs",
            "src/gen/hidden.rs",
            "src/examples/hidden.rs",
            "src/a/benches/hidden.rs",
            "gen/hidden.rs",
            "tests/t.rs",
            "benches/b.rs",
            "examples/e.rs",
            "target/x.rs",
        ];
        for f in files {
            let p = root.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, "").unwrap();
        }
        let mut out = Vec::new();
        sources(&root, &mut out);
        let mut got: Vec<String> = out.iter().map(|p| p.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/")).collect();
        got.sort();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(got, vec!["gen/hidden.rs", "src/a/benches/hidden.rs", "src/examples/hidden.rs", "src/gen/hidden.rs", "src/lib.rs", "src/tests/hidden.rs"]);
    }

    /// The audit of 2026-12-22, H10: a function that returns `!` is known
    /// across the files and crates of one run. A Task body that calls the
    /// `!` function of a library crate of the Application is reported; the
    /// library's own loop, in a function that returns `!`, is not; and a
    /// system crate's safe state calls it freely. A function of that name
    /// under `cfg(test)` gives no name.
    #[test]
    fn a_never_returning_function_of_another_crate_is_not_called_from_a_task() {
        let root = std::env::temp_dir().join(format!("rsk-lint-never-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let files = [
            ("lib/src/lib.rs", "#![no_std]\npub fn stuck() -> ! {\n    loop {}\n}\n#[cfg(test)]\nfn only_test() -> ! {\n    loop {}\n}\n"),
            ("part/src/lib.rs", "#![no_std]\npub fn task(bad: bool) {\n    if bad {\n        lib::stuck()\n    }\n    only_test();\n}\nfn only_test() {}\n"),
            ("system/src/lib.rs", "#![no_std]\npub fn safe_state() -> ! {\n    lib::stuck()\n}\n"),
        ];
        for (f, text) in files {
            let p = root.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, text).unwrap();
        }
        let core = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../profile/core_subset.toml")).unwrap();
        let opts = Options { app_dirs: vec![root.join("lib"), root.join("part"), root.join("system")], root: Some(root.clone()), core_subset_toml: core, ..Options::default() };
        let report = run(&opts).unwrap();
        let _ = std::fs::remove_dir_all(&root);
        let found: Vec<(&str, String, usize)> = report.findings.iter().filter(|f| f.rule == "PR-16").map(|f| (f.rule, f.file.replace('\\', "/"), f.line)).collect();
        assert_eq!(found, [("PR-16", "part/src/lib.rs".to_string(), 4)], "{:#?}", report.findings);
        assert!(report.findings.iter().any(|f| f.message.contains("`task` names `stuck`")));
        assert_eq!(report.loops.iter().filter(|l| l.kind == "exempt").count(), 1);
    }

    /// The audit of 2026-12-20, H9: a file outside the crate's directory
    /// that the crate brings in by `include!` or `#[path]` is linted, with
    /// the modules it declares; one that cannot be found is a finding.
    #[test]
    fn code_brought_in_from_outside_is_linted_or_refused() {
        let root = std::env::temp_dir().join(format!("rsk-lint-follow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let bad = "pub async fn f() {}\n";
        let files = [
            ("app/src/lib.rs", "#![no_std]\n#[path = \"../../shared/m.rs\"]\nmod m;\ninclude!(\"../../shared/inc.rs\");\n#[cfg(test)]\n#[path = \"../../shared/only_test.rs\"]\nmod t;\n"),
            ("shared/m.rs", "mod child;\n"),
            ("shared/m/child.rs", bad),
            ("shared/inc.rs", bad),
            ("shared/only_test.rs", bad),
            ("app2/src/lib.rs", "#![no_std]\ninclude!(concat!(env!(\"OUT_DIR\"), \"/g.rs\"));\n#[path = \"missing.rs\"]\nmod gone;\n"),
        ];
        for (f, text) in files {
            let p = root.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, text).unwrap();
        }
        let core = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../profile/core_subset.toml")).unwrap();
        let run_on = |dir: &str| {
            let opts = Options { app_dirs: vec![root.join(dir)], root: Some(root.clone()), core_subset_toml: core.clone(), ..Options::default() };
            run(&opts).unwrap()
        };
        let r = run_on("app");
        let mut at: Vec<(String, &str)> = r.findings.iter().filter(|f| f.rule == "PR-09").map(|f| (f.file.replace('\\', "/"), f.rule)).collect();
        at.sort();
        let r2 = run_on("app2");
        let cannot: Vec<usize> = r2.findings.iter().filter(|f| f.rule == "R3.2").map(|f| f.line).collect();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(at, vec![("shared/inc.rs".to_string(), "PR-09"), ("shared/m/child.rs".to_string(), "PR-09")], "{:?}", r.findings);
        assert!(r.notes.iter().any(|n| n.starts_with("3 files outside")), "{:?}", r.notes);
        assert_eq!(cannot, vec![2, 4], "{:?}", r2.findings);
    }
}
