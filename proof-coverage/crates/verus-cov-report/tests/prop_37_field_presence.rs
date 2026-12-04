// Feature: verus-cov, Property 37: Report field presence and null discipline per Result_Status
//
// For all data models, a verified report contains the obligation,
// check-record, status, rollup, vacuity, and precondition sections and omits
// the failed-obligation list; a verification_failed report contains the
// failed-obligation list and omits those verified-only sections; and a field
// is null exactly in the cases Requirement 16.14 enumerates.
// Validates: Requirements 16.2, 16.6, 16.7, 16.8, 16.13, 16.14
//
// The reports are built by the real Report_Writer from generated inputs of
// both Result_Status values (`gen_writer`). The oracle shares no code with
// the writer. It checks, on the JSON value:
// - presence: the fields of 16.2 and 16.6 in both reports, the sections of
//   16.7 and 16.8 exactly in verified ones, the Failed_Obligations exactly in
//   verification_failed ones (16.13), and covered_obligations of the Trusted
//   elements exactly in verified ones (13.4);
// - "only": every null in the report is at a position `NULLABLE` lists,
//   each with the case of 16.14 that allows it;
// - "for": at each such position the value is null exactly when the input
//   says the case holds. A span is null exactly when no candidate span (the
//   element's own or an invocation site) lies in a Source_File (17.6); every
//   generated span lies within the lines and columns of its file.

mod common;

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use verus_cov_model::check::CheckRecord;
use verus_cov_model::report::{ResultStatus, VacuityWarning};
use verus_cov_model::source::{SourceFunction, SourceModelElement, SpanCandidates};
use verus_cov_model::span::SourceSpan;
use verus_cov_model::status::{ElementStatus, ObligationStatus};
use verus_cov_testkit::gen_writer::{WRITER_ROOT, WriterCase, writer_case};

/// The positions where null may appear, array items as `[]` and Rollup
/// categories as `*`, with the case of Requirement 16.14 for each.
const NULLABLE: [(&str, &str); 38] = [
    (
        "/functions/[]/span",
        "function without a span in a Source_File",
    ),
    ("/functions/[]/flag_reason", "Flag_Reason not assigned"),
    ("/source_elements/[]/span", "17.6 null span"),
    (
        "/source_elements/[]/owning_function",
        "17.6 unknown function",
    ),
    (
        "/source_elements/[]/definition_span",
        "no macro_rules definition span",
    ),
    ("/diagnostics/[]/span", "cause without a Source_Span"),
    ("/obligations/[]/owning_function", "17.6 unknown function"),
    ("/obligations/[]/goal_span", "17.6 null span"),
    (
        "/obligations/[]/goal_definition_span",
        "no macro_rules definition span",
    ),
    (
        "/obligations/[]/pointer_width",
        "checked once for all widths",
    ),
    ("/obligations/[]/initial_check", "Initial_Check did not run"),
    ("/obligations/[]/baseline_cost", "Initial_Check not unsat"),
    ("/obligations/[]/initial_core", "Initial_Check not unsat"),
    (
        "/obligations/[]/confirmation_check",
        "Confirmation_Check did not run",
    ),
    ("/obligations/[]/final_core", "undefined Final_Core"),
    ("/check_records/[]/obligation", "Precondition_Check"),
    ("/check_records/[]/function", "not a Precondition_Check"),
    (
        "/check_records/[]/resource_limit",
        "ran without a Resource_Limit",
    ),
    ("/element_statuses/[]/reason", "Status_Reason not assigned"),
    (
        "/obligation_statuses/[]/reason",
        "Status_Reason not assigned",
    ),
    (
        "/obligation_statuses/[]/supporting_check",
        "no Check_Record (10.9)",
    ),
    (
        "/rollups/functions/[]/span",
        "function without a span in a Source_File",
    ),
    (
        "/rollups/functions/[]/counts/per_category/*/coverage_ratio",
        "denominator 0",
    ),
    (
        "/rollups/modules/[]/counts/per_category/*/coverage_ratio",
        "denominator 0",
    ),
    (
        "/rollups/target_crate/counts/per_category/*/coverage_ratio",
        "denominator 0",
    ),
    ("/vacuity_warnings/[]/function", "17.6 unknown function"),
    ("/vacuity_warnings/[]/goal_span", "17.6 null span"),
    ("/vacuity_warnings/[]/requires_spans/[]", "17.6 null span"),
    (
        "/vacuity_warnings/[]/requires_clauses/[]/span",
        "17.6 null span",
    ),
    ("/failed_obligations/[]/span", "17.6 null span"),
    (
        "/failed_obligations/[]/definition_span",
        "no macro_rules definition span",
    ),
    (
        "/trusted_base/functions/[]/span",
        "function without a span in a Source_File",
    ),
    (
        "/trusted_base/functions/[]/reasons/[]/cause/span",
        "cause without a span in a Source_File",
    ),
    (
        "/trusted_base/functions/[]/assuming_attributes/[]/span",
        "attribute without a span in a Source_File",
    ),
    (
        "/trusted_base/items/[]/span",
        "Trusted_Item without a span in a Source_File",
    ),
    ("/trusted_base/elements/[]/span", "17.6 null span"),
    (
        "/trusted_base/elements/[]/owning_function",
        "17.6 unknown function",
    ),
    (
        "/trusted_base/elements/[]/covered_obligations/[]/reason",
        "Status_Reason not assigned",
    ),
];

const SCHEMA_TEXT: &str = include_str!("../schema/coverage-report-2.1.0.schema.json");

/// The sections of a verified report only (Requirements 16.7, 16.8).
const VERIFIED_ONLY: [&str; 8] = [
    "obligations",
    "instrumentation_divergences",
    "check_records",
    "element_statuses",
    "obligation_statuses",
    "rollups",
    "vacuity_warnings",
    "precondition_satisfiability",
];

/// The fields of both reports (Requirements 16.2, 16.6).
const BOTH: [&str; 10] = [
    "schema_version",
    "result_status",
    "column_unit",
    "target_crate_root",
    "over_approximation_notes",
    "run_metadata",
    "diagnostics",
    "trusted_base",
    "functions",
    "source_elements",
];

// ---------------------------------------------------------------------------
// Nulls and their positions
// ---------------------------------------------------------------------------

fn nulls(v: &Value, pattern: &str, out: &mut Vec<String>) {
    match v {
        Value::Null => out.push(pattern.to_owned()),
        Value::Array(items) => items
            .iter()
            .for_each(|i| nulls(i, &format!("{pattern}/[]"), out)),
        Value::Object(fields) => {
            for (k, item) in fields {
                let k = if pattern.ends_with("/per_category") {
                    "*"
                } else {
                    k.as_str()
                };
                nulls(item, &format!("{pattern}/{k}"), out);
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// The input's side of each case
// ---------------------------------------------------------------------------

fn in_source_file(case: &WriterCase, s: &SourceSpan) -> bool {
    let file = s.file();
    let relative = file
        .strip_prefix(WRITER_ROOT)
        .and_then(|r| r.strip_prefix('/'))
        .unwrap_or(file);
    case.source.source_files.contains(relative)
}

fn usable(case: &WriterCase, s: &Option<SourceSpan>) -> bool {
    s.as_ref().is_some_and(|s| in_source_file(case, s))
}

/// Whether 17.6 gives the element a span: its own span or an invocation
/// site lies in a Source_File.
fn mapped(case: &WriterCase, c: &SpanCandidates) -> bool {
    usable(case, &c.span) || c.invocation_chain.iter().any(|i| usable(case, &i.span))
}

/// Whether 17.4 keeps a definition span: a macro_rules invocation site in a
/// Source_File, and the element's own span in one.
fn has_definition_span(case: &WriterCase, c: &SpanCandidates) -> bool {
    usable(case, &c.span)
        && c.invocation_chain
            .iter()
            .any(|i| i.is_macro_rules && usable(case, &i.span))
}

fn element_reason(s: ElementStatus) -> bool {
    match s {
        ElementStatus::Assumed { .. } => true,
        ElementStatus::Unused { reason } | ElementStatus::NotVerified { reason } => {
            reason.is_some()
        }
        ElementStatus::Necessary | ElementStatus::Redundant | ElementStatus::Trusted => false,
    }
}

fn str_of<T: serde::Serialize>(x: &T) -> String {
    serde_json::to_value(x)
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned()
}

fn expect(bad: &mut Vec<String>, what: String, value: &Value, null: bool) {
    if value.is_null() != null {
        bad.push(format!("{what}: {value} but null expected {null}"));
    }
}

/// Every place where the null of the report disagrees with the input.
fn null_mismatches(case: &WriterCase, v: &Value) -> Vec<String> {
    let mut bad = Vec::new();
    let id = |x: &Value, f: &str| x[f].as_str().unwrap_or("").to_owned();
    let functions: BTreeMap<&str, &SourceFunction> = case
        .source
        .functions
        .iter()
        .map(|f| (f.id.as_str(), f))
        .collect();
    let elements: BTreeMap<&str, &SourceModelElement> = case
        .source
        .elements
        .iter()
        .map(|e| (e.id.as_str(), e))
        .collect();

    // Functions (16.6) and their copies in the Trusted_Base and Rollups.
    let mut function_null = BTreeMap::new();
    for f in v["functions"].as_array().unwrap() {
        let fid = id(f, "id");
        let input = functions[fid.as_str()];
        let null = !mapped(case, &input.span);
        function_null.insert(fid.clone(), null);
        expect(&mut bad, format!("functions {fid} span"), &f["span"], null);
        let flag = case.trust.functions[&input.id].missing_ensures;
        expect(
            &mut bad,
            format!("functions {fid} flag_reason"),
            &f["flag_reason"],
            flag.is_none(),
        );
    }
    for (section, field) in [("trusted_base", "functions"), ("rollups", "functions")] {
        for f in v[section][field].as_array().into_iter().flatten() {
            let fid = id(f, "function");
            expect(
                &mut bad,
                format!("{section} {fid} span"),
                &f["span"],
                function_null[&fid],
            );
        }
    }

    // Source_Elements (16.6) and the Trusted elements.
    let mut element_null = BTreeMap::new();
    for e in v["source_elements"].as_array().unwrap() {
        let eid = id(e, "id");
        let input = elements[eid.as_str()];
        let null = !mapped(case, &input.span);
        element_null.insert(eid.clone(), null);
        expect(&mut bad, format!("element {eid} span"), &e["span"], null);
        expect(
            &mut bad,
            format!("element {eid} owning_function"),
            &e["owning_function"],
            input.function.is_none(),
        );
        expect(
            &mut bad,
            format!("element {eid} definition_span"),
            &e["definition_span"],
            !has_definition_span(case, &input.span),
        );
    }
    for e in v["trusted_base"]["elements"].as_array().unwrap() {
        let eid = id(e, "element");
        let input = elements[eid.as_str()];
        expect(
            &mut bad,
            format!("trusted {eid} span"),
            &e["span"],
            element_null[&eid],
        );
        expect(
            &mut bad,
            format!("trusted {eid} owning_function"),
            &e["owning_function"],
            input.function.is_none(),
        );
        for u in e["covered_obligations"].as_array().into_iter().flatten() {
            let assumed = u["status"] == "assumed_necessary";
            expect(
                &mut bad,
                format!("trusted {eid} use reason"),
                &u["reason"],
                !assumed,
            );
        }
    }

    // Trusted_Base reasons, assuming attributes and items (13.1, 13.6).
    for f in v["trusted_base"]["functions"].as_array().unwrap() {
        let fid = id(f, "function");
        let t = &case.trust.functions[&functions[fid.as_str()].id];
        let cause_spans: BTreeSet<bool> = t
            .trusted_base_reasons
            .iter()
            .filter_map(|r| match r {
                verus_cov_model::source::TrustedBaseReason::UnsupportedFeature { cause } => {
                    Some(match cause {
                        verus_cov_model::source::UnsupportedCause::UnknownAttribute {
                            span,
                            ..
                        }
                        | verus_cov_model::source::UnsupportedCause::UninspectedConstruct {
                            span,
                            ..
                        } => usable(case, span),
                    })
                }
                _ => None,
            })
            .collect();
        for r in f["reasons"].as_array().unwrap() {
            if r["kind"] == "unsupported_feature" {
                let null = r["cause"]["span"].is_null();
                if !cause_spans.contains(&!null) {
                    bad.push(format!(
                        "{fid}: a cause span null={null} that no input cause gives"
                    ));
                }
            }
        }
        for a in f["assuming_attributes"].as_array().unwrap() {
            let text = a["attribute_text"].as_str().unwrap();
            let input = t
                .assuming_attributes
                .iter()
                .find(|x| x.attribute_text == text)
                .expect("an input attribute");
            expect(
                &mut bad,
                format!("{fid} attribute {text}"),
                &a["span"],
                !usable(case, &input.span),
            );
        }
    }
    for i in v["trusted_base"]["items"].as_array().unwrap() {
        let path = id(i, "rust_path");
        let input = case
            .trust
            .trusted_items
            .iter()
            .find(|x| x.rust_path == path)
            .expect("an input item");
        expect(
            &mut bad,
            format!("item {path} span"),
            &i["span"],
            !mapped(case, &input.span),
        );
    }

    // Diagnostics (20.3): a Diagnostic recorded by the driver or the analysis
    // carries the span of its cause, in a Source_File or not, and null only
    // where the cause has none. A Trust_Mapper note names a function, so its
    // span is selected like the function's (17.4-17.6) and is null where no
    // Source_File holds it.
    let input_spans: BTreeMap<&str, bool> = case
        .driver_diagnostics
        .iter()
        .chain(&case.analysis.diagnostics)
        .map(|d| (d.message(), d.span().is_some()))
        .chain(
            case.trust
                .notes
                .iter()
                .map(|n| (n.message.as_str(), usable(case, &n.span))),
        )
        .collect();
    for d in v["diagnostics"].as_array().unwrap() {
        let message = d["message"].as_str().unwrap();
        match input_spans.get(message) {
            Some(has) => expect(&mut bad, format!("diagnostic {message}"), &d["span"], !has),
            // The selector's: an unmapped element or a discarded span has no
            // usable span to point at.
            None => expect(&mut bad, format!("diagnostic {message}"), &d["span"], true),
        }
    }

    if case.result_status == ResultStatus::VerificationFailed {
        for f in v["failed_obligations"].as_array().unwrap() {
            let order = f["verus_order"].as_u64().unwrap();
            let input = case
                .failed
                .iter()
                .find(|r| u64::from(r.verus_order) == order)
                .expect("an input failure");
            expect(
                &mut bad,
                format!("failure {order} span"),
                &f["span"],
                !mapped(case, &input.span),
            );
            expect(
                &mut bad,
                format!("failure {order} definition_span"),
                &f["definition_span"],
                !has_definition_span(case, &input.span),
            );
        }
        return bad;
    }

    // Proof_Obligations (16.7).
    let a = &case.analysis;
    for o in v["obligations"].as_array().unwrap() {
        let oid = id(o, "id");
        let input = a.obligations.iter().find(|x| x.id.as_str() == oid).unwrap();
        let unsat = o["initial_check"] == "unsat";
        expect(
            &mut bad,
            format!("{oid} owning_function"),
            &o["owning_function"],
            input.owning_function.is_none(),
        );
        expect(
            &mut bad,
            format!("{oid} goal_span"),
            &o["goal_span"],
            input.goal_span.is_none(),
        );
        expect(
            &mut bad,
            format!("{oid} goal_definition_span"),
            &o["goal_definition_span"],
            input.goal_definition_span.is_none(),
        );
        expect(
            &mut bad,
            format!("{oid} pointer_width"),
            &o["pointer_width"],
            input.pointer_width.is_none(),
        );
        expect(
            &mut bad,
            format!("{oid} initial_check"),
            &o["initial_check"],
            input.initial_check.is_none(),
        );
        expect(
            &mut bad,
            format!("{oid} baseline_cost"),
            &o["baseline_cost"],
            !unsat,
        );
        expect(
            &mut bad,
            format!("{oid} initial_core"),
            &o["initial_core"],
            !unsat,
        );
        expect(
            &mut bad,
            format!("{oid} confirmation_check"),
            &o["confirmation_check"],
            input.confirmation_check.is_none(),
        );
        expect(
            &mut bad,
            format!("{oid} final_core"),
            &o["final_core"],
            input.final_core.is_none(),
        );
    }

    // Check_Records.
    let records: BTreeMap<&str, &CheckRecord> = a
        .check_records
        .iter()
        .chain(&case.precondition_checks)
        .map(|c| (c.id.as_str(), c))
        .collect();
    for c in v["check_records"].as_array().unwrap() {
        let cid = id(c, "id");
        let precondition = c["kind"] == "precondition";
        expect(
            &mut bad,
            format!("{cid} obligation"),
            &c["obligation"],
            precondition,
        );
        expect(
            &mut bad,
            format!("{cid} function"),
            &c["function"],
            !precondition,
        );
        expect(
            &mut bad,
            format!("{cid} resource_limit"),
            &c["resource_limit"],
            records[cid.as_str()].resource_limit.is_none(),
        );
    }

    // Statuses.
    for s in v["element_statuses"].as_array().unwrap() {
        let (eid, cat) = (id(s, "element"), id(s, "category"));
        let input = a
            .element_statuses
            .iter()
            .find(|x| x.element.as_str() == eid && str_of(&x.category) == cat)
            .unwrap();
        expect(
            &mut bad,
            format!("{eid} {cat} reason"),
            &s["reason"],
            !element_reason(input.status),
        );
    }
    for s in v["obligation_statuses"].as_array().unwrap() {
        let (eid, oid) = (id(s, "element"), id(s, "obligation"));
        let input = a
            .obligation_statuses
            .iter()
            .find(|x| x.element.as_str() == eid && x.obligation.as_str() == oid)
            .unwrap();
        let has_reason = matches!(input.status, ObligationStatus::Assumed { .. });
        expect(
            &mut bad,
            format!("{oid} {eid} reason"),
            &s["reason"],
            !has_reason,
        );
        expect(
            &mut bad,
            format!("{oid} {eid} supporting_check"),
            &s["supporting_check"],
            input.supporting_check.is_none(),
        );
    }

    // Coverage_Ratios: null exactly when the denominator is 0 (12.4).
    let mut scopes: Vec<(String, &Value)> =
        vec![("crate".into(), &v["rollups"]["target_crate"]["counts"])];
    for kind in ["functions", "modules"] {
        for r in v["rollups"][kind].as_array().unwrap() {
            scopes.push((r.to_string().chars().take(40).collect(), &r["counts"]));
        }
    }
    for (scope, counts) in scopes {
        for (cat, c) in counts["per_category"].as_object().unwrap() {
            let n = |k: &str| c["statuses"][k].as_u64().unwrap();
            let denominator =
                n("necessary") + n("assumed_necessary") + n("redundant") + n("unused");
            expect(
                &mut bad,
                format!("{scope} {cat} coverage_ratio"),
                &c["coverage_ratio"],
                denominator == 0,
            );
        }
    }

    // Vacuity_Warnings and Precondition_Satisfiability.
    for w in v["vacuity_warnings"].as_array().unwrap() {
        let input = case.vacuity_warnings.iter().find(|x| match x {
            VacuityWarning::UnsatisfiablePreconditions { function, .. } => {
                w["kind"] == "unsatisfiable_preconditions" && w["function"] == function.as_str()
            }
            VacuityWarning::BodyIndependentPostcondition { obligation, .. } => {
                w["kind"] == "body_independent_postcondition"
                    && w["obligation"] == obligation.as_str()
            }
        });
        match input.expect("an input warning") {
            VacuityWarning::UnsatisfiablePreconditions { requires_spans, .. } => {
                let want = requires_spans.iter().filter(|s| s.is_none()).count();
                let got = w["requires_spans"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|s| s.is_null())
                    .count();
                if want != got {
                    bad.push(format!("{w}: {got} null requires spans, {want} expected"));
                }
            }
            VacuityWarning::BodyIndependentPostcondition {
                function,
                goal_span,
                requires_clauses,
                ..
            } => {
                expect(
                    &mut bad,
                    format!("warning {} function", w["obligation"]),
                    &w["function"],
                    function.is_none(),
                );
                expect(
                    &mut bad,
                    format!("warning {} goal_span", w["obligation"]),
                    &w["goal_span"],
                    goal_span.is_none(),
                );
                for c in w["requires_clauses"].as_array().unwrap() {
                    let input = requires_clauses
                        .iter()
                        .find(|x| c["element"] == x.element.as_str())
                        .unwrap();
                    expect(
                        &mut bad,
                        format!("requires clause {}", c["element"]),
                        &c["span"],
                        input.span.is_none(),
                    );
                }
            }
        }
    }
    for p in v["precondition_satisfiability"].as_array().unwrap() {
        let fid = id(p, "function");
        let input = case
            .preconditions
            .iter()
            .find(|x| x.function().as_str() == fid)
            .unwrap();
        // Not nullable: the schema omits `check` of a not_checked result
        // rather than writing null (design, PreconditionResult).
        if p.get("check").is_some() != input.check().is_some() {
            bad.push(format!("precondition {fid}: check present is wrong: {p}"));
        }
    }
    bad
}

// ---------------------------------------------------------------------------
// The property
// ---------------------------------------------------------------------------

fn is_schema_version(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.bytes().all(|b| b.is_ascii_digit())
                && (p.len() == 1 || !p.starts_with('0'))
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn fields_are_present_and_null_exactly_as_specified(case in writer_case()) {
        let v = common::json(&common::build(&case));
        let top = v.as_object().unwrap();
        let verified = case.result_status == ResultStatus::Verified;

        // 16.2 and 16.6: both reports.
        for f in BOTH {
            prop_assert!(top.contains_key(f), "missing {}", f);
            prop_assert!(!top[f].is_null(), "{} is null", f);
        }
        prop_assert!(is_schema_version(v["schema_version"].as_str().unwrap()));
        prop_assert_eq!(
            &v["result_status"],
            if verified { "verified" } else { "verification_failed" }
        );
        let notes = v["over_approximation_notes"].as_object().unwrap();
        prop_assert!(!notes.is_empty());
        prop_assert!(notes.values().all(|n| n.as_str().is_some_and(|s| !s.is_empty())));

        // 16.7, 16.8, 16.13: the sections of one Result_Status only.
        for f in VERIFIED_ONLY {
            prop_assert_eq!(top.contains_key(f), verified, "{}", f);
        }
        prop_assert_eq!(top.contains_key("failed_obligations"), !verified);
        for e in v["trusted_base"]["elements"].as_array().unwrap() {
            prop_assert_eq!(e.get("covered_obligations").is_some(), verified, "{}", e);
        }

        // 16.14, "only": every null is at a listed position.
        let allowed: BTreeSet<&str> = NULLABLE.iter().map(|(p, _)| *p).collect();
        let mut found = Vec::new();
        nulls(&v, "", &mut found);
        let unlisted: Vec<&String> = found.iter().filter(|p| !allowed.contains(p.as_str())).collect();
        prop_assert!(unlisted.is_empty(), "null at {:?}", unlisted);

        // 16.14, "for": null exactly when the case holds.
        let bad = null_mismatches(&case, &v);
        prop_assert!(bad.is_empty(), "{:#?}", bad);
    }
}

/// Every position whose schema admits null: a `type` list with "null", or an
/// `anyOf`/`oneOf` branch of type null. `$ref`s are followed; properties of a
/// `per_category` object are written `*`.
fn schema_nullable(schema: &Value) -> BTreeSet<String> {
    fn admits_null(n: &Value) -> bool {
        n["type"]
            .as_array()
            .is_some_and(|t| t.contains(&Value::from("null")))
            || ["anyOf", "oneOf"].iter().any(|k| {
                n[*k]
                    .as_array()
                    .is_some_and(|bs| bs.iter().any(|b| b["type"] == "null"))
            })
    }
    fn walk(root: &Value, n: &Value, pattern: &str, depth: usize, out: &mut BTreeSet<String>) {
        assert!(
            depth < 64,
            "the schema nests deeper than expected at {pattern}"
        );
        if admits_null(n) {
            out.insert(pattern.to_owned());
        }
        if let Some(r) = n["$ref"].as_str() {
            let def = r.strip_prefix("#/$defs/").expect("a local $ref");
            walk(root, &root["$defs"][def], pattern, depth + 1, out);
        }
        if let Some(props) = n["properties"].as_object() {
            for (k, sub) in props {
                let k = if pattern.ends_with("/per_category") {
                    "*"
                } else {
                    k.as_str()
                };
                walk(root, sub, &format!("{pattern}/{k}"), depth + 1, out);
            }
        }
        if n["items"].is_object() {
            walk(root, &n["items"], &format!("{pattern}/[]"), depth + 1, out);
        }
        for k in ["anyOf", "oneOf", "allOf"] {
            for b in n[k].as_array().into_iter().flatten() {
                walk(root, b, pattern, depth + 1, out);
            }
        }
    }
    let mut out = BTreeSet::new();
    walk(schema, schema, "", 0, &mut out);
    out
}

/// The table of nullable positions is the schema's, no more and no less.
#[test]
fn the_table_matches_the_schema_nullability() {
    let schema: Value = serde_json::from_str(SCHEMA_TEXT).unwrap();
    let in_schema = schema_nullable(&schema);
    let in_table: BTreeSet<String> = NULLABLE.iter().map(|(p, _)| (*p).to_owned()).collect();
    let only_schema: Vec<_> = in_schema.difference(&in_table).collect();
    let only_table: Vec<_> = in_table.difference(&in_schema).collect();
    assert!(
        only_schema.is_empty() && only_table.is_empty(),
        "nullable in the schema only: {only_schema:?}; in the table only: {only_table:?}"
    );
}

/// Nullable in the schema, but never null for inputs the stages can produce:
/// a Trusted Source_Element takes its Trust_Class from its function
/// (Requirement 3), so its owner is known, and the Report_Writer refuses a
/// Trusted element without one.
const NEVER_NULL_IN_INPUTS: [&str; 1] = ["/trusted_base/elements/[]/owning_function"];

/// Every nullable position is generated both null and not null, so the
/// property checks each case of 16.14 both ways.
#[test]
fn generated_reports_exercise_every_nullable_position() {
    fn values(v: &Value, pattern: &str, out: &mut BTreeMap<String, (bool, bool)>) {
        let e = out.entry(pattern.to_owned()).or_default();
        if v.is_null() {
            e.0 = true;
        } else {
            e.1 = true;
        }
        match v {
            Value::Array(items) => items
                .iter()
                .for_each(|i| values(i, &format!("{pattern}/[]"), out)),
            Value::Object(fields) => {
                for (k, item) in fields {
                    let k = if pattern.ends_with("/per_category") {
                        "*"
                    } else {
                        k.as_str()
                    };
                    values(item, &format!("{pattern}/{k}"), out);
                }
            }
            _ => {}
        }
    }
    let mut runner = TestRunner::deterministic();
    let strategy = writer_case();
    let mut seen = BTreeMap::new();
    for _ in 0..2000 {
        let case = strategy.new_tree(&mut runner).unwrap().current();
        values(&common::json(&common::build(&case)), "", &mut seen);
    }
    let one_way: Vec<String> = NULLABLE
        .iter()
        .filter(|(p, _)| !NEVER_NULL_IN_INPUTS.contains(p))
        .filter_map(|(p, _)| match seen.get(*p) {
            Some((true, true)) => None,
            Some((null, _)) => Some(format!(
                "{p}: only {}",
                if *null { "null" } else { "non-null" }
            )),
            None => Some(format!("{p}: never")),
        })
        .collect();
    assert!(one_way.is_empty(), "{one_way:#?}");
}
