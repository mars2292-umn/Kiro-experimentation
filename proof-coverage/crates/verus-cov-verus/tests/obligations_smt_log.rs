//! Obligation enumeration (task 22.5) end to end on real Verus output: the
//! SMT log of the spike 4 crate (`tests/data/obligations/`, captured with the
//! pinned Verus, see the README there) parsed into goal records and
//! enumerated. A second test re-runs the pinned Verus when `VERUS` is set and
//! checks the fresh log enumerates the same; without it the test is skipped.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use verus_cov_model::obligation::ObligationKind;
use verus_cov_model::source::SourceModel;
use verus_cov_verus::obligations::smt_log::parse_log_dir;
use verus_cov_verus::obligations::{Enumeration, PathResolver, QueryRecord, enumerate};
use verus_cov_verus::source_model::{ExtractConfig, FsReader, extract};

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/obligations")
}

fn checked_in() -> (Vec<QueryRecord>, Enumeration) {
    let queries = parse_log_dir(&data_dir().join("log")).expect("checked-in log parses");
    let enumeration =
        enumerate(&queries, &|_| None, &SourceModel::default()).expect("checked-in log enumerates");
    (queries, enumeration)
}

/// What a fresh run must reproduce: everything but the owner (resolved
/// separately) and the span candidates (empty in the fallback).
type Row = (
    String,
    ObligationKind,
    String,
    Option<String>,
    Option<u64>,
    Option<u8>,
);

fn rows(e: &Enumeration) -> Vec<Row> {
    e.obligations
        .iter()
        .map(|o| {
            (
                o.id.as_str().to_owned(),
                o.kind,
                o.goal_note.clone(),
                o.callee.clone(),
                o.normal_rlimit,
                o.pointer_width,
            )
        })
        .collect()
}

#[test]
fn spike4_log_counts_and_kinds() {
    let (queries, e) = checked_in();
    // Spike 4: 55 goal labels in 34 queries on the pass crate.
    assert_eq!(queries.len(), 34);
    assert_eq!(e.obligations.len(), 55);
    assert!(e.skipped.is_empty(), "{:?}", e.skipped);

    let mut by_kind: BTreeMap<ObligationKind, usize> = BTreeMap::new();
    for o in &e.obligations {
        *by_kind.entry(o.kind).or_default() += 1;
    }
    let expected = [
        (ObligationKind::Postcondition, 7),
        (ObligationKind::Assertion, 7),
        (ObligationKind::LoopInvariant, 9),
        (ObligationKind::CalleePrecondition, 6),
        (ObligationKind::ArithmeticOverflow, 12),
        (ObligationKind::DivisionByZero, 2),
        (ObligationKind::Bounds, 6),
        (ObligationKind::Termination, 6),
    ];
    assert_eq!(by_kind, expected.into_iter().collect::<BTreeMap<_, _>>());

    // Every query ran with the pinned default rlimit, and every goal reports it.
    assert!(queries.iter().all(|q| q.rlimit == Some(30_000_000)));
    assert!(
        e.obligations
            .iter()
            .all(|o| o.normal_rlimit == Some(30_000_000))
    );
    // No goal of this crate is checked per pointer width.
    assert!(e.obligations.iter().all(|o| o.pointer_width.is_none()));
    // Ids are unique.
    let mut ids: Vec<&str> = e.obligations.iter().map(|o| o.id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 55);
    // Every query names its source location in the crate's one file.
    for q in &queries {
        let loc = q
            .location
            .as_ref()
            .unwrap_or_else(|| panic!("{:?} has no location", q.key));
        assert!(loc.file.ends_with("lib.rs"), "{}", loc.file);
    }
}

#[test]
fn spike4_log_mixed_function_and_callees() {
    let (_, e) = checked_in();
    let find = |id: &str| {
        e.obligations
            .iter()
            .find(|o| o.id.as_str() == id)
            .unwrap_or_else(|| panic!("no obligation {id}"))
    };

    let mixed: Vec<_> = (0..5)
        .map(|n| {
            let o = find(&format!("lib::g_mixed/Function-Def/0/{n}"));
            (o.kind, o.callee.as_deref())
        })
        .collect();
    assert_eq!(
        mixed,
        [
            (
                ObligationKind::Bounds,
                Some("req%vstd!std_specs.vec.vec_index.")
            ),
            (ObligationKind::Assertion, None),
            (ObligationKind::ArithmeticOverflow, None),
            (
                ObligationKind::CalleePrecondition,
                Some("req%lib!local_callee.")
            ),
            (ObligationKind::Postcondition, None),
        ]
    );
    assert!(
        !e.obligations
            .iter()
            .any(|o| o.id.as_str() == "lib::g_mixed/Function-Def/0/5")
    );

    // Signed division: the overflow case and the zero divisor are separate goals.
    let div = find("lib::g_arith_signed_div/Function-Def/0/0");
    assert_eq!(div.kind, ObligationKind::ArithmeticOverflow);
    assert!(
        div.goal_note
            .starts_with("possible overflow case for signed division")
    );
    assert_eq!(
        find("lib::g_arith_signed_div/Function-Def/0/1").kind,
        ObligationKind::DivisionByZero
    );

    // A loop gives two queries of one function: the body and the entry.
    assert_eq!(
        find("lib::g_loop/Function-Def/0/1").kind,
        ObligationKind::LoopInvariant
    );
    assert_eq!(
        find("lib::g_loop/Function-Def/0/2").kind,
        ObligationKind::Termination
    );
    let entry = find("lib::g_loop/Function-Def/1/0");
    assert_eq!(entry.goal_note, "invariant not satisfied before loop");

    // The nonlinear query spun off into its own file is the lemma's second
    // Function-Def query.
    assert_eq!(
        find("lib::local_lemma/Function-Def/1/0").kind,
        ObligationKind::Assertion
    );

    // Index callees count as Bounds whether Verus writes the vstd spec or the
    // core trait; other callees are callee preconditions.
    let callees: BTreeMap<&str, ObligationKind> = e
        .obligations
        .iter()
        .filter_map(|o| Some((o.callee.as_deref()?, o.kind)))
        .collect();
    assert_eq!(
        callees,
        [
            (
                "req%alloc!vec.impl&%1.remove.",
                ObligationKind::CalleePrecondition
            ),
            ("req%core!ops.index.Index.index.", ObligationKind::Bounds),
            ("req%lib!local_callee.", ObligationKind::CalleePrecondition),
            ("req%lib!local_lemma.", ObligationKind::CalleePrecondition),
            (
                "req%vstd!arithmetic.div_mod.lemma_fundamental_div_mod.",
                ObligationKind::CalleePrecondition
            ),
            ("req%vstd!std_specs.vec.vec_index.", ObligationKind::Bounds),
            (
                "req%vstd!std_specs.vec.vec_index_mut.",
                ObligationKind::Bounds
            ),
        ]
        .into_iter()
        .collect()
    );
}

#[test]
fn spike4_log_owners_resolve_against_the_source_model() {
    let extraction = extract(&ExtractConfig::new(data_dir().join("lib.rs")), &FsReader);
    let resolver = PathResolver::new(&extraction.model, "lib");
    let queries = parse_log_dir(&data_dir().join("log")).unwrap();
    for q in &queries {
        assert!(
            resolver.resolve(q).is_some(),
            "{} does not resolve",
            q.function_path
        );
    }
    let e = enumerate(&queries, &|q| resolver.resolve(q), &extraction.model).unwrap();
    for o in &e.obligations {
        let owner = o.owning_function.as_ref().expect("owner");
        let path = o.id.as_str().split('/').next().unwrap();
        assert_eq!(owner.as_str(), path.replacen("lib::", "crate::", 1));
    }
}

#[test]
fn live_verus_log_enumerates_like_the_checked_in_capture() {
    let Some(verus) = std::env::var_os("VERUS") else {
        eprintln!("skipped: VERUS is not set (source .tools/env.sh to run it)");
        return;
    };
    let work = Path::new(env!("CARGO_TARGET_TMPDIR")).join("obligations_live");
    let _ = std::fs::remove_dir_all(&work);
    let log = work.join("log");
    std::fs::create_dir_all(&log).unwrap();
    let root = work.join("lib.rs");
    std::fs::copy(data_dir().join("lib.rs"), &root).unwrap();

    let out = Command::new(verus)
        .arg(&root)
        .arg("--crate-type=lib")
        .arg("--log")
        .arg("smt")
        .arg("--log-dir")
        .arg(&log)
        .output()
        .expect("run verus");
    assert!(
        out.status.success(),
        "verus failed:\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    let live = parse_log_dir(&log).expect("live log parses");
    let live_e = enumerate(&live, &|_| None, &SourceModel::default()).expect("live log enumerates");
    let (_, saved_e) = checked_in();
    assert_eq!(rows(&live_e), rows(&saved_e));
    assert_eq!(live_e.skipped.len(), saved_e.skipped.len());
}
