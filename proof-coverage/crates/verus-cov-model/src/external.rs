//! Uses of the Tracked_Crates' ensures clauses (Requirement 27).
//!
//! A run that tracks other crates records, apart from everything else in the
//! Coverage_Report, which ensures clauses of those crates' functions the
//! Target_Crate's proofs use. `cargo verus-cov` combines these sections of
//! the reports of a workspace's packages, so that an ensures clause used
//! only by callers in another crate is not reported as unused.
//!
//! An External_Element is no Source_Element of the Target_Crate: it has no
//! entry among the report's Source_Elements, no Trust_Class, and it is in no
//! Rollup. Its statuses use the same types as a Source_Element's.

use crate::check::CheckRecord;
use crate::ids::ElementId;
use crate::status::{ElementStatusEntry, ObligationStatusEntry};
use serde::{Deserialize, Serialize};

/// The prefix of the identifier of an External_Element; no Source_Element
/// identifier starts with it.
pub const EXTERNAL_ID_PREFIX: &str = "extern:";

/// What of a Tracked_Crate's function an External_Element is.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum ExternalKind {
    /// One ensures clause.
    #[default]
    Ensures,
    /// The body of a spec function that the Target_Crate can see: every
    /// axiom Verus derives from it, as one.
    SpecBody,
    /// A broadcast lemma: the fact Verus adds where the lemma is in use,
    /// its requires and ensures clauses as one.
    Broadcast,
}

/// One ensures clause of a function of a Tracked_Crate, the body of one of
/// its spec functions, or one of its broadcast lemmas, as the Target_Crate's
/// run saw it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExternalElement {
    /// `extern:<crate>::<function path>@<index>.ensures`, or
    /// `extern:<crate>::<function path>.body` or `.broadcast`.
    pub id: ElementId,
    /// For a body or a broadcast lemma, `index` is 0 and the span is the
    /// function's.
    #[serde(default)]
    pub kind: ExternalKind,
    /// The Tracked_Crate, as Verus names it.
    pub crate_name: String,
    /// Verus's name of the function, starting with the crate's name.
    pub function: String,
    /// The clause's position among the function's ensures clauses, the
    /// `default_ensures` clauses after the others, from 0.
    pub index: u32,
    /// Whether it is a `default_ensures` clause of a trait method.
    pub default_ensures: bool,
    /// The file of the clause as the Tracked_Crate's compilation named it:
    /// absolute, or relative to the directory that compilation ran in.
    pub file: String,
    /// Lines and columns from 1; the end is exclusive.
    pub start_line: u32,
    pub start_col: u32,
    pub end_line: u32,
    pub end_col: u32,
}

impl ExternalElement {
    /// The identifier of clause `index` of `function`.
    pub fn id_of(function: &str, index: u32) -> ElementId {
        ElementId::new(format!("{EXTERNAL_ID_PREFIX}{function}@{index:04}.ensures"))
    }

    /// The identifier of the element of `kind` of `function`; `index` is
    /// for an ensures clause.
    pub fn id_of_kind(kind: ExternalKind, function: &str, index: u32) -> ElementId {
        match kind {
            ExternalKind::Ensures => Self::id_of(function, index),
            ExternalKind::SpecBody => {
                ElementId::new(format!("{EXTERNAL_ID_PREFIX}{function}.body"))
            }
            ExternalKind::Broadcast => {
                ElementId::new(format!("{EXTERNAL_ID_PREFIX}{function}.broadcast"))
            }
        }
    }
}

/// The version of the External_Uses file's format.
pub const EXTERNAL_USES_VERSION: &str = "1.1.0";

/// The path of the External_Uses file of the Coverage_Report at `report`:
/// `x.json` gives `x.external.json`, any other name gets `.external.json`
/// appended.
pub fn external_uses_path(report: &std::path::Path) -> std::path::PathBuf {
    beside(report, ".external.json")
}

/// The file beside `report` with `suffix` in place of a final `.json`, or
/// appended to any other name.
pub fn beside(report: &std::path::Path, suffix: &str) -> std::path::PathBuf {
    let mut name = report
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    if let Some(stem) = name.to_str().and_then(|n| n.strip_suffix(".json")) {
        name = stem.into();
    }
    name.push(suffix);
    report.with_file_name(name)
}

/// The External_Uses file of Requirement 27, written beside the
/// Coverage_Report of a run that tracks other crates.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExternalUses {
    /// [`EXTERNAL_USES_VERSION`].
    pub schema_version: String,
    /// The Target_Crate, as Verus names it.
    pub target_crate: String,
    /// SHA-256 of the Coverage_Report file of the same run, lower-case hex:
    /// a file left by an earlier run does not match the report beside it.
    pub report_sha256: String,
    /// The Tracked_Crates, in the order given.
    pub tracked_crates: Vec<String>,
    /// The ensures clauses of the Tracked_Crates' functions that the
    /// Target_Crate imports, by identifier.
    pub elements: Vec<ExternalElement>,
    /// The Checks of the External_Pass, in the order of the obligations and
    /// within one obligation in the order they ran. Their kind is `shrink`;
    /// `enabled_labels` holds Source_Elements and External_Elements.
    pub check_records: Vec<CheckRecord>,
    /// One per Proof_Obligation and External_Element with a Hypothesis in
    /// its query that the External_Pass did not find Unused, by obligation,
    /// then element. The Unused pairs are left out (on a 20,000-line crate
    /// they were 120,165 of 121,129); `element_statuses` counts them.
    pub obligation_statuses: Vec<ObligationStatusEntry>,
    /// Three per External_Element, one per Obligation_Category, by element,
    /// then category.
    pub element_statuses: Vec<ElementStatusEntry>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn the_external_uses_file_is_named_after_the_report() {
        for (report, external) in [
            ("verus-cov-report.json", "verus-cov-report.external.json"),
            ("out/r.json", "out/r.external.json"),
            ("r", "r.external.json"),
            ("a.b/r.txt", "a.b/r.txt.external.json"),
        ] {
            assert_eq!(external_uses_path(Path::new(report)), Path::new(external));
        }
    }

    #[test]
    fn external_identifiers_cannot_be_source_elements() {
        let id = ExternalElement::id_of("lemmas::m::f", 2);
        assert_eq!(id.as_str(), "extern:lemmas::m::f@0002.ensures");
    }
}
