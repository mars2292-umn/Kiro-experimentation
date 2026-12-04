//! The Report_Parser (task 18.1; Requirements 16.11, 16.15).
//!
//! [`parse_report`] reads a Coverage_Report into the data model that the
//! Report_Writer serializes. It checks, in this order, and stops at the first
//! condition that fails:
//!
//! 1. the input is UTF-8 JSON;
//! 2. it has a Schema_Version (a string `schema_version` at the top level);
//! 3. the Schema_Version is one whose schema Verus_Cov has
//!    ([`crate::schema`]);
//! 4. it validates against that schema;
//! 5. it deserializes into the data model. The schema does not state every
//!    rule of the data model (for example that an Obligation_Status entry's
//!    supporting Check is null exactly where Requirement 10.9 says), so a
//!    report can pass step 4 and still fail here; that is reported as its own
//!    condition;
//! 6. its identifiers are unique and every reference resolves
//!    ([`check_integrity`]).
//!
//! On any failure it returns the error of that one condition and no value.
//! Step 5 comes before step 6 because the integrity check reads the typed
//! report.

use crate::schema;
use std::collections::BTreeSet;
use std::fmt;
use verus_cov_model::ids::{CheckId, ElementId, FunctionId, ObligationId};
use verus_cov_model::report::{CoverageReport, VacuityWarning};

/// Why a byte string is not a Coverage_Report Verus_Cov can read
/// (Requirement 16.15). Each variant names one condition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// The input is not UTF-8, or not JSON.
    NotUtf8Json { detail: String },
    /// There is no top-level `schema_version` string.
    MissingSchemaVersion,
    /// The Schema_Version is not one Verus_Cov has a schema for.
    UnknownSchemaVersion { version: String },
    /// The report does not validate against the schema of its version: the
    /// first validation error and the JSON Pointer of the value it concerns.
    SchemaInvalid { pointer: String, message: String },
    /// The report validates against the schema but does not deserialize into
    /// the data model.
    NotDataModel { detail: String },
    /// An identifier is duplicated or a reference names nothing.
    Integrity(IntegrityError),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::NotUtf8Json { detail } => write!(f, "not UTF-8 JSON: {detail}"),
            ParseError::MissingSchemaVersion => {
                write!(
                    f,
                    "no Schema_Version: the top-level schema_version string is missing"
                )
            }
            ParseError::UnknownSchemaVersion { version } => {
                write!(f, "unknown Schema_Version {version}")
            }
            ParseError::SchemaInvalid { pointer, message } => {
                let at = if pointer.is_empty() { "/" } else { pointer };
                write!(f, "does not validate against its schema at {at}: {message}")
            }
            ParseError::NotDataModel { detail } => write!(
                f,
                "validates against its schema but is not a Coverage_Report: {detail}"
            ),
            ParseError::Integrity(e) => write!(f, "identifier integrity: {e}"),
        }
    }
}

impl std::error::Error for ParseError {}

/// Read a Coverage_Report (Requirements 16.11, 16.15).
pub fn parse_report(bytes: &[u8]) -> Result<CoverageReport, ParseError> {
    let text = std::str::from_utf8(bytes).map_err(|e| ParseError::NotUtf8Json {
        detail: e.to_string(),
    })?;
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| ParseError::NotUtf8Json {
            detail: e.to_string(),
        })?;
    let version = value
        .get("schema_version")
        .and_then(serde_json::Value::as_str)
        .ok_or(ParseError::MissingSchemaVersion)?;
    let validator = schema::validator(version).ok_or_else(|| ParseError::UnknownSchemaVersion {
        version: version.to_owned(),
    })?;
    if let Some(e) = validator.iter_errors(&value).next() {
        return Err(ParseError::SchemaInvalid {
            pointer: e.instance_path().to_string(),
            message: e.to_string(),
        });
    }
    let mut value = value;
    integral_floats_as_integers(&mut value);
    let report: CoverageReport =
        serde_json::from_value(value).map_err(|e| ParseError::NotDataModel {
            detail: e.to_string(),
        })?;
    check_integrity(&report).map_err(ParseError::Integrity)?;
    Ok(report)
}

/// Writes each number with a zero fractional part, such as `2057.0`, as an
/// integer. JSON Schema counts such a number as an integer, so a report
/// that validates may have one in an integer field, which serde would
/// refuse (Requirement 16.11); a floating-point field reads an integer as
/// the same value. Numbers past the 64-bit integer range stay as they are.
fn integral_floats_as_integers(value: &mut serde_json::Value) {
    use serde_json::Value;
    const TWO_POW_63: f64 = 9_223_372_036_854_775_808.0;
    match value {
        Value::Number(n) if n.is_f64() => {
            let f = n.as_f64().unwrap_or(f64::NAN);
            if f.fract() == 0.0 {
                if (0.0..2.0 * TWO_POW_63).contains(&f) {
                    *n = (f as u64).into();
                } else if (-TWO_POW_63..0.0).contains(&f) {
                    *n = (f as i64).into();
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(integral_floats_as_integers),
        Value::Object(fields) => fields.values_mut().for_each(integral_floats_as_integers),
        _ => {}
    }
}

/// A duplicated identifier or a reference that names nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IntegrityError {
    /// Two functions, Source_Elements, Proof_Obligations or Check_Records
    /// share an identifier.
    Duplicate { what: &'static str, id: String },
    /// A reference, at `location`, to a `what` the report does not have.
    Unresolved {
        what: &'static str,
        id: String,
        location: String,
    },
}

impl fmt::Display for IntegrityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IntegrityError::Duplicate { what, id } => write!(f, "duplicate {what} identifier {id}"),
            IntegrityError::Unresolved { what, id, location } => {
                write!(
                    f,
                    "{location} names {what} {id}, which the report does not have"
                )
            }
        }
    }
}

impl std::error::Error for IntegrityError {}

/// Whether the function, Source_Element, Proof_Obligation and Check_Record
/// identifiers are unique, and every reference to one names an object of the
/// report (Requirements 16.9, 16.15). The Report_Writer runs the same check
/// on what it builds.
pub fn check_integrity(r: &CoverageReport) -> Result<(), IntegrityError> {
    let functions = unique("function", r.functions.iter().map(|f| f.id.as_str()))?;
    let elements = unique(
        "Source_Element",
        r.source_elements.iter().map(|e| e.id.as_str()),
    )?;
    let obligations = unique(
        "Proof_Obligation",
        r.obligations.iter().flatten().map(|o| o.id.as_str()),
    )?;
    let checks = unique(
        "Check_Record",
        r.check_records.iter().flatten().map(|c| c.id.as_str()),
    )?;
    let ids = Ids {
        functions,
        elements,
        obligations,
        checks,
    };

    for e in &r.source_elements {
        let at = || format!("Source_Element {}", e.id.as_str());
        ids.function_opt(e.owning_function.as_ref(), at)?;
    }
    for o in r.obligations.iter().flatten() {
        let at = || format!("Proof_Obligation {}", o.id.as_str());
        ids.function_opt(o.owning_function.as_ref(), at)?;
        for e in o.initial_core.iter().chain(o.final_core.iter()).flatten() {
            ids.element(e, at)?;
        }
    }
    for c in r.check_records.iter().flatten() {
        let at = || format!("Check_Record {}", c.id.as_str());
        ids.obligation_opt(c.obligation.as_ref(), at)?;
        ids.function_opt(c.function.as_ref(), at)?;
        for e in &c.enabled_labels {
            ids.element(e, at)?;
        }
    }
    for d in r.instrumentation_divergences.iter().flatten() {
        let at = || {
            format!(
                "the Instrumentation_Divergence of {}",
                d.obligation.as_str()
            )
        };
        ids.obligation(&d.obligation, at)?;
        ids.check(&d.initial_check, at)?;
    }
    for s in r.element_statuses.iter().flatten() {
        ids.element(&s.element, || "an Element_Status".to_owned())?;
    }
    for s in r.obligation_statuses.iter().flatten() {
        let at = || {
            format!(
                "the Obligation_Status of {} for {}",
                s.element.as_str(),
                s.obligation.as_str()
            )
        };
        ids.element(&s.element, at)?;
        ids.obligation(&s.obligation, at)?;
        if let Some(c) = &s.supporting_check {
            ids.check(c, at)?;
        }
    }
    for w in r.vacuity_warnings.iter().flatten() {
        match w {
            VacuityWarning::UnsatisfiablePreconditions {
                function, check, ..
            } => {
                let at = || {
                    format!(
                        "the unsatisfiable_preconditions warning of {}",
                        function.as_str()
                    )
                };
                ids.function(function, at)?;
                ids.check(check, at)?;
            }
            VacuityWarning::BodyIndependentPostcondition {
                obligation,
                function,
                requires_clauses,
                check,
                ..
            } => {
                let at = || {
                    format!(
                        "the body_independent_postcondition warning of {}",
                        obligation.as_str()
                    )
                };
                ids.obligation(obligation, at)?;
                ids.function_opt(function.as_ref(), at)?;
                for c in requires_clauses {
                    ids.element(&c.element, at)?;
                }
                ids.check(check, at)?;
            }
        }
    }
    for p in r.precondition_satisfiability.iter().flatten() {
        let at = || {
            format!(
                "the Precondition_Satisfiability of {}",
                p.function().as_str()
            )
        };
        ids.function(p.function(), at)?;
        if let Some(c) = p.check() {
            ids.check(c, at)?;
        }
    }
    for f in &r.trusted_base.functions {
        ids.function(&f.function, || "the Trusted_Base function list".to_owned())?;
    }
    for e in &r.trusted_base.elements {
        let at = || format!("the Trusted element {}", e.element.as_str());
        ids.element(&e.element, at)?;
        ids.function_opt(e.owning_function.as_ref(), at)?;
        for u in e.covered_obligations.iter().flatten() {
            ids.obligation(u.obligation(), at)?;
        }
    }
    if let Some(rollups) = &r.rollups {
        for f in &rollups.functions {
            ids.function(&f.function, || "the function Rollups".to_owned())?;
        }
    }
    Ok(())
}

fn unique<'a>(
    what: &'static str,
    ids: impl Iterator<Item = &'a str>,
) -> Result<BTreeSet<&'a str>, IntegrityError> {
    let mut set = BTreeSet::new();
    for id in ids {
        if !set.insert(id) {
            return Err(IntegrityError::Duplicate {
                what,
                id: id.to_owned(),
            });
        }
    }
    Ok(set)
}

/// The identifiers of a report, for resolving references.
struct Ids<'a> {
    functions: BTreeSet<&'a str>,
    elements: BTreeSet<&'a str>,
    obligations: BTreeSet<&'a str>,
    checks: BTreeSet<&'a str>,
}

impl Ids<'_> {
    fn resolve(
        set: &BTreeSet<&str>,
        what: &'static str,
        id: &str,
        at: impl FnOnce() -> String,
    ) -> Result<(), IntegrityError> {
        if set.contains(id) {
            Ok(())
        } else {
            Err(IntegrityError::Unresolved {
                what,
                id: id.to_owned(),
                location: at(),
            })
        }
    }

    fn function(&self, id: &FunctionId, at: impl FnOnce() -> String) -> Result<(), IntegrityError> {
        Self::resolve(&self.functions, "function", id.as_str(), at)
    }

    fn function_opt(
        &self,
        id: Option<&FunctionId>,
        at: impl FnOnce() -> String,
    ) -> Result<(), IntegrityError> {
        id.map_or(Ok(()), |id| self.function(id, at))
    }

    fn element(&self, id: &ElementId, at: impl FnOnce() -> String) -> Result<(), IntegrityError> {
        Self::resolve(&self.elements, "Source_Element", id.as_str(), at)
    }

    fn obligation(
        &self,
        id: &ObligationId,
        at: impl FnOnce() -> String,
    ) -> Result<(), IntegrityError> {
        Self::resolve(&self.obligations, "Proof_Obligation", id.as_str(), at)
    }

    fn obligation_opt(
        &self,
        id: Option<&ObligationId>,
        at: impl FnOnce() -> String,
    ) -> Result<(), IntegrityError> {
        id.map_or(Ok(()), |id| self.obligation(id, at))
    }

    fn check(&self, id: &CheckId, at: impl FnOnce() -> String) -> Result<(), IntegrityError> {
        Self::resolve(&self.checks, "Check_Record", id.as_str(), at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atomic::report_bytes;
    use crate::schema::fixtures;
    use proptest::prelude::*;
    use serde_json::{Value, json};
    use verus_cov_model::ids::FunctionId;
    use verus_cov_testkit::gen_report::{ReportParams, coverage_report};

    fn bytes(v: &Value) -> Vec<u8> {
        serde_json::to_vec(v).unwrap()
    }

    fn verified_value() -> Value {
        serde_json::to_value(fixtures::verified()).unwrap()
    }

    #[test]
    fn fixtures_parse_back_to_themselves() {
        for r in [
            fixtures::verified(),
            fixtures::failed(4),
            fixtures::failed(0),
        ] {
            assert_eq!(parse_report(&report_bytes(&r).unwrap()).unwrap(), r);
        }
    }

    #[test]
    fn not_utf8_json() {
        let e = parse_report(b"{\"schema_version\": \"1.0.0\xff\"}").unwrap_err();
        assert!(matches!(e, ParseError::NotUtf8Json { .. }), "{e:?}");
        let e = parse_report(b"{\"schema_version\": ").unwrap_err();
        assert!(matches!(e, ParseError::NotUtf8Json { .. }), "{e:?}");
        // A byte order mark is not JSON either.
        let mut with_bom = b"\xef\xbb\xbf".to_vec();
        with_bom.extend(report_bytes(&fixtures::verified()).unwrap());
        let e = parse_report(&with_bom).unwrap_err();
        assert!(matches!(e, ParseError::NotUtf8Json { .. }), "{e:?}");
    }

    #[test]
    fn missing_schema_version() {
        let mut v = verified_value();
        v.as_object_mut().unwrap().remove("schema_version");
        assert_eq!(
            parse_report(&bytes(&v)),
            Err(ParseError::MissingSchemaVersion)
        );
        v["schema_version"] = json!(1);
        assert_eq!(
            parse_report(&bytes(&v)),
            Err(ParseError::MissingSchemaVersion)
        );
        assert_eq!(parse_report(b"[]"), Err(ParseError::MissingSchemaVersion));
    }

    #[test]
    fn unknown_schema_version() {
        let mut v = verified_value();
        v["schema_version"] = json!("9.0.0");
        assert_eq!(
            parse_report(&bytes(&v)),
            Err(ParseError::UnknownSchemaVersion {
                version: "9.0.0".into()
            })
        );
    }

    #[test]
    fn schema_invalid_names_the_pointer() {
        let mut v = verified_value();
        v["functions"][0]["class"] = json!("half_verified");
        match parse_report(&bytes(&v)) {
            Err(ParseError::SchemaInvalid { pointer, .. }) => {
                assert_eq!(pointer, "/functions/0/class")
            }
            other => panic!("{other:?}"),
        }
        // A one-status section in a report of the other status.
        let mut v = serde_json::to_value(fixtures::failed(1)).unwrap();
        v["rollups"] = verified_value()["rollups"].clone();
        assert!(matches!(
            parse_report(&bytes(&v)),
            Err(ParseError::SchemaInvalid { .. })
        ));
    }

    #[test]
    fn schema_valid_but_not_the_data_model() {
        // A span that ends before it starts: the schema checks each number,
        // the data model also checks their order (Requirement 17.1).
        let mut v = verified_value();
        let span = &mut v["functions"][0]["span"];
        span["start_line"] = json!(9);
        span["end_line"] = json!(8);
        assert!(
            schema::validator(schema::SCHEMA_VERSION)
                .unwrap()
                .is_valid(&v)
        );
        assert!(matches!(
            parse_report(&bytes(&v)),
            Err(ParseError::NotDataModel { .. })
        ));
    }

    /// JSON Schema counts `2057.0` as an integer, so a report that writes
    /// an integer field that way validates and must parse (Requirement
    /// 16.11).
    #[test]
    fn integral_floats_in_integer_fields_parse() {
        let mut v = verified_value();
        let span = &mut v["functions"][0]["span"];
        let line = span["start_line"].as_u64().unwrap();
        span["start_line"] = json!(line as f64);
        assert!(bytes(&v).windows(2).any(|w| w == b".0"));
        assert!(
            schema::validator(schema::SCHEMA_VERSION)
                .unwrap()
                .is_valid(&v)
        );
        assert_eq!(parse_report(&bytes(&v)).unwrap(), fixtures::verified());
        // Not an integer: still refused by the schema.
        v["functions"][0]["span"]["start_line"] = json!(line as f64 + 0.5);
        assert!(matches!(
            parse_report(&bytes(&v)),
            Err(ParseError::SchemaInvalid { .. })
        ));
        let mut n = json!([2057.0, -3.0, 0.5, 1e300, -0.0]);
        integral_floats_as_integers(&mut n);
        assert_eq!(n, json!([2057, -3, 0.5, 1e300, 0]));
    }

    #[test]
    fn duplicate_identifiers() {
        let mut r = fixtures::verified();
        let first = r.functions[0].clone();
        r.functions.push(first);
        assert_eq!(
            parse_report(&report_bytes(&r).unwrap()),
            Err(ParseError::Integrity(IntegrityError::Duplicate {
                what: "function",
                id: "f1".into()
            }))
        );
        let mut r = fixtures::verified();
        let first = r.check_records.as_ref().unwrap()[0].clone();
        r.check_records.as_mut().unwrap().push(first);
        assert!(matches!(
            parse_report(&report_bytes(&r).unwrap()),
            Err(ParseError::Integrity(IntegrityError::Duplicate {
                what: "Check_Record",
                ..
            }))
        ));
    }

    #[test]
    fn unresolved_references() {
        let unresolved = |r: &CoverageReport| match parse_report(&report_bytes(r).unwrap()) {
            Err(ParseError::Integrity(IntegrityError::Unresolved { what, id, .. })) => (what, id),
            other => panic!("{other:?}"),
        };
        let mut r = fixtures::verified();
        r.source_elements[0].owning_function = Some(FunctionId::new("nowhere"));
        assert_eq!(unresolved(&r), ("function", "nowhere".into()));

        let mut r = fixtures::verified();
        r.obligations.as_mut().unwrap()[0].final_core = Some(vec![ElementId::new("e99")]);
        assert_eq!(unresolved(&r), ("Source_Element", "e99".into()));

        let mut r = fixtures::verified();
        r.instrumentation_divergences.as_mut().unwrap()[0].initial_check = CheckId::new("c99");
        assert_eq!(unresolved(&r), ("Check_Record", "c99".into()));

        let mut r = fixtures::failed(2);
        r.trusted_base.elements[0].element = ElementId::new("e98");
        assert_eq!(unresolved(&r), ("Source_Element", "e98".into()));
    }

    #[test]
    fn the_first_failing_condition_is_named() {
        // Both an unknown version and a schema violation: the version wins.
        let mut v = verified_value();
        v["schema_version"] = json!("3.0.0");
        v["functions"] = json!("not a list");
        assert!(matches!(
            parse_report(&bytes(&v)),
            Err(ParseError::UnknownSchemaVersion { .. })
        ));
        // Both a schema violation and a duplicate: the schema wins.
        let mut r = fixtures::verified();
        let first = r.functions[0].clone();
        r.functions.push(first);
        let mut v = serde_json::to_value(&r).unwrap();
        v["result_status"] = json!("maybe");
        assert!(matches!(
            parse_report(&bytes(&v)),
            Err(ParseError::SchemaInvalid { .. })
        ));
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(128))]

        /// Generated reports of both Result_Status values parse back to
        /// themselves.
        #[test]
        fn generated_reports_round_trip(r in coverage_report(ReportParams::default())) {
            let back = parse_report(&report_bytes(&r).unwrap());
            prop_assert_eq!(back, Ok(r));
        }
    }
}
