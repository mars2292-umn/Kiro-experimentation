//! The JSON Schema documents of the Coverage_Report and their registry
//! (task 17.1; Requirements 16.3, 16.5, 19.6, 20.3, 21.4, 21.5, 21.7).
//!
//! Each Schema_Version that the Report_Writer can write has one embedded
//! document under `schema/`. A published document never changes: a format
//! change gets a new Schema_Version and a new document (Requirement 16.5).
//!
//! Besides standard JSON Schema 2020-12, the documents use two annotation
//! keywords that validators ignore:
//!
//! - `x-sort-key` on every array: the order of its items (Requirement 16.10).
//! - `x-timing-field: true` on exactly the Timing_Fields (Requirement 19.6),
//!   the fields listed in `verus_cov_model::report::TIMING_FIELDS`.

/// The Schema_Version the Report_Writer writes. 2.0.0 added the Check
/// result `incomplete`, which changed the meaning of `unknown` and of the
/// Obligation_Status necessary (Requirement 16.5; DECISIONS.md, 2026-12-04).
/// 2.1.0 added the definition span of a Goal_Element (Requirement 17.4):
/// `goal_definition_span` on Proof_Obligations and `definition_span` on
/// Failed_Obligations, an addition that leaves the major number alone.
/// 2.2.0 lets a Proof_Obligation whose Confirmation_Check did not return
/// unsat have a Final_Core, which its Fallback_Pass defines (Requirement
/// 8.15); every 2.1.0 report is a valid 2.2.0 report but for the version.
pub const SCHEMA_VERSION: &str = "2.2.0";

/// One embedded JSON Schema document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SchemaDocument {
    /// The Schema_Version the document describes.
    pub version: &'static str,
    /// The document text.
    pub text: &'static str,
}

/// Every Schema_Version Verus_Cov can write or read, oldest first. Reports
/// of 1.0.0, 2.0.0 and 2.1.0 are still read: their values all exist in the data
/// model, their `schema_version` says which meanings apply, and the
/// definition spans of Goal_Elements they lack read as null.
pub const SCHEMA_DOCUMENTS: &[SchemaDocument] = &[
    SchemaDocument {
        version: "1.0.0",
        text: include_str!("../schema/coverage-report-1.0.0.schema.json"),
    },
    SchemaDocument {
        version: "2.0.0",
        text: include_str!("../schema/coverage-report-2.0.0.schema.json"),
    },
    SchemaDocument {
        version: "2.1.0",
        text: include_str!("../schema/coverage-report-2.1.0.schema.json"),
    },
    SchemaDocument {
        version: "2.2.0",
        text: include_str!("../schema/coverage-report-2.2.0.schema.json"),
    },
];

/// The document of `version`, or `None` if Verus_Cov has none
/// (Requirement 16.15).
pub fn schema_document(version: &str) -> Option<&'static SchemaDocument> {
    SCHEMA_DOCUMENTS.iter().find(|d| d.version == version)
}

/// The document of the Schema_Version the Report_Writer writes.
pub fn current_schema() -> &'static SchemaDocument {
    schema_document(SCHEMA_VERSION).expect("the current Schema_Version is registered")
}

/// The parsed document of `version`.
///
/// # Panics
/// If the embedded document is not JSON; the tests rule that out.
pub fn schema_value(version: &str) -> Option<serde_json::Value> {
    schema_document(version)
        .map(|d| serde_json::from_str(d.text).expect("embedded schema documents are valid JSON"))
}

/// A validator for reports of `version`, or `None` if Verus_Cov has no
/// document for it.
///
/// # Panics
/// If the embedded document is not a valid JSON Schema; the tests rule that
/// out.
pub fn validator(version: &str) -> Option<jsonschema::Validator> {
    schema_value(version).map(|schema| {
        jsonschema::validator_for(&schema).expect("embedded schema documents are valid schemas")
    })
}

/// Hand-built reports shared by the tests of this crate.
#[cfg(test)]
pub(crate) mod fixtures {
    use std::collections::BTreeMap;
    use std::ffi::OsStr;
    use verus_cov_model::check::{CheckKind, CheckOutcomeData, CheckRecord, CheckResult};
    use verus_cov_model::defaults::{self, TimeBudgetSetting};
    use verus_cov_model::diagnostic::{Diagnostic, DiagnosticKind};
    use verus_cov_model::ids::{CheckId, ElementId, FunctionId, ObligationId};
    use verus_cov_model::obligation::{
        FailedObligation, InstrumentationDivergence, ObligationCategory, ObligationKind,
        ProofObligation,
    };
    use verus_cov_model::report::*;
    use verus_cov_model::source::{
        ElementKind, FlagReason, FunctionClass, FunctionInfo, SourceElement, TrustClass,
        TrustedBaseReason, TrustedItem, TrustedItemKind, UnsupportedCause,
    };
    use verus_cov_model::span::{SourceSpan, SpanMark};
    use verus_cov_model::status::{
        ElementStatus, ElementStatusEntry, ObligationStatus, ObligationStatusEntry, StatusKind,
        StatusReason,
    };

    pub fn span(line: u32) -> SourceSpan {
        SourceSpan::new("src/lib.rs", line, 1, line, 10).unwrap()
    }

    fn f(id: &str) -> FunctionId {
        FunctionId::new(id)
    }
    fn e(id: &str) -> ElementId {
        ElementId::new(id)
    }
    fn o(id: &str) -> ObligationId {
        ObligationId::new(id)
    }
    fn c(id: &str) -> CheckId {
        CheckId::new(id)
    }

    fn arg(s: &str) -> RecordedArgument {
        RecordedArgument::from_os_str(OsStr::new(s))
    }

    fn metadata(setting: TimeBudgetSetting) -> RunMetadata {
        let mut verus_arguments = vec![arg("src/lib.rs"), arg("--crate-type=lib")];
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            verus_arguments.push(RecordedArgument::from_os_str(OsStr::from_bytes(b"x\xff")));
        }
        RunMetadata {
            verus_version: "0.2026.10.04.426d8b0".into(),
            z3_version: "4.16.0".into(),
            verus_cov_version: "0.1.0".into(),
            z3_sha256: "ab".repeat(32),
            platform_os: "macos".into(),
            platform_arch: "aarch64".into(),
            verus_arguments,
            added_verus_arguments: vec![
                arg("--output-json"),
                arg(&format!("--emit=dep-info={TEMPORARY_PATH_PLACEHOLDER}")),
            ],
            solver_seed: 0,
            cost_multiplier: 3.0,
            shrinking_enabled: true,
            time_budget_setting: setting,
            time_budget_in_effect_seconds: 12.5,
            time_budget_exhausted: false,
            budget_exhausted_status_count: 1,
            verus_wall_ms: 2057,
            total_run_ms: 9000,
            sum_initial_ms: 10,
            sum_confirmation_ms: 11,
            sum_shrink_ms: 12,
            sum_precondition_ms: 13,
        }
    }

    fn trusted_base(verified: bool) -> TrustedBaseSection {
        let counts = TrustedBaseCounts {
            external_body_functions: 1,
            unsupported_feature_functions: 1,
            trusted_base_functions: 1,
            trusted_elements: 1,
            trusted_items: 1,
            ..Default::default()
        };
        let line_counts = TrustedBaseLineCounts {
            external_body_lines: 4,
            ..Default::default()
        };
        TrustedBaseSection {
            functions: vec![TrustedBaseFunction {
                function: f("f2"),
                class: FunctionClass::ExternalBody,
                span: Some(span(20)),
                reasons: vec![
                    TrustedBaseReason::ExternalBody,
                    TrustedBaseReason::UnsupportedFeature {
                        cause: UnsupportedCause::UnknownAttribute {
                            attribute_text: "#[verifier::new_thing]".into(),
                            span: None,
                        },
                    },
                ],
                assuming_attributes: vec![],
            }],
            items: vec![TrustedItem {
                rust_path: "crate::LIMIT".into(),
                kind: TrustedItemKind::Constant,
                span: Some(span(30)),
                span_mark: SpanMark::Direct,
            }],
            elements: vec![TrustedElement {
                element: e("e3"),
                kind: ElementKind::EnsuresClause,
                span: Some(span(21)),
                owning_function: Some(f("f2")),
                covered_obligations: verified.then(|| {
                    vec![
                        TrustedElementUse::new(
                            o("o1"),
                            ObligationStatus::assumed(StatusReason::BudgetExhausted).unwrap(),
                        )
                        .unwrap(),
                    ]
                }),
            }],
            crate_counts: counts,
            crate_line_counts: line_counts,
            modules: vec![ModuleTrustedBase {
                module_path: "crate".into(),
                counts,
                line_counts,
            }],
        }
    }

    fn base(status: ResultStatus, setting: TimeBudgetSetting) -> CoverageReport {
        CoverageReport {
            schema_version: super::SCHEMA_VERSION.into(),
            result_status: status,
            column_unit: defaults::COLUMN_UNIT,
            target_crate_root: "/work/demo".into(),
            over_approximation_notes: OverApproxNotes::current(),
            run_metadata: metadata(setting),
            diagnostics: vec![
                Diagnostic::new(
                    DiagnosticKind::UnsupportedFeature,
                    "unknown attribute",
                    Some(span(19)),
                )
                .unwrap(),
                Diagnostic::new(DiagnosticKind::UnmappedElement, "e4 has no span", None).unwrap(),
            ],
            trusted_base: trusted_base(status == ResultStatus::Verified),
            functions: vec![
                FunctionInfo {
                    id: f("f1"),
                    rust_path: "crate::f1".into(),
                    class: FunctionClass::Verified,
                    span: Some(span(1)),
                    span_mark: SpanMark::Direct,
                    missing_ensures: true,
                    flag_reason: Some(FlagReason::NoEnsures),
                },
                FunctionInfo {
                    id: f("f2"),
                    rust_path: "crate::f2".into(),
                    class: FunctionClass::ExternalBody,
                    span: Some(span(20)),
                    span_mark: SpanMark::MacroInvocationSite,
                    missing_ensures: false,
                    flag_reason: None,
                },
            ],
            source_elements: vec![
                element(
                    "e1",
                    ElementKind::RequiresClause,
                    Some("f1"),
                    TrustClass::Checked,
                ),
                element(
                    "e2",
                    ElementKind::ExecStatement,
                    Some("f1"),
                    TrustClass::Checked,
                ),
                element(
                    "e3",
                    ElementKind::EnsuresClause,
                    Some("f2"),
                    TrustClass::Trusted,
                ),
                SourceElement {
                    span: None,
                    span_mark: SpanMark::Unmapped,
                    ..element("e4", ElementKind::ProofStatement, None, TrustClass::Checked)
                },
            ],
            obligations: None,
            instrumentation_divergences: None,
            check_records: None,
            element_statuses: None,
            obligation_statuses: None,
            rollups: None,
            vacuity_warnings: None,
            precondition_satisfiability: None,
            failed_obligations: None,
        }
    }

    fn element(
        id: &str,
        kind: ElementKind,
        owner: Option<&str>,
        trust: TrustClass,
    ) -> SourceElement {
        SourceElement {
            id: e(id),
            kind,
            owning_function: owner.map(f),
            span: Some(span(2)),
            span_mark: SpanMark::Direct,
            trust,
            definition_span: None,
        }
    }

    fn record(
        id: &str,
        kind: CheckKind,
        obligation: &str,
        labels: &[&str],
        r: CheckResult,
    ) -> CheckRecord {
        CheckRecord::for_obligation(
            c(id),
            kind,
            o(obligation),
            CheckOutcomeData {
                enabled_labels: labels.iter().map(|l| e(l)).collect(),
                result: r,
                resource_limit: Some(200_000),
                resources_consumed: 1234,
                duration_ms: 3,
            },
        )
    }

    /// Target_Crate counts: spec 1 necessary, 1 redundant, 1 trusted; safety
    /// 1 unused and 1 not_verified; unclassified 1 assumed_necessary.
    fn rollups() -> Rollups {
        let mut counts = RollupCounts::empty();
        counts.element_count = 4;
        counts.missing_ensures_count = 1;
        counts.unmapped_element_count = 1;
        *counts
            .obligation_kind_counts
            .get_mut(&ObligationKind::Postcondition)
            .unwrap() = 1;
        *counts
            .obligation_kind_counts
            .get_mut(&ObligationKind::ArithmeticOverflow)
            .unwrap() = 1;
        *counts
            .vacuity_warning_counts
            .get_mut(&VacuityKind::BodyIndependentPostcondition)
            .unwrap() = 1;
        let cat = |counts: &mut RollupCounts, c| counts.per_category.get_mut(&c).unwrap().clone();
        let mut spec = cat(&mut counts, ObligationCategory::Spec);
        spec.statuses.add(StatusKind::Necessary, 1);
        spec.statuses.add(StatusKind::Redundant, 1);
        spec.statuses.add(StatusKind::Trusted, 1);
        spec.statuses.add(StatusKind::Unused, 1);
        spec.coverage_ratio = spec.statuses.coverage_ratio();
        *spec
            .obligation_kind_counts
            .get_mut(&ObligationKind::Postcondition)
            .unwrap() = 1;
        let mut safety = cat(&mut counts, ObligationCategory::Safety);
        safety.statuses.add(StatusKind::Unused, 3);
        safety.statuses.add(StatusKind::NotVerified, 1);
        safety.coverage_ratio = safety.statuses.coverage_ratio();
        let mut unclassified = cat(&mut counts, ObligationCategory::Unclassified);
        unclassified.statuses.add(StatusKind::AssumedNecessary, 1);
        unclassified.statuses.add(StatusKind::Unused, 3);
        unclassified.assumed_reason_counts = BTreeMap::from([(StatusReason::Unknown, 1)]);
        unclassified.coverage_ratio = unclassified.statuses.coverage_ratio();
        counts.per_category.insert(ObligationCategory::Spec, spec);
        counts
            .per_category
            .insert(ObligationCategory::Safety, safety);
        counts
            .per_category
            .insert(ObligationCategory::Unclassified, unclassified);

        let mut target_crate = CrateRollup::empty("demo");
        target_crate.counts = counts.clone();
        *target_crate
            .diagnostic_kind_counts
            .get_mut(&DiagnosticKind::UnsupportedFeature)
            .unwrap() = 1;
        *target_crate
            .diagnostic_kind_counts
            .get_mut(&DiagnosticKind::UnmappedElement)
            .unwrap() = 1;
        target_crate
            .unknown_function_elements
            .get_mut(&ObligationCategory::Safety)
            .unwrap()
            .add(StatusKind::Unused, 1);
        Rollups {
            functions: vec![
                FunctionRollup {
                    function: f("f1"),
                    rust_path: "crate::f1".into(),
                    span: Some(span(1)),
                    counts: counts.clone(),
                },
                FunctionRollup {
                    function: f("f2"),
                    rust_path: "crate::f2".into(),
                    span: None,
                    counts: RollupCounts::empty(),
                },
            ],
            modules: vec![ModuleRollup {
                module_path: "crate".into(),
                counts,
            }],
            target_crate,
        }
    }

    /// A report with Result_Status verified and every section populated.
    pub fn verified() -> CoverageReport {
        let mut r = base(
            ResultStatus::Verified,
            TimeBudgetSetting::Seconds { seconds: 90.0 },
        );
        let mut o1 = ProofObligation::new(
            o("o1"),
            ObligationKind::Postcondition,
            Some(f("f1")),
            Some(span(3)),
            SpanMark::Direct,
        );
        o1.initial_check = Some(CheckResult::Unsat);
        o1.baseline_cost = Some(100);
        o1.initial_core = Some(vec![e("e1"), e("e2")]);
        o1.confirmation_check = Some(CheckResult::Unsat);
        o1.final_core = Some(vec![e("e1")]);
        let mut o2 = ProofObligation::new(
            o("o2"),
            ObligationKind::ArithmeticOverflow,
            None,
            None,
            SpanMark::Unmapped,
        );
        o2.pointer_width = Some(64);
        o2.initial_check = Some(CheckResult::Sat);
        o2.unattributed_hypotheses = 2;
        r.obligations = Some(vec![o1, o2]);
        r.instrumentation_divergences = Some(vec![InstrumentationDivergence {
            obligation: o("o2"),
            initial_check_result: CheckResult::Sat,
            initial_check: c("c3"),
        }]);
        let mut c5 = CheckRecord::for_precondition(
            c("c5"),
            f("f1"),
            CheckOutcomeData {
                enabled_labels: vec![],
                result: CheckResult::Unsat,
                resource_limit: None,
                resources_consumed: 77,
                duration_ms: 13,
            },
        );
        c5.resource_limit = None;
        r.check_records = Some(vec![
            record(
                "c1",
                CheckKind::Initial,
                "o1",
                &["e1", "e2"],
                CheckResult::Unsat,
            ),
            record(
                "c2",
                CheckKind::Confirmation,
                "o1",
                &["e1", "e2"],
                CheckResult::Unsat,
            ),
            record("c3", CheckKind::Initial, "o2", &[], CheckResult::Sat),
            record("c4", CheckKind::Shrink, "o1", &["e1"], CheckResult::Unsat),
            c5,
        ]);
        r.element_statuses = Some(vec![
            ElementStatusEntry {
                element: e("e1"),
                category: ObligationCategory::Spec,
                status: ElementStatus::Necessary,
            },
            ElementStatusEntry {
                element: e("e1"),
                category: ObligationCategory::Unclassified,
                status: ElementStatus::assumed(StatusReason::Unknown).unwrap(),
            },
            ElementStatusEntry {
                element: e("e2"),
                category: ObligationCategory::Safety,
                status: ElementStatus::NotVerified {
                    reason: Some(StatusReason::ExcludedByArguments),
                },
            },
            ElementStatusEntry {
                element: e("e4"),
                category: ObligationCategory::Safety,
                status: ElementStatus::Unused {
                    reason: Some(StatusReason::NoHypothesisOccurrence),
                },
            },
        ]);
        r.obligation_statuses = Some(vec![
            ObligationStatusEntry::new(
                e("e1"),
                o("o1"),
                ObligationStatus::Necessary,
                Some(c("c4")),
            )
            .unwrap(),
            ObligationStatusEntry::new(
                e("e2"),
                o("o1"),
                ObligationStatus::Redundant,
                Some(c("c4")),
            )
            .unwrap(),
            ObligationStatusEntry::new(
                e("e3"),
                o("o1"),
                ObligationStatus::assumed(StatusReason::BudgetExhausted).unwrap(),
                None,
            )
            .unwrap(),
        ]);
        r.rollups = Some(rollups());
        r.vacuity_warnings = Some(vec![
            VacuityWarning::UnsatisfiablePreconditions {
                function: f("f1"),
                requires_spans: vec![Some(span(1)), None],
                check: c("c5"),
            },
            VacuityWarning::BodyIndependentPostcondition {
                obligation: o("o1"),
                function: Some(f("f1")),
                goal_span: Some(span(3)),
                detail: BodyIndependenceDetail::RequiresOnly,
                requires_clauses: vec![RequiresClauseRef {
                    element: e("e1"),
                    span: Some(span(2)),
                }],
                check: c("c4"),
            },
        ]);
        r.precondition_satisfiability = Some(vec![
            PreconditionResult::new(
                f("f1"),
                PreconditionSatisfiability::Unsatisfiable,
                Some(c("c5")),
            )
            .unwrap(),
            PreconditionResult::new(f("f2"), PreconditionSatisfiability::NotChecked, None).unwrap(),
        ]);
        r
    }

    /// A report with Result_Status verification_failed and `n` failed
    /// obligations, every third with a null span.
    pub fn failed(n: u32) -> CoverageReport {
        let mut r = base(ResultStatus::VerificationFailed, defaults::TIME_BUDGET);
        r.failed_obligations = Some(
            (0..n)
                .map(|i| {
                    let mapped = i % 3 != 2;
                    FailedObligation {
                        span: mapped.then(|| span(i + 1)),
                        span_mark: if mapped {
                            SpanMark::Direct
                        } else {
                            SpanMark::Unmapped
                        },
                        definition_span: None,
                        message: "postcondition not satisfied".into(),
                        verus_order: i,
                    }
                })
                .collect(),
        );
        r
    }

    #[test]
    fn fixtures_are_consistent() {
        for r in [verified(), failed(3)] {
            assert!(r.sections_match_result_status());
            let back: CoverageReport =
                serde_json::from_value(serde_json::to_value(&r).unwrap()).unwrap();
            assert_eq!(back, r);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures;
    use super::*;
    use serde_json::{Value, json};
    use std::collections::BTreeSet;
    use verus_cov_model::diagnostic::DiagnosticKind;
    use verus_cov_model::obligation::ObligationKind;
    use verus_cov_model::report::{self, TIMING_FIELDS, is_schema_version};
    use verus_cov_model::status::StatusReason;

    fn schema() -> Value {
        schema_value(SCHEMA_VERSION).unwrap()
    }

    fn assert_valid(v: &Value) {
        let validator = validator(SCHEMA_VERSION).unwrap();
        let errors: Vec<String> = validator
            .iter_errors(v)
            .map(|e| format!("{} at {}", e, e.instance_path()))
            .collect();
        assert!(errors.is_empty(), "{errors:#?}");
    }

    fn assert_invalid(v: &Value, what: &str) {
        assert!(
            !validator(SCHEMA_VERSION).unwrap().is_valid(v),
            "{what} was accepted"
        );
    }

    #[test]
    fn registry() {
        assert_eq!(current_schema().version, SCHEMA_VERSION);
        assert!(schema_document("0.9.0").is_none());
        assert!(validator("3.0.0").is_none());
        let mut versions = BTreeSet::new();
        for d in SCHEMA_DOCUMENTS {
            assert!(is_schema_version(d.version), "{}", d.version);
            assert!(versions.insert(d.version), "{} registered twice", d.version);
            let v: Value = serde_json::from_str(d.text).unwrap();
            assert_eq!(v["properties"]["schema_version"]["const"], json!(d.version));
            assert_eq!(
                v["$schema"],
                json!("https://json-schema.org/draft/2020-12/schema")
            );
            assert!(jsonschema::validator_for(&v).is_ok());
        }
    }

    #[test]
    fn both_result_statuses_validate() {
        assert_valid(&serde_json::to_value(fixtures::verified()).unwrap());
        assert_valid(&serde_json::to_value(fixtures::failed(5)).unwrap());
        assert_valid(&serde_json::to_value(fixtures::failed(0)).unwrap());
    }

    /// Apply `edit` to a serialized fixture and expect validation to fail.
    fn rejects(verified: bool, what: &str, edit: impl FnOnce(&mut Value)) {
        let mut v = serde_json::to_value(if verified {
            fixtures::verified()
        } else {
            fixtures::failed(2)
        })
        .unwrap();
        edit(&mut v);
        assert_invalid(&v, what);
    }

    fn at<'a>(v: &'a mut Value, pointer: &str) -> &'a mut Value {
        v.pointer_mut(pointer)
            .unwrap_or_else(|| panic!("{pointer} not in the fixture"))
    }

    #[test]
    fn nulls_are_refused_where_not_allowed() {
        for pointer in [
            "/run_metadata/solver_seed",
            "/run_metadata/time_budget_setting",
            "/functions/0/class",
            "/functions/0/span_mark",
            "/source_elements/0/trust",
            "/obligations/0/kind",
            "/obligations/0/unattributed_hypotheses",
            "/check_records/0/resources_consumed",
            "/check_records/0/duration_ms",
            "/diagnostics/0/message",
            "/trusted_base/elements/0/covered_obligations",
            "/rollups/target_crate/counts/element_count",
            "/vacuity_warnings/0/check",
            "/precondition_satisfiability/0/check",
        ] {
            rejects(true, pointer, |v| *at(v, pointer) = Value::Null);
        }
        rejects(false, "failed span_mark", |v| {
            *at(v, "/failed_obligations/0/span_mark") = Value::Null
        });
    }

    #[test]
    fn unknown_keys_are_refused() {
        for pointer in [
            "",
            "/run_metadata",
            "/functions/0",
            "/obligations/0",
            "/check_records/0",
            "/rollups/target_crate/counts/per_category/spec",
            "/rollups/target_crate/diagnostic_kind_counts",
            "/trusted_base/functions/0/reasons/1/cause",
            "/vacuity_warnings/1",
            "/precondition_satisfiability/1",
            "/over_approximation_notes",
        ] {
            rejects(true, pointer, |v| {
                at(v, pointer)
                    .as_object_mut()
                    .unwrap()
                    .insert("extra".into(), json!(1));
            });
        }
    }

    #[test]
    fn bad_enum_values_are_refused() {
        for (pointer, value) in [
            ("/result_status", json!("ok")),
            ("/column_unit", json!("graphemes")),
            ("/diagnostics/0/kind", json!("warning")),
            ("/obligations/0/kind", json!("ensures")),
            ("/check_records/0/result", json!("timeout")),
            ("/element_statuses/0/status", json!("covered")),
            ("/vacuity_warnings/1/detail", json!("body_only")),
            ("/obligations/1/pointer_width", json!(16)),
            ("/run_metadata/solver_seed", json!(2_147_483_648u64)),
            ("/run_metadata/cost_multiplier", json!(0)),
            ("/run_metadata/z3_sha256", json!("ABC")),
            ("/schema_version", json!("1.0.1")),
            (
                "/over_approximation_notes/covered",
                json!("Covered statuses are exact."),
            ),
            ("/diagnostics/0/message", json!("")),
            ("/functions/0/id", json!("")),
            ("/source_elements/0/span/start_line", json!(0)),
            (
                "/run_metadata/verus_arguments/0",
                json!({"non_utf8_hex": "F"}),
            ),
        ] {
            rejects(true, pointer, |v| *at(v, pointer) = value.clone());
        }
    }

    #[test]
    fn sections_follow_the_result_status() {
        rejects(true, "verified without rollups", |v| {
            v.as_object_mut().unwrap().remove("rollups");
        });
        rejects(true, "verified with failed_obligations", |v| {
            v.as_object_mut()
                .unwrap()
                .insert("failed_obligations".into(), json!([]));
        });
        rejects(
            true,
            "verified Trusted element without its obligations",
            |v| {
                at(v, "/trusted_base/elements/0")
                    .as_object_mut()
                    .unwrap()
                    .remove("covered_obligations");
            },
        );
        rejects(true, "a null section instead of an omitted one", |v| {
            *at(v, "/vacuity_warnings") = Value::Null
        });
        rejects(false, "failed with obligations", |v| {
            v.as_object_mut()
                .unwrap()
                .insert("obligations".into(), json!([]));
        });
        rejects(false, "failed without failed_obligations", |v| {
            v.as_object_mut().unwrap().remove("failed_obligations");
        });
        rejects(false, "failed Trusted element with obligations", |v| {
            at(v, "/trusted_base/elements/0")
                .as_object_mut()
                .unwrap()
                .insert("covered_obligations".into(), json!([]));
        });
    }

    /// One edit of a serialized fixture.
    type Edit = Box<dyn FnOnce(&mut Value)>;

    #[test]
    fn field_rules_follow_requirement_16_14() {
        let cases: Vec<(&str, Edit)> = vec![
            (
                "unused obligation status with a reason",
                Box::new(|v| {
                    *at(v, "/obligation_statuses/1/status") = json!("unused");
                    *at(v, "/obligation_statuses/1/reason") = json!("unknown");
                }),
            ),
            (
                "assumed obligation status without a reason",
                Box::new(|v| {
                    *at(v, "/obligation_statuses/2/reason") = Value::Null;
                }),
            ),
            (
                "budget_exhausted with a supporting check",
                Box::new(|v| {
                    *at(v, "/obligation_statuses/2/supporting_check") = json!("c4");
                }),
            ),
            (
                "necessary without a supporting check",
                Box::new(|v| {
                    *at(v, "/obligation_statuses/0/supporting_check") = Value::Null;
                }),
            ),
            (
                "element unused with excluded_by_arguments",
                Box::new(|v| {
                    *at(v, "/element_statuses/3/reason") = json!("excluded_by_arguments");
                }),
            ),
            (
                "element trusted with a reason",
                Box::new(|v| {
                    *at(v, "/element_statuses/0/status") = json!("trusted");
                    *at(v, "/element_statuses/0/reason") = json!("unknown");
                }),
            ),
            (
                "Trusted element use that is redundant",
                Box::new(|v| {
                    *at(v, "/trusted_base/elements/0/covered_obligations/0/status") =
                        json!("redundant");
                }),
            ),
            (
                "precondition check naming an obligation",
                Box::new(|v| {
                    *at(v, "/check_records/4/obligation") = json!("o1");
                }),
            ),
            (
                "shrink check naming a function",
                Box::new(|v| {
                    *at(v, "/check_records/3/function") = json!("f1");
                }),
            ),
            (
                "flag reason without the flag",
                Box::new(|v| {
                    *at(v, "/functions/1/flag_reason") = json!("no_ensures");
                }),
            ),
            (
                "flag without a reason",
                Box::new(|v| {
                    *at(v, "/functions/0/flag_reason") = Value::Null;
                }),
            ),
            (
                "baseline cost for a sat initial check",
                Box::new(|v| {
                    *at(v, "/obligations/1/baseline_cost") = json!(5);
                }),
            ),
            (
                "no initial core for an unsat initial check",
                Box::new(|v| {
                    *at(v, "/obligations/0/initial_core") = Value::Null;
                }),
            ),
            (
                "final core without an unsat confirmation",
                Box::new(|v| {
                    *at(v, "/obligations/1/final_core") = json!([]);
                }),
            ),
            (
                "category not of the kind",
                Box::new(|v| {
                    *at(v, "/obligations/0/category") = json!("safety");
                }),
            ),
            (
                "precondition unknown without a reason",
                Box::new(|v| {
                    *at(v, "/precondition_satisfiability/0/satisfiability") = json!("unknown");
                }),
            ),
            (
                "precondition reason sat",
                Box::new(|v| {
                    *at(v, "/precondition_satisfiability/0/satisfiability") = json!("unknown");
                    at(v, "/precondition_satisfiability/0")
                        .as_object_mut()
                        .unwrap()
                        .insert("reason".into(), json!("sat"));
                }),
            ),
            (
                "not_checked with a check",
                Box::new(|v| {
                    at(v, "/precondition_satisfiability/1")
                        .as_object_mut()
                        .unwrap()
                        .insert("check".into(), json!("c5"));
                }),
            ),
            (
                "assumed reason count of 0",
                Box::new(|v| {
                    *at(
                        v,
                        "/rollups/target_crate/counts/per_category/unclassified/assumed_reason_counts/unknown",
                    ) = json!(0);
                }),
            ),
            (
                "assumed reason count for no_hypothesis_occurrence",
                Box::new(|v| {
                    at(v, "/rollups/target_crate/counts/per_category/unclassified/assumed_reason_counts")
                    .as_object_mut()
                    .unwrap()
                    .insert("no_hypothesis_occurrence".into(), json!(1));
                }),
            ),
            (
                "a spec kind count in the safety group",
                Box::new(|v| {
                    at(
                        v,
                        "/rollups/target_crate/counts/per_category/safety/obligation_kind_counts",
                    )
                    .as_object_mut()
                    .unwrap()
                    .insert("postcondition".into(), json!(0));
                }),
            ),
            (
                "a missing diagnostic kind count",
                Box::new(|v| {
                    at(v, "/rollups/target_crate/diagnostic_kind_counts")
                        .as_object_mut()
                        .unwrap()
                        .remove("spec_alias");
                }),
            ),
            (
                "coverage ratio above 1",
                Box::new(|v| {
                    *at(
                        v,
                        "/rollups/target_crate/counts/per_category/spec/coverage_ratio",
                    ) = json!(1.5);
                }),
            ),
            (
                "an empty reasons list",
                Box::new(|v| {
                    *at(v, "/trusted_base/functions/0/reasons") = json!([]);
                }),
            ),
        ];
        for (what, edit) in cases {
            rejects(true, what, edit);
        }
    }

    #[test]
    fn statements_equal_the_model_constants() {
        let s = schema();
        let notes = &s["$defs"]["OverApproxNotes"]["properties"];
        assert_eq!(notes["covered"]["const"], json!(report::COVERED_STATEMENT));
        assert_eq!(
            notes["necessary"]["const"],
            json!(report::NECESSARY_STATEMENT)
        );
        assert_eq!(
            notes["not_covered"]["const"],
            json!(report::NOT_COVERED_STATEMENT)
        );
    }

    fn names<T: serde::Serialize>(all: &[T]) -> Vec<Value> {
        all.iter()
            .map(|x| serde_json::to_value(x).unwrap())
            .collect()
    }

    #[test]
    fn enumerations_equal_the_model_enums() {
        let s = schema();
        let defs = &s["$defs"];
        assert_eq!(
            defs["DiagnosticKind"]["enum"],
            json!(names(&DiagnosticKind::ALL))
        );
        assert_eq!(
            defs["ObligationKind"]["enum"],
            json!(names(&ObligationKind::ALL))
        );
        let assumed: Vec<StatusReason> = StatusReason::ALL
            .into_iter()
            .filter(|r| r.is_assumed_reason())
            .collect();
        assert_eq!(
            defs["ObligationStatusEntry"]["properties"]["reason"]["enum"],
            json!(
                names(&assumed)
                    .into_iter()
                    .chain([Value::Null])
                    .collect::<Vec<_>>()
            )
        );
        assert_eq!(
            defs["ElementStatusEntry"]["properties"]["reason"]["enum"],
            json!(
                names(&StatusReason::ALL)
                    .into_iter()
                    .chain([Value::Null])
                    .collect::<Vec<_>>()
            )
        );
        assert_eq!(
            defs["CrateRollup"]["properties"]["diagnostic_kind_counts"]["required"],
            json!(names(&DiagnosticKind::ALL))
        );
    }

    /// Visit every subschema that describes a value, skipping the
    /// conditional parts (`if`, `then`, `else`, `not`, `allOf`), which only
    /// constrain values already described.
    fn visit(node: &Value, f: &mut dyn FnMut(&Value, bool)) {
        let Some(obj) = node.as_object() else { return };
        for (key, child) in obj {
            match key.as_str() {
                "properties" | "$defs" => {
                    for v in child.as_object().unwrap().values() {
                        f(v, true);
                        visit(v, f);
                    }
                }
                "oneOf" => {
                    for v in child.as_array().unwrap() {
                        f(v, true);
                        visit(v, f);
                    }
                }
                "anyOf" => {
                    for v in child.as_array().unwrap() {
                        visit(v, f);
                    }
                }
                "items" | "additionalProperties" if child.is_object() => {
                    f(child, false);
                    visit(child, f);
                }
                _ => {}
            }
        }
    }

    #[test]
    fn every_field_is_typed_and_described_and_every_array_has_a_sort_key() {
        let s = schema();
        f_check(&s, true);
        visit(&s, &mut |node, is_field| f_check(node, is_field));
    }

    fn f_check(node: &Value, is_field: bool) {
        let o = node.as_object().unwrap();
        if is_field {
            let d = o.get("description").and_then(Value::as_str).unwrap_or("");
            assert!(!d.trim().is_empty(), "no description: {node}");
            assert!(
                ["type", "$ref", "anyOf", "oneOf"]
                    .iter()
                    .any(|k| o.contains_key(*k)),
                "no type: {node}"
            );
        }
        let is_array = match o.get("type") {
            Some(Value::String(t)) => t == "array",
            Some(Value::Array(ts)) => ts.contains(&json!("array")),
            _ => false,
        };
        if is_array {
            let key = o.get("x-sort-key").and_then(Value::as_str).unwrap_or("");
            assert!(!key.trim().is_empty(), "array without x-sort-key: {node}");
        }
        if o.get("type") == Some(&json!("object")) && o.contains_key("properties") {
            assert_eq!(o.get("additionalProperties"), Some(&json!(false)), "{node}");
        }
    }

    /// Every instance path the schema describes, as a JSON Pointer with `*`
    /// for array items, with the subschemas at that path.
    fn paths(schema: &Value) -> Vec<(String, Value)> {
        fn walk(defs: &Value, node: &Value, path: &str, out: &mut Vec<(String, Value)>) {
            if let Some(r) = node.get("$ref").and_then(Value::as_str) {
                let name = r.strip_prefix("#/$defs/").unwrap();
                walk(defs, &defs[name], path, out);
            }
            out.push((path.to_owned(), node.clone()));
            for key in ["anyOf", "oneOf"] {
                if let Some(branches) = node.get(key).and_then(Value::as_array) {
                    for b in branches {
                        walk(defs, b, path, out);
                    }
                }
            }
            if let Some(props) = node.get("properties").and_then(Value::as_object) {
                for (k, v) in props {
                    walk(defs, v, &format!("{path}/{k}"), out);
                }
            }
            if let Some(items) = node.get("items").filter(|i| i.is_object()) {
                walk(defs, items, &format!("{path}/*"), out);
            }
        }
        let mut out = Vec::new();
        walk(&schema["$defs"], schema, "", &mut out);
        out
    }

    #[test]
    fn timing_fields_are_exactly_the_model_list() {
        let marked: BTreeSet<String> = paths(&schema())
            .into_iter()
            .filter(|(_, n)| n.get("x-timing-field") == Some(&json!(true)))
            .map(|(p, _)| p)
            .collect();
        let expected: BTreeSet<String> = TIMING_FIELDS.iter().map(|s| s.to_string()).collect();
        assert_eq!(marked, expected);
    }

    #[test]
    fn nullable_fields_are_exactly_those_of_requirement_16_14() {
        let nullable: BTreeSet<String> = paths(&schema())
            .into_iter()
            .filter(|(_, n)| match n.get("type") {
                Some(Value::String(t)) => t == "null",
                Some(Value::Array(ts)) => ts.contains(&json!("null")),
                _ => false,
            })
            .map(|(p, _)| p)
            .collect();
        let mut expected: BTreeSet<String> = [
            // Diagnostics with no cause span (20.3).
            "/diagnostics/*/span",
            // Spans and owners that Requirement 17 reports as null or unknown.
            "/functions/*/span",
            "/source_elements/*/span",
            "/source_elements/*/owning_function",
            "/obligations/*/goal_span",
            "/obligations/*/owning_function",
            "/trusted_base/functions/*/span",
            "/trusted_base/functions/*/reasons/*/cause/span",
            "/trusted_base/functions/*/assuming_attributes/*/span",
            "/trusted_base/items/*/span",
            "/trusted_base/elements/*/span",
            "/trusted_base/elements/*/owning_function",
            "/rollups/functions/*/span",
            "/vacuity_warnings/*/requires_spans/*",
            "/vacuity_warnings/*/function",
            "/vacuity_warnings/*/goal_span",
            "/vacuity_warnings/*/requires_clauses/*/span",
            "/failed_obligations/*/span",
            // Definition spans (17.4).
            "/source_elements/*/definition_span",
            "/obligations/*/goal_definition_span",
            "/failed_obligations/*/definition_span",
            // Flag_Reason and Status_Reasons not assigned.
            "/functions/*/flag_reason",
            "/element_statuses/*/reason",
            "/obligation_statuses/*/reason",
            "/trusted_base/elements/*/covered_obligations/*/reason",
            // Checks that did not run, cores and costs.
            "/obligations/*/pointer_width",
            "/obligations/*/initial_check",
            "/obligations/*/baseline_cost",
            "/obligations/*/initial_core",
            "/obligations/*/confirmation_check",
            "/obligations/*/final_core",
            // Check_Record subjects and limits.
            "/check_records/*/obligation",
            "/check_records/*/function",
            "/check_records/*/resource_limit",
            // Supporting checks (10.9).
            "/obligation_statuses/*/supporting_check",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        for scope in [
            "/rollups/functions/*",
            "/rollups/modules/*",
            "/rollups/target_crate",
        ] {
            for cat in ["spec", "safety", "unclassified"] {
                expected.insert(format!("{scope}/counts/per_category/{cat}/coverage_ratio"));
            }
        }
        assert_eq!(nullable, expected);
    }
}
