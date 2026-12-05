//! Unit tests for the fixed statements and schema versioning (task 17.11;
//! Requirements 16.5, 21.4, 21.5, 21.7).
//!
//! - The three fixed statements of the model equal the texts the JSON Schema
//!   document states for them, say what Requirements 21.4, 21.5 and 21.7
//!   require, and appear unchanged in reports of both Result_Status values.
//! - The published documents of Schema_Versions 1.0.0, 2.0.0, 2.1.0 and 2.2.0 are
//!   pinned by their SHA-256: a published document never changes
//!   (Requirement 16.5), so a change to a file fails here until it is made
//!   under a new Schema_Version. 2.0.0 differs from 1.0.0 exactly by the Check
//!   result `incomplete` and the necessary statement that goes with it
//!   (DECISIONS.md, 2026-12-04); 2.1.0 differs from 2.0.0 exactly by the
//!   definition spans of Goal_Elements (Requirement 17.4); 2.2.0 differs
//!   from 2.1.0 exactly by allowing a Final_Core after an unconfirmed core,
//!   which a Fallback_Pass defines (Requirement 8.15). Reports of 1.0.0,
//!   2.0.0 and 2.1.0 are still read.

mod common;

use proptest::strategy::{Strategy, ValueTree};
use proptest::test_runner::TestRunner;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use verus_cov_model::report::{
    COVERED_STATEMENT, NECESSARY_STATEMENT, NOT_COVERED_STATEMENT, OverApproxNotes, ResultStatus,
};
use verus_cov_report::schema::{
    SCHEMA_DOCUMENTS, SCHEMA_VERSION, current_schema, schema_document, schema_value,
};
use verus_cov_testkit::gen_writer::writer_case;

const SCHEMA_1_0_0: &str = include_str!("../schema/coverage-report-1.0.0.schema.json");
const SCHEMA_2_0_0: &str = include_str!("../schema/coverage-report-2.0.0.schema.json");
const SCHEMA_2_1_0: &str = include_str!("../schema/coverage-report-2.1.0.schema.json");
const SCHEMA_2_2_0: &str = include_str!("../schema/coverage-report-2.2.0.schema.json");

/// The SHA-256 of `schema/coverage-report-1.0.0.schema.json` as published
/// (`shasum -a 256` gives the same digest).
const PUBLISHED_1_0_0_SHA256: &str =
    "af5f14de0b599b4ba12e4921dc08e09b5af7c329790ea84b88a2e9a16d0bbfe3";

/// The SHA-256 of `schema/coverage-report-2.0.0.schema.json` as published.
const PUBLISHED_2_0_0_SHA256: &str =
    "ac03ad92871c9316fb769f05447833d98aa4d0597d568e87958f565f0311fcc4";

/// The SHA-256 of `schema/coverage-report-2.1.0.schema.json` as published.
const PUBLISHED_2_1_0_SHA256: &str =
    "d61e3cc0b512823959136967e941967808615d32938e21120a021a5e46353fa1";

/// The SHA-256 of `schema/coverage-report-2.2.0.schema.json` as published.
const PUBLISHED_2_2_0_SHA256: &str =
    "014469a0f5e666c455ee0f9e86bdd704d01842bd78c9c9c22fc70d18dfd2f0bb";

// ---------------------------------------------------------------------------
// Fixed statements
// ---------------------------------------------------------------------------

/// The statement texts the current schema documents, by property name.
fn documented_statements() -> Value {
    let schema: Value = serde_json::from_str(SCHEMA_2_2_0).unwrap();
    let notes = &schema["$defs"]["OverApproxNotes"];
    let props = notes["properties"].as_object().unwrap();
    json!({
        "covered": props["covered"]["const"],
        "necessary": props["necessary"]["const"],
        "not_covered": props["not_covered"]["const"],
    })
}

#[test]
fn statements_equal_the_schema_documented_texts() {
    let documented = documented_statements();
    assert_eq!(documented["covered"], json!(COVERED_STATEMENT));
    assert_eq!(documented["necessary"], json!(NECESSARY_STATEMENT));
    assert_eq!(documented["not_covered"], json!(NOT_COVERED_STATEMENT));
    assert_eq!(
        serde_json::to_value(OverApproxNotes::current()).unwrap(),
        documented
    );
}

#[test]
fn the_schema_fixes_every_statement_and_requires_them_in_every_report() {
    let schema: Value = serde_json::from_str(SCHEMA_2_2_0).unwrap();
    let notes = &schema["$defs"]["OverApproxNotes"];
    let required: Vec<&str> = notes["required"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    let props: Vec<&str> = notes["properties"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(props.len(), 3, "exactly the three statements: {props:?}");
    for p in &props {
        assert!(required.contains(p), "{p} is required");
        assert!(
            notes["properties"][p]["const"].is_string(),
            "{p} is a fixed text"
        );
    }
    assert_eq!(notes["additionalProperties"], json!(false));
    let top: Vec<&str> = schema["required"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert!(
        top.contains(&"over_approximation_notes"),
        "the statements are a required top-level field"
    );
}

/// Each statement says what its requirement asks for.
#[test]
fn statements_carry_the_required_content() {
    let checks: [(&str, &str, &[&str]); 3] = [
        (
            "21.4",
            COVERED_STATEMENT,
            &[
                "Covered statuses",
                "over-approximate",
                "the proofs depend on",
                "may not be needed by the Proof_Obligation",
            ],
        ),
        (
            "21.5",
            NECESSARY_STATEMENT,
            &[
                "necessary status",
                "Shrink_Check returned sat or incomplete",
                "which Verus reports as a failure",
                "after an incomplete result it may not be needed",
                "every Label outside the Working_Core disabled",
                "may not be needed when Labels outside the Working_Core are enabled",
            ],
        ),
        (
            "21.7",
            NOT_COVERED_STATEMENT,
            &[
                "Not_Covered Obligation_Status",
                "backed by a Check_Record with result unsat",
                "Label of that Source_Element was disabled",
                "no_hypothesis_occurrence",
                "contains a Hypothesis attributed to that Source_Element",
                "only when the Initial_Check of every Proof_Obligation of that Obligation_Category returned unsat",
            ],
        ),
    ];
    for (requirement, text, phrases) in checks {
        for phrase in phrases {
            assert!(
                text.contains(phrase),
                "the statement of Requirement {requirement} lacks {phrase:?}"
            );
        }
    }
}

/// Reports of both Result_Status values carry the documented texts.
#[test]
fn written_reports_carry_the_documented_statements() {
    let documented = documented_statements();
    let mut runner = TestRunner::deterministic();
    let strategy = writer_case();
    let mut statuses = Vec::new();
    for _ in 0..64 {
        let case = strategy.new_tree(&mut runner).unwrap().current();
        let r = common::json(&common::build(&case));
        assert_eq!(r["over_approximation_notes"], documented);
        statuses.push(case.result_status);
    }
    assert!(statuses.contains(&ResultStatus::Verified));
    assert!(statuses.contains(&ResultStatus::VerificationFailed));
}

// ---------------------------------------------------------------------------
// Schema versioning
// ---------------------------------------------------------------------------

#[test]
fn published_schemas_are_unchanged() {
    for (version, text, published) in [
        ("1.0.0", SCHEMA_1_0_0, PUBLISHED_1_0_0_SHA256),
        ("2.0.0", SCHEMA_2_0_0, PUBLISHED_2_0_0_SHA256),
        ("2.1.0", SCHEMA_2_1_0, PUBLISHED_2_1_0_SHA256),
        ("2.2.0", SCHEMA_2_2_0, PUBLISHED_2_2_0_SHA256),
    ] {
        assert_eq!(
            sha256_hex(text.as_bytes()),
            published,
            "schema {version} is published; add a new Schema_Version instead of editing it \
             (Requirement 16.5)"
        );
    }
}

#[test]
fn the_registry_holds_exactly_the_published_documents() {
    let versions: Vec<&str> = SCHEMA_DOCUMENTS.iter().map(|d| d.version).collect();
    assert_eq!(
        versions,
        ["1.0.0", "2.0.0", "2.1.0", "2.2.0"],
        "the registered Schema_Versions"
    );
    assert_eq!(SCHEMA_VERSION, "2.2.0");
    for (version, text) in [
        ("1.0.0", SCHEMA_1_0_0),
        ("2.0.0", SCHEMA_2_0_0),
        ("2.1.0", SCHEMA_2_1_0),
        ("2.2.0", SCHEMA_2_2_0),
    ] {
        let doc = schema_document(version).expect("registered");
        assert_eq!(doc.text, text, "the registry embeds the file");
        let value = schema_value(version).unwrap();
        assert_eq!(
            value["properties"]["schema_version"]["const"],
            json!(version)
        );
        assert!(
            value["$id"]
                .as_str()
                .unwrap()
                .ends_with(&format!("/coverage-report-{version}.schema.json")),
            "the document's $id names its version"
        );
    }
    assert_eq!(current_schema(), schema_document("2.2.0").unwrap());
    for other in [
        "1.0.1", "1.1.0", "2.0.1", "2.1.1", "2.2.1", "2.3.0", "3.0.0", "0.9.0", "1.0", "",
    ] {
        assert!(
            schema_document(other).is_none(),
            "{other:?} is not registered"
        );
        assert!(schema_value(other).is_none());
    }
}

/// 2.0.0 is 1.0.0 with the Check result `incomplete` (in the Check result
/// enum and as a reason of an unknown Precondition_Satisfiability), the
/// necessary statement that says what it means, and its own version and
/// `$id`; nothing else changed.
#[test]
fn schema_2_0_0_differs_from_1_0_0_only_by_incomplete() {
    let old: Value = serde_json::from_str(SCHEMA_1_0_0).unwrap();
    let mut new: Value = serde_json::from_str(SCHEMA_2_0_0).unwrap();
    let results = new["$defs"]["CheckResult"]["enum"].as_array_mut().unwrap();
    let at = results.iter().position(|v| v == "incomplete").unwrap();
    assert_eq!(
        results[at - 1],
        json!("unknown"),
        "incomplete follows unknown"
    );
    results.remove(at);
    let mut reasons = 0;
    strip_precondition_incomplete(&mut new, &mut reasons);
    assert_eq!(reasons, 1, "one Precondition_Satisfiability reason enum");
    new["$defs"]["CheckResult"]["description"] = old["$defs"]["CheckResult"]["description"].clone();
    new["$defs"]["OverApproxNotes"]["properties"]["necessary"]["const"] =
        old["$defs"]["OverApproxNotes"]["properties"]["necessary"]["const"].clone();
    new["$id"] = old["$id"].clone();
    new["title"] = old["title"].clone();
    new["properties"]["schema_version"]["const"] = json!("1.0.0");
    assert_eq!(new, old);
}

/// 2.1.0 is 2.0.0 with `goal_definition_span` on Proof_Obligations and
/// `definition_span` on Failed_Obligations, each required and nullable, and
/// its own version and `$id`; nothing else changed.
#[test]
fn schema_2_1_0_differs_from_2_0_0_only_by_goal_definition_spans() {
    let old: Value = serde_json::from_str(SCHEMA_2_0_0).unwrap();
    let mut new: Value = serde_json::from_str(SCHEMA_2_1_0).unwrap();
    let element_def = new["$defs"]["SourceElement"]["properties"]["definition_span"].clone();
    for (def, field) in [
        ("ProofObligation", "goal_definition_span"),
        ("FailedObligation", "definition_span"),
    ] {
        let d = new["$defs"][def].as_object_mut().unwrap();
        let removed = d["properties"]
            .as_object_mut()
            .unwrap()
            .remove(field)
            .unwrap_or_else(|| panic!("{def} has {field}"));
        assert_eq!(
            removed["anyOf"], element_def["anyOf"],
            "{def}.{field}: a nullable span"
        );
        assert!(
            removed["description"]
                .as_str()
                .is_some_and(|t| t.contains("Requirement 17.4")),
            "{def}.{field} cites 17.4"
        );
        let required = d["required"].as_array_mut().unwrap();
        let at = required.iter().position(|v| v == field).expect("required");
        required.remove(at);
    }
    new["$id"] = old["$id"].clone();
    new["title"] = old["title"].clone();
    new["properties"]["schema_version"]["const"] = json!("2.0.0");
    assert_eq!(new, old);
}

/// 2.2.0 is 2.1.0 with a Final_Core allowed, as an array or null, when the
/// Confirmation_Check did not return unsat (a Fallback_Pass defines it,
/// Requirement 8.15) and still null when there was no Confirmation_Check;
/// with the description of `final_core` and its own version and `$id`.
#[test]
fn schema_2_2_0_differs_from_2_1_0_only_by_the_fallback_final_core() {
    let old: Value = serde_json::from_str(SCHEMA_2_1_0).unwrap();
    let mut new: Value = serde_json::from_str(SCHEMA_2_2_0).unwrap();
    let ob = &mut new["$defs"]["ProofObligation"];
    let rule = ob["allOf"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|r| r["if"]["properties"]["confirmation_check"].is_object())
        .expect("the Final_Core rule");
    assert_eq!(
        rule["else"]["then"]["properties"]["final_core"]["type"],
        json!(["array", "null"])
    );
    assert_eq!(
        rule["else"]["else"]["properties"]["final_core"]["type"],
        json!("null")
    );
    rule["else"] = json!({"properties": {"final_core": {"type": "null"}}});
    assert!(
        ob["properties"]["final_core"]["description"]
            .as_str()
            .is_some_and(|t| t.contains("Requirement 8.15"))
    );
    ob["properties"]["final_core"]["description"] =
        old["$defs"]["ProofObligation"]["properties"]["final_core"]["description"].clone();
    new["$id"] = old["$id"].clone();
    new["title"] = old["title"].clone();
    new["properties"]["schema_version"]["const"] = json!("2.1.0");
    assert_eq!(new, old);
}

/// A 2.1.0 report is still read.
#[test]
fn a_2_1_0_report_is_still_read() {
    let mut runner = TestRunner::deterministic();
    let strategy = writer_case();
    for _ in 0..32 {
        let case = strategy.new_tree(&mut runner).unwrap().current();
        let mut r = common::json(&common::build(&case));
        r["schema_version"] = json!("2.1.0");
        let parsed = verus_cov_report::parser::parse_report(&serde_json::to_vec(&r).unwrap())
            .expect("a 2.1.0 report parses");
        assert_eq!(parsed.schema_version, "2.1.0");
    }
}

/// A report written as 2.0.0 (no definition span on any goal) is still read,
/// its goals' definition spans null.
#[test]
fn a_2_0_0_report_is_still_read() {
    let mut runner = TestRunner::deterministic();
    let strategy = writer_case();
    for _ in 0..32 {
        let case = strategy.new_tree(&mut runner).unwrap().current();
        let mut r = common::json(&common::build(&case));
        r["schema_version"] = json!("2.0.0");
        strip_goal_definition_spans(&mut r);
        let parsed = verus_cov_report::parser::parse_report(&serde_json::to_vec(&r).unwrap())
            .expect("a 2.0.0 report parses");
        assert_eq!(parsed.schema_version, "2.0.0");
        for o in parsed.obligations.iter().flatten() {
            assert_eq!(o.goal_definition_span, None);
        }
        for f in parsed.failed_obligations.iter().flatten() {
            assert_eq!(f.definition_span, None);
        }
    }
}

/// Removes the fields 2.1.0 added from a written report.
fn strip_goal_definition_spans(r: &mut Value) {
    for (list, field) in [
        ("obligations", "goal_definition_span"),
        ("failed_obligations", "definition_span"),
    ] {
        if let Some(items) = r.get_mut(list).and_then(Value::as_array_mut) {
            for o in items {
                o.as_object_mut().unwrap().remove(field);
            }
        }
    }
}

/// Removes `incomplete` from every reason enum that lists exactly the
/// results of an unknown Precondition_Satisfiability.
fn strip_precondition_incomplete(v: &mut Value, n: &mut usize) {
    match v {
        Value::Object(m) => {
            if let Some(Value::Array(e)) = m.get_mut("enum")
                && *e
                    == [
                        json!("unknown"),
                        json!("incomplete"),
                        json!("resource_limit_exceeded"),
                        json!("solver_error"),
                    ]
            {
                e.remove(1);
                *n += 1;
            }
            for (_, x) in m.iter_mut() {
                strip_precondition_incomplete(x, n);
            }
        }
        Value::Array(a) => a
            .iter_mut()
            .for_each(|x| strip_precondition_incomplete(x, n)),
        _ => {}
    }
}

/// A report written before 2.0.0 (no `incomplete` anywhere, the 1.0.0
/// statement and version, no definition spans of goals) is still read.
#[test]
fn a_1_0_0_report_is_still_read() {
    let old: Value = serde_json::from_str(SCHEMA_1_0_0).unwrap();
    let mut runner = TestRunner::deterministic();
    let strategy = writer_case();
    let mut read = 0;
    for _ in 0..64 {
        let case = strategy.new_tree(&mut runner).unwrap().current();
        let mut r = common::json(&common::build(&case));
        if r.to_string().contains("\"incomplete\"") {
            continue;
        }
        r["schema_version"] = json!("1.0.0");
        strip_goal_definition_spans(&mut r);
        r["over_approximation_notes"]["necessary"] =
            old["$defs"]["OverApproxNotes"]["properties"]["necessary"]["const"].clone();
        let parsed = verus_cov_report::parser::parse_report(&serde_json::to_vec(&r).unwrap())
            .expect("a 1.0.0 report parses");
        assert_eq!(parsed.schema_version, "1.0.0");
        read += 1;
    }
    assert!(read >= 16, "only {read} reports without incomplete");
}

/// SHA-256, lower-case hex.
fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
