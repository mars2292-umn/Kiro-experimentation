//! The Trusted_Base_Section (task 16.6; Requirements 3.17, 13).
//!
//! Module counts cover the functions whose `module_path` is that module, and
//! the Trusted_Items whose `module_path` is that module (Requirement 13.2).
//! The Target_Crate's counts are the sums over the modules, so the
//! aggregation invariant of Requirement 13.7 holds by construction. The
//! line counts of Requirement 13.5 count each `(file, line)` at most once per
//! scope, so the Target_Crate's line counts are computed over the whole crate
//! rather than summed (Requirement 13.7 does not cover them).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use verus_cov_model::analysis::AnalysisResult;
use verus_cov_model::ids::{ElementId, FunctionId};
use verus_cov_model::report::{
    ModuleTrustedBase, TrustedBaseCounts, TrustedBaseFunction, TrustedBaseLineCounts,
    TrustedBaseSection, TrustedElement, TrustedElementUse,
};
use verus_cov_model::source::{
    AssumeKind, AssumeSite, FunctionClass, FunctionInfo, SourceElement, SourceFunction,
    SourceModel, TrustClass, TrustMap, TrustedBaseReason, TrustedItem,
};
use verus_cov_model::span::SourceSpan;

/// What the Trusted_Base_Section is built from, for both Result_Status
/// values.
#[derive(Debug, Clone, Copy)]
pub struct TrustedBaseInput<'a> {
    /// Modules, each function's module, body span and assume sites, and the
    /// Source_Files.
    pub source: &'a SourceModel,
    /// Function_Classes, Trusted_Base reasons and Trusted_Items with their
    /// modules.
    pub trust: &'a TrustMap,
    /// Every function, with its selected span.
    pub functions: &'a [FunctionInfo],
    /// Every Source_Element, with its selected span and Trust_Class.
    pub elements: &'a [SourceElement],
    /// The Trusted_Items with their selected spans, one per Trusted_Item of
    /// the TrustMap (matched by qualified name).
    pub items: &'a [TrustedItem],
    /// The analysis of a verified run; `None` for a verification_failed run,
    /// whose Trusted elements then carry no obligation list (Requirement
    /// 13.4).
    pub analysis: Option<&'a AnalysisResult>,
}

/// An input that is not consistent with itself: a producer bug.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrustedBaseError {
    /// A function missing from the TrustMap or from the function list.
    UnknownFunction(FunctionId),
    /// A function or Trusted_Item whose module is not in the module list.
    UnknownModule(String),
    /// A Source_Element with Trust_Class Trusted and no owning function, which
    /// no module can count (Trusted elements are assume and admit statements
    /// and clauses of External_Body functions, so they always have one).
    TrustedElementWithoutFunction(ElementId),
    /// A Trusted_Item with no counterpart of the same qualified name in the
    /// TrustMap, or the reverse.
    UnmatchedTrustedItem(String),
}

impl fmt::Display for TrustedBaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TrustedBaseError::UnknownFunction(id) => write!(
                f,
                "function {} is missing from the trust map or the function list",
                id.as_str()
            ),
            TrustedBaseError::UnknownModule(m) => {
                write!(f, "module {m} is not in the module list")
            }
            TrustedBaseError::TrustedElementWithoutFunction(e) => write!(
                f,
                "Trusted Source_Element {} has no owning function",
                e.as_str()
            ),
            TrustedBaseError::UnmatchedTrustedItem(p) => {
                write!(f, "Trusted_Item {p} is not in both item lists")
            }
        }
    }
}

impl std::error::Error for TrustedBaseError {}

/// The Trusted_Base_Section (Requirements 13.1 to 13.7).
pub fn build_trusted_base(
    input: &TrustedBaseInput<'_>,
) -> Result<TrustedBaseSection, TrustedBaseError> {
    let infos: BTreeMap<&FunctionId, &FunctionInfo> =
        input.functions.iter().map(|f| (&f.id, f)).collect();
    let mut modules: BTreeMap<&str, ModuleAcc> = input
        .source
        .modules
        .iter()
        .map(|m| (m.path.as_str(), ModuleAcc::default()))
        .collect();
    let mut crate_lines = LineSets::default();
    let mut function_list = Vec::new();
    let mut module_of: BTreeMap<&FunctionId, &str> = BTreeMap::new();

    for f in &input.source.functions {
        let trust = input
            .trust
            .functions
            .get(&f.id)
            .ok_or_else(|| TrustedBaseError::UnknownFunction(f.id.clone()))?;
        let info = infos
            .get(&f.id)
            .ok_or_else(|| TrustedBaseError::UnknownFunction(f.id.clone()))?;
        let acc = modules
            .get_mut(f.module_path.as_str())
            .ok_or_else(|| TrustedBaseError::UnknownModule(f.module_path.clone()))?;
        module_of.insert(&f.id, f.module_path.as_str());

        let c = &mut acc.counts;
        match trust.class {
            FunctionClass::ExternalBody => c.external_body_functions += 1,
            FunctionClass::External => c.external_functions += 1,
            FunctionClass::ContainsAssume => {
                c.contains_assume_functions += 1;
                let (assumes, admits) = assume_and_admit_count(&f.assume_sites);
                c.assume_statements += assumes;
                c.admit_statements += admits;
            }
            FunctionClass::Verified => {}
        }
        if trust
            .trusted_base_reasons
            .iter()
            .any(|r| matches!(r, TrustedBaseReason::UnsupportedFeature { .. }))
        {
            c.unsupported_feature_functions += 1;
        }
        if trust.in_trusted_base() {
            c.trusted_base_functions += 1;
            function_list.push(TrustedBaseFunction {
                function: f.id.clone(),
                class: trust.class,
                span: info.span.clone(),
                reasons: trust.trusted_base_reasons.clone(),
                assuming_attributes: trust.assuming_attributes.clone(),
            });
        }
        acc.lines
            .add_body(trust.class, f, &input.source.source_files);
        crate_lines.add_body(trust.class, f, &input.source.source_files);
    }
    function_list.sort_by(|a, b| a.function.cmp(&b.function));

    let mut elements = Vec::new();
    for e in input
        .elements
        .iter()
        .filter(|e| e.trust == TrustClass::Trusted)
    {
        let owner = e
            .owning_function
            .as_ref()
            .ok_or_else(|| TrustedBaseError::TrustedElementWithoutFunction(e.id.clone()))?;
        let module = module_of
            .get(owner)
            .ok_or_else(|| TrustedBaseError::UnknownFunction(owner.clone()))?;
        modules
            .get_mut(module)
            .expect("module_of names listed modules")
            .counts
            .trusted_elements += 1;
        elements.push(TrustedElement {
            element: e.id.clone(),
            kind: e.kind,
            span: e.span.clone(),
            owning_function: e.owning_function.clone(),
            covered_obligations: input.analysis.map(|a| covered_uses(a, &e.id)),
        });
    }
    elements.sort_by(|a, b| a.element.cmp(&b.element));

    let mapped: BTreeSet<&str> = input.items.iter().map(|i| i.rust_path.as_str()).collect();
    for item in &input.trust.trusted_items {
        if !mapped.contains(item.rust_path.as_str()) {
            return Err(TrustedBaseError::UnmatchedTrustedItem(
                item.rust_path.clone(),
            ));
        }
        modules
            .get_mut(item.module_path.as_str())
            .ok_or_else(|| TrustedBaseError::UnknownModule(item.module_path.clone()))?
            .counts
            .trusted_items += 1;
    }
    let known: BTreeSet<&str> = input
        .trust
        .trusted_items
        .iter()
        .map(|i| i.rust_path.as_str())
        .collect();
    if let Some(extra) = input
        .items
        .iter()
        .find(|i| !known.contains(i.rust_path.as_str()))
    {
        return Err(TrustedBaseError::UnmatchedTrustedItem(
            extra.rust_path.clone(),
        ));
    }
    let mut items = input.items.to_vec();
    items.sort_by(|a, b| a.rust_path.cmp(&b.rust_path));

    let mut crate_counts = TrustedBaseCounts::default();
    let modules: Vec<ModuleTrustedBase> = modules
        .into_iter()
        .map(|(path, acc)| {
            crate_counts.merge(&acc.counts);
            ModuleTrustedBase {
                module_path: path.to_owned(),
                counts: acc.counts,
                line_counts: acc.lines.counts(),
            }
        })
        .collect();

    Ok(TrustedBaseSection {
        functions: function_list,
        items,
        elements,
        crate_counts,
        crate_line_counts: crate_lines.counts(),
        modules,
    })
}

#[derive(Default)]
struct ModuleAcc {
    counts: TrustedBaseCounts,
    lines: LineSets,
}

/// The lines of External_Body and External bodies in one scope, each
/// `(file, line)` once (Requirement 13.5).
#[derive(Default)]
struct LineSets {
    external_body: BTreeSet<(String, u32)>,
    external: BTreeSet<(String, u32)>,
    bodies_without_span: usize,
}

impl LineSets {
    fn add_body(
        &mut self,
        class: FunctionClass,
        f: &SourceFunction,
        source_files: &BTreeSet<String>,
    ) {
        let set = match class {
            FunctionClass::ExternalBody => &mut self.external_body,
            FunctionClass::External => &mut self.external,
            _ => return,
        };
        if !f.has_body {
            // A function without a body contributes 0 lines and is not a
            // body without a span.
            return;
        }
        match f
            .body_span
            .as_ref()
            .filter(|s| source_files.contains(s.file()))
        {
            Some(span) => set.extend(body_lines(span).map(|l| (span.file().to_owned(), l))),
            None => self.bodies_without_span += 1,
        }
    }

    fn counts(&self) -> TrustedBaseLineCounts {
        TrustedBaseLineCounts {
            external_body_lines: self.external_body.len(),
            external_lines: self.external.len(),
            bodies_without_span: self.bodies_without_span,
        }
    }
}

/// The lines of a body: from the line of its opening brace (the span's
/// start) to the line of its closing brace (the span's end line, since the
/// end is just after the brace), inclusive.
pub fn body_lines(body_span: &SourceSpan) -> std::ops::RangeInclusive<u32> {
    body_span.start_line()..=body_span.end_line()
}

/// The number of assume and of admit statements among a function's sites.
/// A statement that both the syntax walk and the Verus front end found is
/// counted once: sites with the same Source_Element, or without one but with
/// the same span candidates, are the same statement.
fn assume_and_admit_count(sites: &[AssumeSite]) -> (usize, usize) {
    let mut distinct: Vec<&AssumeSite> = Vec::new();
    for s in sites {
        let same = |d: &&AssumeSite| {
            d.kind == s.kind
                && match (&d.element, &s.element) {
                    (Some(a), Some(b)) => a == b,
                    (None, None) => d.span == s.span,
                    _ => false,
                }
        };
        if !distinct.iter().any(same) {
            distinct.push(s);
        }
    }
    let assumes = distinct
        .iter()
        .filter(|s| s.kind == AssumeKind::Assume)
        .count();
    (assumes, distinct.len() - assumes)
}

/// The Covered Obligation_Statuses of one element, sorted by obligation
/// identifier (Requirement 13.4).
fn covered_uses(analysis: &AnalysisResult, element: &ElementId) -> Vec<TrustedElementUse> {
    let mut uses: Vec<TrustedElementUse> = analysis
        .obligation_statuses
        .iter()
        .filter(|s| &s.element == element)
        .filter_map(|s| TrustedElementUse::new(s.obligation.clone(), s.status))
        .collect();
    uses.sort_by(|a, b| a.obligation().cmp(b.obligation()));
    uses
}

#[cfg(test)]
mod tests {
    use super::*;
    use verus_cov_model::ids::{CheckId, ObligationId};
    use verus_cov_model::source::{
        AssumingAttribute, DeclarationForm, ElementKind, FunctionMode, FunctionTrust, SiteSource,
        SourceModule, SourceTrustedItem, SpanCandidates, TrustedItemKind, UnsupportedCause,
    };
    use verus_cov_model::span::SpanMark;
    use verus_cov_model::status::{ObligationStatus, ObligationStatusEntry, StatusReason};

    fn fid(s: &str) -> FunctionId {
        FunctionId::new(s)
    }

    fn span(file: &str, start: u32, end: u32) -> SourceSpan {
        SourceSpan::new(file, start, 1, end, 2).unwrap()
    }

    fn site(kind: AssumeKind, element: Option<&str>, source: SiteSource, line: u32) -> AssumeSite {
        AssumeSite {
            kind,
            element: element.map(ElementId::new),
            source,
            span: SpanCandidates {
                span: Some(span("src/lib.rs", line, line)),
                invocation_chain: vec![],
            },
        }
    }

    fn function(id: &str, module: &str, body: Option<SourceSpan>) -> SourceFunction {
        SourceFunction {
            bit_vector: false,
            literal_true_ensures: false,
            id: fid(id),
            rust_path: format!("{module}::{id}"),
            module_path: module.into(),
            mode: FunctionMode::Exec,
            form: DeclarationForm::FnItem,
            in_verus_macro: true,
            attributes: vec![],
            has_body: true,
            body_span: body,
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

    fn trust(class: FunctionClass, reasons: Vec<TrustedBaseReason>) -> FunctionTrust {
        FunctionTrust {
            class,
            missing_ensures: None,
            trusted_base_reasons: reasons,
            assuming_attributes: vec![],
        }
    }

    fn info(id: &str, class: FunctionClass) -> FunctionInfo {
        FunctionInfo {
            id: fid(id),
            rust_path: format!("crate::{id}"),
            class,
            span: Some(span("src/lib.rs", 1, 1)),
            span_mark: SpanMark::Direct,
            missing_ensures: false,
            flag_reason: None,
        }
    }

    fn trusted_element(id: &str, owner: &str) -> SourceElement {
        SourceElement {
            id: ElementId::new(id),
            kind: ElementKind::ProofStatement,
            owning_function: Some(fid(owner)),
            span: None,
            span_mark: SpanMark::Unmapped,
            trust: TrustClass::Trusted,
            definition_span: None,
        }
    }

    struct Fixture {
        source: SourceModel,
        trust: TrustMap,
        functions: Vec<FunctionInfo>,
        elements: Vec<SourceElement>,
        items: Vec<TrustedItem>,
        analysis: AnalysisResult,
    }

    impl Fixture {
        fn input(&self, verified: bool) -> TrustedBaseInput<'_> {
            TrustedBaseInput {
                source: &self.source,
                trust: &self.trust,
                functions: &self.functions,
                elements: &self.elements,
                items: &self.items,
                analysis: verified.then_some(&self.analysis),
            }
        }
    }

    /// Modules `crate` and `crate::m` and an empty `crate::z`.
    ///
    /// - `eb1` (crate): External_Body, body lines 10 to 14 of lib.rs.
    /// - `eb2` (crate): External_Body nested in `eb1`, lines 12 to 13.
    /// - `eb3` (crate::m): External_Body with a body outside the Source_Files.
    /// - `ex1` (crate::m): External, lines 1 to 3 of m.rs.
    /// - `ca1` (crate): Contains_Assume with two assumes (one found twice)
    ///   and one admit; also an Unsupported_Feature reason.
    /// - `v1` (crate::m): Verified, with only an Unsupported_Feature reason.
    /// - `v2` (crate): Verified, not in the Trusted_Base.
    fn fixture() -> Fixture {
        let module = |p: &str| SourceModule {
            path: p.into(),
            file: None,
        };
        let mut ca1 = function("ca1", "crate", Some(span("src/lib.rs", 20, 30)));
        ca1.assume_sites = vec![
            site(AssumeKind::Assume, Some("a1"), SiteSource::Syntax, 21),
            site(AssumeKind::Assume, Some("a1"), SiteSource::FrontEnd, 21),
            site(AssumeKind::Assume, None, SiteSource::FrontEnd, 22),
            site(AssumeKind::Admit, Some("a3"), SiteSource::Syntax, 23),
        ];
        let mut eb2 = function("eb2", "crate", Some(span("src/lib.rs", 12, 13)));
        eb2.parent_function = Some(fid("eb1"));
        let mut source = SourceModel {
            source_files: ["src/lib.rs".to_string(), "src/m.rs".to_string()]
                .into_iter()
                .collect(),
            modules: vec![module("crate"), module("crate::m"), module("crate::z")],
            functions: vec![
                function("eb1", "crate", Some(span("src/lib.rs", 10, 14))),
                eb2,
                function("eb3", "crate::m", Some(span("/elsewhere/gen.rs", 1, 9))),
                function("ex1", "crate::m", Some(span("src/m.rs", 1, 3))),
                ca1,
                function("v1", "crate::m", None),
                function("v2", "crate", Some(span("src/lib.rs", 40, 50))),
            ],
            ..Default::default()
        };
        source.normalize();

        let unsupported = || TrustedBaseReason::UnsupportedFeature {
            cause: UnsupportedCause::UnknownAttribute {
                attribute_text: "#[verifier::new_thing]".into(),
                span: None,
            },
        };
        let mut ca1_trust = trust(
            FunctionClass::ContainsAssume,
            vec![TrustedBaseReason::ContainsAssume, unsupported()],
        );
        ca1_trust.assuming_attributes = vec![AssumingAttribute {
            attribute_text: "#[verifier::assume_x]".into(),
            span: None,
        }];
        let trust_map = TrustMap {
            functions: [
                (
                    fid("eb1"),
                    trust(
                        FunctionClass::ExternalBody,
                        vec![TrustedBaseReason::ExternalBody],
                    ),
                ),
                (
                    fid("eb2"),
                    trust(
                        FunctionClass::ExternalBody,
                        vec![TrustedBaseReason::ExternalBody],
                    ),
                ),
                (
                    fid("eb3"),
                    trust(
                        FunctionClass::ExternalBody,
                        vec![TrustedBaseReason::ExternalBody],
                    ),
                ),
                (
                    fid("ex1"),
                    trust(FunctionClass::External, vec![TrustedBaseReason::External]),
                ),
                (fid("ca1"), ca1_trust),
                (
                    fid("v1"),
                    trust(FunctionClass::Verified, vec![unsupported()]),
                ),
                (fid("v2"), trust(FunctionClass::Verified, vec![])),
            ]
            .into_iter()
            .collect(),
            elements: BTreeMap::new(),
            trusted_items: vec![SourceTrustedItem {
                rust_path: "crate::m::K".into(),
                kind: TrustedItemKind::Constant,
                module_path: "crate::m".into(),
                span: SpanCandidates::default(),
            }],
            notes: vec![],
        };
        let functions = source
            .functions
            .iter()
            .map(|f| info(f.id.as_str(), trust_map.functions[&f.id].class))
            .collect();
        let elements = vec![
            trusted_element("a3", "ca1"),
            trusted_element("a1", "ca1"),
            trusted_element("r1", "eb3"),
            SourceElement {
                trust: TrustClass::Checked,
                ..trusted_element("c1", "v2")
            },
        ];
        let items = vec![TrustedItem {
            rust_path: "crate::m::K".into(),
            kind: TrustedItemKind::Constant,
            span: None,
            span_mark: SpanMark::Unmapped,
        }];
        let entry = |el: &str, o: &str, status, check: Option<&str>| {
            ObligationStatusEntry::new(
                ElementId::new(el),
                ObligationId::new(o),
                status,
                check.map(CheckId::new),
            )
            .unwrap()
        };
        let analysis = AnalysisResult {
            obligation_statuses: vec![
                entry("a1", "o2", ObligationStatus::Necessary, Some("c1")),
                entry(
                    "a1",
                    "o1",
                    ObligationStatus::assumed(StatusReason::Unknown).unwrap(),
                    Some("c2"),
                ),
                entry("a1", "o3", ObligationStatus::Redundant, Some("c3")),
                entry("a3", "o1", ObligationStatus::Unused, Some("c4")),
            ],
            ..Default::default()
        };
        Fixture {
            source,
            trust: trust_map,
            functions,
            elements,
            items,
            analysis,
        }
    }

    fn module<'a>(s: &'a TrustedBaseSection, path: &str) -> &'a ModuleTrustedBase {
        s.modules.iter().find(|m| m.module_path == path).unwrap()
    }

    #[test]
    fn function_list_has_each_trusted_base_function_once_with_reasons() {
        let s = build_trusted_base(&fixture().input(true)).unwrap();
        let ids: Vec<&str> = s.functions.iter().map(|f| f.function.as_str()).collect();
        assert_eq!(ids, ["ca1", "eb1", "eb2", "eb3", "ex1", "v1"]);
        let ca1 = &s.functions[0];
        assert_eq!(ca1.class, FunctionClass::ContainsAssume);
        assert_eq!(ca1.reasons.len(), 2);
        assert_eq!(ca1.assuming_attributes.len(), 1);
        assert!(ca1.span.is_some());
        let v1 = s.functions.last().unwrap();
        assert_eq!(v1.class, FunctionClass::Verified);
        assert!(matches!(
            v1.reasons[..],
            [TrustedBaseReason::UnsupportedFeature { .. }]
        ));
    }

    #[test]
    fn counts_per_module_and_aggregation_invariant() {
        let s = build_trusted_base(&fixture().input(true)).unwrap();
        let root = module(&s, "crate").counts;
        assert_eq!(root.external_body_functions, 2);
        assert_eq!(root.contains_assume_functions, 1);
        assert_eq!(root.unsupported_feature_functions, 1);
        assert_eq!(root.trusted_base_functions, 3);
        assert_eq!(
            root.assume_statements, 2,
            "the twice-found assume counts once"
        );
        assert_eq!(root.admit_statements, 1);
        assert_eq!(root.trusted_elements, 2);
        let m = module(&s, "crate::m").counts;
        assert_eq!(m.external_body_functions, 1);
        assert_eq!(m.external_functions, 1);
        assert_eq!(m.unsupported_feature_functions, 1);
        assert_eq!(m.trusted_base_functions, 3);
        assert_eq!(m.trusted_elements, 1);
        assert_eq!(m.trusted_items, 1);
        // The empty module is listed with zero counts.
        let z = module(&s, "crate::z");
        assert_eq!(z.counts, TrustedBaseCounts::default());
        assert_eq!(z.line_counts, TrustedBaseLineCounts::default());

        // Requirement 13.7, field by field.
        let mut sum = TrustedBaseCounts::default();
        for m in &s.modules {
            sum.merge(&m.counts);
        }
        assert_eq!(s.crate_counts, sum);
        assert_eq!(s.crate_counts.trusted_base_functions, s.functions.len());
        assert_eq!(s.crate_counts.trusted_elements, s.elements.len());
        assert_eq!(s.crate_counts.trusted_items, s.items.len());
    }

    #[test]
    fn line_counts_count_each_line_once() {
        let s = build_trusted_base(&fixture().input(true)).unwrap();
        // eb1 covers 10..=14 and the nested eb2 12..=13: 5 lines, not 7.
        let root = module(&s, "crate").line_counts;
        assert_eq!(root.external_body_lines, 5);
        assert_eq!(root.external_lines, 0);
        assert_eq!(root.bodies_without_span, 0);
        let m = module(&s, "crate::m").line_counts;
        assert_eq!(
            m.external_body_lines, 0,
            "eb3's body is outside the Source_Files"
        );
        assert_eq!(m.bodies_without_span, 1);
        assert_eq!(m.external_lines, 3);
        assert_eq!(
            s.crate_line_counts,
            TrustedBaseLineCounts {
                external_body_lines: 5,
                external_lines: 3,
                bodies_without_span: 1,
            }
        );
    }

    #[test]
    fn functions_without_a_body_contribute_nothing() {
        let mut f = fixture();
        let eb3 = f
            .source
            .functions
            .iter_mut()
            .find(|x| x.id.as_str() == "eb3")
            .unwrap();
        eb3.has_body = false;
        eb3.body_span = None;
        let s = build_trusted_base(&f.input(true)).unwrap();
        assert_eq!(module(&s, "crate::m").line_counts.bodies_without_span, 0);
    }

    #[test]
    fn trusted_elements_list_covered_obligations_only_when_verified() {
        let s = build_trusted_base(&fixture().input(true)).unwrap();
        let ids: Vec<&str> = s.elements.iter().map(|e| e.element.as_str()).collect();
        assert_eq!(ids, ["a1", "a3", "r1"]);
        let a1 = s.elements[0].covered_obligations.as_ref().unwrap();
        let obligations: Vec<&str> = a1.iter().map(|u| u.obligation().as_str()).collect();
        assert_eq!(obligations, ["o1", "o2"], "sorted; redundant o3 left out");
        assert_eq!(
            a1[0].status(),
            ObligationStatus::assumed(StatusReason::Unknown).unwrap()
        );
        // a3 is Unused for o1 and r1 has no status: both get an empty list.
        assert_eq!(s.elements[1].covered_obligations, Some(vec![]));
        assert_eq!(s.elements[2].covered_obligations, Some(vec![]));
        assert_eq!(s.elements[0].owning_function, Some(fid("ca1")));

        let failed = build_trusted_base(&fixture().input(false)).unwrap();
        assert!(
            failed
                .elements
                .iter()
                .all(|e| e.covered_obligations.is_none())
        );
        // Everything else is the same for both Result_Status values.
        assert_eq!(failed.crate_counts, s.crate_counts);
        assert_eq!(failed.functions, s.functions);
    }

    #[test]
    fn inconsistent_inputs_are_errors() {
        let mut f = fixture();
        f.trust.functions.remove(&fid("v2"));
        assert_eq!(
            build_trusted_base(&f.input(true)),
            Err(TrustedBaseError::UnknownFunction(fid("v2")))
        );

        let mut f = fixture();
        f.elements[0].owning_function = None;
        assert!(matches!(
            build_trusted_base(&f.input(true)),
            Err(TrustedBaseError::TrustedElementWithoutFunction(_))
        ));

        let mut f = fixture();
        f.items.clear();
        assert_eq!(
            build_trusted_base(&f.input(true)),
            Err(TrustedBaseError::UnmatchedTrustedItem("crate::m::K".into()))
        );

        let mut f = fixture();
        f.source.modules.retain(|m| m.path != "crate::m");
        assert!(matches!(
            build_trusted_base(&f.input(true)),
            Err(TrustedBaseError::UnknownModule(_))
        ));
    }

    #[test]
    fn body_lines_are_inclusive() {
        assert_eq!(body_lines(&span("a.rs", 3, 3)).count(), 1);
        assert_eq!(body_lines(&span("a.rs", 3, 7)).count(), 5);
    }
}
