//! The Workspace_Summary of `cargo verus-cov --workspace` (Requirement 27).
//!
//! Each package's run reports its own crate. An ensures clause that only
//! callers in another crate use is Unused in its own crate's report. The
//! runs of a workspace track each other's crates and write an External_Uses
//! file each; [`merge`] matches every External_Element to the ensures
//! clause it is in the report of the crate that declares it, and gives that
//! clause the strongest of its own Element_Status and the Element_Statuses
//! the other crates found for it: Necessary, then Assumed_Necessary, then
//! Redundant, then Unused.
//!
//! The Coverage_Reports are not changed. The summary lists, per crate, the
//! clauses whose status differs and the counts before and after.
//!
//! An External_Element matches the ensures clause of the declaring crate's
//! report whose Source_Span, in the same file, contains the start of the
//! External_Element's span; the smallest such clause when there are
//! several. An External_Element with a status other than "no occurrence"
//! and no match is listed as unmatched: its uses are not counted anywhere.
//! The body of a function that has no statement in its crate's report, the
//! value of a `const`, is listed apart from those, as a const value.

use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use verus_cov_model::external::{
    EXTERNAL_USES_VERSION, ExternalElement, ExternalKind, ExternalUses, external_uses_path,
};
use verus_cov_model::ids::ElementId;
use verus_cov_model::obligation::ObligationCategory;
use verus_cov_model::report::{CoverageReport, StatusCounts};
use verus_cov_model::source::{ElementKind, SourceElement};
use verus_cov_model::span::SourceSpan;
use verus_cov_model::status::{ASSUMED_REASON_PRECEDENCE, ElementStatus, StatusKind, StatusReason};
use verus_cov_report::parser::parse_report;

/// The version of the Workspace_Summary's format.
pub const WORKSPACE_SUMMARY_VERSION: &str = "1.1.0";

/// The default file name of the Workspace_Summary, in the workspace root.
pub const WORKSPACE_SUMMARY_FILE: &str = "verus-cov-workspace.json";

/// One package's run.
#[derive(Debug, Clone)]
pub struct CrateRun {
    pub package: String,
    pub report_path: PathBuf,
    pub report: CoverageReport,
    /// `None` when the run tracked no crate.
    pub external: Option<ExternalUses>,
}

/// Read the Coverage_Report at `report_path` and, when `tracked`, the
/// External_Uses file beside it, which must belong to that report.
pub fn load(package: &str, report_path: &Path, tracked: bool) -> Result<CrateRun, String> {
    let bytes = std::fs::read(report_path)
        .map_err(|e| format!("cannot read {}: {e}", report_path.display()))?;
    let report = parse_report(&bytes).map_err(|e| format!("{}: {e}", report_path.display()))?;
    let external = if tracked {
        let path = external_uses_path(report_path);
        let text =
            std::fs::read(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let x: ExternalUses =
            serde_json::from_slice(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        if x.schema_version != EXTERNAL_USES_VERSION {
            return Err(format!(
                "{}: version {} is not {EXTERNAL_USES_VERSION}",
                path.display(),
                x.schema_version
            ));
        }
        let hash = verus_cov_verus::preflight::sha256_file(report_path)
            .map_err(|e| format!("cannot read {}: {e}", report_path.display()))?;
        if x.report_sha256 != hash {
            return Err(format!(
                "{} is not of the run that wrote {}",
                path.display(),
                report_path.display()
            ));
        }
        Some(x)
    } else {
        None
    };
    Ok(CrateRun {
        package: package.to_owned(),
        report_path: report_path.to_owned(),
        report,
        external,
    })
}

/// A status as the summary writes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Status {
    pub status: StatusKind,
    pub reason: Option<StatusReason>,
}

impl From<ElementStatus> for Status {
    fn from(s: ElementStatus) -> Self {
        Status {
            status: s.kind(),
            reason: s.reason(),
        }
    }
}

/// One crate's finding about a clause of another.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UsedBy {
    /// The using crate, as Verus names it.
    pub crate_name: String,
    #[serde(flatten)]
    pub status: Status,
}

/// An ensures clause whose status over the workspace differs from its own
/// crate's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChangedElement {
    pub element: ElementId,
    pub span: Option<SourceSpan>,
    pub category: ObligationCategory,
    pub own: Status,
    pub workspace: Status,
    /// The crates with a Hypothesis of the clause in a query of the
    /// category, by crate.
    pub used_by: Vec<UsedBy>,
}

/// The Element_Status counts of one category, before and after.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CategoryChange {
    pub own: StatusCounts,
    pub own_coverage_ratio: Option<f64>,
    pub workspace: StatusCounts,
    pub workspace_coverage_ratio: Option<f64>,
}

/// One crate of the workspace.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CrateSummary {
    pub package: String,
    /// The crate as Verus names it; `None` for a report without Rollups
    /// (a crate that did not verify), which takes no part in the merge.
    pub crate_name: Option<String>,
    pub report: String,
    /// The crates this run tracked.
    pub tracked_crates: Vec<String>,
    /// The External_Elements of other runs matched to a clause of this crate.
    pub matched_external_elements: usize,
    pub per_category: BTreeMap<ObligationCategory, CategoryChange>,
    /// By element, then category.
    pub changed: Vec<ChangedElement>,
}

/// An External_Element with a use and no clause to count it for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Unmatched {
    pub used_by: String,
    pub element: ExternalElement,
    /// What the using crate's proofs make of it, by category; a category
    /// with no query that holds it is left out.
    pub statuses: BTreeMap<ObligationCategory, Status>,
    pub reason: String,
}

/// The Workspace_Summary.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WorkspaceSummary {
    pub schema_version: String,
    /// In the order of the runs.
    pub crates: Vec<CrateSummary>,
    pub unmatched: Vec<Unmatched>,
    /// The uses of a body that has no statement in its crate's report: the
    /// value of a `const`. There is no Source_Element to count them for,
    /// and so no status of the declaring crate that they would change.
    pub const_values: Vec<Unmatched>,
    /// The packages whose runs did not succeed: not in `crates`, and their
    /// uses of the other crates' clauses are not counted.
    pub failed_packages: Vec<String>,
}

fn rank(k: StatusKind) -> u8 {
    match k {
        StatusKind::Necessary => 3,
        StatusKind::AssumedNecessary => 2,
        StatusKind::Redundant => 1,
        _ => 0,
    }
}

/// The strongest of `own` and `others` (module documentation). A Trusted or
/// Not_Verified clause stays as it is: nothing checks it in its own crate.
pub fn combine(own: ElementStatus, others: &[ElementStatus]) -> ElementStatus {
    if matches!(own.kind(), StatusKind::Trusted | StatusKind::NotVerified) {
        return own;
    }
    let all = || std::iter::once(own).chain(others.iter().copied());
    let top = all().map(|s| rank(s.kind())).max().unwrap_or(0);
    match top {
        3 => ElementStatus::Necessary,
        2 => {
            let reason = ASSUMED_REASON_PRECEDENCE
                .iter()
                .copied()
                .find(|r| all().any(|s| s == ElementStatus::Assumed { reason: *r }))
                .expect("an Assumed_Necessary status has a reason of the precedence order");
            ElementStatus::Assumed { reason }
        }
        1 => ElementStatus::Redundant,
        // Unused: with an occurrence if any of them has one.
        _ => all()
            .find(|s| *s == ElementStatus::Unused { reason: None })
            .unwrap_or(own),
    }
}

/// Whether `file`, as another crate's run names it, is the file `rel` of the
/// crate rooted at `root`.
fn same_file(root: &str, rel: &str, file: &str) -> bool {
    let abs = format!("{}/{rel}", root.trim_end_matches('/'));
    file == abs
        || file == rel
        || abs.ends_with(&format!("/{file}"))
        || file.ends_with(&format!("/{rel}"))
}

/// The ensures clause of `report` that `x` is (module documentation).
fn find<'a>(report: &'a CoverageReport, x: &ExternalElement) -> Vec<&'a SourceElement> {
    // The elements of the function that are clauses, or that are not.
    let of_function = |clauses: bool| -> Vec<&'a SourceElement> {
        let Some(function) = declaring_function(report, x) else {
            return Vec::new();
        };
        report
            .source_elements
            .iter()
            .filter(|e| e.owning_function.as_ref() == Some(function))
            .filter(|e| match clauses {
                true => e.kind == ElementKind::EnsuresClause,
                false => !e.kind.is_clause(),
            })
            .collect()
    };
    match x.kind {
        ExternalKind::Ensures => find_at(report, x)
            .or_else(|| find_named(report, x))
            .into_iter()
            .collect(),
        // The body as one: every statement of the spec function.
        ExternalKind::SpecBody => of_function(false),
        // The lemma as one: each of its ensures clauses.
        ExternalKind::Broadcast => of_function(true),
    }
}

/// The function of `x` in the declaring crate's report: the one function
/// there that has its module and name, or of several (the same name in
/// several impls) the one whose span `x` starts in. Verus names an imported method
/// `krate::module::impl&%N::name`, the report `crate::module::Type::name`.
fn declaring_function<'a>(
    report: &'a CoverageReport,
    x: &ExternalElement,
) -> Option<&'a verus_cov_model::ids::FunctionId> {
    let found: Vec<_> = report
        .functions
        .iter()
        .filter(|f| same_function(&x.function, f.id.as_str()))
        .collect();
    if let [one] = found[..] {
        return Some(&one.id);
    }
    // The same name in several impls of the module: the one that `x`
    // starts in.
    let at = (x.start_line, x.start_col);
    let mut holding = found.iter().filter(|f| {
        f.span.as_ref().is_some_and(|s| {
            same_file(&report.target_crate_root, s.file(), &x.file)
                && (s.start_line(), s.start_col()) <= at
                && at < (s.end_line(), s.end_col())
        })
    });
    let first = holding.next()?;
    holding.next().is_none().then_some(&first.id)
}

/// Whether `external`, a function as Verus names it in a crate that imports
/// it, is `reported`, a function of the declaring crate's report.
fn same_function(external: &str, reported: &str) -> bool {
    let segments: Vec<&str> = external.split("::").collect();
    let Some((name, before)) = segments.split_last() else {
        return false;
    };
    let method = before.last().is_some_and(|s| s.starts_with("impl&%"));
    let Some(module) = before.get(1..before.len() - usize::from(method)) else {
        return false;
    };
    let p: Vec<&str> = reported.split("::").collect();
    let Some((last, rest)) = p.split_last() else {
        return false;
    };
    let Some((first, middle)) = rest.split_first() else {
        return false;
    };
    let module_of = if method {
        middle.split_last().map(|(_, m)| m)
    } else {
        Some(middle)
    };
    *first == "crate" && last == name && module_of == Some(module)
}

/// The clause by its function and its place among that function's ensures
/// clauses: for a clause whose expression a macro writes, which the using
/// crate sees at its place in the macro and the declaring crate's report has
/// at the invocation.
fn find_named<'a>(report: &'a CoverageReport, x: &ExternalElement) -> Option<&'a SourceElement> {
    let function = declaring_function(report, x)?;
    let mut clauses: Vec<&SourceElement> = report
        .source_elements
        .iter()
        .filter(|e| e.kind == ElementKind::EnsuresClause)
        .filter(|e| e.owning_function.as_ref() == Some(function))
        .collect();
    clauses.sort_by(|a, b| a.id.cmp(&b.id));
    clauses.get(x.index as usize).copied()
}

fn find_at<'a>(report: &'a CoverageReport, x: &ExternalElement) -> Option<&'a SourceElement> {
    let at = (x.start_line, x.start_col);
    report
        .source_elements
        .iter()
        .filter(|e| e.kind == ElementKind::EnsuresClause)
        .filter_map(|e| Some((e, e.span.as_ref()?)))
        .filter(|(_, s)| {
            same_file(&report.target_crate_root, s.file(), &x.file)
                && (s.start_line(), s.start_col()) <= at
                && at < (s.end_line(), s.end_col())
        })
        .min_by_key(|(_, s)| {
            (
                s.end_line() - s.start_line(),
                s.end_col().abs_diff(s.start_col()),
            )
        })
        .map(|(e, _)| e)
}

fn crate_name(report: &CoverageReport) -> Option<&str> {
    report
        .rollups
        .as_ref()
        .map(|r| r.target_crate.crate_name.as_str())
}

/// The uses of a declaring run's Source_Element in one category: the
/// using crates and the statuses they give it.
type Uses<'a> = BTreeMap<(usize, &'a ElementId, ObligationCategory), Vec<(&'a str, ElementStatus)>>;

/// Combine the runs of a workspace.
pub fn merge(runs: &[CrateRun]) -> WorkspaceSummary {
    // (declaring run, element, category) -> the using crates' statuses
    let mut uses: Uses<'_> = BTreeMap::new();
    let mut matched = vec![0usize; runs.len()];
    let mut unmatched = Vec::new();
    let mut const_values = Vec::new();
    for run in runs {
        let Some(x) = &run.external else { continue };
        let by_id: BTreeMap<&ElementId, &ExternalElement> =
            x.elements.iter().map(|e| (&e.id, e)).collect();
        let mut target: BTreeMap<&ElementId, Option<(usize, Vec<&ElementId>)>> = BTreeMap::new();
        for s in &x.element_statuses {
            // In no query of the category: nothing to add.
            if s.status
                == (ElementStatus::Unused {
                    reason: Some(StatusReason::NoHypothesisOccurrence),
                })
            {
                continue;
            }
            let Some(el) = by_id.get(&s.element) else {
                continue;
            };
            let found = target.entry(&s.element).or_insert_with(|| {
                let declaring = runs
                    .iter()
                    .position(|r| crate_name(&r.report) == Some(el.crate_name.as_str()));
                let hit = declaring
                    .map(|i| (i, find(&runs[i].report, el)))
                    .filter(|(_, found)| !found.is_empty())
                    .map(|(i, found)| (i, found.into_iter().map(|e| &e.id).collect()));
                match hit {
                    Some((i, _)) => matched[i] += 1,
                    None => {
                        // A body in a function the report has, with no
                        // statement: the value of a const.
                        let valued = el.kind == ExternalKind::SpecBody
                            && declaring
                                .is_some_and(|i| declaring_function(&runs[i].report, el).is_some());
                        let list = if valued {
                            &mut const_values
                        } else {
                            &mut unmatched
                        };
                        list.push(Unmatched {
                            used_by: x.target_crate.clone(),
                            element: (*el).clone(),
                            statuses: x
                                .element_statuses
                                .iter()
                                .filter(|t| t.element == s.element)
                                .filter(|t| {
                                    t.status
                                        != ElementStatus::Unused {
                                            reason: Some(StatusReason::NoHypothesisOccurrence),
                                        }
                                })
                                .map(|t| (t.category, t.status.into()))
                                .collect(),
                            reason: match declaring {
                                None => format!("no verified run of crate {}", el.crate_name),
                                Some(i) if declaring_function(&runs[i].report, el).is_none() => {
                                    "the crate's report has no one function of this name: a \
                                 function that a macro or a derive writes has no \
                                 Source_Elements"
                                        .to_owned()
                                }
                                Some(_) if valued => "the function has no statement in the \
                                                  crate's report: the value of a const"
                                    .to_owned(),
                                Some(_) => "the function has no such element in the crate's \
                                        report (a changed file)"
                                    .to_owned(),
                            },
                        })
                    }
                }
                hit
            });
            if let Some((i, ids)) = found {
                for id in ids.iter() {
                    uses.entry((*i, *id, s.category))
                        .or_default()
                        .push((x.target_crate.as_str(), s.status));
                }
            }
        }
    }

    let crates = runs
        .iter()
        .enumerate()
        .map(|(i, run)| {
            let report = &run.report;
            let spans: BTreeMap<&ElementId, Option<&SourceSpan>> = report
                .source_elements
                .iter()
                .map(|e| (&e.id, e.span.as_ref()))
                .collect();
            let mut per_category = BTreeMap::new();
            let mut changed = Vec::new();
            if let Some(rollups) = &report.rollups {
                for c in ObligationCategory::ALL {
                    let own = rollups.target_crate.counts.per_category[&c].statuses;
                    per_category.insert(
                        c,
                        CategoryChange {
                            own,
                            own_coverage_ratio: own.coverage_ratio(),
                            workspace: own,
                            workspace_coverage_ratio: None,
                        },
                    );
                }
                for s in report.element_statuses.iter().flatten() {
                    let Some(found) = uses.get(&(i, &s.element, s.category)) else {
                        continue;
                    };
                    let others: Vec<ElementStatus> = found.iter().map(|(_, st)| *st).collect();
                    let combined = combine(s.status, &others);
                    if combined.kind() == s.status.kind() {
                        continue;
                    }
                    let counts = &mut per_category
                        .get_mut(&s.category)
                        .expect("every category")
                        .workspace;
                    *counts = moved(*counts, s.status.kind(), combined.kind());
                    // One entry per using crate: a crate may use the element
                    // in two ways (a broadcast lemma and its clause).
                    let mut per_crate: BTreeMap<&str, Vec<ElementStatus>> = BTreeMap::new();
                    for (name, st) in found {
                        per_crate.entry(name).or_default().push(*st);
                    }
                    let used_by: Vec<UsedBy> = per_crate
                        .into_iter()
                        .map(|(name, all)| UsedBy {
                            crate_name: name.to_owned(),
                            status: combine(all[0], &all[1..]).into(),
                        })
                        .collect();
                    changed.push(ChangedElement {
                        element: s.element.clone(),
                        span: spans.get(&s.element).copied().flatten().cloned(),
                        category: s.category,
                        own: s.status.into(),
                        workspace: combined.into(),
                        used_by,
                    });
                }
                for change in per_category.values_mut() {
                    change.workspace_coverage_ratio = change.workspace.coverage_ratio();
                }
            }
            changed.sort_by(|a, b| (&a.element, a.category).cmp(&(&b.element, b.category)));
            CrateSummary {
                package: run.package.clone(),
                crate_name: crate_name(report).map(str::to_owned),
                report: run.report_path.display().to_string(),
                tracked_crates: run
                    .external
                    .as_ref()
                    .map(|x| x.tracked_crates.clone())
                    .unwrap_or_default(),
                matched_external_elements: matched[i],
                per_category,
                changed,
            }
        })
        .collect();
    WorkspaceSummary {
        schema_version: WORKSPACE_SUMMARY_VERSION.to_owned(),
        crates,
        unmatched,
        const_values,
        failed_packages: Vec::new(),
    }
}

/// `counts` with one element moved from `from` to `to`.
fn moved(mut counts: StatusCounts, from: StatusKind, to: StatusKind) -> StatusCounts {
    let mut out = StatusCounts::default();
    for k in StatusKind::ALL {
        let n = counts.get(k);
        let n = if k == from { n.saturating_sub(1) } else { n };
        out.add(k, if k == to { n + 1 } else { n });
    }
    counts = out;
    counts
}

fn percent(r: Option<f64>) -> String {
    r.map_or("n/a".to_owned(), |r| format!("{:.1}%", 100.0 * r))
}

fn kind_text(s: &Status) -> String {
    let k = serde_json::to_value(s.status)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default();
    match s.reason.and_then(|r| serde_json::to_value(r).ok()) {
        Some(serde_json::Value::String(r)) => format!("{k} ({r})"),
        _ => k,
    }
}

/// The summary as text, for standard output.
pub fn text(summary: &WorkspaceSummary) -> String {
    let mut out = String::from(
        "Workspace summary: ensures clauses, spec function bodies and broadcast lemmas used \
         from other crates\n",
    );
    if !summary.failed_packages.is_empty() {
        out.push_str(&format!(
            "\nNot in the summary, their runs did not succeed: {}\n",
            summary.failed_packages.join(", ")
        ));
    }
    for c in &summary.crates {
        let name = c.crate_name.as_deref().unwrap_or("(not verified)");
        out.push_str(&format!("\n{} ({name})\n", c.package));
        for (cat, label) in [
            (ObligationCategory::Spec, "spec"),
            (ObligationCategory::Safety, "safety"),
        ] {
            if let Some(ch) = c.per_category.get(&cat) {
                out.push_str(&format!(
                    "  {label} coverage: {} alone, {} over the workspace\n",
                    percent(ch.own_coverage_ratio),
                    percent(ch.workspace_coverage_ratio)
                ));
            }
        }
        for e in &c.changed {
            let place = e.span.as_ref().map_or(String::new(), |s| {
                format!("{}:{}:{} ", s.file(), s.start_line(), s.start_col())
            });
            let by: Vec<&str> = e.used_by.iter().map(|u| u.crate_name.as_str()).collect();
            let cat = serde_json::to_value(e.category)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default();
            out.push_str(&format!(
                "  {place}{cat}: {} -> {} (from {})\n",
                kind_text(&e.own),
                kind_text(&e.workspace),
                by.join(", ")
            ));
        }
    }
    let covered = |u: &Unmatched| {
        u.statuses
            .values()
            .find(|s| {
                matches!(
                    s.status,
                    StatusKind::Necessary | StatusKind::AssumedNecessary
                )
            })
            .cloned()
    };
    if !summary.unmatched.is_empty() {
        out.push_str(&format!(
            "\n{} elements used from another crate could not be matched to an element of \
             the declaring crate's report; see \"unmatched\" in the summary file\n",
            summary.unmatched.len()
        ));
        // The ones a proof needs, or may need.
        for u in &summary.unmatched {
            if let Some(s) = covered(u) {
                let what = match u.element.kind {
                    ExternalKind::Ensures => format!("ensures clause {}", u.element.index),
                    ExternalKind::SpecBody => "body".to_owned(),
                    ExternalKind::Broadcast => "broadcast lemma".to_owned(),
                };
                out.push_str(&format!(
                    "  {} {what} ({}:{}): {} to {}\n",
                    u.element.function,
                    u.element.file,
                    u.element.start_line,
                    kind_text(&s),
                    u.used_by
                ));
            }
        }
    }
    if !summary.const_values.is_empty() {
        let needed = summary
            .const_values
            .iter()
            .filter(|u| covered(u).is_some())
            .count();
        out.push_str(&format!(
            "\n{} values of consts are used from another crate, {needed} of them necessary \
             or assumed necessary; a const has no element in its crate's report, so no \
             status changes; see \"const_values\" in the summary file\n",
            summary.const_values.len()
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const NO_OCCURRENCE: ElementStatus = ElementStatus::Unused {
        reason: Some(StatusReason::NoHypothesisOccurrence),
    };
    const UNUSED: ElementStatus = ElementStatus::Unused { reason: None };

    fn assumed(reason: StatusReason) -> ElementStatus {
        ElementStatus::Assumed { reason }
    }

    #[test]
    fn the_strongest_status_wins() {
        use ElementStatus::*;
        assert_eq!(combine(NO_OCCURRENCE, &[Necessary, Redundant]), Necessary);
        assert_eq!(combine(Redundant, &[UNUSED]), Redundant);
        assert_eq!(combine(NO_OCCURRENCE, &[Redundant]), Redundant);
        assert_eq!(combine(NO_OCCURRENCE, &[UNUSED]), UNUSED);
        assert_eq!(combine(NO_OCCURRENCE, &[]), NO_OCCURRENCE);
        assert_eq!(combine(Necessary, &[UNUSED]), Necessary);
        // the reason first in the precedence order
        assert_eq!(
            combine(
                assumed(StatusReason::BudgetExhausted),
                &[assumed(StatusReason::ResourceLimitExceeded), Redundant]
            ),
            assumed(StatusReason::ResourceLimitExceeded)
        );
    }

    #[test]
    fn an_unchecked_clause_stays_as_it_is() {
        for own in [
            ElementStatus::Trusted,
            ElementStatus::NotVerified { reason: None },
        ] {
            assert_eq!(combine(own, &[ElementStatus::Necessary]), own);
        }
    }

    #[test]
    fn files_match_absolute_or_relative() {
        assert!(same_file("/w/lemmas", "src/lib.rs", "/w/lemmas/src/lib.rs"));
        assert!(same_file("/w/lemmas/", "src/lib.rs", "src/lib.rs"));
        assert!(same_file("/w/lemmas", "src/lib.rs", "lemmas/src/lib.rs"));
        assert!(!same_file(
            "/w/lemmas",
            "src/lib.rs",
            "/w/lemmas/src/other.rs"
        ));
        assert!(!same_file("/w/lemmas", "src/lib.rs", "b.rs"));
    }

    #[test]
    fn an_imported_function_is_found_by_module_and_name() {
        assert!(same_function("lemmas::hidden", "crate::hidden"));
        assert!(same_function("lemmas::a::b::f", "crate::a::b::f"));
        assert!(!same_function("lemmas::a::f", "crate::b::f"));
        assert!(!same_function("lemmas::a::f", "crate::a::g"));
        // A method: Verus numbers the impl, the report names the type.
        assert!(same_function(
            "lemmas::a::impl&%3::get",
            "crate::a::Pair::get"
        ));
        assert!(!same_function("lemmas::a::impl&%3::get", "crate::a::get"));
        assert!(!same_function("lemmas::a::get", "crate::a::Pair::get"));
        assert!(!same_function("lemmas", "crate::lemmas"));
    }

    #[test]
    fn moving_one_element_keeps_the_total() {
        let mut c = StatusCounts::default();
        c.add(StatusKind::Unused, 3);
        c.add(StatusKind::Necessary, 1);
        let m = moved(c, StatusKind::Unused, StatusKind::Necessary);
        assert_eq!((m.unused, m.necessary, m.total()), (2, 2, 4));
    }
}
