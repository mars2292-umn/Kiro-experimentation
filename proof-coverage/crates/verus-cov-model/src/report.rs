//! The Coverage_Report and its sections (task 4.5; Requirements 12, 13, 14,
//! 15, 16, 19.3, 21.4, 21.5, 21.7, 22.2, 22.3).
//!
//! These are the types that the Report_Writer serializes and the
//! Report_Parser produces. Building their contents (Rollups, the
//! Trusted_Base_Section, sort orders) is the report crate's job; this module
//! holds the values and the small helpers every producer needs.
//!
//! Serialization rules (design, Data Models):
//!
//! - Enums are lower snake case.
//! - Maps are `BTreeMap`s keyed by unit-variant enums, so keys are strings in
//!   a fixed order.
//! - `Option` fields are `null` exactly where Requirement 16.14 lists. The
//!   sections that exist for one Result_Status only are omitted, never `null`
//!   (Requirement 16.13): they carry `skip_serializing_if`.
//! - The detail of a Precondition_Satisfiability exists only for some values;
//!   absent detail is omitted, never `null`.

use crate::check::{CheckRecord, CheckResult};
use crate::defaults::TimeBudgetSetting;
use crate::diagnostic::{Diagnostic, DiagnosticKind};
use crate::ids::{CheckId, ElementId, FunctionId, ObligationId};
use crate::obligation::{
    FailedObligation, InstrumentationDivergence, ObligationCategory, ObligationKind,
    ProofObligation, category_of,
};
use crate::source::{
    AssumingAttribute, ElementKind, FunctionClass, FunctionInfo, SourceElement, TrustedBaseReason,
    TrustedItem,
};
use crate::span::{ColumnUnit, SourceSpan};
use crate::status::{
    ElementStatusEntry, ObligationStatus, ObligationStatusEntry, StatusKind, StatusReason,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ffi::OsStr;

// ---------------------------------------------------------------------------
// Top level
// ---------------------------------------------------------------------------

/// The top-level Result_Status (Requirement 16.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultStatus {
    Verified,
    VerificationFailed,
}

/// One Coverage_Report (Requirement 16).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoverageReport {
    /// MAJOR.MINOR.PATCH (Requirement 16.2); see [`is_schema_version`].
    pub schema_version: String,
    pub result_status: ResultStatus,
    /// The unit of every Source_Span column (Requirement 17.3, D-5).
    pub column_unit: ColumnUnit,
    /// The absolute Target_Crate_Root, with `/` separators (Requirement 17.8).
    pub target_crate_root: String,
    /// The fixed statements of Requirements 21.4, 21.5 and 21.7.
    pub over_approximation_notes: OverApproxNotes,
    pub run_metadata: RunMetadata,

    // Both Result_Status values (Requirement 16.6).
    pub diagnostics: Vec<Diagnostic>,
    pub trusted_base: TrustedBaseSection,
    pub functions: Vec<FunctionInfo>,
    pub source_elements: Vec<SourceElement>,

    // Result_Status verified only (Requirements 16.7, 16.8, 16.13).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub obligations: Option<Vec<ProofObligation>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instrumentation_divergences: Option<Vec<InstrumentationDivergence>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_records: Option<Vec<CheckRecord>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element_statuses: Option<Vec<ElementStatusEntry>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub obligation_statuses: Option<Vec<ObligationStatusEntry>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rollups: Option<Rollups>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vacuity_warnings: Option<Vec<VacuityWarning>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub precondition_satisfiability: Option<Vec<PreconditionResult>>,

    // Result_Status verification_failed only (Requirements 2.3, 16.13).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed_obligations: Option<Vec<FailedObligation>>,
}

impl CoverageReport {
    /// Whether each section is present exactly for the Result_Status it
    /// belongs to (Requirement 16.13), including the per-element obligation
    /// lists of the Trusted_Base_Section (Requirement 13.4).
    pub fn sections_match_result_status(&self) -> bool {
        let verified = self.result_status == ResultStatus::Verified;
        let verified_only = [
            self.obligations.is_some(),
            self.instrumentation_divergences.is_some(),
            self.check_records.is_some(),
            self.element_statuses.is_some(),
            self.obligation_statuses.is_some(),
            self.rollups.is_some(),
            self.vacuity_warnings.is_some(),
            self.precondition_satisfiability.is_some(),
        ];
        verified_only.iter().all(|&present| present == verified)
            && self
                .trusted_base
                .elements
                .iter()
                .all(|e| e.covered_obligations.is_some() == verified)
            && self.failed_obligations.is_some() != verified
    }
}

/// Whether `v` has the form MAJOR.MINOR.PATCH, each part a non-negative
/// decimal integer without leading zeros (Requirement 16.2).
pub fn is_schema_version(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.bytes().all(|b| b.is_ascii_digit())
                && (p.len() == 1 || !p.starts_with('0'))
        })
}

/// The Timing_Fields of a Coverage_Report, as JSON Pointers in which `*`
/// stands for every index of an array (Requirements 19.6, 19.8, 22.2, 22.3).
/// No other field is a Timing_Field; in particular the Time_Budget setting,
/// each Resource_Limit and each resources-consumed value are not.
pub const TIMING_FIELDS: [&str; 8] = [
    "/run_metadata/time_budget_in_effect_seconds",
    "/run_metadata/verus_wall_ms",
    "/run_metadata/total_run_ms",
    "/run_metadata/sum_initial_ms",
    "/run_metadata/sum_confirmation_ms",
    "/run_metadata/sum_shrink_ms",
    "/run_metadata/sum_precondition_ms",
    "/check_records/*/duration_ms",
];

/// Remove every Timing_Field from a serialized Coverage_Report, which is the
/// comparison of Requirement 19.5.
pub fn remove_timing_fields(report: &mut serde_json::Value) {
    fn remove(v: &mut serde_json::Value, path: &[&str]) {
        match path {
            [] => {}
            [last] => {
                if let Some(obj) = v.as_object_mut() {
                    obj.remove(*last);
                }
            }
            ["*", rest @ ..] => {
                if let Some(items) = v.as_array_mut() {
                    for item in items {
                        remove(item, rest);
                    }
                }
            }
            [key, rest @ ..] => {
                if let Some(child) = v.get_mut(*key) {
                    remove(child, rest);
                }
            }
        }
    }
    for pointer in TIMING_FIELDS {
        let path: Vec<&str> = pointer.trim_start_matches('/').split('/').collect();
        remove(report, &path);
    }
}

// ---------------------------------------------------------------------------
// Fixed statements
// ---------------------------------------------------------------------------

/// Requirement 21.4.
pub const COVERED_STATEMENT: &str = "Covered statuses (necessary and assumed_necessary) over-approximate \
the Source_Elements that the proofs depend on: a Source_Element with a Covered status may not be \
needed by the Proof_Obligation.";

/// Requirement 21.5.
pub const NECESSARY_STATEMENT: &str = "A necessary status means that the Shrink_Check returned sat \
or incomplete (Z3 gave up without refuting the query, which Verus reports as a failure) with the \
Label of that Source_Element disabled and every Label outside the Working_Core disabled; \
the Source_Element may not be needed when Labels outside the Working_Core are enabled, and after an \
incomplete result it may not be needed even when they are disabled.";

/// Requirement 21.7.
pub const NOT_COVERED_STATEMENT: &str = "Each Not_Covered Obligation_Status (redundant or unused) \
is backed by a Check_Record with result unsat in which the Label of that Source_Element was \
disabled. The Element_Status unused with Status_Reason no_hypothesis_occurrence means that no \
Obligation_Query of that Obligation_Category contains a Hypothesis attributed to that \
Source_Element. A Source_Element has a Not_Covered Element_Status for an Obligation_Category, \
including unused with no_hypothesis_occurrence, only when the Initial_Check of every \
Proof_Obligation of that Obligation_Category returned unsat.";

/// The fixed top-level statements, the same in every Coverage_Report of one
/// Schema_Version (Requirements 21.4, 21.5, 21.7). The JSON Schema document
/// states the same texts (task 17.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverApproxNotes {
    pub covered: String,
    pub necessary: String,
    pub not_covered: String,
}

impl OverApproxNotes {
    /// The statements of this Verus_Cov version.
    pub fn current() -> Self {
        Self {
            covered: COVERED_STATEMENT.to_owned(),
            necessary: NECESSARY_STATEMENT.to_owned(),
            not_covered: NOT_COVERED_STATEMENT.to_owned(),
        }
    }
}

// ---------------------------------------------------------------------------
// Run metadata
// ---------------------------------------------------------------------------

/// What a run used and how long it took (Requirements 9.4, 19.3, 19.8,
/// 22.2 to 22.4). Fields ending in `_ms`, and the Time_Budget in effect, are
/// Timing_Fields ([`TIMING_FIELDS`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunMetadata {
    pub verus_version: String,
    pub z3_version: String,
    pub verus_cov_version: String,
    /// SHA-256 of the Z3 executable used in the run, as lower-case hex.
    pub z3_sha256: String,
    /// For example `macos`, `linux` (Rust's `std::env::consts::OS`).
    pub platform_os: String,
    /// For example `aarch64`, `x86_64` (Rust's `std::env::consts::ARCH`).
    pub platform_arch: String,
    /// The user's Verus_Arguments, in their original order, each exactly
    /// (see [`RecordedArgument`]).
    pub verus_arguments: Vec<RecordedArgument>,
    /// The arguments Verus_Cov adds to the Verus command line (Spike 5),
    /// kept apart from the user's. A temporary path in them (the dep-info
    /// file, the fallback's log directory) is written as
    /// [`TEMPORARY_PATH_PLACEHOLDER`], so that two runs record the same
    /// arguments (Requirement 19.5).
    pub added_verus_arguments: Vec<RecordedArgument>,
    pub solver_seed: u32,
    pub cost_multiplier: f64,
    pub shrinking_enabled: bool,
    /// The setting, equal in two runs with the same options; not a
    /// Timing_Field (Requirements 19.3, 19.6).
    pub time_budget_setting: TimeBudgetSetting,
    /// The Time_Budget in effect in seconds; a Timing_Field (Requirement 19.8).
    pub time_budget_in_effect_seconds: f64,
    pub time_budget_exhausted: bool,
    /// The number of Assumed_Necessary Obligation_Statuses with reason
    /// budget_exhausted (Requirement 9.4).
    pub budget_exhausted_status_count: usize,
    /// Total wall-clock time of the Verus invocations (Requirement 22.2).
    pub verus_wall_ms: u64,
    /// From CLI start until the Report_Writer begins writing (22.2).
    pub total_run_ms: u64,
    /// Sums of Check_Record durations per Check kind, 0 when none ran
    /// (Requirements 22.3, 22.4).
    pub sum_initial_ms: u64,
    pub sum_confirmation_ms: u64,
    pub sum_shrink_ms: u64,
    pub sum_precondition_ms: u64,
}

/// Written in place of a temporary path in the arguments Verus_Cov adds.
pub const TEMPORARY_PATH_PLACEHOLDER: &str = "<temporary path>";

/// One command-line argument as the report records it (Requirement 19.3,
/// decided at checkpoint 3): a JSON string when the argument is valid
/// Unicode, otherwise `{"non_utf8_hex": "<bytes>"}` with the platform's
/// encoded bytes (`OsStr::as_encoded_bytes`) in lower-case hex. Both forms
/// are exact, and the object form cannot be mistaken for any string.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RecordedArgument {
    Text(String),
    NonUtf8 { non_utf8_hex: String },
}

impl RecordedArgument {
    pub fn from_os_str(arg: &OsStr) -> Self {
        match arg.to_str() {
            Some(s) => RecordedArgument::Text(s.to_owned()),
            None => RecordedArgument::NonUtf8 {
                non_utf8_hex: arg
                    .as_encoded_bytes()
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect(),
            },
        }
    }
}

// ---------------------------------------------------------------------------
// Rollups
// ---------------------------------------------------------------------------

/// Every Rollup of a verified run (Requirement 12.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rollups {
    /// One per function, sorted by function identifier.
    pub functions: Vec<FunctionRollup>,
    /// One per module, including modules with no functions, sorted by module
    /// path.
    pub modules: Vec<ModuleRollup>,
    pub target_crate: CrateRollup,
}

/// The Rollup of one function (Requirement 12.10).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FunctionRollup {
    pub function: FunctionId,
    pub rust_path: String,
    pub span: Option<SourceSpan>,
    pub counts: RollupCounts,
}

/// The Rollup of one module: the functions defined directly in it
/// (Requirement 12.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModuleRollup {
    pub module_path: String,
    pub counts: RollupCounts,
}

/// The Rollup of the Target_Crate (Requirements 12.9, 17.10, 20.4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CrateRollup {
    pub crate_name: String,
    pub counts: RollupCounts,
    /// Source_Elements with an unknown enclosing function, mapped or
    /// unmapped, per category and Element_Status: the correction term of the
    /// aggregation invariant (Requirements 12.7, 17.10). All three categories
    /// present.
    pub unknown_function_elements: BTreeMap<ObligationCategory, StatusCounts>,
    /// Diagnostics per kind, every kind present (Requirement 20.4).
    pub diagnostic_kind_counts: BTreeMap<DiagnosticKind, usize>,
}

impl CrateRollup {
    /// A crate Rollup with every count 0 and every key present.
    pub fn empty(crate_name: impl Into<String>) -> Self {
        Self {
            crate_name: crate_name.into(),
            counts: RollupCounts::empty(),
            unknown_function_elements: ObligationCategory::ALL
                .into_iter()
                .map(|c| (c, StatusCounts::default()))
                .collect(),
            diagnostic_kind_counts: DiagnosticKind::ALL.into_iter().map(|k| (k, 0)).collect(),
        }
    }
}

/// The counts every Rollup scope has (Requirements 12.3, 12.5).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RollupCounts {
    /// Source_Elements in the scope.
    pub element_count: usize,
    /// All three categories always present (Requirements 6.6, 12.3).
    pub per_category: BTreeMap<ObligationCategory, CategoryCounts>,
    /// Proof_Obligations owned by functions in the scope, all nine kinds
    /// present (Requirement 12.5).
    pub obligation_kind_counts: BTreeMap<ObligationKind, usize>,
    /// Vacuity_Warnings concerning the scope, both kinds present.
    pub vacuity_warning_counts: BTreeMap<VacuityKind, usize>,
    pub missing_ensures_count: usize,
    /// Source_Elements marked unmapped; macro_invocation_site does not count.
    pub unmapped_element_count: usize,
}

impl RollupCounts {
    /// Counts for an empty scope, with every key present.
    pub fn empty() -> Self {
        Self {
            element_count: 0,
            per_category: ObligationCategory::ALL
                .into_iter()
                .map(|c| (c, CategoryCounts::empty(c)))
                .collect(),
            obligation_kind_counts: ObligationKind::ALL.into_iter().map(|k| (k, 0)).collect(),
            vacuity_warning_counts: VacuityKind::ALL.into_iter().map(|k| (k, 0)).collect(),
            missing_ensures_count: 0,
            unmapped_element_count: 0,
        }
    }
}

/// The counts of one Obligation_Category in one Rollup.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CategoryCounts {
    /// Proof_Obligations of this category per kind: the kinds of this
    /// category only, each present (Requirement 6.6).
    pub obligation_kind_counts: BTreeMap<ObligationKind, usize>,
    pub statuses: StatusCounts,
    /// Assumed_Necessary Element_Statuses per Status_Reason, listing only
    /// reasons that occur (Requirement 12.5).
    pub assumed_reason_counts: BTreeMap<StatusReason, usize>,
    /// Null when no Source_Element is Covered or Not_Covered
    /// (Requirements 12.4, 16.14); see [`StatusCounts::coverage_ratio`].
    pub coverage_ratio: Option<f64>,
}

impl CategoryCounts {
    /// Counts for a category with no Source_Element and no Proof_Obligation.
    pub fn empty(category: ObligationCategory) -> Self {
        Self {
            obligation_kind_counts: ObligationKind::ALL
                .into_iter()
                .filter(|&k| category_of(k) == category)
                .map(|k| (k, 0))
                .collect(),
            statuses: StatusCounts::default(),
            assumed_reason_counts: BTreeMap::new(),
            coverage_ratio: None,
        }
    }
}

/// Source_Elements per Element_Status (Requirements 12.3, 12.6).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusCounts {
    pub necessary: usize,
    pub redundant: usize,
    pub assumed_necessary: usize,
    pub unused: usize,
    pub trusted: usize,
    pub not_verified: usize,
}

impl StatusCounts {
    pub fn get(&self, kind: StatusKind) -> usize {
        match kind {
            StatusKind::Necessary => self.necessary,
            StatusKind::Redundant => self.redundant,
            StatusKind::AssumedNecessary => self.assumed_necessary,
            StatusKind::Unused => self.unused,
            StatusKind::Trusted => self.trusted,
            StatusKind::NotVerified => self.not_verified,
        }
    }

    pub fn add(&mut self, kind: StatusKind, n: usize) {
        let slot = match kind {
            StatusKind::Necessary => &mut self.necessary,
            StatusKind::Redundant => &mut self.redundant,
            StatusKind::AssumedNecessary => &mut self.assumed_necessary,
            StatusKind::Unused => &mut self.unused,
            StatusKind::Trusted => &mut self.trusted,
            StatusKind::NotVerified => &mut self.not_verified,
        };
        *slot += n;
    }

    /// Add every count of `other`.
    pub fn merge(&mut self, other: &StatusCounts) {
        for k in StatusKind::ALL {
            self.add(k, other.get(k));
        }
    }

    /// The sum of the six counts: the element count of the scope under the
    /// count invariant (Requirement 12.6).
    pub fn total(&self) -> usize {
        StatusKind::ALL.iter().map(|&k| self.get(k)).sum()
    }

    pub fn covered(&self) -> usize {
        self.necessary + self.assumed_necessary
    }

    pub fn not_covered(&self) -> usize {
        self.redundant + self.unused
    }

    /// Covered / (Covered + Not_Covered), or `None` when that denominator is
    /// 0 (glossary Coverage_Ratio, Requirement 12.4). Trusted and
    /// Not_Verified are in neither count.
    pub fn coverage_ratio(&self) -> Option<f64> {
        let denominator = self.covered() + self.not_covered();
        (denominator != 0).then(|| self.covered() as f64 / denominator as f64)
    }
}

// ---------------------------------------------------------------------------
// Trusted_Base_Section
// ---------------------------------------------------------------------------

/// The Trusted_Base_Section, a top-level section outside every Rollup
/// (Requirement 13.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustedBaseSection {
    /// Each function of the Trusted_Base once, sorted by function identifier
    /// (Requirement 13.1).
    pub functions: Vec<TrustedBaseFunction>,
    /// Sorted by qualified name (Requirement 13.6).
    pub items: Vec<TrustedItem>,
    /// Source_Elements with Trust_Class Trusted, sorted by identifier
    /// (Requirements 13.4, 13.6).
    pub elements: Vec<TrustedElement>,
    /// The Target_Crate's counts: the sums over `modules` (Requirement 13.7).
    pub crate_counts: TrustedBaseCounts,
    pub crate_line_counts: TrustedBaseLineCounts,
    /// One entry per module, including all-zero ones, sorted by module path
    /// (Requirements 13.2, 13.5).
    pub modules: Vec<ModuleTrustedBase>,
}

/// One function of the Trusted_Base (Requirement 13.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustedBaseFunction {
    pub function: FunctionId,
    pub class: FunctionClass,
    pub span: Option<SourceSpan>,
    /// Every reason that applies, non-empty. An Unsupported_Feature reason
    /// carries the attribute text (3.12) or the construct's span (3.14).
    pub reasons: Vec<TrustedBaseReason>,
    /// The attributes that made the function Contains_Assume
    /// (Requirement 3.15); empty otherwise.
    pub assuming_attributes: Vec<AssumingAttribute>,
}

/// One Source_Element with Trust_Class Trusted (Requirements 13.4, 13.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustedElement {
    pub element: ElementId,
    pub kind: ElementKind,
    pub span: Option<SourceSpan>,
    pub owning_function: Option<FunctionId>,
    /// The Proof_Obligations for which the element is Necessary or
    /// Assumed_Necessary, sorted by obligation identifier; empty when there
    /// are none. Present only when the Result_Status is verified
    /// (Requirement 13.4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub covered_obligations: Option<Vec<TrustedElementUse>>,
}

/// One Covered Obligation_Status of a Trusted Source_Element
/// (Requirement 13.4): written as the obligation, the status, and the
/// Status_Reason for Assumed_Necessary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "TrustedElementUseWire", try_from = "TrustedElementUseWire")]
pub struct TrustedElementUse {
    obligation: ObligationId,
    status: ObligationStatus,
}

impl TrustedElementUse {
    /// A use, or `None` if `status` is not Covered.
    pub fn new(obligation: ObligationId, status: ObligationStatus) -> Option<Self> {
        status.is_covered().then_some(Self { obligation, status })
    }

    pub fn obligation(&self) -> &ObligationId {
        &self.obligation
    }

    pub fn status(&self) -> ObligationStatus {
        self.status
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TrustedElementUseWire {
    obligation: ObligationId,
    status: StatusKind,
    reason: Option<StatusReason>,
}

impl From<TrustedElementUse> for TrustedElementUseWire {
    fn from(u: TrustedElementUse) -> Self {
        Self {
            obligation: u.obligation,
            status: u.status.kind(),
            reason: u.status.reason(),
        }
    }
}

impl TryFrom<TrustedElementUseWire> for TrustedElementUse {
    type Error = String;

    fn try_from(w: TrustedElementUseWire) -> Result<Self, String> {
        ObligationStatus::from_parts(w.status, w.reason)
            .and_then(|s| TrustedElementUse::new(w.obligation, s))
            .ok_or_else(|| {
                format!(
                    "a Trusted element's use must be necessary or assumed_necessary with a \
                     reason, not {:?} with {:?}",
                    w.status, w.reason
                )
            })
    }
}

/// The Trusted_Base counts of one scope (Requirement 13.2).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustedBaseCounts {
    pub external_body_functions: usize,
    pub external_functions: usize,
    pub contains_assume_functions: usize,
    /// Functions in the Trusted_Base because of a Trust_Mapper
    /// Unsupported_Feature Diagnostic.
    pub unsupported_feature_functions: usize,
    /// Distinct functions in the Trusted_Base.
    pub trusted_base_functions: usize,
    /// assume statements in the bodies of Contains_Assume functions.
    pub assume_statements: usize,
    /// admit statements in the bodies of Contains_Assume functions.
    pub admit_statements: usize,
    pub trusted_elements: usize,
    pub trusted_items: usize,
}

impl TrustedBaseCounts {
    /// Add every count of `other` (the aggregation of Requirement 13.7).
    pub fn merge(&mut self, other: &TrustedBaseCounts) {
        self.external_body_functions += other.external_body_functions;
        self.external_functions += other.external_functions;
        self.contains_assume_functions += other.contains_assume_functions;
        self.unsupported_feature_functions += other.unsupported_feature_functions;
        self.trusted_base_functions += other.trusted_base_functions;
        self.assume_statements += other.assume_statements;
        self.admit_statements += other.admit_statements;
        self.trusted_elements += other.trusted_elements;
        self.trusted_items += other.trusted_items;
    }
}

/// The Trusted_Base source line counts of one scope (Requirement 13.5).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustedBaseLineCounts {
    /// Lines in the bodies of External_Body functions, each line once.
    pub external_body_lines: usize,
    /// Lines in the bodies of External functions, each line once.
    pub external_lines: usize,
    /// External_Body and External functions whose body has no span in a
    /// Source_File.
    pub bodies_without_span: usize,
}

/// The Trusted_Base counts of one module: functions defined directly in it
/// (Requirements 13.2, 13.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleTrustedBase {
    pub module_path: String,
    pub counts: TrustedBaseCounts,
    pub line_counts: TrustedBaseLineCounts,
}

// ---------------------------------------------------------------------------
// Vacuity
// ---------------------------------------------------------------------------

/// The kind of a Vacuity_Warning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VacuityKind {
    UnsatisfiablePreconditions,
    BodyIndependentPostcondition,
}

impl VacuityKind {
    pub const ALL: [VacuityKind; 2] = [
        VacuityKind::UnsatisfiablePreconditions,
        VacuityKind::BodyIndependentPostcondition,
    ];
}

/// The detail of a body_independent_postcondition warning
/// (Requirements 15.2, 15.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BodyIndependenceDetail {
    PreludeOnly,
    RequiresOnly,
}

/// A requires clause named in a body_independent_postcondition warning
/// (Requirement 15.4).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RequiresClauseRef {
    pub element: ElementId,
    pub span: Option<SourceSpan>,
}

/// A Vacuity_Warning (Requirements 14.3, 15.1, 15.4), tagged by `kind`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VacuityWarning {
    UnsatisfiablePreconditions {
        function: FunctionId,
        /// The span of every requires clause of the function, written and
        /// inherited, ordered by file path, start line, start column, with
        /// null spans last (Requirement 14.3).
        requires_spans: Vec<Option<SourceSpan>>,
        /// The Precondition_Check that returned unsat.
        check: CheckId,
    },
    BodyIndependentPostcondition {
        obligation: ObligationId,
        /// The owning function; null when unknown (Requirement 17.6).
        function: Option<FunctionId>,
        goal_span: Option<SourceSpan>,
        detail: BodyIndependenceDetail,
        /// The requires clauses whose Label is in the Final_Core or that are
        /// unlabelable in the query, sorted by element identifier.
        requires_clauses: Vec<RequiresClauseRef>,
        /// The Confirmation_Check or Shrink_Check that returned unsat with
        /// exactly the Final_Core enabled.
        check: CheckId,
    },
}

impl VacuityWarning {
    pub fn kind(&self) -> VacuityKind {
        match self {
            VacuityWarning::UnsatisfiablePreconditions { .. } => {
                VacuityKind::UnsatisfiablePreconditions
            }
            VacuityWarning::BodyIndependentPostcondition { .. } => {
                VacuityKind::BodyIndependentPostcondition
            }
        }
    }
}

/// The Check results that make a Precondition_Satisfiability unknown
/// (Requirement 14.4).
pub const PRECONDITION_UNKNOWN_RESULTS: [CheckResult; 4] = [
    CheckResult::Unknown,
    CheckResult::Incomplete,
    CheckResult::ResourceLimitExceeded,
    CheckResult::SolverError,
];

/// The Precondition_Satisfiability of one function (Requirements 14.3 to
/// 14.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PreconditionSatisfiability {
    Satisfiable,
    Unsatisfiable,
    /// Holds one of [`PRECONDITION_UNKNOWN_RESULTS`].
    Unknown {
        reason: CheckResult,
    },
    NotChecked,
}

/// The value of `satisfiability` in the report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SatisfiabilityKind {
    Satisfiable,
    Unsatisfiable,
    Unknown,
    NotChecked,
}

impl PreconditionSatisfiability {
    /// Unknown with `reason`, or `None` if `reason` cannot make it unknown.
    pub fn unknown(reason: CheckResult) -> Option<Self> {
        PRECONDITION_UNKNOWN_RESULTS
            .contains(&reason)
            .then_some(PreconditionSatisfiability::Unknown { reason })
    }

    pub fn kind(self) -> SatisfiabilityKind {
        match self {
            PreconditionSatisfiability::Satisfiable => SatisfiabilityKind::Satisfiable,
            PreconditionSatisfiability::Unsatisfiable => SatisfiabilityKind::Unsatisfiable,
            PreconditionSatisfiability::Unknown { .. } => SatisfiabilityKind::Unknown,
            PreconditionSatisfiability::NotChecked => SatisfiabilityKind::NotChecked,
        }
    }

    pub fn reason(self) -> Option<CheckResult> {
        match self {
            PreconditionSatisfiability::Unknown { reason } => Some(reason),
            _ => None,
        }
    }

    /// Whether a Precondition_Check ran, so the result names its Check_Record.
    pub fn was_checked(self) -> bool {
        self != PreconditionSatisfiability::NotChecked
    }
}

/// The Precondition_Satisfiability of one function that Requirement 14.1
/// selects (Requirement 16.8). Written flat: `function`, `satisfiability`,
/// `reason` only for unknown, and `check` (the Precondition_Check's
/// Check_Record) except for not_checked. Absent detail is omitted, not null.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "PreconditionWire", try_from = "PreconditionWire")]
pub struct PreconditionResult {
    function: FunctionId,
    satisfiability: PreconditionSatisfiability,
    check: Option<CheckId>,
}

impl PreconditionResult {
    /// A result, or `None` if `check` is given for not_checked or missing
    /// otherwise.
    pub fn new(
        function: FunctionId,
        satisfiability: PreconditionSatisfiability,
        check: Option<CheckId>,
    ) -> Option<Self> {
        (satisfiability.was_checked() == check.is_some()).then_some(Self {
            function,
            satisfiability,
            check,
        })
    }

    pub fn function(&self) -> &FunctionId {
        &self.function
    }

    pub fn satisfiability(&self) -> PreconditionSatisfiability {
        self.satisfiability
    }

    pub fn check(&self) -> Option<&CheckId> {
        self.check.as_ref()
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PreconditionWire {
    function: FunctionId,
    satisfiability: SatisfiabilityKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reason: Option<CheckResult>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    check: Option<CheckId>,
}

impl From<PreconditionResult> for PreconditionWire {
    fn from(p: PreconditionResult) -> Self {
        Self {
            function: p.function,
            satisfiability: p.satisfiability.kind(),
            reason: p.satisfiability.reason(),
            check: p.check,
        }
    }
}

impl TryFrom<PreconditionWire> for PreconditionResult {
    type Error = String;

    fn try_from(w: PreconditionWire) -> Result<Self, String> {
        let satisfiability = match (w.satisfiability, w.reason) {
            (SatisfiabilityKind::Satisfiable, None) => PreconditionSatisfiability::Satisfiable,
            (SatisfiabilityKind::Unsatisfiable, None) => PreconditionSatisfiability::Unsatisfiable,
            (SatisfiabilityKind::NotChecked, None) => PreconditionSatisfiability::NotChecked,
            (SatisfiabilityKind::Unknown, Some(r)) => PreconditionSatisfiability::unknown(r)
                .ok_or_else(|| format!("{r:?} cannot make a precondition unknown"))?,
            (k, r) => return Err(format!("satisfiability {k:?} cannot have reason {r:?}")),
        };
        let has_check = w.check.is_some();
        PreconditionResult::new(w.function, satisfiability, w.check).ok_or_else(|| {
            format!(
                "satisfiability {:?} {} a Check_Record",
                w.satisfiability,
                if has_check { "cannot have" } else { "needs" }
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::{CheckKind, CheckOutcomeData};
    use crate::defaults;
    use crate::source::TrustClass;
    use crate::span::SpanMark;
    use crate::status::ElementStatus;
    use serde_json::json;

    fn span(line: u32) -> SourceSpan {
        SourceSpan::new("src/lib.rs", line, 1, line, 10).unwrap()
    }

    fn metadata() -> RunMetadata {
        RunMetadata {
            verus_version: "0.2026.10.04.426d8b0".into(),
            z3_version: "4.16.0".into(),
            verus_cov_version: "0.1.0".into(),
            z3_sha256: "00".repeat(32),
            platform_os: "macos".into(),
            platform_arch: "aarch64".into(),
            verus_arguments: vec![
                RecordedArgument::from_os_str(OsStr::new("src/lib.rs")),
                RecordedArgument::from_os_str(OsStr::new("--crate-type=lib")),
            ],
            added_verus_arguments: vec![RecordedArgument::from_os_str(OsStr::new("--output-json"))],
            solver_seed: 0,
            cost_multiplier: 0.1 + 0.2,
            shrinking_enabled: true,
            time_budget_setting: defaults::TIME_BUDGET,
            time_budget_in_effect_seconds: 12.345_678_901_234_5,
            time_budget_exhausted: false,
            budget_exhausted_status_count: 0,
            verus_wall_ms: 2057,
            total_run_ms: 9000,
            sum_initial_ms: 10,
            sum_confirmation_ms: 11,
            sum_shrink_ms: 12,
            sum_precondition_ms: 13,
        }
    }

    fn trusted_base(verified: bool) -> TrustedBaseSection {
        TrustedBaseSection {
            functions: vec![TrustedBaseFunction {
                function: FunctionId::new("f1"),
                class: FunctionClass::ExternalBody,
                span: Some(span(1)),
                reasons: vec![TrustedBaseReason::ExternalBody],
                assuming_attributes: vec![],
            }],
            items: vec![],
            elements: vec![TrustedElement {
                element: ElementId::new("e2"),
                kind: ElementKind::EnsuresClause,
                span: None,
                owning_function: Some(FunctionId::new("f1")),
                covered_obligations: verified.then(|| {
                    vec![
                        TrustedElementUse::new(
                            ObligationId::new("o1"),
                            ObligationStatus::Necessary,
                        )
                        .unwrap(),
                    ]
                }),
            }],
            crate_counts: TrustedBaseCounts::default(),
            crate_line_counts: TrustedBaseLineCounts::default(),
            modules: vec![ModuleTrustedBase {
                module_path: "crate".into(),
                counts: TrustedBaseCounts::default(),
                line_counts: TrustedBaseLineCounts::default(),
            }],
        }
    }

    fn base(status: ResultStatus) -> CoverageReport {
        CoverageReport {
            schema_version: "2.1.0".into(),
            result_status: status,
            column_unit: defaults::COLUMN_UNIT,
            target_crate_root: "/work/crate".into(),
            over_approximation_notes: OverApproxNotes::current(),
            run_metadata: metadata(),
            diagnostics: vec![
                Diagnostic::new(DiagnosticKind::UnmappedElement, "e3 has no span", None).unwrap(),
            ],
            trusted_base: trusted_base(status == ResultStatus::Verified),
            functions: vec![FunctionInfo {
                id: FunctionId::new("f1"),
                rust_path: "crate::f".into(),
                class: FunctionClass::ExternalBody,
                span: Some(span(1)),
                span_mark: SpanMark::Direct,
                missing_ensures: false,
                flag_reason: None,
            }],
            source_elements: vec![SourceElement {
                id: ElementId::new("e2"),
                kind: ElementKind::EnsuresClause,
                owning_function: Some(FunctionId::new("f1")),
                span: None,
                span_mark: SpanMark::Unmapped,
                trust: TrustClass::Trusted,
                definition_span: None,
            }],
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

    fn verified() -> CoverageReport {
        let mut r = base(ResultStatus::Verified);
        let o1 = ObligationId::new("o1");
        let f1 = FunctionId::new("f1");
        let mut counts = RollupCounts::empty();
        counts.element_count = 1;
        let spec = counts
            .per_category
            .get_mut(&ObligationCategory::Spec)
            .unwrap();
        spec.statuses.add(StatusKind::Trusted, 1);
        spec.coverage_ratio = Some(2.0 / 3.0);
        let mut crate_rollup = CrateRollup::empty("demo");
        crate_rollup.counts = counts.clone();
        *crate_rollup
            .diagnostic_kind_counts
            .get_mut(&DiagnosticKind::UnmappedElement)
            .unwrap() = 1;
        r.obligations = Some(vec![ProofObligation::new(
            o1.clone(),
            ObligationKind::Postcondition,
            Some(f1.clone()),
            Some(span(2)),
            SpanMark::Direct,
        )]);
        r.instrumentation_divergences = Some(vec![]);
        r.check_records = Some(vec![CheckRecord::for_precondition(
            CheckId::new("c1"),
            f1.clone(),
            CheckOutcomeData {
                enabled_labels: vec![],
                result: CheckResult::Sat,
                resource_limit: None,
                resources_consumed: 5,
                duration_ms: 7,
            },
        )]);
        r.element_statuses = Some(vec![ElementStatusEntry {
            element: ElementId::new("e2"),
            category: ObligationCategory::Spec,
            status: ElementStatus::Trusted,
        }]);
        r.obligation_statuses = Some(vec![]);
        r.rollups = Some(Rollups {
            functions: vec![FunctionRollup {
                function: f1.clone(),
                rust_path: "crate::f".into(),
                span: Some(span(1)),
                counts: counts.clone(),
            }],
            modules: vec![ModuleRollup {
                module_path: "crate".into(),
                counts,
            }],
            target_crate: crate_rollup,
        });
        r.vacuity_warnings = Some(vec![VacuityWarning::BodyIndependentPostcondition {
            obligation: o1,
            function: Some(f1.clone()),
            goal_span: Some(span(2)),
            detail: BodyIndependenceDetail::PreludeOnly,
            requires_clauses: vec![],
            check: CheckId::new("c1"),
        }]);
        r.precondition_satisfiability = Some(vec![
            PreconditionResult::new(
                f1,
                PreconditionSatisfiability::Satisfiable,
                Some(CheckId::new("c1")),
            )
            .unwrap(),
        ]);
        r
    }

    fn failed() -> CoverageReport {
        let mut r = base(ResultStatus::VerificationFailed);
        r.failed_obligations = Some(vec![FailedObligation {
            span: None,
            span_mark: SpanMark::Unmapped,
            definition_span: None,
            message: "postcondition not satisfied".into(),
            verus_order: 0,
        }]);
        r
    }

    #[test]
    fn both_result_statuses_round_trip_with_exact_floats() {
        for r in [verified(), failed()] {
            assert!(r.sections_match_result_status());
            let json = serde_json::to_string(&r).unwrap();
            let back: CoverageReport = serde_json::from_str(&json).unwrap();
            assert_eq!(back, r);
            assert_eq!(
                back.run_metadata.cost_multiplier.to_bits(),
                (0.1f64 + 0.2).to_bits()
            );
        }
    }

    #[test]
    fn one_status_sections_are_omitted_not_null() {
        let v = serde_json::to_value(failed()).unwrap();
        let obj = v.as_object().unwrap();
        for key in [
            "obligations",
            "instrumentation_divergences",
            "check_records",
            "element_statuses",
            "obligation_statuses",
            "rollups",
            "vacuity_warnings",
            "precondition_satisfiability",
        ] {
            assert!(!obj.contains_key(key), "{key} present in a failed report");
        }
        assert!(obj.contains_key("failed_obligations"));
        assert!(
            !v["trusted_base"]["elements"][0]
                .as_object()
                .unwrap()
                .contains_key("covered_obligations")
        );

        let v = serde_json::to_value(verified()).unwrap();
        assert!(!v.as_object().unwrap().contains_key("failed_obligations"));
        assert_eq!(
            v["trusted_base"]["elements"][0]["covered_obligations"],
            json!([{"obligation": "o1", "status": "necessary", "reason": null}])
        );
    }

    #[test]
    fn section_presence_mismatch_is_detected() {
        let mut r = verified();
        r.rollups = None;
        assert!(!r.sections_match_result_status());
        let mut r = failed();
        r.trusted_base.elements[0].covered_obligations = Some(vec![]);
        assert!(!r.sections_match_result_status());
        let mut r = verified();
        r.failed_obligations = Some(vec![]);
        assert!(!r.sections_match_result_status());
    }

    #[test]
    fn rollup_maps_have_every_key_as_strings() {
        let v = serde_json::to_value(RollupCounts::empty()).unwrap();
        // serde_json::Value sorts object keys, so compare sets here; the
        // written order is checked on the string below.
        let keys = |p: &str| -> Vec<String> {
            let mut k: Vec<String> = v
                .pointer(p)
                .unwrap()
                .as_object()
                .unwrap()
                .keys()
                .cloned()
                .collect();
            k.sort();
            k
        };
        let sorted = |names: &[&str]| -> Vec<String> {
            let mut k: Vec<String> = names.iter().map(|s| s.to_string()).collect();
            k.sort();
            k
        };
        assert_eq!(
            keys("/per_category"),
            sorted(&["spec", "safety", "unclassified"])
        );
        assert_eq!(keys("/obligation_kind_counts").len(), 9);
        assert_eq!(
            keys("/vacuity_warning_counts"),
            sorted(&[
                "unsatisfiable_preconditions",
                "body_independent_postcondition"
            ])
        );
        assert_eq!(
            keys("/per_category/spec/obligation_kind_counts"),
            sorted(&[
                "postcondition",
                "assertion",
                "loop_invariant",
                "callee_precondition"
            ])
        );
        assert_eq!(
            keys("/per_category/safety/obligation_kind_counts"),
            sorted(&[
                "arithmetic_overflow",
                "division_by_zero",
                "bounds",
                "termination"
            ])
        );
        assert_eq!(
            keys("/per_category/unclassified/obligation_kind_counts"),
            ["unclassified"]
        );
        assert_eq!(
            v.pointer("/per_category/spec/coverage_ratio"),
            Some(&json!(null))
        );
        // The written text keeps the enum's declaration order.
        let text = serde_json::to_string(&RollupCounts::empty()).unwrap();
        let at = |k: &str| text.find(&format!("\"{k}\":{{")).unwrap();
        assert!(at("spec") < at("safety") && at("safety") < at("unclassified"));

        let c = CrateRollup::empty("demo");
        assert_eq!(c.diagnostic_kind_counts.len(), DiagnosticKind::ALL.len());
        assert_eq!(c.unknown_function_elements.len(), 3);
    }

    #[test]
    fn status_counts_and_coverage_ratio() {
        let mut s = StatusCounts::default();
        assert_eq!(s.coverage_ratio(), None);
        s.add(StatusKind::Trusted, 4);
        s.add(StatusKind::NotVerified, 1);
        assert_eq!(
            s.coverage_ratio(),
            None,
            "Trusted and Not_Verified excluded"
        );
        s.add(StatusKind::Necessary, 1);
        s.add(StatusKind::AssumedNecessary, 2);
        s.add(StatusKind::Redundant, 3);
        s.add(StatusKind::Unused, 2);
        assert_eq!(s.total(), 13);
        assert_eq!(s.coverage_ratio(), Some(3.0 / 8.0));
        let mut t = s;
        t.merge(&s);
        for k in StatusKind::ALL {
            assert_eq!(t.get(k), 2 * s.get(k));
        }
    }

    #[test]
    fn trusted_base_counts_merge_every_field() {
        let one = TrustedBaseCounts {
            external_body_functions: 1,
            external_functions: 2,
            contains_assume_functions: 3,
            unsupported_feature_functions: 4,
            trusted_base_functions: 5,
            assume_statements: 6,
            admit_statements: 7,
            trusted_elements: 8,
            trusted_items: 9,
        };
        let mut sum = one;
        sum.merge(&one);
        let v = serde_json::to_value(sum).unwrap();
        let w = serde_json::to_value(one).unwrap();
        for (k, x) in v.as_object().unwrap() {
            assert_eq!(x.as_u64().unwrap(), 2 * w[k].as_u64().unwrap(), "{k}");
        }
    }

    #[test]
    fn trusted_element_use_accepts_only_covered_statuses() {
        assert!(TrustedElementUse::new(ObligationId::new("o"), ObligationStatus::Unused).is_none());
        let bad = r#"{"obligation":"o","status":"redundant","reason":null}"#;
        assert!(serde_json::from_str::<TrustedElementUse>(bad).is_err());
        let ok = r#"{"obligation":"o","status":"assumed_necessary","reason":"budget_exhausted"}"#;
        let u: TrustedElementUse = serde_json::from_str(ok).unwrap();
        assert_eq!(
            u.status(),
            ObligationStatus::assumed(StatusReason::BudgetExhausted).unwrap()
        );
        let wrong_reason =
            r#"{"obligation":"o","status":"assumed_necessary","reason":"excluded_by_arguments"}"#;
        assert!(serde_json::from_str::<TrustedElementUse>(wrong_reason).is_err());
    }

    #[test]
    fn precondition_results_are_flat_and_checked() {
        let f = || FunctionId::new("f");
        let c = || Some(CheckId::new("c"));
        let unknown =
            PreconditionSatisfiability::unknown(CheckResult::ResourceLimitExceeded).unwrap();
        let r = PreconditionResult::new(f(), unknown, c()).unwrap();
        assert_eq!(
            serde_json::to_value(&r).unwrap(),
            json!({"function": "f", "satisfiability": "unknown",
                   "reason": "resource_limit_exceeded", "check": "c"})
        );
        let n = PreconditionResult::new(f(), PreconditionSatisfiability::NotChecked, None).unwrap();
        assert_eq!(
            serde_json::to_value(&n).unwrap(),
            json!({"function": "f", "satisfiability": "not_checked"})
        );
        for x in [r, n] {
            let back: PreconditionResult =
                serde_json::from_value(serde_json::to_value(&x).unwrap()).unwrap();
            assert_eq!(back, x);
        }

        assert!(PreconditionSatisfiability::unknown(CheckResult::Sat).is_none());
        assert!(PreconditionSatisfiability::unknown(CheckResult::Stopped).is_none());
        assert!(
            PreconditionResult::new(f(), PreconditionSatisfiability::NotChecked, c()).is_none()
        );
        assert!(
            PreconditionResult::new(f(), PreconditionSatisfiability::Satisfiable, None).is_none()
        );
        for bad in [
            json!({"function": "f", "satisfiability": "unknown", "check": "c"}),
            json!({"function": "f", "satisfiability": "unknown", "reason": "unsat", "check": "c"}),
            json!({"function": "f", "satisfiability": "satisfiable", "reason": "unknown", "check": "c"}),
            json!({"function": "f", "satisfiability": "satisfiable"}),
            json!({"function": "f", "satisfiability": "not_checked", "check": "c"}),
            json!({"function": "f", "satisfiability": "satisfiable", "check": null}),
        ] {
            assert!(
                serde_json::from_value::<PreconditionResult>(bad.clone()).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn vacuity_warnings_are_tagged_by_kind() {
        let w = VacuityWarning::UnsatisfiablePreconditions {
            function: FunctionId::new("f"),
            requires_spans: vec![Some(span(3)), None],
            check: CheckId::new("c"),
        };
        assert_eq!(w.kind(), VacuityKind::UnsatisfiablePreconditions);
        let v = serde_json::to_value(&w).unwrap();
        assert_eq!(v["kind"], json!("unsatisfiable_preconditions"));
        assert_eq!(v["requires_spans"][1], json!(null));
        assert_eq!(serde_json::from_value::<VacuityWarning>(v).unwrap(), w);
    }

    #[test]
    fn recorded_arguments_are_exact() {
        let text = RecordedArgument::from_os_str(OsStr::new("a b'\"$"));
        assert_eq!(serde_json::to_value(&text).unwrap(), json!("a b'\"$"));
        // A string that looks like the object form stays a string.
        let tricky = RecordedArgument::from_os_str(OsStr::new(r#"{"non_utf8_hex":"ff"}"#));
        let back: RecordedArgument =
            serde_json::from_value(serde_json::to_value(&tricky).unwrap()).unwrap();
        assert_eq!(back, tricky);
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            let raw = RecordedArgument::from_os_str(OsStr::from_bytes(b"a\xffb"));
            let v = serde_json::to_value(&raw).unwrap();
            assert_eq!(v, json!({"non_utf8_hex": "61ff62"}));
            assert_eq!(serde_json::from_value::<RecordedArgument>(v).unwrap(), raw);
        }
    }

    #[test]
    fn schema_version_form() {
        for ok in ["1.0.0", "0.0.0", "10.2.33"] {
            assert!(is_schema_version(ok), "{ok}");
        }
        for bad in [
            "1.0", "1.0.0.0", "01.0.0", "1.00.0", "1.0.-1", "1.0.x", "", "1..0", "v1.0.0",
        ] {
            assert!(!is_schema_version(bad), "{bad}");
        }
    }

    #[test]
    fn timing_fields_are_removed_and_nothing_else() {
        let mut a = serde_json::to_value(verified()).unwrap();
        let mut other = verified();
        let m = &mut other.run_metadata;
        m.time_budget_in_effect_seconds += 1.0;
        m.verus_wall_ms += 1;
        m.total_run_ms += 1;
        m.sum_initial_ms += 1;
        m.sum_confirmation_ms += 1;
        m.sum_shrink_ms += 1;
        m.sum_precondition_ms += 1;
        other.check_records.as_mut().unwrap()[0].duration_ms += 1;
        let mut b = serde_json::to_value(&other).unwrap();
        assert_ne!(a, b);
        remove_timing_fields(&mut a);
        remove_timing_fields(&mut b);
        assert_eq!(a, b);
        // The Time_Budget setting, resource limits and consumption stay.
        assert!(a.pointer("/run_metadata/time_budget_setting").is_some());
        assert!(a.pointer("/check_records/0/resources_consumed").is_some());
        assert!(a.pointer("/check_records/0/resource_limit").is_some());
        assert!(a.pointer("/check_records/0/duration_ms").is_none());

        // A failed report has no check_records; removal is a no-op there.
        let mut f = serde_json::to_value(failed()).unwrap();
        remove_timing_fields(&mut f);
        assert!(f.pointer("/run_metadata/total_run_ms").is_none());
    }

    #[test]
    fn check_kind_is_reachable_from_records() {
        // The verified fixture's only Check_Record is a Precondition_Check.
        let r = verified();
        assert_eq!(r.check_records.unwrap()[0].kind, CheckKind::Precondition);
    }

    #[test]
    fn fixed_statements_are_non_empty_and_distinct() {
        let n = OverApproxNotes::current();
        assert!(!n.covered.is_empty() && !n.necessary.is_empty() && !n.not_covered.is_empty());
        assert_ne!(n.covered, n.necessary);
        assert_ne!(n.necessary, n.not_covered);
        assert!(
            !n.covered.contains("  "),
            "line continuations left no double spaces"
        );
        assert!(!n.not_covered.contains("  "));
    }
}
