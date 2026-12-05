//! The primary Verus_Driver on the real patched Verus (task 22.6).
//!
//! Runs only when `VERUS_COV_PATCHED_VERUS` names the patched Verus that
//! `crates/verus-cov-verus/primary-patch/build.sh` installs (`.tools/env.sh`
//! sets it) and a Z3 is found (`VERUS_Z3_PATH`, else the `z3` beside the
//! patched Verus); otherwise each test prints why it skipped and passes.
//!
//! On the Spike 4 crate (`tests/data/obligations/lib.rs`) and the Spike 1
//! crate (`tests/data/primary/labeling.rs`) it checks that:
//! - every Proof_Obligation of task 22.5's enumeration has a labeled query
//!   and a well-formed attribution;
//! - every Label maps to a Source_Element of task 22.4's SourceModel;
//! - every obligation's Initial_Check on real Z3 is unsat, with a core of
//!   its Labels (no Instrumentation_Divergence, Requirements 5.5, 7.6);
//! - each function's Precondition_Check query is accepted by Z3;
//! - on the Spike 4 crate, the obligations are those task 22.5 enumerates
//!   from the release Verus's SMT log of the same crate.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use verus_cov_core::driver_api::{DriverConfig, VerifiedRun, VerusDriver, VerusResult};
use verus_cov_core::labeler::label_for;
use verus_cov_core::solver_api::{QueryError, QueryRef, SolverProvider};
use verus_cov_model::check::CheckResult;
use verus_cov_model::defaults::initial_check_limit;
use verus_cov_model::sidecar::VirElement;
use verus_cov_model::source::SourceModel;
use verus_cov_solver::z3_session::Z3Provider;
use verus_cov_verus::obligations::{enumerate, smt_log};
use verus_cov_verus::primary::{
    PrimaryDriver, PrimaryQueries, read_sidecar, run_patched, sidecar_dir,
};
use verus_cov_verus::runner::CaptureDir;
use verus_cov_verus::source_model::{ExtractConfig, FsReader};

fn data(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(rel)
}

/// The patched Verus and the Z3 to give it, or why the test skips.
fn tools() -> Result<(PathBuf, PathBuf), String> {
    let verus = std::env::var_os("VERUS_COV_PATCHED_VERUS")
        .map(PathBuf::from)
        .ok_or("VERUS_COV_PATCHED_VERUS is not set (source .tools/env.sh after build.sh)")?;
    if !verus.is_file() {
        return Err(format!("{} does not exist", verus.display()));
    }
    let z3 = std::env::var_os("VERUS_Z3_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| verus.with_file_name("z3"));
    if !z3.is_file() {
        return Err(format!("no Z3 at {}", z3.display()));
    }
    Ok((verus, z3))
}

fn run(verus: &Path, z3: &Path, crate_root: &Path) -> VerifiedRun {
    let driver = PrimaryDriver {
        verus: verus.to_owned(),
        extract: ExtractConfig::new(crate_root),
    };
    let args: Vec<OsString> = vec![crate_root.into(), "--crate-type=lib".into()];
    match driver.run(
        &args,
        &DriverConfig {
            z3_path: z3.to_owned(),
        },
    ) {
        VerusResult::Verified(v) => v,
        other => panic!("{}: expected Verified, got {other:?}", crate_root.display()),
    }
}

/// The checks every crate gets; returns the obligation identifiers.
fn check_run(run: &VerifiedRun, z3: &Path, name: &str) -> BTreeSet<String> {
    assert!(!run.obligations.is_empty(), "{name}: no obligations");
    let access = &*run.query_access;
    let mut provider = Z3Provider::new(z3, access);
    let mut labeled_elements = BTreeSet::new();
    for ob in &run.obligations {
        let id = ob.id.as_str();
        // A labeled query and a well-formed attribution.
        let map = access
            .hypotheses(&ob.id)
            .unwrap_or_else(|e| panic!("{name} {id}: {e}"));
        assert!(map.is_well_formed(), "{name} {id}");
        let q = access
            .query(QueryRef::Obligation(&ob.id))
            .unwrap_or_else(|e| panic!("{name} {id}: {e}"));
        let want: BTreeSet<_> = map.labels.values().cloned().collect();
        assert_eq!(q.labels, want, "{name} {id}: script Labels");
        assert!(
            !q.script.contains("cov%v"),
            "{name} {id}: a patch Label left"
        );
        // Labels name SourceModel elements.
        for (e, l) in &map.labels {
            assert!(
                run.source_model.element(e).is_some(),
                "{name} {id}: Label {} of an element not in the SourceModel",
                l.as_str()
            );
            assert_eq!(l, &label_for(e));
            labeled_elements.insert(e.clone());
        }
        // The Initial_Check on real Z3: unsat, core within the Labels.
        let mut session = provider
            .open(QueryRef::Obligation(&ob.id))
            .unwrap_or_else(|e| panic!("{name} {id}: {e}"));
        let out = session.initial_check(initial_check_limit(ob.normal_rlimit), 0);
        assert_eq!(
            out.result,
            CheckResult::Unsat,
            "{name} {id}: Instrumentation_Divergence"
        );
        let core = out.core.expect("a core");
        assert!(
            core.is_subset(&q.labels),
            "{name} {id}: core outside the Labels"
        );
    }
    assert!(!labeled_elements.is_empty(), "{name}: nothing labeled");
    // The Precondition_Check queries: built from the main body query, and
    // Z3 accepts them (unknown is the usual verdict, Spike 6). A function
    // with no Function-Def query (a spec function's termination query only)
    // has none (Requirement 14.6).
    let mut preconditions = 0;
    for (f, limit) in &run.function_rlimits {
        let has_body_query = run.obligations.iter().any(|o| {
            o.owning_function.as_ref() == Some(f) && o.id.as_str().contains("/Function-Def/")
        });
        match provider.open(QueryRef::Precondition(f)) {
            Ok(mut s) => {
                let out = s.check_with_labels(&Default::default(), Some(*limit), 0);
                assert_ne!(
                    out.result,
                    CheckResult::SolverError,
                    "{name} precondition {f:?}"
                );
                preconditions += 1;
            }
            Err(QueryError::Unavailable { .. }) if !has_body_query => {}
            Err(e) => panic!("{name} precondition {f:?}: {e}"),
        }
    }
    assert!(preconditions > 0, "{name}: no Precondition_Check query");
    let unattributed: Vec<usize> = run
        .obligations
        .iter()
        .map(|o| access.hypotheses(&o.id).unwrap().unattributed_hypotheses)
        .collect();
    eprintln!(
        "{name}: Unattributed_Hypotheses per obligation: max {}, total {}",
        unattributed.iter().max().unwrap_or(&0),
        unattributed.iter().sum::<usize>()
    );
    eprintln!(
        "{name}: {} obligations, {} labeled elements, all Initial_Checks unsat",
        run.obligations.len(),
        labeled_elements.len()
    );
    run.obligations
        .iter()
        .map(|o| o.id.as_str().to_owned())
        .collect()
}

/// Prints the VIR elements that map to no SourceModel element, and checks
/// that each of them is accounted for: mapped or listed as unmapped.
fn mapping_report(verus: &Path, z3: &Path, root: &Path, name: &str) {
    let capture = CaptureDir::new().unwrap();
    let args: Vec<OsString> = vec![root.into(), "--crate-type=lib".into()];
    let run = run_patched(verus, &args, z3, capture);
    let sidecar = read_sidecar(&sidecar_dir(&run.capture)).unwrap();
    let mut config = ExtractConfig::new(root);
    config.dep_info_files = None;
    let model = verus_cov_verus::source_model::extract(&config, &FsReader).model;
    let q = PrimaryQueries::new(sidecar.clone(), &model).unwrap();
    let all: Vec<&VirElement> = sidecar
        .elements
        .functions
        .iter()
        .flat_map(|f| f.elements.iter())
        .collect();
    let map = q.mapping();
    for e in &all {
        assert!(map.by_label.contains_key(&e.label) != map.unmapped.contains(&e.label));
    }
    eprintln!(
        "{name}: {} VIR elements, {} mapped to {} SourceModel elements, {} unmapped",
        all.len(),
        map.by_label.len(),
        map.by_label.values().collect::<BTreeSet<_>>().len(),
        map.unmapped.len()
    );
    for e in all.iter().filter(|e| map.unmapped.contains(&e.label)) {
        eprintln!(
            "  unmapped {:?} {:?} chain {}",
            e.kind,
            e.span,
            e.expansion_chain.len()
        );
    }
}

#[test]
fn spike4_crate_every_obligation_labeled_and_unsat() {
    let (verus, z3) = match tools() {
        Ok(t) => t,
        Err(why) => return eprintln!("skipped: {why}"),
    };
    let root = data("obligations/lib.rs");
    let run = run(&verus, &z3, &root);
    let ids = check_run(&run, &z3, "spike4");
    mapping_report(&verus, &z3, &root, "spike4");
    // The same obligations task 22.5 enumerates from the release's log.
    let records = smt_log::parse_log_dir(&data("obligations/log")).unwrap();
    let from_log: BTreeSet<String> = enumerate(&records, &|_| None, &SourceModel::default())
        .unwrap()
        .obligations
        .iter()
        .map(|o| o.id.as_str().to_owned())
        .collect();
    assert_eq!(ids, from_log);
    // Every function of the crate resolves, so every obligation has an owner.
    assert!(run.obligations.iter().all(|o| o.owning_function.is_some()));
}

#[test]
fn spike1_crate_every_obligation_labeled_and_unsat() {
    let (verus, z3) = match tools() {
        Ok(t) => t,
        Err(why) => return eprintln!("skipped: {why}"),
    };
    let root = data("primary/labeling.rs");
    let run = run(&verus, &z3, &root);
    check_run(&run, &z3, "spike1");
    mapping_report(&verus, &z3, &root, "spike1");
}

/// The 1-based line of `text` that ends with `// MARK: {mark}`.
fn marked_line(text: &str, mark: &str) -> u32 {
    let found: Vec<usize> = text
        .lines()
        .enumerate()
        .filter(|(_, l)| l.trim_end().ends_with(&format!("// MARK: {mark}")))
        .map(|(i, _)| i + 1)
        .collect();
    assert_eq!(found.len(), 1, "one line marked {mark}");
    found[0] as u32
}

/// On `tests/data/primary/goals.rs`:
/// - the definition `(= tmp%.. e)` of the temporary an assert is evaluated
///   into is unguarded and recorded as Prelude with origin `temporary`
///   (Requirement 5.10), while the assumed copy of the assertion stays a
///   guarded Hypothesis;
/// - a goal from a macro_rules expansion keeps its span in the definition
///   and carries the expansion chain, whose macro_rules invocation is the
///   one in the function body (Requirement 17.4); the driver turns the chain
///   into the goal's invocation candidates;
/// - a goal written directly has no chain and is its own call site.
#[test]
fn goals_carry_temporaries_and_expansion_chains() {
    use verus_cov_model::sidecar::{HypothesisClass, SidecarQuery, VerusSpan};
    let (verus, z3) = match tools() {
        Ok(t) => t,
        Err(why) => return eprintln!("skipped: {why}"),
    };
    let root = data("primary/goals.rs");
    let text = std::fs::read_to_string(&root).unwrap();
    let capture = CaptureDir::new().unwrap();
    let args: Vec<OsString> = vec![root.clone().into(), "--crate-type=lib".into()];
    let run = run_patched(&verus, &args, &z3, capture);
    let sidecar = read_sidecar(&sidecar_dir(&run.capture)).unwrap();
    let query = |name: &str| -> &SidecarQuery {
        sidecar
            .files
            .iter()
            .flat_map(|f| f.queries.iter())
            .find(|q| q.description == "Function-Def" && q.function.ends_with(name))
            .unwrap_or_else(|| panic!("no query of {name}"))
    };
    let assertion = |q: &SidecarQuery| {
        let goals: Vec<_> = q
            .goals
            .iter()
            .filter(|g| g.note == "assertion failed")
            .cloned()
            .collect();
        assert_eq!(goals.len(), 1, "{}: {goals:?}", q.function);
        goals.into_iter().next().unwrap()
    };

    // The temporary of the assert.
    let q = query("::asserted");
    let temps: Vec<_> = q
        .hypotheses
        .iter()
        .filter(|h| h.origin == "temporary")
        .collect();
    assert!(
        !temps.is_empty(),
        "no temporary definition: {:?}",
        q.hypotheses
    );
    for h in temps {
        assert_eq!(h.class, HypothesisClass::Prelude);
        assert!(h.labels.is_empty());
    }
    assert!(
        q.hypotheses
            .iter()
            .any(|h| h.class == HypothesisClass::Hypothesis && h.origin == "assume"),
        "the assumed copy of the assertion stays guarded: {:?}",
        q.hypotheses
    );
    let lines: Vec<&str> = q.body.lines().map(str::trim).collect();
    let mut definitions = 0;
    for (i, l) in lines.iter().enumerate() {
        if l.starts_with("(= tmp%") {
            definitions += 1;
            let before = lines[..i].iter().rev().find(|l| !l.is_empty());
            assert!(
                !before.is_some_and(|b| b.starts_with("cov%v") || b.starts_with("(and cov%v")),
                "a guarded temporary definition: {:?} {l}",
                before
            );
        }
    }
    assert!(definitions > 0, "{}", q.body);
    let direct = assertion(q);
    assert!(direct.expansion_chain.is_empty(), "{direct:?}");
    assert_eq!(
        direct.source_callsite.as_deref(),
        direct.span.as_deref().and_then(|s| s.strip_suffix(" (#0)"))
    );

    // The goal from `check_pos!`.
    let goal = assertion(query("::expanded"));
    let span = VerusSpan::parse(goal.span.as_deref().unwrap()).unwrap();
    assert_eq!(
        span.start_line,
        marked_line(&text, "definition"),
        "{goal:?}"
    );
    let rules: Vec<_> = goal
        .expansion_chain
        .iter()
        .filter(|x| x.is_macro_rules)
        .collect();
    assert_eq!(rules.len(), 1, "{goal:?}");
    assert_eq!(rules[0].macro_name.as_deref(), Some("check_pos"));
    let line = marked_line(&text, "invocation");
    let col = text
        .lines()
        .nth(line as usize - 1)
        .unwrap()
        .find("check_pos!(x)")
        .unwrap() as u32
        + 1;
    let site = VerusSpan::parse(rules[0].call_site.as_deref().unwrap()).unwrap();
    assert_eq!(
        (site.start_line, site.start_col, site.end_line, site.end_col),
        (line, col, line, col + "check_pos!(x)".len() as u32),
        "the invocation through its closing delimiter"
    );
    let callsite = VerusSpan::parse(goal.source_callsite.as_deref().unwrap()).unwrap();
    assert_eq!(callsite.start_line, line);

    // Through the driver: the goal's candidates hold the invocation.
    let mut config = ExtractConfig::new(&root);
    config.dep_info_files = None;
    let model = verus_cov_verus::source_model::extract(&config, &FsReader).model;
    let q = PrimaryQueries::new(sidecar.clone(), &model).unwrap();
    let chained: Vec<_> = q
        .enumeration()
        .obligations
        .iter()
        .filter(|o| !o.goal_span.invocation_chain.is_empty())
        .collect();
    assert_eq!(chained.len(), 1, "{chained:#?}");
    let inv = &chained[0].goal_span.invocation_chain;
    let rules: Vec<_> = inv.iter().filter(|m| m.is_macro_rules).collect();
    assert_eq!(rules.len(), 1, "{inv:?}");
    assert_eq!(rules[0].macro_name, "check_pos");
    let s = rules[0].span.as_ref().expect("the invocation's span");
    assert_eq!((s.start_line(), s.start_col()), (line, col));
    assert_eq!(
        chained[0].goal_span.span.as_ref().map(|s| s.start_line()),
        Some(marked_line(&text, "definition"))
    );
}

/// The requires clauses a trait method impl inherits from a declaration in
/// vstd reach the VerifiedRun (Requirements 14.1, 15.7), on the
/// `inherited_requires` integration fixture: each `valid_op` inherits one
/// clause from `ResourceAlgebra::valid_op`; the other methods inherit none.
#[test]
fn inherited_requires_of_an_outside_trait_method() {
    let (verus, z3) = match tools() {
        Ok(t) => t,
        Err(why) => return eprintln!("skipped: {why}"),
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/inherited_requires/src/lib.rs");
    let run = run(&verus, &z3, &root);
    let got: Vec<(String, usize)> = run
        .outside_trait_requires
        .iter()
        .map(|(id, n)| {
            let f = run
                .source_model
                .function(id)
                .expect("a SourceModel function");
            (f.rust_path.clone(), *n)
        })
        .collect();
    assert_eq!(
        got,
        [
            (
                "crate::<Always as ResourceAlgebra>::valid_op".to_string(),
                1
            ),
            ("crate::<Never as ResourceAlgebra>::valid_op".to_string(), 1),
        ]
    );
}

/// The requires clauses a trait method impl inherits from a declaration in
/// the crate are guarded with the declaration's Labels (Requirements 5.2,
/// 15.7), on the `local_trait_requires` fixture: every goal of `C::get` has
/// no Unattributed_Hypothesis and labels the declaration's requires clause.
#[test]
fn inherited_requires_of_a_trait_method_in_the_crate() {
    let (verus, z3) = match tools() {
        Ok(t) => t,
        Err(why) => return eprintln!("skipped: {why}"),
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/local_trait_requires/src/lib.rs");
    let run = run(&verus, &z3, &root);
    let model = &run.source_model;
    let path_of = |f: &verus_cov_model::ids::FunctionId| {
        model
            .function(f)
            .expect("a SourceModel function")
            .rust_path
            .clone()
    };
    let decl_requires: Vec<_> = model
        .elements
        .iter()
        .filter(|e| {
            e.kind == verus_cov_model::source::ElementKind::RequiresClause
                && e.function
                    .as_ref()
                    .is_some_and(|f| path_of(f) == "crate::Counter::get")
        })
        .map(|e| e.id.clone())
        .collect();
    assert_eq!(decl_requires.len(), 1, "{:#?}", model.functions);
    let impl_goals: Vec<_> = run
        .obligations
        .iter()
        .filter(|o| {
            o.owning_function
                .as_ref()
                .is_some_and(|f| path_of(f) == "crate::<C as Counter>::get")
        })
        .collect();
    assert!(!impl_goals.is_empty(), "{:#?}", run.obligations);
    for o in impl_goals {
        let map = run
            .query_access
            .hypotheses(&o.id)
            .expect("a Hypothesis map");
        assert_eq!(map.unattributed_hypotheses, 0, "{}", o.id.as_str());
        assert!(
            map.labels.contains_key(&decl_requires[0]),
            "{}: {:?}",
            o.id.as_str(),
            map.labels
        );
    }
}

/// A `broadcast use` statement in a body is a Source_Element, and the
/// broadcast facts it brings in are attributed to it (Requirements 3, 5.2),
/// on the `body_broadcast_use` fixture: the lemma's goals have no
/// Unattributed_Hypothesis and label the statement.
#[test]
fn a_broadcast_use_in_a_body_is_an_element() {
    let (verus, z3) = match tools() {
        Ok(t) => t,
        Err(why) => return eprintln!("skipped: {why}"),
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/body_broadcast_use/src/lib.rs");
    let run = run(&verus, &z3, &root);
    let model = &run.source_model;
    let statement: Vec<_> = model
        .elements
        .iter()
        // The lemma's only proof statement.
        .filter(|e| e.kind == verus_cov_model::source::ElementKind::ProofStatement)
        .map(|e| e.id.clone())
        .collect();
    assert_eq!(statement.len(), 1, "{:#?}", model.elements);
    assert!(!run.obligations.is_empty());
    for o in &run.obligations {
        let map = run
            .query_access
            .hypotheses(&o.id)
            .expect("a Hypothesis map");
        assert_eq!(map.unattributed_hypotheses, 0, "{}", o.id.as_str());
        assert!(
            map.labels.contains_key(&statement[0]),
            "{}: {:?}",
            o.id.as_str(),
            map.labels
        );
    }
}

/// The axiom that defines a lifted closure and a `char` parameter's type
/// constraint are Prelude (Requirement 5.10), on the `prelude_axioms`
/// fixture: no goal has an Unattributed_Hypothesis.
#[test]
fn generated_query_axioms_are_prelude() {
    let (verus, z3) = match tools() {
        Ok(t) => t,
        Err(why) => return eprintln!("skipped: {why}"),
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/prelude_axioms/src/lib.rs");
    let run = run(&verus, &z3, &root);
    assert!(!run.obligations.is_empty());
    for o in &run.obligations {
        let map = run
            .query_access
            .hypotheses(&o.id)
            .expect("a Hypothesis map");
        assert_eq!(map.unattributed_hypotheses, 0, "{}", o.id.as_str());
    }
}

/// A `const` item is a function that owns the goals of its value, and the
/// value is its definition, Prelude by Requirement 5.10 (Requirements 3.1,
/// 5.2), on the `const_item` fixture: the const's goals have no
/// Unattributed_Hypothesis and label no element.
#[test]
fn a_const_value_is_prelude() {
    let (verus, z3) = match tools() {
        Ok(t) => t,
        Err(why) => return eprintln!("skipped: {why}"),
    };
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/const_item/src/lib.rs");
    let run = run(&verus, &z3, &root);
    let postconditions = run
        .obligations
        .iter()
        .filter(|o| o.kind == verus_cov_model::obligation::ObligationKind::Postcondition)
        .count();
    assert_eq!(postconditions, 1, "{:#?}", run.obligations);
    for o in &run.obligations {
        let owner = o
            .owning_function
            .as_ref()
            .and_then(|f| run.source_model.function(f))
            .map(|f| f.rust_path.clone());
        assert!(
            matches!(owner.as_deref(), Some("crate::MASK" | "crate::SHIFTED")),
            "{}: {owner:?}",
            o.id.as_str()
        );
        let map = run
            .query_access
            .hypotheses(&o.id)
            .expect("a Hypothesis map");
        assert_eq!(map.unattributed_hypotheses, 0, "{}", o.id.as_str());
        // Only ensures clauses: no part of the value is an element.
        for e in map.labels.keys() {
            let kind = run.source_model.element(e).map(|e| e.kind);
            assert_eq!(
                kind,
                Some(verus_cov_model::source::ElementKind::EnsuresClause),
                "{}",
                e.as_str()
            );
        }
    }
}

/// The body of a `via` function is checked inside the termination query of
/// the spec function that names it, and its statements are attributed to
/// the `via` function's elements (Requirements 5.2, 15.7), on the
/// `via_decreases` fixture: the termination goal of `down` has no
/// Unattributed_Hypothesis and labels the lemma call.
#[test]
fn a_via_function_body_is_attributed_to_its_elements() {
    let (verus, z3) = match tools() {
        Ok(t) => t,
        Err(why) => return eprintln!("skipped: {why}"),
    };
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/via_decreases/src/lib.rs");
    let run = run(&verus, &z3, &root);
    let model = &run.source_model;
    let path_of =
        |f: &verus_cov_model::ids::FunctionId| model.function(f).map(|f| f.rust_path.clone());
    let lemma_call: Vec<_> = model
        .elements
        .iter()
        .filter(|e| {
            e.function
                .as_ref()
                .and_then(path_of)
                .is_some_and(|p| p == "crate::down_decreases")
                && e.span.span.as_ref().is_some_and(|s| s.start_line() == 29)
        })
        .map(|e| e.id.clone())
        .collect();
    assert_eq!(lemma_call.len(), 1, "{:#?}", model.elements);
    let down: Vec<_> = run
        .obligations
        .iter()
        .filter(|o| {
            o.owning_function
                .as_ref()
                .and_then(path_of)
                .is_some_and(|p| p == "crate::down")
        })
        .collect();
    assert!(!down.is_empty(), "{:#?}", run.obligations);
    for o in &run.obligations {
        let map = run
            .query_access
            .hypotheses(&o.id)
            .expect("a Hypothesis map");
        assert_eq!(map.unattributed_hypotheses, 0, "{}", o.id.as_str());
    }
    for o in down {
        let map = run.query_access.hypotheses(&o.id).expect("a map");
        assert!(
            map.labels.contains_key(&lemma_call[0]),
            "{}: {:?}",
            o.id.as_str(),
            map.labels
        );
    }
}

/// The value of an associated const is checked as a function body, like a
/// free const's (Requirements 3, 5.10), on the `impl_const` fixture: its
/// goals belong to the const, have no Unattributed_Hypothesis and label no
/// element.
#[test]
fn an_associated_const_value_is_prelude() {
    let (verus, z3) = match tools() {
        Ok(t) => t,
        Err(why) => return eprintln!("skipped: {why}"),
    };
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/impl_const/src/lib.rs");
    let run = run(&verus, &z3, &root);
    assert!(!run.obligations.is_empty());
    for o in &run.obligations {
        let owner = o
            .owning_function
            .as_ref()
            .and_then(|f| run.source_model.function(f))
            .map(|f| f.rust_path.clone());
        assert_eq!(
            owner.as_deref(),
            Some("crate::Flags::MASK"),
            "{}",
            o.id.as_str()
        );
        let map = run
            .query_access
            .hypotheses(&o.id)
            .expect("a Hypothesis map");
        assert_eq!(map.unattributed_hypotheses, 0, "{}", o.id.as_str());
        assert!(map.labels.is_empty(), "{:?}", map.labels);
    }
}
