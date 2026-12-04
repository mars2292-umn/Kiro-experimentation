//! Unit tests for the fixed statements and schema versioning (task 17.11;
//! Requirements 16.5, 21.4, 21.5, 21.7).
//!
//! - The three fixed statements of the model equal the texts the JSON Schema
//!   document states for them, say what Requirements 21.4, 21.5 and 21.7
//!   require, and appear unchanged in reports of both Result_Status values.
//! - The published document of Schema_Version 1.0.0 is pinned by its SHA-256:
//!   a published document never changes (Requirement 16.5), so a change to
//!   the file fails here until it is made under a new Schema_Version.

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

/// The SHA-256 of `schema/coverage-report-1.0.0.schema.json` as published
/// (`shasum -a 256` gives the same digest).
const PUBLISHED_1_0_0_SHA256: &str =
    "af5f14de0b599b4ba12e4921dc08e09b5af7c329790ea84b88a2e9a16d0bbfe3";

// ---------------------------------------------------------------------------
// Fixed statements
// ---------------------------------------------------------------------------

/// The statement texts the schema documents, by property name.
fn documented_statements() -> Value {
    let schema: Value = serde_json::from_str(SCHEMA_1_0_0).unwrap();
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
    let schema: Value = serde_json::from_str(SCHEMA_1_0_0).unwrap();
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
                "Shrink_Check returned sat",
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
fn published_schema_1_0_0_is_unchanged() {
    let digest = sha256_hex(SCHEMA_1_0_0.as_bytes());
    assert_eq!(
        digest, PUBLISHED_1_0_0_SHA256,
        "schema 1.0.0 is published; add a new Schema_Version instead of editing it \
         (Requirement 16.5)"
    );
}

#[test]
fn the_registry_holds_exactly_the_published_document() {
    let versions: Vec<&str> = SCHEMA_DOCUMENTS.iter().map(|d| d.version).collect();
    assert_eq!(versions, ["1.0.0"], "the registered Schema_Versions");
    assert_eq!(SCHEMA_VERSION, "1.0.0");
    let doc = schema_document("1.0.0").expect("1.0.0 is registered");
    assert_eq!(doc.text, SCHEMA_1_0_0, "the registry embeds the file");
    assert_eq!(current_schema(), doc);
    for other in ["1.0.1", "1.1.0", "2.0.0", "0.9.0", "1.0", ""] {
        assert!(
            schema_document(other).is_none(),
            "{other:?} is not registered"
        );
        assert!(schema_value(other).is_none());
    }
    let value = schema_value("1.0.0").unwrap();
    assert_eq!(
        value["properties"]["schema_version"]["const"],
        json!("1.0.0")
    );
    assert!(
        value["$id"]
            .as_str()
            .unwrap()
            .ends_with("/coverage-report-1.0.0.schema.json"),
        "the document's $id names its version"
    );
}

/// SHA-256, lower-case hex.
fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
