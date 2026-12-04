// Feature: verus-cov, Property 40: Parser rejects malformed input naming one failing condition
//
// For all inputs that are not UTF-8 JSON, lack a known Schema_Version, fail
// schema validation, or violate identifier integrity, the Report_Parser
// returns an error naming one holding condition and produces no data model
// value.
// Validates: Requirements 16.15
//
// Each case starts from a valid generated report and applies one or more
// corruptions. Each corruption breaks exactly one of the parser's documented
// conditions, in this order:
//
// 1. UTF-8 JSON: an invalid byte, a truncated document, a leading non-JSON
//    character;
// 2. a Schema_Version string: removed, a number, null;
// 3. a known Schema_Version: an unregistered version string;
// 4. schema validity: an extra top-level property, a negative Solver_Seed,
//    an unknown Result_Status;
// 5. the data model: a span whose start is after its end, which the schema
//    describes but cannot express;
// 6. identifier integrity: a duplicated function or Source_Element
//    identifier, a reference to a function or Source_Element that does not
//    exist.
//
// The oracle expects the error of the lowest-numbered condition among the
// applied corruptions, and checks that the error names a condition that
// holds: the unknown version is the one written, the schema error is at a
// corrupted location, the duplicated or unresolved identifier is one the
// corruption introduced. It shares no code with `parser.rs`.

use proptest::prelude::*;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use verus_cov_model::report::CoverageReport;
use verus_cov_report::atomic::report_bytes;
use verus_cov_report::parser::{IntegrityError, ParseError, parse_report};
use verus_cov_testkit::gen_report::any_coverage_report;

/// One corruption, with the parameters it needs.
#[derive(Debug, Clone)]
enum Corruption {
    // 1
    InvalidByte { at: prop::sample::Index },
    Truncate { at: prop::sample::Index },
    LeadingGarbage,
    // 2
    RemoveVersion,
    VersionNotString { null: bool },
    // 3
    UnknownVersion { version: &'static str },
    // 4
    ExtraProperty,
    NegativeSeed,
    UnknownStatus,
    // 5
    BackwardSpan { which: prop::sample::Index },
    // 6
    DuplicateFunctionId,
    DuplicateElementId,
    DanglingOwner { which: prop::sample::Index },
    DanglingStatusElement { which: prop::sample::Index },
}

impl Corruption {
    /// The number of the condition the corruption breaks.
    fn condition(&self) -> u8 {
        use Corruption::*;
        match self {
            InvalidByte { .. } | Truncate { .. } | LeadingGarbage => 1,
            RemoveVersion | VersionNotString { .. } => 2,
            UnknownVersion { .. } => 3,
            ExtraProperty | NegativeSeed | UnknownStatus => 4,
            BackwardSpan { .. } => 5,
            DuplicateFunctionId
            | DuplicateElementId
            | DanglingOwner { .. }
            | DanglingStatusElement { .. } => 6,
        }
    }
}

fn corruption() -> impl Strategy<Value = Corruption> {
    use Corruption::*;
    prop_oneof![
        any::<prop::sample::Index>().prop_map(|at| InvalidByte { at }),
        any::<prop::sample::Index>().prop_map(|at| Truncate { at }),
        Just(LeadingGarbage),
        Just(RemoveVersion),
        any::<bool>().prop_map(|null| VersionNotString { null }),
        prop::sample::select(vec!["0.0.0", "1.0", "2.0.0", ""])
            .prop_map(|version| UnknownVersion { version }),
        Just(ExtraProperty),
        Just(NegativeSeed),
        Just(UnknownStatus),
        any::<prop::sample::Index>().prop_map(|which| BackwardSpan { which }),
        Just(DuplicateFunctionId),
        Just(DuplicateElementId),
        any::<prop::sample::Index>().prop_map(|which| DanglingOwner { which }),
        any::<prop::sample::Index>().prop_map(|which| DanglingStatusElement { which }),
    ]
}

const NO_FUNCTION: &str = "no such function";
const NO_ELEMENT: &str = "no such element";

/// What the applied corruptions introduced, for the holding-condition checks.
#[derive(Debug, Default)]
struct Applied {
    conditions: BTreeSet<u8>,
    unknown_version: Option<String>,
    schema_pointers: BTreeSet<String>,
    duplicated: BTreeSet<String>,
    dangling: BTreeSet<String>,
}

/// The pointers (JSON Pointer form) of every span object in `v`.
fn span_pointers(v: &Value, at: String, out: &mut Vec<String>) {
    match v {
        Value::Object(m) => {
            if m.contains_key("start_line") && m.contains_key("end_line") {
                out.push(at.clone());
            }
            for (k, x) in m {
                span_pointers(
                    x,
                    format!("{at}/{}", k.replace('~', "~0").replace('/', "~1")),
                    out,
                );
            }
        }
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                span_pointers(x, format!("{at}/{i}"), out);
            }
        }
        _ => {}
    }
}

/// Apply a JSON-level corruption. Returns false when the report has nothing
/// it applies to.
fn apply_json(c: &Corruption, v: &mut Value, applied: &mut Applied) -> bool {
    use Corruption::*;
    let top = v.as_object_mut().expect("a report is an object");
    match c {
        InvalidByte { .. } | Truncate { .. } | LeadingGarbage => unreachable!("byte level"),
        RemoveVersion => {
            top.remove("schema_version");
        }
        VersionNotString { null } => {
            top.insert(
                "schema_version".into(),
                if *null { Value::Null } else { json!(1) },
            );
        }
        UnknownVersion { version } => {
            top.insert("schema_version".into(), json!(version));
            applied.unknown_version = Some((*version).to_owned());
        }
        ExtraProperty => {
            top.insert("x_not_in_the_schema".into(), json!(true));
            applied.schema_pointers.insert(String::new());
        }
        NegativeSeed => {
            top.get_mut("run_metadata")
                .and_then(Value::as_object_mut)
                .expect("run_metadata")
                .insert("solver_seed".into(), json!(-1));
            applied
                .schema_pointers
                .insert("/run_metadata/solver_seed".into());
        }
        UnknownStatus => {
            top.insert("result_status".into(), json!("almost_verified"));
            // A status-dependent rule may report at the root instead.
            applied.schema_pointers.insert("/result_status".into());
            applied.schema_pointers.insert(String::new());
        }
        BackwardSpan { which } => {
            let mut spans = Vec::new();
            span_pointers(v, String::new(), &mut spans);
            if spans.is_empty() {
                return false;
            }
            let p = &spans[which.index(spans.len())];
            let s = v.pointer_mut(p).and_then(Value::as_object_mut).unwrap();
            let end = s["end_line"].as_u64().unwrap();
            s.insert("start_line".into(), json!(end + 1));
        }
        DuplicateFunctionId | DuplicateElementId => {
            let (list, key) = if matches!(c, DuplicateFunctionId) {
                ("functions", "id")
            } else {
                ("source_elements", "id")
            };
            let a = top.get_mut(list).and_then(Value::as_array_mut).unwrap();
            if a.len() < 2 {
                return false;
            }
            let id = a[0][key].clone();
            a[1].as_object_mut().unwrap().insert(key.into(), id.clone());
            applied.duplicated.insert(id.as_str().unwrap().to_owned());
        }
        DanglingOwner { which } => {
            let a = top
                .get_mut("source_elements")
                .and_then(Value::as_array_mut)
                .unwrap();
            if a.is_empty() {
                return false;
            }
            let i = which.index(a.len());
            a[i].as_object_mut()
                .unwrap()
                .insert("owning_function".into(), json!(NO_FUNCTION));
            applied.dangling.insert(NO_FUNCTION.into());
        }
        DanglingStatusElement { which } => {
            let Some(a) = top
                .get_mut("element_statuses")
                .and_then(Value::as_array_mut)
                .filter(|a| !a.is_empty())
            else {
                return false;
            };
            let i = which.index(a.len());
            a[i].as_object_mut()
                .unwrap()
                .insert("element".into(), json!(NO_ELEMENT));
            applied.dangling.insert(NO_ELEMENT.into());
        }
    }
    applied.conditions.insert(c.condition());
    true
}

/// Apply a byte-level corruption.
fn apply_bytes(c: &Corruption, bytes: &mut Vec<u8>, applied: &mut Applied) {
    use Corruption::*;
    match c {
        InvalidByte { at } => {
            let i = at.index(bytes.len());
            bytes.insert(i, 0xFF);
        }
        Truncate { at } => {
            // Cut before the closing brace, so the rest is never JSON. An
            // earlier cut may have removed every brace already; the bytes
            // are then not JSON either way.
            if let Some(end) = bytes.iter().rposition(|b| *b == b'}') {
                bytes.truncate(at.index(end));
            }
        }
        LeadingGarbage => bytes.insert(0, b'x'),
        _ => unreachable!("JSON level"),
    }
    applied.conditions.insert(1);
}

/// The corrupted bytes, and what was applied. `None` when no corruption
/// applied to this report.
fn corrupt(r: &CoverageReport, cs: &[Corruption]) -> Option<(Vec<u8>, Applied)> {
    let mut applied = Applied::default();
    let mut v = serde_json::to_value(r).unwrap();
    // Later conditions first, so a corruption of an earlier one is never
    // undone (an unknown version written over a removed one).
    let mut json_level: Vec<&Corruption> = cs.iter().filter(|c| c.condition() > 1).collect();
    json_level.sort_by_key(|c| std::cmp::Reverse(c.condition()));
    for c in json_level {
        apply_json(c, &mut v, &mut applied);
    }
    let mut bytes = serde_json::to_vec_pretty(&v).unwrap();
    for c in cs.iter().filter(|c| c.condition() == 1) {
        apply_bytes(c, &mut bytes, &mut applied);
    }
    (!applied.conditions.is_empty()).then_some((bytes, applied))
}

/// The number of the condition an error names.
fn named(e: &ParseError) -> u8 {
    match e {
        ParseError::NotUtf8Json { .. } => 1,
        ParseError::MissingSchemaVersion => 2,
        ParseError::UnknownSchemaVersion { .. } => 3,
        ParseError::SchemaInvalid { .. } => 4,
        ParseError::NotDataModel { .. } => 5,
        ParseError::Integrity(_) => 6,
    }
}

fn check(r: &CoverageReport, cs: &[Corruption]) -> Result<(), TestCaseError> {
    let Some((bytes, applied)) = corrupt(r, cs) else {
        return Ok(());
    };
    let first = *applied.conditions.first().unwrap();
    let e = match parse_report(&bytes) {
        Ok(_) => {
            return Err(TestCaseError::fail(format!(
                "accepted a report with conditions {:?} broken",
                applied.conditions
            )));
        }
        Err(e) => e,
    };
    prop_assert_eq!(named(&e), first, "{} (broken: {:?})", e, applied.conditions);
    match &e {
        ParseError::UnknownSchemaVersion { version } => {
            prop_assert_eq!(Some(version), applied.unknown_version.as_ref());
        }
        ParseError::SchemaInvalid { pointer, .. } => {
            prop_assert!(
                applied.schema_pointers.contains(pointer),
                "schema error at {:?}, corrupted {:?}",
                pointer,
                applied.schema_pointers
            );
        }
        ParseError::Integrity(IntegrityError::Duplicate { id, .. }) => {
            prop_assert!(
                applied.duplicated.contains(id),
                "duplicate {} not introduced",
                id
            );
        }
        ParseError::Integrity(IntegrityError::Unresolved { id, .. }) => {
            prop_assert!(
                applied.dangling.contains(id),
                "unresolved {} not introduced",
                id
            );
        }
        _ => {}
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// One corruption: the error names exactly its condition.
    #[test]
    fn one_corruption_is_named(r in any_coverage_report(), c in corruption()) {
        check(&r, &[c])?;
    }

    /// Several corruptions: the error names the first broken condition.
    #[test]
    fn the_first_broken_condition_is_named(
        r in any_coverage_report(),
        cs in prop::collection::vec(corruption(), 2..5),
    ) {
        check(&r, &cs)?;
    }
}

/// The valid reports the corruptions start from are accepted, so every
/// rejection above comes from a corruption.
#[test]
fn uncorrupted_reports_are_accepted() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;
    let mut runner = TestRunner::deterministic();
    for _ in 0..100 {
        let r = any_coverage_report()
            .new_tree(&mut runner)
            .unwrap()
            .current();
        let bytes = report_bytes(&r).unwrap();
        assert!(parse_report(&bytes).is_ok());
    }
}

/// Every corruption applies to some generated report, so each condition is
/// exercised.
#[test]
fn every_corruption_applies_somewhere() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;
    let mut runner = TestRunner::deterministic();
    let mut seen = BTreeSet::new();
    for _ in 0..400 {
        let r = any_coverage_report()
            .new_tree(&mut runner)
            .unwrap()
            .current();
        let c = corruption().new_tree(&mut runner).unwrap().current();
        if corrupt(&r, std::slice::from_ref(&c)).is_some() {
            seen.insert(
                format!("{c:?}")
                    .split([' ', '{'])
                    .next()
                    .unwrap()
                    .to_owned(),
            );
        }
    }
    for name in [
        "InvalidByte",
        "Truncate",
        "LeadingGarbage",
        "RemoveVersion",
        "VersionNotString",
        "UnknownVersion",
        "ExtraProperty",
        "NegativeSeed",
        "UnknownStatus",
        "BackwardSpan",
        "DuplicateFunctionId",
        "DuplicateElementId",
        "DanglingOwner",
        "DanglingStatusElement",
    ] {
        assert!(seen.contains(name), "never applied: {name}");
    }
}
