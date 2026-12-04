//! Labeling preservation on both Verus_Drivers (task 22.8, Requirements
//! 5.5 and 7.6).
//!
//! On the fixture crate `tests/fixtures/labeling` (see its README), each
//! driver runs Verus through `VerusDriver::run`, as the CLI will, and for
//! every Proof_Obligation the test opens the query through `QueryAccess` and
//! the real Z3 through `Z3Provider`, as the analyzer will:
//! - the Initial_Check is unsat (no Instrumentation_Divergence);
//! - every Label of its Unsat_Core is one of the query's Labels and maps to
//!   a Source_Element of the run's SourceModel;
//! - the query's Labels are those of its HypothesisMap, which is well formed.
//!
//! One test per driver and construct of the fixture, so a construct a driver
//! fails on shows by name, and one test that both drivers enumerate the same
//! Proof_Obligations.
//!
//! Gating follows the other driver tests, not the plan's
//! `VERUS_COV_INTEGRATION=1` (that gate is for the CLI harness of task 25,
//! which builds the binary): the primary driver's tests run when
//! `VERUS_COV_PATCHED_VERUS` names the patched Verus, the fallback's when
//! `VERUS` names the pinned Verus, and both need `VERUS_Z3_PATH` (or a `z3`
//! beside Verus). `.tools/env.sh` sets all three. Otherwise each test prints
//! why it skipped and passes.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use verus_cov_core::driver_api::{DriverConfig, VerifiedRun, VerusDriver, VerusResult};
use verus_cov_core::solver_api::{LabelSet, QueryRef, SolverProvider};
use verus_cov_model::check::CheckResult;
use verus_cov_model::defaults::initial_check_limit;
use verus_cov_solver::z3_session::Z3Provider;
use verus_cov_verus::fallback::FallbackDriver;
use verus_cov_verus::preflight::ToolEnv;
use verus_cov_verus::primary::PrimaryDriver;
use verus_cov_verus::source_model::ExtractConfig;

/// The fixture's root file.
fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/labeling/src/lib.rs")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Driver {
    Primary,
    Fallback,
}

impl Driver {
    fn name(self) -> &'static str {
        match self {
            Driver::Primary => "primary",
            Driver::Fallback => "fallback",
        }
    }

    /// The Verus executable and the Z3 to give it, or why the test skips.
    fn tools(self) -> Result<(PathBuf, PathBuf), String> {
        let var = match self {
            Driver::Primary => "VERUS_COV_PATCHED_VERUS",
            Driver::Fallback => "VERUS",
        };
        let verus = std::env::var_os(var)
            .map(PathBuf::from)
            .ok_or_else(|| format!("{var} is not set (source .tools/env.sh)"))?;
        if !verus.is_file() {
            return Err(format!("{var}: {} does not exist", verus.display()));
        }
        let z3 = std::env::var_os("VERUS_Z3_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|| verus.with_file_name("z3"));
        if !z3.is_file() {
            return Err(format!("no Z3 at {}", z3.display()));
        }
        Ok((verus, z3))
    }
}

/// What the test records of one Proof_Obligation.
#[derive(Debug)]
struct Obligation {
    id: String,
    /// The owning function's identifier, when the driver resolved it.
    owner: Option<String>,
    labels: usize,
    core_labels: usize,
    unattributed: usize,
    /// Every way this obligation broke labeling preservation.
    failures: Vec<String>,
}

#[derive(Debug)]
struct Outcome {
    obligations: Vec<Obligation>,
    /// Failures of the run as a whole.
    failures: Vec<String>,
}

/// Runs `driver` on a copy of the fixture and checks every obligation once;
/// the per-construct tests share the result.
fn outcome(driver: Driver) -> Result<&'static Outcome, String> {
    static PRIMARY: OnceLock<Result<Outcome, String>> = OnceLock::new();
    static FALLBACK: OnceLock<Result<Outcome, String>> = OnceLock::new();
    let cell = match driver {
        Driver::Primary => &PRIMARY,
        Driver::Fallback => &FALLBACK,
    };
    cell.get_or_init(|| {
        let (verus, z3) = driver.tools()?;
        Ok(check(driver, &verus, &z3))
    })
    .as_ref()
    .map_err(Clone::clone)
}

fn run(driver: Driver, verus: &Path, z3: &Path) -> VerusResult {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("labeling-{}", driver.name()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let root = dir.join("lib.rs");
    std::fs::copy(fixture(), &root).unwrap();
    let args: Vec<OsString> = vec![root.clone().into(), "--crate-type=lib".into()];
    let cfg = DriverConfig {
        z3_path: z3.to_owned(),
    };
    match driver {
        Driver::Primary => PrimaryDriver {
            verus: verus.to_owned(),
            extract: ExtractConfig::new(&root),
        }
        .run(&args, &cfg),
        Driver::Fallback => FallbackDriver::new(verus, ToolEnv::from_process()).run(&args, &cfg),
    }
}

fn check(driver: Driver, verus: &Path, z3: &Path) -> Outcome {
    let run = match run(driver, verus, z3) {
        VerusResult::Verified(v) => v,
        other => {
            return Outcome {
                obligations: Vec::new(),
                failures: vec![format!("expected Verified, got {other:?}")],
            };
        }
    };
    let mut failures = Vec::new();
    if run.obligations.is_empty() {
        failures.push("no obligations".to_owned());
    }
    let obligations = run
        .obligations
        .iter()
        .map(|o| check_obligation(&run, o, z3))
        .collect();
    Outcome {
        obligations,
        failures,
    }
}

fn check_obligation(
    run: &VerifiedRun,
    o: &verus_cov_core::driver_api::RawObligation,
    z3: &Path,
) -> Obligation {
    let access = &*run.query_access;
    let mut r = Obligation {
        id: o.id.as_str().to_owned(),
        owner: o.owning_function.as_ref().map(|f| f.as_str().to_owned()),
        labels: 0,
        core_labels: 0,
        unattributed: 0,
        failures: Vec::new(),
    };
    let map = match access.hypotheses(&o.id) {
        Ok(m) => m,
        Err(e) => {
            r.failures.push(format!("hypotheses: {e}"));
            return r;
        }
    };
    if !map.is_well_formed() {
        r.failures.push("HypothesisMap not well formed".to_owned());
    }
    r.labels = map.labels.len();
    r.unattributed = map.unattributed_hypotheses;
    for e in map.labels.keys() {
        if run.source_model.element(e).is_none() {
            r.failures
                .push(format!("labeled {} is not in the SourceModel", e.as_str()));
        }
    }
    match access.query(QueryRef::Obligation(&o.id)) {
        Ok(q) => {
            let want: LabelSet = map.labels.values().cloned().collect();
            if q.labels != want {
                r.failures
                    .push("the query's Labels are not its HypothesisMap's".to_owned());
            }
        }
        Err(e) => r.failures.push(format!("query: {e}")),
    }
    let mut provider = Z3Provider::new(z3, access);
    let mut session = match provider.open(QueryRef::Obligation(&o.id)) {
        Ok(s) => s,
        Err(e) => {
            r.failures.push(format!("open: {e}"));
            return r;
        }
    };
    let out = session.initial_check(initial_check_limit(o.normal_rlimit), 0);
    if out.result != CheckResult::Unsat {
        r.failures.push(format!(
            "Instrumentation_Divergence: Initial_Check {:?}",
            out.result
        ));
    }
    let core = out.core.unwrap_or_default();
    r.core_labels = core.len();
    for l in &core {
        match map.element_of(l) {
            None => r
                .failures
                .push(format!("core Label {} is not the query's", l.as_str())),
            Some(e) if run.source_model.element(e).is_none() => r.failures.push(format!(
                "core Label {} names {}, not in the SourceModel",
                l.as_str(),
                e.as_str()
            )),
            Some(_) => {}
        }
    }
    r
}

/// One construct of the fixture: the functions whose obligations it puts
/// in the run, by the last segment of the function's path, and those of them
/// whose assert-by Verus spins off into a query of its own (a second query
/// of the function, occurrence 1 of its obligation identifiers).
struct Construct {
    name: &'static str,
    functions: &'static [&'static str],
    spun_off: &'static [&'static str],
}

const CONSTRUCTS: [Construct; 8] = [
    Construct {
        name: "requires_ensures",
        functions: &["add_small"],
        spun_off: &[],
    },
    // The loop, and the macro_rules invocation after it.
    Construct {
        name: "loop",
        functions: &["count_up"],
        spun_off: &[],
    },
    // The nonlinear assert-by is spun off.
    Construct {
        name: "assert_and_assert_by",
        functions: &["uses_lemma"],
        spun_off: &["uses_lemma"],
    },
    Construct {
        name: "lemma_with_ensures",
        functions: &["lemma_sq_nonneg", "uses_lemma"],
        spun_off: &["lemma_sq_nonneg"],
    },
    // `sq` has no obligation of its own; its uses are `uses_lemma`'s.
    Construct {
        name: "spec_function",
        functions: &["uses_lemma"],
        spun_off: &[],
    },
    Construct {
        name: "bit_vector",
        functions: &["low_bits"],
        spun_off: &["low_bits"],
    },
    Construct {
        name: "trait_impl",
        functions: &["halve", "use_halver"],
        spun_off: &[],
    },
    // The closure's obligations are the enclosing function's.
    Construct {
        name: "closure",
        functions: &["apply_closure"],
        spun_off: &[],
    },
];

/// The last path segment of the function an obligation belongs to: its
/// owner's, else the function path its identifier starts with.
fn function_name(o: &Obligation) -> String {
    let path = o
        .owner
        .clone()
        .unwrap_or_else(|| o.id.split('/').next().unwrap_or_default().to_owned());
    path.rsplit("::").next().unwrap_or_default().to_owned()
}

/// Checks the obligations of one construct's functions.
fn check_construct(driver: Driver, construct: &str) {
    let o = match outcome(driver) {
        Ok(o) => o,
        Err(why) => return eprintln!("skipped: {why}"),
    };
    assert!(o.failures.is_empty(), "{}: {:?}", driver.name(), o.failures);
    let c = CONSTRUCTS.iter().find(|c| c.name == construct).unwrap();
    for f in c.functions {
        let mine: Vec<&Obligation> = o
            .obligations
            .iter()
            .filter(|x| function_name(x) == *f)
            .collect();
        assert!(
            !mine.is_empty(),
            "{} {construct}: no obligation of `{f}`",
            driver.name()
        );
        if c.spun_off.contains(f) {
            assert!(
                mine.iter().any(|x| x.id.split('/').nth(2) == Some("1")),
                "{} {construct}: the spun-off query of `{f}` gave no obligation",
                driver.name()
            );
        }
        for x in mine {
            assert!(
                x.failures.is_empty(),
                "{} {construct} {}: {:?}",
                driver.name(),
                x.id,
                x.failures
            );
        }
    }
}

/// Checks every obligation and prints the counts.
fn check_whole_crate(driver: Driver) {
    let o = match outcome(driver) {
        Ok(o) => o,
        Err(why) => return eprintln!("skipped: {why}"),
    };
    assert!(o.failures.is_empty(), "{}: {:?}", driver.name(), o.failures);
    let mut per_function: BTreeMap<String, (usize, usize, usize, usize)> = BTreeMap::new();
    for x in &o.obligations {
        let e = per_function.entry(function_name(x)).or_default();
        e.0 += 1;
        e.1 += x.labels;
        e.2 += x.core_labels;
        e.3 += x.unattributed;
    }
    eprintln!(
        "{}: {} obligations, {} core Labels, {} Unattributed_Hypotheses",
        driver.name(),
        o.obligations.len(),
        o.obligations.iter().map(|x| x.core_labels).sum::<usize>(),
        o.obligations.iter().map(|x| x.unattributed).sum::<usize>()
    );
    for (f, (n, l, c, u)) in &per_function {
        eprintln!("  {f}: {n} obligations, {l} Labels, {c} core Labels, {u} unattributed");
    }
    let failed: Vec<(&str, &Vec<String>)> = o
        .obligations
        .iter()
        .filter(|x| !x.failures.is_empty())
        .map(|x| (x.id.as_str(), &x.failures))
        .collect();
    assert!(failed.is_empty(), "{}: {failed:#?}", driver.name());
}

macro_rules! construct_tests {
    ($($(#[$attr:meta])* $test:ident: $driver:expr, $construct:literal;)*) => {
        $(
            #[test]
            $(#[$attr])*
            fn $test() {
                check_construct($driver, $construct);
            }
        )*
    };
}

construct_tests! {
    primary_requires_ensures: Driver::Primary, "requires_ensures";
    primary_loop: Driver::Primary, "loop";
    primary_assert_and_assert_by: Driver::Primary, "assert_and_assert_by";
    primary_lemma_with_ensures: Driver::Primary, "lemma_with_ensures";
    primary_spec_function: Driver::Primary, "spec_function";
    primary_bit_vector: Driver::Primary, "bit_vector";
    primary_trait_impl: Driver::Primary, "trait_impl";
    primary_closure: Driver::Primary, "closure";
    fallback_requires_ensures: Driver::Fallback, "requires_ensures";
    fallback_loop: Driver::Fallback, "loop";
    fallback_assert_and_assert_by: Driver::Fallback, "assert_and_assert_by";
    fallback_lemma_with_ensures: Driver::Fallback, "lemma_with_ensures";
    fallback_spec_function: Driver::Fallback, "spec_function";
    fallback_bit_vector: Driver::Fallback, "bit_vector";
    fallback_trait_impl: Driver::Fallback, "trait_impl";
    fallback_closure: Driver::Fallback, "closure";
}

#[test]
fn primary_whole_crate() {
    check_whole_crate(Driver::Primary);
}

#[test]
fn fallback_whole_crate() {
    check_whole_crate(Driver::Fallback);
}

fn obligation_ids() -> Option<(BTreeSet<String>, BTreeSet<String>)> {
    let ids =
        |o: &Outcome| -> BTreeSet<String> { o.obligations.iter().map(|x| x.id.clone()).collect() };
    match (outcome(Driver::Primary), outcome(Driver::Fallback)) {
        (Ok(p), Ok(f)) => Some((ids(p), ids(f))),
        (Err(why), _) | (_, Err(why)) => {
            eprintln!("skipped: {why}");
            None
        }
    }
}

/// Both drivers find the same obligations, the spun-off bit-vector query's
/// included: the release Verus writes that query at the top level of its own
/// log file, with no `(push)` and `(pop)`.
#[test]
fn both_drivers_enumerate_the_same_obligations() {
    let Some((primary, fallback)) = obligation_ids() else {
        return;
    };
    assert_eq!(primary, fallback);
}
