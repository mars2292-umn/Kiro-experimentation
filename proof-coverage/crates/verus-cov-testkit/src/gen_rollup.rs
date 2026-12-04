//! G-rollup: random inputs for the Rollups and the Trusted_Base_Section
//! (tasks 16.2 to 16.5 and 16.7; design, Testing Strategy).
//!
//! The values are owned, so a test builds the report crate's input structs
//! from them; the test kit does not depend on `verus-cov-report`. Every
//! reference resolves: elements, obligations and Trusted elements name
//! generated functions or none, and every function names a generated module.
//! Modules without functions occur, and so do functions without elements.

use proptest::prelude::*;
use proptest::sample::Index;
use std::collections::BTreeSet;
use verus_cov_model::analysis::AnalysisResult;
use verus_cov_model::ids::{ElementId, FunctionId, ObligationId};
use verus_cov_model::obligation::{ObligationCategory, ObligationKind, ProofObligation};
use verus_cov_model::report::VacuityWarning;
use verus_cov_model::source::{
    AssumeKind, AssumeSite, DeclarationForm, ElementKind, FlagReason, FunctionClass, FunctionInfo,
    FunctionMode, FunctionTrust, SiteSource, SourceElement, SourceFunction, SourceModel,
    SourceModule, SourceTrustedItem, SpanCandidates, TrustClass, TrustMap, TrustedBaseReason,
    TrustedItem, TrustedItemKind, UnsupportedCause,
};
use verus_cov_model::span::{SourceSpan, SpanMark};
use verus_cov_model::status::{
    ASSUMED_REASON_PRECEDENCE, ElementStatus, ElementStatusEntry, StatusReason,
};

/// The modules of every generated case, with their own Source_Files:
/// `crate::a::b` and `crate::c` are inline modules without a file.
pub const ROLLUP_MODULES: [(&str, Option<&str>); 4] = [
    ("crate", Some("src/lib.rs")),
    ("crate::a", Some("src/a.rs")),
    ("crate::a::b", None),
    ("crate::c", None),
];

/// Files that body spans may name: the two Source_Files, a file that is not
/// one (not listed), and a file outside the Target_Crate.
pub const BODY_FILES: [&str; 4] = ["src/lib.rs", "src/a.rs", "src/gone.rs", "/opt/vstd/seq.rs"];

const CRATE_NAME: &str = "demo";

/// A function in a generated SourceModel, with defaults for everything a
/// Rollup or the Trusted_Base_Section does not read.
pub fn plain_source_function(id: &FunctionId, module_path: &str) -> SourceFunction {
    SourceFunction {
        bit_vector: false,
        literal_true_ensures: false,
        id: id.clone(),
        rust_path: format!("{module_path}::{}", id.as_str()),
        module_path: module_path.to_owned(),
        mode: FunctionMode::Exec,
        form: DeclarationForm::FnItem,
        in_verus_macro: true,
        attributes: vec![],
        has_body: true,
        body_span: None,
        span: SpanCandidates::default(),
        parent_function: None,
        is_trait_method_declaration: false,
        implements: None,
        has_returns_clause: false,
        default_ensures_clauses: 0,
        elements: vec![],
        assume_sites: vec![],
        uninspected: vec![],
    }
}

fn modules() -> Vec<SourceModule> {
    ROLLUP_MODULES
        .iter()
        .map(|(path, file)| SourceModule {
            path: (*path).to_owned(),
            file: file.map(str::to_owned),
        })
        .collect()
}

fn function_id(i: usize) -> FunctionId {
    FunctionId::new(format!("f{i}"))
}

// ---------------------------------------------------------------------------
// Rollups
// ---------------------------------------------------------------------------

/// What `build_rollups` reads, owned.
#[derive(Debug, Clone)]
pub struct RollupCase {
    pub crate_name: String,
    pub source: SourceModel,
    pub functions: Vec<FunctionInfo>,
    pub elements: Vec<SourceElement>,
    pub analysis: AnalysisResult,
    pub vacuity_warnings: Vec<VacuityWarning>,
}

/// The scope of one Rollup (Requirement 12.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    Function(FunctionId),
    Module(String),
    TargetCrate,
}

impl RollupCase {
    /// Whether something owned by `owner` is in `scope`: a function's own
    /// things, a module's functions' things (Requirement 12.2), and
    /// everything for the Target_Crate (12.9).
    pub fn in_scope(&self, scope: &Scope, owner: Option<&FunctionId>) -> bool {
        match scope {
            Scope::TargetCrate => true,
            Scope::Function(f) => owner == Some(f),
            Scope::Module(m) => owner.and_then(|f| self.module_of(f)) == Some(m.as_str()),
        }
    }

    /// The module path of a function of the case.
    pub fn module_of(&self, f: &FunctionId) -> Option<&str> {
        self.source
            .functions
            .iter()
            .find(|s| &s.id == f)
            .map(|s| s.module_path.as_str())
    }

    /// The Element_Status of `element` for `category`.
    pub fn status(&self, element: &ElementId, category: ObligationCategory) -> ElementStatus {
        self.analysis
            .element_statuses
            .iter()
            .find(|e| &e.element == element && e.category == category)
            .map(|e| e.status)
            .expect("three statuses per element")
    }
}

/// Bounds for [`rollup_case`].
#[derive(Debug, Clone, Copy)]
pub struct RollupParams {
    pub max_functions: usize,
    pub max_elements: usize,
    pub max_obligations: usize,
    /// Whether an element with no known enclosing function may still have a
    /// span. Such an element is in the correction term of Requirement 12.7
    /// like an unmapped one; the default generates both.
    pub mapped_unknown_owner: bool,
}

impl Default for RollupParams {
    fn default() -> Self {
        Self {
            max_functions: 6,
            max_elements: 16,
            max_obligations: 10,
            mapped_unknown_owner: true,
        }
    }
}

fn element_status() -> impl Strategy<Value = ElementStatus> {
    prop_oneof![
        Just(ElementStatus::Necessary),
        Just(ElementStatus::Redundant),
        prop::sample::select(ASSUMED_REASON_PRECEDENCE.to_vec())
            .prop_map(|reason| ElementStatus::Assumed { reason }),
        prop::sample::select(vec![None, Some(StatusReason::NoHypothesisOccurrence)])
            .prop_map(|reason| ElementStatus::Unused { reason }),
        Just(ElementStatus::Trusted),
        prop::sample::select(vec![None, Some(StatusReason::ExcludedByArguments)])
            .prop_map(|reason| ElementStatus::NotVerified { reason }),
    ]
}

const ELEMENT_KINDS: [ElementKind; 6] = [
    ElementKind::ExecStatement,
    ElementKind::ProofStatement,
    ElementKind::RequiresClause,
    ElementKind::EnsuresClause,
    ElementKind::LoopInvariantClause,
    ElementKind::DecreasesClause,
];

type ElementSeed = (Option<Index>, Index, SpanMark, [ElementStatus; 3]);

fn element_seed() -> impl Strategy<Value = ElementSeed> {
    (
        prop::option::weighted(0.75, any::<Index>()),
        any::<Index>(),
        prop::sample::select(vec![
            SpanMark::Direct,
            SpanMark::Direct,
            SpanMark::MacroInvocationSite,
            SpanMark::Unmapped,
        ]),
        [element_status(), element_status(), element_status()],
    )
}

/// A Rollup input. Statuses are any well-formed Element_Status, since the
/// Rollups count what the Core_Analyzer assigned without judging it.
pub fn rollup_case(params: RollupParams) -> impl Strategy<Value = RollupCase> {
    let functions = prop::collection::vec(
        (any::<Index>(), any::<bool>(), prop::option::of(1u32..40)),
        0..=params.max_functions,
    );
    let elements = prop::collection::vec(element_seed(), 0..=params.max_elements);
    let obligations = prop::collection::vec(
        (
            prop::sample::select(ObligationKind::ALL.to_vec()),
            prop::option::weighted(0.8, any::<Index>()),
        ),
        0..=params.max_obligations,
    );
    (functions, elements, obligations).prop_map(move |(fs, es, os)| {
        let mut source = SourceModel {
            source_files: ["src/lib.rs", "src/a.rs"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            modules: modules(),
            ..Default::default()
        };
        let mut functions = Vec::new();
        for (i, (module, missing, line)) in fs.iter().enumerate() {
            let id = function_id(i);
            let module_path = ROLLUP_MODULES[module.index(ROLLUP_MODULES.len())].0;
            source
                .functions
                .push(plain_source_function(&id, module_path));
            functions.push(FunctionInfo {
                id: id.clone(),
                rust_path: format!("{module_path}::{}", id.as_str()),
                class: FunctionClass::Verified,
                span: line.and_then(|l| SourceSpan::new("src/lib.rs", l, 1, l + 1, 2).ok()),
                span_mark: if line.is_some() {
                    SpanMark::Direct
                } else {
                    SpanMark::Unmapped
                },
                missing_ensures: *missing,
                flag_reason: missing.then_some(FlagReason::NoEnsures),
            });
        }
        let owner = |ix: &Option<Index>| match ix {
            Some(ix) if !functions.is_empty() => Some(function_id(ix.index(functions.len()))),
            _ => None,
        };
        let mut elements = Vec::new();
        let mut element_statuses = Vec::new();
        for (i, (ix, kind, mark, statuses)) in es.iter().enumerate() {
            let id = ElementId::new(format!("e{i}"));
            let owning_function = owner(ix);
            let mark = if owning_function.is_none() && !params.mapped_unknown_owner {
                SpanMark::Unmapped
            } else {
                *mark
            };
            elements.push(SourceElement {
                id: id.clone(),
                kind: ELEMENT_KINDS[kind.index(ELEMENT_KINDS.len())],
                owning_function,
                span: (mark != SpanMark::Unmapped)
                    .then(|| SourceSpan::new("src/lib.rs", i as u32 + 1, 1, i as u32 + 1, 9))
                    .and_then(Result::ok),
                span_mark: mark,
                trust: TrustClass::Checked,
                definition_span: None,
            });
            for (category, status) in ObligationCategory::ALL.into_iter().zip(statuses) {
                element_statuses.push(ElementStatusEntry {
                    element: id.clone(),
                    category,
                    status: *status,
                });
            }
        }
        let obligations = os
            .iter()
            .enumerate()
            .map(|(i, (kind, ix))| {
                ProofObligation::new(
                    ObligationId::new(format!("o{i}")),
                    *kind,
                    owner(ix),
                    None,
                    SpanMark::Unmapped,
                )
            })
            .collect();
        RollupCase {
            crate_name: CRATE_NAME.to_owned(),
            source,
            functions,
            elements,
            analysis: AnalysisResult {
                obligations,
                element_statuses,
                ..Default::default()
            },
            vacuity_warnings: vec![],
        }
    })
}

/// [`rollup_case`] with the default bounds.
pub fn any_rollup_case() -> impl Strategy<Value = RollupCase> {
    rollup_case(RollupParams::default())
}

// ---------------------------------------------------------------------------
// Trusted_Base_Section
// ---------------------------------------------------------------------------

/// What `build_trusted_base` reads, owned. `analysis` is `None` for a
/// verification_failed run.
#[derive(Debug, Clone)]
pub struct TrustedBaseCase {
    pub source: SourceModel,
    pub trust: TrustMap,
    pub functions: Vec<FunctionInfo>,
    pub elements: Vec<SourceElement>,
    pub items: Vec<TrustedItem>,
    pub analysis: Option<AnalysisResult>,
}

const CLASSES: [FunctionClass; 4] = [
    FunctionClass::Verified,
    FunctionClass::ExternalBody,
    FunctionClass::External,
    FunctionClass::ContainsAssume,
];

/// A body span: lines from a small range so bodies of one file overlap and
/// share lines, which each scope must count once.
fn body_span() -> impl Strategy<Value = SourceSpan> {
    (
        prop::sample::select(BODY_FILES.to_vec()),
        1u32..20,
        0u32..6,
        1u32..10,
        1u32..10,
    )
        .prop_map(|(file, start, len, c1, c2)| {
            let end = start + len;
            let c2 = if len == 0 { c1.max(c2) } else { c2 };
            SourceSpan::new(file, start, c1, end, c2).expect("start not after end")
        })
}

type FnSeed = (
    Index,
    FunctionClass,
    bool,
    Option<SourceSpan>,
    bool,
    Vec<(bool, Option<u8>)>,
);

fn fn_seed() -> impl Strategy<Value = FnSeed> {
    (
        any::<Index>(),
        prop::sample::select(CLASSES.to_vec()),
        prop::bool::weighted(0.85),
        prop::option::weighted(0.85, body_span()),
        prop::bool::weighted(0.2),
        prop::collection::vec((any::<bool>(), prop::option::of(0u8..3)), 0..4),
    )
}

/// A Trusted_Base_Section input for both Result_Status values.
pub fn trusted_base_case() -> impl Strategy<Value = TrustedBaseCase> {
    let functions = prop::collection::vec(fn_seed(), 0..8);
    let elements = prop::collection::vec(
        (
            any::<Index>(),
            prop::sample::select(vec![
                TrustClass::Checked,
                TrustClass::Trusted,
                TrustClass::NotVerified,
            ]),
        ),
        0..10,
    );
    let items = prop::collection::vec(any::<Index>(), 0..4);
    (functions, elements, items, any::<bool>()).prop_map(|(fs, es, items, verified)| {
        let mut source = SourceModel {
            source_files: ["src/lib.rs", "src/a.rs"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            modules: modules(),
            ..Default::default()
        };
        let mut trust = TrustMap::default();
        let mut functions = Vec::new();
        for (i, (module, class, has_body, body, unsupported, sites)) in fs.iter().enumerate() {
            let id = function_id(i);
            let module_path = ROLLUP_MODULES[module.index(ROLLUP_MODULES.len())].0;
            let mut f = plain_source_function(&id, module_path);
            f.has_body = *has_body;
            f.body_span = body.clone().filter(|_| *has_body);
            // Sites without an element share span candidates, so the
            // de-duplication of statements found twice is exercised.
            f.assume_sites = sites
                .iter()
                .map(|(admit, element)| AssumeSite {
                    kind: if *admit {
                        AssumeKind::Admit
                    } else {
                        AssumeKind::Assume
                    },
                    element: element.map(|k| ElementId::new(format!("{}_s{k}", id.as_str()))),
                    source: SiteSource::Syntax,
                    span: SpanCandidates::default(),
                })
                .collect();
            source.functions.push(f);
            let mut reasons = match class {
                FunctionClass::ExternalBody => vec![TrustedBaseReason::ExternalBody],
                FunctionClass::External => vec![TrustedBaseReason::External],
                FunctionClass::ContainsAssume => vec![TrustedBaseReason::ContainsAssume],
                FunctionClass::Verified => vec![],
            };
            if *unsupported {
                reasons.push(TrustedBaseReason::UnsupportedFeature {
                    cause: UnsupportedCause::UninspectedConstruct {
                        description: "macro invocation opaque!".into(),
                        span: None,
                    },
                });
            }
            trust.functions.insert(
                id.clone(),
                FunctionTrust {
                    class: *class,
                    missing_ensures: None,
                    trusted_base_reasons: reasons,
                    assuming_attributes: vec![],
                },
            );
            functions.push(FunctionInfo {
                id: id.clone(),
                rust_path: format!("{module_path}::{}", id.as_str()),
                class: *class,
                span: None,
                span_mark: SpanMark::Unmapped,
                missing_ensures: false,
                flag_reason: None,
            });
        }
        let elements = if functions.is_empty() {
            vec![]
        } else {
            es.iter()
                .enumerate()
                .map(|(i, (owner, trust_class))| SourceElement {
                    id: ElementId::new(format!("e{i}")),
                    kind: ElementKind::ProofStatement,
                    owning_function: Some(function_id(owner.index(functions.len()))),
                    span: None,
                    span_mark: SpanMark::Unmapped,
                    trust: *trust_class,
                    definition_span: None,
                })
                .collect()
        };
        let mut seen = BTreeSet::new();
        let mut mapped = Vec::new();
        for (k, module) in items.iter().enumerate() {
            let module_path = ROLLUP_MODULES[module.index(ROLLUP_MODULES.len())].0;
            let rust_path = format!("{module_path}::Item{k}");
            if !seen.insert(rust_path.clone()) {
                continue;
            }
            trust.trusted_items.push(SourceTrustedItem {
                rust_path: rust_path.clone(),
                kind: TrustedItemKind::Constant,
                module_path: module_path.to_owned(),
                span: SpanCandidates::default(),
            });
            mapped.push(TrustedItem {
                rust_path,
                kind: TrustedItemKind::Constant,
                span: None,
                span_mark: SpanMark::Unmapped,
            });
        }
        TrustedBaseCase {
            source,
            trust,
            functions,
            elements,
            items: mapped,
            analysis: verified.then(AnalysisResult::default),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;

    #[test]
    fn rollup_cases_cover_the_interesting_shapes() {
        let mut runner = TestRunner::deterministic();
        let strategy = any_rollup_case();
        let mut seen = BTreeSet::new();
        for _ in 0..300 {
            let c = strategy.new_tree(&mut runner).unwrap().current();
            for e in &c.elements {
                match (&e.owning_function, e.span_mark) {
                    (None, SpanMark::Unmapped) => seen.insert("unmapped, unknown function"),
                    (None, _) => seen.insert("mapped, unknown function"),
                    (Some(_), SpanMark::Unmapped) => seen.insert("unmapped, known function"),
                    (Some(_), SpanMark::MacroInvocationSite) => seen.insert("invocation site"),
                    (Some(_), SpanMark::Direct) => seen.insert("direct"),
                };
            }
            if c.analysis
                .obligations
                .iter()
                .any(|o| o.owning_function.is_none())
            {
                seen.insert("obligation without function");
            }
            let used: BTreeSet<&str> = c
                .source
                .functions
                .iter()
                .map(|f| f.module_path.as_str())
                .collect();
            if used.len() < ROLLUP_MODULES.len() {
                seen.insert("module without functions");
            }
            assert_eq!(c.analysis.element_statuses.len(), 3 * c.elements.len());
        }
        for case in [
            "unmapped, unknown function",
            "mapped, unknown function",
            "unmapped, known function",
            "invocation site",
            "direct",
            "obligation without function",
            "module without functions",
        ] {
            assert!(seen.contains(case), "never generated: {case}");
        }
    }

    #[test]
    fn trusted_base_cases_cover_overlapping_and_missing_bodies() {
        let mut runner = TestRunner::deterministic();
        let strategy = trusted_base_case();
        let mut seen = BTreeSet::new();
        for _ in 0..300 {
            let c = strategy.new_tree(&mut runner).unwrap().current();
            let mut lines = BTreeSet::new();
            for f in &c.source.functions {
                let class = c.trust.functions[&f.id].class;
                let external =
                    matches!(class, FunctionClass::ExternalBody | FunctionClass::External);
                match (&f.body_span, f.has_body) {
                    (_, false) if external => seen.insert("external without body"),
                    (None, true) if external => seen.insert("external body without span"),
                    (Some(s), true) if external && !c.source.source_files.contains(s.file()) => {
                        seen.insert("external body outside the Source_Files")
                    }
                    (Some(s), true) if external => {
                        for l in s.start_line()..=s.end_line() {
                            if !lines.insert((s.file().to_owned(), l)) {
                                seen.insert("shared body line");
                            }
                        }
                        true
                    }
                    _ => false,
                };
            }
            if c.elements.iter().any(|e| e.trust == TrustClass::Trusted) {
                seen.insert("trusted element");
            }
            if !c.items.is_empty() {
                seen.insert("trusted item");
            }
        }
        for case in [
            "external without body",
            "external body without span",
            "external body outside the Source_Files",
            "shared body line",
            "trusted element",
            "trusted item",
        ] {
            assert!(seen.contains(case), "never generated: {case}");
        }
    }
}
