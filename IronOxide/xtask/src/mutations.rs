//! Proof mutation fixtures (R52.2 model validation; verification_plan.md
//! section 9.2): `cargo xtask mutations [--check] [--only <id>]`.
//!
//! A Verus specification earns DO-333 credit only if it can fail: a
//! specification that every implementation satisfies (a vacuous one) proves
//! nothing. The register `docs/proof_mutations.toml` lists, for the
//! specifications that matter most, one source mutation each that breaks
//! the code or the Hardware_Model, and the text that the Verus failure must
//! then contain. This command copies the source tree, applies one mutation
//! at a time, runs `cargo-verus verify` on the mutated package, and fails
//! unless Verus rejects the mutant with the expected diagnostic. A mutant
//! that Verus accepts is reported as a vacuity finding against the named
//! specification. A mutation with `prover = "creusot"` (2026-11-09) is
//! judged by the App_Prover instead: `cargo creusot -p <package> -- --offline`
//! in the copied tree's `proofs/creusot`, the package a proof member, and
//! the mutant is killed when the proof fails with the expected text (the
//! contracts the generated role modules carry, Verification_Plan 5.15).
//! A mutation with `prover = "lean"` (2026-11-14) changes a file of the
//! Lean project `proofs/aeneas/lean` (an Aeneas translation or a statement
//! over one) and is killed when `lake build` fails with the expected text
//! in a copy of the project at `target/xtask-mutations/lean`
//! (Verification_Plan 7.3).
//!
//! `--check` validates the register without Verus: every mutation names an
//! existing file in which `find` occurs exactly once (so the mutation stays
//! applicable as the code moves), and every `expect` is non-empty. The
//! repository checks (`cargo xtask check`, verification job step 1) run it.
//!
//! The copy lives in `target/xtask-mutations/tree` and the Verus target
//! directory in `target/xtask-mutations/verus`, so vstd is built once for
//! every mutation. Each run's output is written to
//! `target/xtask-mutations/<id>.log`.

use std::path::Path;

use toml::{Table, Value};

use crate::cmd::Cmd;
use crate::diag::{Report, Rule};
use crate::rebuild::copy_tree;
use crate::tools::Verus;

pub const MUTATIONS: &str = "docs/proof_mutations.toml";

/// One registered mutation.
#[derive(Clone, Debug)]
pub struct Mutation {
    pub id: String,
    /// The specification the mutation must trip (for the report).
    pub kills: String,
    /// Source file, relative to the repository root.
    pub file: String,
    /// Text that occurs exactly once in `file`.
    pub find: String,
    /// Its replacement.
    pub replace: String,
    /// Substrings that the Verus output must all contain.
    pub expect: Vec<String>,
    /// The package `cargo-verus verify -p` runs on (or, for the App_Prover,
    /// the proof member `cargo creusot -p` runs on).
    pub package: String,
    /// `verus` (the default), `creusot`, `lean` or `kani`.
    pub prover: String,
    /// For `prover = "kani"`: the one harness to run (`cargo kani
    /// --harness`); every harness of the package when absent.
    pub harness: Option<String>,
    /// `kill = "compile"`: the specification this mutant must trip is a
    /// rule of the compiler's (a trait bound, ownership of a proof token),
    /// so the kill is a compile error and not a failed proof. Without it a
    /// run that fails before any proof is attempted is not a kill.
    pub by_compiler: bool,
}

fn field<'a>(t: &'a Table, key: &str, id: &str) -> Result<&'a str, String> {
    t.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{MUTATIONS}: mutation `{id}` lacks the string field `{key}`"))
}

/// Reads the register.
pub fn load(root: &Path) -> Result<Vec<Mutation>, String> {
    let path = root.join(MUTATIONS);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let table: Table = text.parse().map_err(|e| format!("{MUTATIONS}: {e}"))?;
    if table.get("schema").and_then(Value::as_integer) != Some(1) {
        return Err(format!("{MUTATIONS}: `schema` must be 1"));
    }
    let mut out = Vec::new();
    for (i, m) in table.get("mutation").and_then(Value::as_array).into_iter().flatten().enumerate() {
        let m = m.as_table().ok_or_else(|| format!("{MUTATIONS}: mutation {i} is not a table"))?;
        let id = m.get("id").and_then(Value::as_str).ok_or_else(|| format!("{MUTATIONS}: mutation {i} has no `id`"))?;
        let expect: Vec<String> = m
            .get("expect")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
            .unwrap_or_default();
        out.push(Mutation {
            id: id.to_string(),
            kills: field(m, "kills", id)?.to_string(),
            file: field(m, "file", id)?.to_string(),
            find: field(m, "find", id)?.to_string(),
            replace: field(m, "replace", id)?.to_string(),
            expect,
            package: m.get("package").and_then(Value::as_str).unwrap_or("rsk-kernel").to_string(),
            prover: m.get("prover").and_then(Value::as_str).unwrap_or("verus").to_string(),
            harness: m.get("harness").and_then(Value::as_str).map(str::to_string),
            by_compiler: match m.get("kill").and_then(Value::as_str) {
                None => false,
                Some("compile") => true,
                Some(other) => return Err(format!("{MUTATIONS}: mutation `{id}`: `kill` must be `compile` when present, not `{other}`")),
            },
        });
    }
    Ok(out)
}

/// `--check`: the register is well formed and every mutation applies to the
/// current sources exactly once.
pub fn check(root: &Path, report: &mut Report) -> Vec<Mutation> {
    let mutations = match load(root) {
        Ok(m) => m,
        Err(e) => {
            report.error(Rule::Proof, Some(MUTATIONS.to_string()), e);
            return Vec::new();
        }
    };
    let mut ids = std::collections::BTreeSet::new();
    for m in &mutations {
        if !ids.insert(m.id.clone()) {
            report.error(Rule::Proof, Some(MUTATIONS.to_string()), format!("mutation `{}` is listed twice", m.id));
        }
        if m.expect.is_empty() || m.expect.iter().any(|e| e.trim().is_empty()) {
            report.error(Rule::Proof, Some(MUTATIONS.to_string()), format!("mutation `{}` names no expected diagnostic text", m.id));
        }
        if m.find == m.replace {
            report.error(Rule::Proof, Some(MUTATIONS.to_string()), format!("mutation `{}` changes nothing", m.id));
        }
        if m.prover != "verus" && m.prover != "creusot" && m.prover != "lean" && m.prover != "kani" {
            report.error(Rule::Proof, Some(MUTATIONS.to_string()), format!("mutation `{}`: `prover` must be `verus`, `creusot`, `lean` or `kani`, not `{}`", m.id, m.prover));
        }
        if m.by_compiler && m.prover != "verus" {
            report.error(Rule::Proof, Some(MUTATIONS.to_string()), format!("mutation `{}`: `kill = \"compile\"` is for `prover = \"verus\"`", m.id));
        }
        if m.harness.is_some() && m.prover != "kani" {
            report.error(Rule::Proof, Some(MUTATIONS.to_string()), format!("mutation `{}`: `harness` is for `prover = \"kani\"`", m.id));
        }
        if m.prover == "lean" && !m.file.starts_with(LEAN_DIR) {
            report.error(Rule::Proof, Some(MUTATIONS.to_string()), format!("mutation `{}`: a `lean` mutation's file must be under {LEAN_DIR}", m.id));
        }
        match std::fs::read_to_string(root.join(&m.file)) {
            Ok(text) => {
                let n = text.matches(m.find.as_str()).count();
                if n != 1 {
                    report.error(
                        Rule::Proof,
                        Some(m.file.clone()),
                        format!("mutation `{}`: `find` occurs {n} times in {} (must be exactly once)", m.id, m.file),
                    );
                }
            }
            Err(e) => report.error(Rule::Proof, Some(m.file.clone()), format!("mutation `{}`: cannot read {}: {e}", m.id, m.file)),
        }
    }
    report.note(format!("R52.2: {} proof mutations registered in {MUTATIONS}", mutations.len()));
    mutations
}

/// The verdict of one mutant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Verus rejected the mutant with the expected diagnostic.
    Killed { first_error: String },
    /// Verus accepted the mutant: the specification is vacuous for it.
    Survived { verified: u64 },
    /// Verus failed, but not where the register says (a compile error, or
    /// another specification): the mutation needs revising.
    Unexpected { first_error: String, missing: String },
}

/// Classifies one cargo-verus output (or, for `prover = "creusot"`, one
/// `cargo creusot` output: proved when it succeeds and reports `Proved (`)
/// against the mutation's expectations.
pub fn classify(m: &Mutation, exit_ok: bool, text: &str) -> Verdict {
    let v = classify_text(m, exit_ok, text);
    // A kill is the prover refusing the mutant (audit of 2026-12-03). A run
    // that fails before a proof is attempted (the replacement text does not
    // parse or compile, the build stops elsewhere) refutes nothing, and for
    // the mutants whose expected text is only their own file's name it used
    // to count as a kill.
    if let Verdict::Killed { first_error } = &v {
        if let Some(lacking) = not_a_refutation(m, text) {
            return Verdict::Unexpected { first_error: first_error.clone(), missing: lacking.to_string() };
        }
    }
    v
}

/// Why a failed run is not the prover's refusal of the mutant, if it is
/// not: what its output lacks. Per prover, the mark of a refusal:
/// - Verus: a `verification results::` line with at least one error;
/// - the App_Prover: `proof failed`;
/// - Kani: a failed check or a failed harness;
/// - Lean: an error at a place in a `.lean` file that is not a parser's.
///
/// A mutant declared `kill = "compile"` is refused by the compiler: its
/// mark is a compiler error with a code.
pub fn not_a_refutation(m: &Mutation, text: &str) -> Option<&'static str> {
    let coded = text.lines().any(|l| l.starts_with("error[E"));
    match m.prover.as_str() {
        "kani" => (!text.contains("VERIFICATION:- FAILED") && !text.contains("Status: FAILURE")).then_some("a failed check (the run failed before Kani judged a harness)"),
        "creusot" => (!text.contains("proof failed")).then_some("`proof failed` (the run failed before a proof was attempted)"),
        "lean" => {
            let located = |l: &str| l.strip_prefix("error: ").and_then(|r| r.split_once(".lean:")).is_some();
            let parser = text.lines().any(|l| located(l) && (l.contains("unexpected token") || l.contains(": expected ")));
            if parser {
                Some("an elaboration error (the mutant does not parse)")
            } else if !text.lines().any(located) {
                Some("an error at a place in a `.lean` file (the build failed elsewhere)")
            } else {
                None
            }
        }
        _ if m.by_compiler => (!coded).then_some("a compiler error with a code (`kill = \"compile\"`)"),
        _ => {
            let errors: u64 = crate::proofs::parse_verus_result_lines(text).iter().map(|&(_, e)| e).sum();
            (errors == 0).then_some("a verification error (the run failed before Verus refuted anything; a mutant the compiler is meant to refuse declares `kill = \"compile\"`)")
        }
    }
}

fn classify_text(m: &Mutation, exit_ok: bool, text: &str) -> Verdict {
    if m.prover == "kani" {
        // The job's own judgement of a Kani run (R45.5): a mutant survives
        // when every harness run is verified with no failed check.
        let v = crate::proofs::kani_verdict(exit_ok, text);
        if v.ok {
            return Verdict::Survived { verified: v.successes as u64 };
        }
        let first_error = text
            .lines()
            .find(|l| l.contains("Status: FAILURE") || l.contains("VERIFICATION:- FAILED") || l.starts_with("error"))
            .unwrap_or("(no failure line)")
            .trim()
            .to_string();
        return match m.expect.iter().find(|e| !text.contains(e.as_str())) {
            None => Verdict::Killed { first_error },
            Some(missing) => Verdict::Unexpected { first_error, missing: missing.clone() },
        };
    }
    if m.prover == "lean" {
        // `lake build` succeeds only when every file elaborates; a `sorry`
        // is a warning, so it counts as a survivor only if the build passes.
        if exit_ok {
            return Verdict::Survived { verified: 0 };
        }
        let first_error = text.lines().find(|l| l.starts_with("error")).unwrap_or("(no error line)").to_string();
        return match m.expect.iter().find(|e| !text.contains(e.as_str())) {
            None => Verdict::Killed { first_error },
            Some(missing) => Verdict::Unexpected { first_error, missing: missing.clone() },
        };
    }
    if m.prover == "creusot" {
        if exit_ok && text.contains("Proved (") {
            return Verdict::Survived { verified: 0 };
        }
        let first_error = text
            .lines()
            .find(|l| l.contains("proof failed") || l.starts_with("Error") || l.starts_with("error"))
            .unwrap_or("(no error line)")
            .to_string();
        return match m.expect.iter().find(|e| !text.contains(e.as_str())) {
            None => Verdict::Killed { first_error },
            Some(missing) => Verdict::Unexpected { first_error, missing: missing.clone() },
        };
    }
    let lines = crate::proofs::parse_verus_result_lines(text);
    let errors: u64 = lines.iter().map(|&(_, e)| e).sum();
    let verified: u64 = lines.iter().map(|&(v, _)| v).sum();
    let first_error = text
        .lines()
        .find(|l| l.starts_with("error"))
        .unwrap_or("(no error line)")
        .to_string();
    if exit_ok && errors == 0 {
        return Verdict::Survived { verified };
    }
    match m.expect.iter().find(|e| !text.contains(e.as_str())) {
        None => Verdict::Killed { first_error },
        Some(missing) => Verdict::Unexpected { first_error, missing: missing.clone() },
    }
}

/// The Lean project of the Aeneas translations and their proofs.
const LEAN_DIR: &str = "proofs/aeneas/lean/";

/// `lake`, from the PATH or from elan's directory.
fn lake() -> Option<String> {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_default();
    ["lake".to_string(), home.join(".elan").join("bin").join("lake").to_string_lossy().into_owned()]
        .into_iter()
        .find(|c| Cmd::new(c).arg("--version").output(None).map(|o| o.status.success()).unwrap_or(false))
}

/// A copy of the Lean project for the `lean` mutants, at `work/lean`: the
/// sources, the main project's build output (so that only the mutated file
/// and what imports it are checked again), a link to its fetched packages,
/// and the path of the Aeneas library made absolute (the project names it
/// relative to its own place in the tree).
fn prepare_lean(root: &Path, work: &Path) -> Result<std::path::PathBuf, String> {
    let src = root.join(LEAN_DIR);
    let dest = work.join("lean");
    if dest.exists() {
        std::fs::remove_dir_all(&dest).map_err(|e| format!("cannot remove {}: {e}", dest.display()))?;
    }
    copy_tree(&src, &dest)?;
    let lake_src = src.join(".lake");
    if !lake_src.join("packages").is_dir() || !lake_src.join("build").is_dir() {
        return Err(format!("{LEAN_DIR}.lake is not built: run `lake build` there first"));
    }
    std::fs::create_dir_all(dest.join(".lake")).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    std::os::unix::fs::symlink(lake_src.join("packages"), dest.join(".lake").join("packages")).map_err(|e| format!("cannot link the Lean packages: {e}"))?;
    #[cfg(not(unix))]
    return Err("the lean mutants need a Unix host".to_string());
    copy_tree(&lake_src.join("build"), &dest.join(".lake").join("build"))?;
    let aeneas = src.join("../../../../aeneas/backends/lean");
    let aeneas = aeneas.canonicalize().map_err(|e| format!("the Aeneas Lean library is not at {}: {e}", aeneas.display()))?;
    for name in ["lakefile.lean", "lake-manifest.json"] {
        let path = dest.join(name);
        let text = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        std::fs::write(&path, text.replace("../../../../aeneas/backends/lean", &aeneas.to_string_lossy())).map_err(|e| e.to_string())?;
    }
    Ok(dest)
}

/// Applies the mutations one at a time to a copy of the tree and runs Verus
/// on each. Returns whether every mutant was killed as expected.
pub fn run(root: &Path, only: Option<&str>, report: &mut Report) -> bool {
    let mutations = check(root, report);
    if report.diagnostics.iter().any(|d| d.rule == Rule::Proof) {
        return false;
    }
    let verus = match Verus::locate() {
        Ok(v) => v,
        Err(e) => {
            report.error(Rule::Proof, None, e);
            return false;
        }
    };
    let selected: Vec<&Mutation> = mutations.iter().filter(|m| only.is_none_or(|o| o == m.id)).collect();
    if selected.is_empty() {
        report.error(Rule::Proof, None, format!("no mutation named `{}`", only.unwrap_or("")));
        return false;
    }
    let work = root.join("target").join("xtask-mutations");
    let tree = work.join("tree");
    let target_dir = work.join("verus");
    if tree.exists() {
        if let Err(e) = std::fs::remove_dir_all(&tree) {
            report.error(Rule::Proof, None, format!("cannot remove {}: {e}", tree.display()));
            return false;
        }
    }
    if let Err(e) = copy_tree(root, &tree) {
        report.error(Rule::Proof, None, e);
        return false;
    }
    let _ = std::fs::create_dir_all(&work);
    let mut all_ok = true;
    let mut lean_tree: Option<std::path::PathBuf> = None;
    for m in selected {
        let original = root.join(&m.file);
        if m.prover == "lean" && lean_tree.is_none() {
            match prepare_lean(root, &work) {
                Ok(d) => lean_tree = Some(d),
                Err(e) => {
                    report.error(Rule::Proof, None, e);
                    return false;
                }
            }
        }
        let mutated = match (&lean_tree, m.prover.as_str()) {
            (Some(d), "lean") => d.join(m.file.trim_start_matches(LEAN_DIR)),
            _ => tree.join(&m.file),
        };
        let text = match std::fs::read_to_string(&original) {
            Ok(t) => t,
            Err(e) => {
                report.error(Rule::Proof, Some(m.file.clone()), format!("cannot read: {e}"));
                all_ok = false;
                continue;
            }
        };
        let mutant = text.replacen(m.find.as_str(), m.replace.as_str(), 1);
        if let Err(e) = std::fs::write(&mutated, &mutant) {
            report.error(Rule::Proof, Some(m.file.clone()), format!("cannot write the mutant: {e}"));
            all_ok = false;
            continue;
        }
        let cmd = if m.prover == "lean" {
            let Some(lake) = lake() else {
                report.error(Rule::Proof, None, "lake (Lean) is not installed: the lean mutants cannot be judged".to_string());
                return false;
            };
            Cmd::new(lake).arg("build").cwd(lean_tree.as_ref().expect("prepared above"))
        } else if m.prover == "kani" {
            // The Kani_Harnesses of the package on the mutated tree, under
            // the job's flags; one harness when the mutation names it.
            let mut cmd = Cmd::new("cargo").args(["kani", "-p", &m.package, "--target-dir"]).arg(work.join("kani"));
            if let Some(h) = &m.harness {
                cmd = cmd.args(["--harness", h]);
            }
            for flag in crate::proofs::kani_extra_checks(&m.package) {
                cmd = cmd.arg(flag);
            }
            cmd.cwd(&tree)
        } else if m.prover == "creusot" {
            // The App_Prover over the copied proof workspace: a fresh session
            // (the copy carries the main tree's `verif` and `.why3find`), the
            // member built from the mutated tree's crates.
            let proofs = tree.join("proofs").join("creusot");
            let _ = std::process::Command::new("pkill").args(["-f", "why3find"]).status();
            crate::verify::creusot_session_clear(&proofs);
            Cmd::cargo().args(["creusot", "-p", &m.package, "--", "--offline"]).cwd(&proofs)
        } else {
            Cmd::new(verus.cargo_verus())
                .args(["verus", "verify", "-p", &m.package, "--target-dir"])
                .arg(&target_dir)
                .cwd(&tree)
        };
        println!("   mutation `{}` ({}): $ {}", m.id, m.kills, cmd.display());
        let verdict = match cmd.output(None) {
            Ok(out) => {
                let text = format!("{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
                let _ = std::fs::write(work.join(format!("{}.log", m.id)), &text);
                classify(m, out.status.success(), &text)
            }
            Err(e) => {
                report.error(Rule::Proof, None, format!("cannot run the prover: {e}"));
                all_ok = false;
                let _ = std::fs::write(&mutated, &text);
                continue;
            }
        };
        // Restore the file so that the next mutation starts from the original.
        let _ = std::fs::write(&mutated, &text);
        match verdict {
            Verdict::Killed { first_error } => {
                report.note(format!("mutation `{}` killed by {}: {first_error}", m.id, m.kills));
            }
            Verdict::Survived { verified } => {
                all_ok = false;
                report.error(
                    Rule::Proof,
                    Some(m.file.clone()),
                    if m.prover == "kani" {
                        format!("mutation `{}` survived: Kani verified {verified} harness(es) with no failed check, so {} does not exclude it (R52.2 vacuity)", m.id, m.kills)
                    } else if m.prover == "lean" {
                        format!("mutation `{}` survived: the Lean project builds with it, so {} does not exclude it (R52.2 vacuity)", m.id, m.kills)
                    } else if m.prover == "creusot" {
                        format!("mutation `{}` survived: the App_Prover proved the member, so {} does not exclude it (R52.2 vacuity)", m.id, m.kills)
                    } else {
                        format!(
                            "mutation `{}` survived: Verus verified {verified} items with 0 errors, so {} does not exclude it (R52.2 vacuity)",
                            m.id, m.kills
                        )
                    },
                );
            }
            Verdict::Unexpected { first_error, missing } => {
                all_ok = false;
                report.error(
                    Rule::Proof,
                    Some(m.file.clone()),
                    format!(
                        "mutation `{}` failed the prover, but the output lacks `{missing}` (first error: {first_error}); revise the mutation or its `expect` (see target/xtask-mutations/{}.log)",
                        m.id, m.id
                    ),
                );
            }
        }
    }
    all_ok
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mutation(expect: &[&str]) -> Mutation {
        Mutation {
            id: "m".into(),
            kills: "k".into(),
            file: "f".into(),
            find: "a".into(),
            replace: "b".into(),
            expect: expect.iter().map(|s| s.to_string()).collect(),
            package: "rsk-kernel".into(),
            prover: "verus".into(),
            harness: None,
            by_compiler: false,
        }
    }

    /// R52.2: an App_Prover mutant is killed by a failed proof with the expected text and survives a proved member.
    /// R52.2: a Kani mutant survives only when every harness run is
    /// verified; a failed check kills it when the output names what the
    /// register expects, and is reported when it does not.
    #[test]
    fn r52_2_a_kani_mutant_is_judged_by_the_harness_verdict() {
        let m = Mutation { prover: "kani".into(), harness: Some("h".into()), ..mutation(&["VERIFICATION:- FAILED", "write_u8"]) };
        let pass = "Checking harness h...\nVERIFICATION:- SUCCESSFUL\nComplete - 1 successfully verified harnesses, 0 failures, 1 total.";
        assert_eq!(classify(&m, true, pass), Verdict::Survived { verified: 1 });
        let fail = "Check 3: write_u8.assertion.1\n\t - Status: FAILURE\nVERIFICATION:- FAILED";
        assert!(matches!(classify(&m, false, fail), Verdict::Killed { .. }));
        let other = "Check 3: other.assertion.1\n\t - Status: FAILURE\nVERIFICATION:- FAILED";
        assert!(matches!(classify(&m, false, other), Verdict::Unexpected { .. }));
        // A run that verified nothing (a build error) is not a survivor.
        assert!(!matches!(classify(&Mutation { expect: vec![], ..m.clone() }, false, "error: could not compile"), Verdict::Survived { .. }));
    }

    #[test]
    fn an_app_prover_mutant_is_judged_by_the_proof_verdict() {
        let m = Mutation { prover: "creusot".into(), ..mutation(&["proof failed", "vc_send_"]) };
        assert_eq!(classify(&m, true, "Proved (48 files) ✔\n"), Verdict::Survived { verified: 0 });
        assert!(matches!(classify(&m, false, "File x: proof failed\nGoal Coma.vc_send_req: ✘ (16/17)\nError: 1 unproved files\n"), Verdict::Killed { .. }));
        assert!(matches!(classify(&m, false, "error: expected `{`\n"), Verdict::Unexpected { .. }));
    }

    /// R52.2: a mutant that Verus accepts is a surviving mutant (a vacuity finding against the specification).
    #[test]
    fn a_passing_run_is_a_surviving_mutant() {
        let text = "verification results:: 10 verified, 0 errors\n";
        assert_eq!(classify(&mutation(&["x"]), true, text), Verdict::Survived { verified: 10 });
    }

    /// R52.2: a mutant that Verus rejects with the expected diagnostic text is killed.
    #[test]
    fn a_failing_run_with_the_expected_text_kills_the_mutant() {
        let text = "error: postcondition not satisfied\n  --> a.rs:1:1\nensures basepri_for\nverification results:: 9 verified, 1 errors\n";
        assert!(matches!(classify(&mutation(&["basepri_for", "a.rs"]), false, text), Verdict::Killed { .. }));
    }

    /// R52.2: a mutant that Verus rejects for another reason than the expected one is reported as unexpected, not as killed.
    #[test]
    fn a_failing_run_without_the_expected_text_is_unexpected() {
        let text = "error: expected `{`\nverification results:: 0 verified, 0 errors\n";
        assert_eq!(
            classify(&mutation(&["basepri_for"]), false, text),
            Verdict::Unexpected { first_error: "error: expected `{`".into(), missing: "basepri_for".into() }
        );
    }

    /// R52.2 (audit of 2026-12-03): a run that fails before the prover
    /// judged the mutant is not a kill, even when the output has every
    /// expected text (here the mutated file's own name).
    #[test]
    fn a_run_that_fails_before_any_proof_is_not_a_kill() {
        // Verus: a compile error names the file; no verification error.
        let compile = "error[E0425]: cannot find value `x` in this scope\n  --> crates/rsk-logic/src/hw_model.rs:10:5\nerror: could not compile `rsk-logic`\n";
        let m = mutation(&["hw_model.rs"]);
        assert!(matches!(classify(&m, false, compile), Verdict::Unexpected { .. }));
        let refuted = "error: postcondition not satisfied\n  --> crates/rsk-logic/src/hw_model.rs:10:5\nverification results:: 9 verified, 1 errors\n";
        assert!(matches!(classify(&m, false, refuted), Verdict::Killed { .. }));
        // A mutant the compiler is meant to refuse says so, and then needs the compiler's error.
        let by = Mutation { by_compiler: true, ..m.clone() };
        assert!(matches!(classify(&by, false, compile), Verdict::Killed { .. }));
        assert!(matches!(classify(&by, false, "error: could not compile `rsk-logic`\nhw_model.rs\n"), Verdict::Unexpected { .. }));
        // Lean: a parser's error in the mutated file is not a kill; a failed proof there is.
        let l = Mutation { prover: "lean".into(), ..mutation(&["Sched/Hold.lean"]) };
        assert!(matches!(classify(&l, false, "error: Sched/Hold.lean:10:4: unexpected token ')'; expected term\nerror: build failed\n"), Verdict::Unexpected { .. }));
        assert!(matches!(classify(&l, false, "error: Sched/Hold.lean:10:4: unsolved goals\nerror: build failed\n"), Verdict::Killed { .. }));
        assert!(matches!(classify(&l, false, "error: no such file Sched/Hold.lean\nerror: build failed\n"), Verdict::Unexpected { .. }));
        // The App_Prover and Kani: a build error is not a kill.
        let c = Mutation { prover: "creusot".into(), ..mutation(&["lib.rs"]) };
        assert!(matches!(classify(&c, false, "error[E0308]: mismatched types\n --> src/lib.rs:3:1\n"), Verdict::Unexpected { .. }));
        let k = Mutation { prover: "kani".into(), ..mutation(&["lib.rs"]) };
        assert!(matches!(classify(&k, false, "error[E0308]: mismatched types\n --> src/lib.rs:3:1\n"), Verdict::Unexpected { .. }));
    }

    /// R52.2: every mutation of `docs/proof_mutations.toml` applies to the current sources (its `find` occurs exactly once in an existing file).
    #[test]
    fn the_register_applies_to_the_current_sources() {
        let root = crate::repository_root();
        let mut report = Report::default();
        let mutations = check(&root, &mut report);
        assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);
        assert!(mutations.len() >= 7);
    }
}
