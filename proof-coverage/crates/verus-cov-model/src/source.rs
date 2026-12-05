//! Source structure and trust (task 4.2; Requirements 3, 4, 5.1, 5.9, 13).
//!
//! Three groups of types live here:
//!
//! - the report-facing records [`FunctionInfo`], [`SourceElement`] and
//!   [`TrustedItem`], with their enums;
//! - the [`SourceModel`], the syntax-level input that the Verus_Driver builds
//!   from the Target_Crate (Spike 7: a `verus_syn` parse plus the Verus front
//!   end's post-expansion assume and admit sites) and the Trust_Mapper reads;
//! - the [`TrustMap`] and the [`ExclusionSet`], the Trust_Mapper's output as
//!   plain data, so that the trust and report crates depend only on this crate.
//!
//! Spans in the SourceModel are candidates as Verus or the parser reported
//! them; selecting a Source_Span and Span_Mark from them (Requirement 17) is
//! the job of `verus-cov-report::spans`.

use crate::ids::{ElementId, FunctionId};
use crate::span::{SourceSpan, SpanMark};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

// ---------------------------------------------------------------------------
// Classes and kinds
// ---------------------------------------------------------------------------

/// The syntax-based trust class of a function (Requirement 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FunctionClass {
    Verified,
    ExternalBody,
    External,
    ContainsAssume,
}

/// The kind of a Source_Element (Requirement 5.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ElementKind {
    ExecStatement,
    ProofStatement,
    RequiresClause,
    EnsuresClause,
    LoopInvariantClause,
    DecreasesClause,
}

impl ElementKind {
    /// Whether the kind is a specification clause rather than a statement.
    pub fn is_clause(self) -> bool {
        !matches!(
            self,
            ElementKind::ExecStatement | ElementKind::ProofStatement
        )
    }
}

/// The trust class of a Source_Element (Requirement 3.10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustClass {
    Checked,
    Trusted,
    NotVerified,
}

/// The reason recorded with a set Missing_Ensures_Flag (Requirement 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlagReason {
    NoEnsures,
    TraitSpecUnknown,
}

/// The kind of a Trusted_Item (Requirement 3.17).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustedItemKind {
    /// A constant marked external_body.
    Constant,
    /// A datatype marked external_body.
    Datatype,
    /// A type specification marked external_type_specification.
    TypeSpecification,
}

/// The mode of a function as Verus declares it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FunctionMode {
    Spec,
    Proof,
    Exec,
}

// ---------------------------------------------------------------------------
// Report-facing records (Requirement 16.6)
// ---------------------------------------------------------------------------

/// One function of the Target_Crate as the Coverage_Report lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionInfo {
    pub id: FunctionId,
    /// The qualified Rust path, such as `crate::m::S::f`.
    pub rust_path: String,
    pub class: FunctionClass,
    /// Null when Requirement 17 selects no span for the function (16.14).
    pub span: Option<SourceSpan>,
    pub span_mark: SpanMark,
    pub missing_ensures: bool,
    /// Set exactly when `missing_ensures` is (Requirement 4.3, 16.14).
    pub flag_reason: Option<FlagReason>,
}

/// One Source_Element as the Coverage_Report lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceElement {
    pub id: ElementId,
    pub kind: ElementKind,
    /// Null when the Enclosing_Function is unknown (Requirement 17.6).
    pub owning_function: Option<FunctionId>,
    pub span: Option<SourceSpan>,
    pub span_mark: SpanMark,
    pub trust: TrustClass,
    /// For an element from a macro_rules expansion, its span inside the macro
    /// definition when that lies in a Source_File; null otherwise
    /// (Requirements 17.4, 16.14).
    pub definition_span: Option<SourceSpan>,
}

/// One Trusted_Item as the Trusted_Base_Section lists it (Requirement 13.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustedItem {
    pub rust_path: String,
    pub kind: TrustedItemKind,
    /// Null when the item has no span in a Source_File (Requirement 16.14).
    pub span: Option<SourceSpan>,
    pub span_mark: SpanMark,
}

// ---------------------------------------------------------------------------
// SourceModel: the Trust_Mapper's input
// ---------------------------------------------------------------------------

/// The span information known for one construct, before Requirement 17
/// selects its Source_Span.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SpanCandidates {
    /// The construct's own span, if Verus or the parser reported one. For an
    /// element from a macro_rules expansion this is the span inside the macro
    /// definition.
    pub span: Option<SourceSpan>,
    /// The macro invocation sites that produced the construct, from the
    /// innermost outward. Empty for code written directly in a file.
    pub invocation_chain: Vec<MacroInvocation>,
}

/// One macro invocation site in an expansion chain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacroInvocation {
    /// The macro's name as written, such as `verus` or `my_assume`.
    pub macro_name: String,
    /// Whether the macro is a macro_rules macro (as opposed to the Verus
    /// syntax macros or a procedural macro), which decides Requirement 17.4.
    pub is_macro_rules: bool,
    /// The invocation, from the first character of the macro path through its
    /// closing delimiter.
    pub span: Option<SourceSpan>,
}

/// One module of the Target_Crate, including modules with no functions
/// (Requirement 12, 13.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceModule {
    /// The module path, such as `crate` or `crate::a::b`.
    pub path: String,
    /// The Source_File that holds the module's items, if it has one of its own.
    pub file: Option<String>,
}

/// Where an attribute was written, relative to the function it affects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttributeOrigin {
    /// On the function itself.
    Function,
    /// On an enclosing module.
    Module,
    /// On an enclosing impl block.
    Impl,
    /// On an enclosing trait.
    Trait,
    /// On a statement in the function body.
    Statement,
}

/// A Verus attribute that applies to a function.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceAttribute {
    /// The normalized attribute path, such as `verifier::external_body`; the
    /// old form `verifier(external_body)` normalizes to the same path.
    pub path: String,
    /// The attribute text as written, for Diagnostics (Requirement 3.12).
    pub text: String,
    pub origin: AttributeOrigin,
    pub span: Option<SourceSpan>,
}

/// The syntactic form that declares a function (Requirements 3.1, 3.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeclarationForm {
    /// An ordinary fn item, associated function, or trait method.
    FnItem,
    /// An `axiom fn` or `broadcast axiom fn`.
    AxiomFn,
    /// An `assume_specification` declaration.
    AssumeSpecification,
    /// A fn marked `external_fn_specification`.
    ExternalFnSpecification,
    /// A method of a trait marked `external_trait_specification`.
    ExternalTraitSpecificationMethod,
    /// A `const` item with a value inside `verus!`: Verus checks its value
    /// (and its `ensures`, if it has one) as a function body.
    ConstItem,
}

/// Where the declaration of the trait method a function implements was found
/// (Requirement 4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TraitDeclaration {
    /// In the Target_Crate source: the declaring function, which may be a
    /// method of an `external_trait_specification` trait (Requirement 4.6).
    InTargetCrate { function: FunctionId },
    /// Outside the Target_Crate source, for example in vstd or std.
    OutsideTargetCrate,
    /// Not located, and not known to be outside the Target_Crate (4.4).
    Unknown,
}

/// The trait method that a function implements.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraitLink {
    /// The trait path as written in the implementation.
    pub trait_path: String,
    pub method: String,
    pub declaration: TraitDeclaration,
}

/// Whether an assume site is `assume` or `admit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssumeKind {
    Assume,
    Admit,
}

/// Which source of information found an assume site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SiteSource {
    /// The syntax walk of the Source_File.
    Syntax,
    /// The Verus front end, after macro expansion (Requirement 3.2).
    FrontEnd,
}

/// One assume or admit statement (Requirement 3.7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssumeSite {
    pub kind: AssumeKind,
    /// The Source_Element of the statement, when it has one.
    pub element: Option<ElementId>,
    pub source: SiteSource,
    pub span: SpanCandidates,
}

/// A construct whose expansion the syntax walk could not inspect, such as a
/// macro invocation (Requirement 3.14).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UninspectedConstruct {
    /// What the construct is, such as `macro invocation my_macro!`.
    pub description: String,
    pub span: Option<SourceSpan>,
    /// Whether the Verus front-end output covers the construct, which makes
    /// it inspected (Requirement 3.14).
    pub covered_by_front_end: bool,
}

/// One function of the Target_Crate as the syntax walk found it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceFunction {
    pub id: FunctionId,
    pub rust_path: String,
    /// The module that defines the function directly.
    pub module_path: String,
    pub mode: FunctionMode,
    pub form: DeclarationForm,
    /// Whether the function is written inside the Verus syntax macro, which
    /// decides Verus's external-by-default rule (Requirement 3.3).
    pub in_verus_macro: bool,
    /// Every Verus attribute that applies to the function, wherever written.
    pub attributes: Vec<SourceAttribute>,
    pub has_body: bool,
    /// From the opening to the closing brace of the body (Requirement 13.5).
    pub body_span: Option<SourceSpan>,
    pub span: SpanCandidates,
    /// The function whose body contains this function item, if any.
    pub parent_function: Option<FunctionId>,
    /// Whether this is a trait method declaration.
    pub is_trait_method_declaration: bool,
    /// The trait method this function implements, if any.
    pub implements: Option<TraitLink>,
    /// Whether the declaration has a `returns` clause (Requirement 4.6).
    pub has_returns_clause: bool,
    /// How many of the declaration's own ensures-clause elements are
    /// `default_ensures` clauses (Requirement 4.6): they count as ensures
    /// clauses for the default body only, not for an implementation that
    /// overrides it. 0 when the declaration has none.
    pub default_ensures_clauses: usize,
    /// Whether Verus checks the function in bit-vector mode (`by
    /// (bit_vector)` in the signature, or `#[verifier::bit_vector]`): one
    /// bit-vector query whose hypotheses are the requires clauses and whose
    /// goals are the ensures clauses, with the body not used. Its goals are
    /// postconditions (Requirement 6.10) and it gets no body-independence
    /// warning (Requirement 15.8).
    #[serde(default)]
    pub bit_vector: bool,
    /// Whether one of the function's own ensures clauses is the literal
    /// `true`. Verus leaves such a clause out of the function's `ens%`
    /// definition, so the SMT-text fallback cannot match the definition's
    /// conjuncts to the clauses by position.
    #[serde(default)]
    pub literal_true_ensures: bool,
    /// The function's Source_Elements, in source order.
    pub elements: Vec<ElementId>,
    pub assume_sites: Vec<AssumeSite>,
    pub uninspected: Vec<UninspectedConstruct>,
}

/// One Source_Element as the syntax walk or the Verus front end found it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceModelElement {
    pub id: ElementId,
    pub kind: ElementKind,
    /// The Enclosing_Function, or `None` when it is unknown.
    pub function: Option<FunctionId>,
    pub span: SpanCandidates,
    /// Whether a requires, ensures or decreases clause belongs to a construct
    /// inside the function body (a loop, a closure, or an assert-by proof)
    /// rather than to the function itself. Such a clause is a Body_Element;
    /// the function's own clauses are not (glossary Body_Element). The syntax
    /// walk knows which it parsed; the report's element kind is the same
    /// either way (Requirement 5.9). False for statements and loop invariant
    /// clauses, which are always in the body.
    #[serde(default)]
    pub in_body: bool,
}

/// A Trusted_Item as the syntax walk found it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceTrustedItem {
    pub rust_path: String,
    pub kind: TrustedItemKind,
    pub module_path: String,
    pub span: SpanCandidates,
}

/// The syntax-level model of the Target_Crate: everything the Trust_Mapper
/// needs, built without running any Check (Requirement 3.2).
///
/// Collections are ordered (sorted `Vec`s or `BTree*`), so the model and
/// everything derived from it are deterministic (Requirement 19.5).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SourceModel {
    /// The Source_Files, as paths that the span selection can read.
    pub source_files: BTreeSet<String>,
    /// Every module, sorted by path.
    pub modules: Vec<SourceModule>,
    /// Every function, sorted by identifier.
    pub functions: Vec<SourceFunction>,
    /// Every Source_Element, sorted by identifier.
    pub elements: Vec<SourceModelElement>,
    pub trusted_items: Vec<SourceTrustedItem>,
}

impl SourceModel {
    /// The function with the given identifier.
    pub fn function(&self, id: &FunctionId) -> Option<&SourceFunction> {
        self.functions
            .binary_search_by(|f| f.id.cmp(id))
            .ok()
            .map(|i| &self.functions[i])
    }

    /// The element with the given identifier.
    pub fn element(&self, id: &ElementId) -> Option<&SourceModelElement> {
        self.elements
            .binary_search_by(|e| e.id.cmp(id))
            .ok()
            .map(|i| &self.elements[i])
    }

    /// Sorts every collection by its key, so that lookups work and the model
    /// is in canonical order.
    pub fn normalize(&mut self) {
        self.modules.sort_by(|a, b| a.path.cmp(&b.path));
        self.functions.sort_by(|a, b| a.id.cmp(&b.id));
        self.elements.sort_by(|a, b| a.id.cmp(&b.id));
        self.trusted_items
            .sort_by(|a, b| a.rust_path.cmp(&b.rust_path));
    }
}

// ---------------------------------------------------------------------------
// ExclusionSet (Requirement 3.11)
// ---------------------------------------------------------------------------

/// The functions that the Verus_Arguments exclude from verification in the
/// run, computed from the arguments by Verus's own filter rules (Spike 7).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ExclusionSet(BTreeSet<FunctionId>);

impl ExclusionSet {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, f: FunctionId) -> bool {
        self.0.insert(f)
    }

    pub fn contains(&self, f: &FunctionId) -> bool {
        self.0.contains(f)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &FunctionId> {
        self.0.iter()
    }
}

impl FromIterator<FunctionId> for ExclusionSet {
    fn from_iter<I: IntoIterator<Item = FunctionId>>(iter: I) -> Self {
        Self(iter.into_iter().collect())
    }
}

// ---------------------------------------------------------------------------
// TrustMap: the Trust_Mapper's output
// ---------------------------------------------------------------------------

/// What the Trust_Mapper could not handle in a function, which adds the
/// function to the Trusted_Base (Requirements 3.12, 3.14).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UnsupportedCause {
    /// A Verus attribute absent from the known-attribute list (3.12).
    UnknownAttribute {
        attribute_text: String,
        span: Option<SourceSpan>,
    },
    /// A construct whose content the Trust_Mapper could not inspect (3.14).
    UninspectedConstruct {
        description: String,
        span: Option<SourceSpan>,
    },
}

/// One reason a function is in the Trusted_Base (Requirement 13.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TrustedBaseReason {
    ExternalBody,
    External,
    ContainsAssume,
    /// An Unsupported_Feature Diagnostic recorded by the Trust_Mapper.
    UnsupportedFeature {
        cause: UnsupportedCause,
    },
}

/// An attribute by which Verus assumes something about a function
/// (Requirement 3.15).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssumingAttribute {
    pub attribute_text: String,
    pub span: Option<SourceSpan>,
}

/// The Trust_Mapper's result for one function.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionTrust {
    pub class: FunctionClass,
    /// The Flag_Reason when the Missing_Ensures_Flag is set.
    pub missing_ensures: Option<FlagReason>,
    /// Every reason the function is in the Trusted_Base; empty when it is not.
    pub trusted_base_reasons: Vec<TrustedBaseReason>,
    /// Attributes that made the function Contains_Assume (Requirement 3.15).
    pub assuming_attributes: Vec<AssumingAttribute>,
}

impl FunctionTrust {
    /// Whether the function is in the Trusted_Base.
    pub fn in_trusted_base(&self) -> bool {
        !self.trusted_base_reasons.is_empty()
    }
}

/// The Trust_Mapper's result for one Source_Element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElementTrust {
    pub class: TrustClass,
    /// Whether Not_Verified comes from the Verus_Arguments, which the reports
    /// show as Status_Reason excluded_by_arguments (Requirement 3.11).
    pub excluded_by_arguments: bool,
}

/// The kind of a note the Trust_Mapper records; the Report_Writer turns each
/// into a Diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustNoteKind {
    /// Requirements 3.12 and 3.14 (an Unsupported_Feature Diagnostic).
    UnsupportedFeature,
    /// Requirement 3.16.
    SpecAlias,
    /// Requirement 4.4: the trait declaration could not be located.
    TraitDeclarationNotLocated,
}

/// A note the Trust_Mapper records about a function.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustNote {
    pub kind: TrustNoteKind,
    pub function: FunctionId,
    pub message: String,
    pub span: Option<SourceSpan>,
}

/// The Trust_Mapper's output as plain data (Requirements 3, 4, 13).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TrustMap {
    pub functions: BTreeMap<FunctionId, FunctionTrust>,
    pub elements: BTreeMap<ElementId, ElementTrust>,
    pub trusted_items: Vec<SourceTrustedItem>,
    pub notes: Vec<TrustNote>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(id: &str) -> FunctionId {
        FunctionId::new(id)
    }

    fn json<T: Serialize>(v: &T) -> String {
        serde_json::to_string(v).unwrap()
    }

    #[test]
    fn enums_serialize_snake_case() {
        assert_eq!(json(&FunctionClass::ContainsAssume), "\"contains_assume\"");
        assert_eq!(json(&ElementKind::DecreasesClause), "\"decreases_clause\"");
        assert_eq!(json(&TrustClass::NotVerified), "\"not_verified\"");
        assert_eq!(
            json(&FlagReason::TraitSpecUnknown),
            "\"trait_spec_unknown\""
        );
        assert_eq!(
            json(&TrustedItemKind::TypeSpecification),
            "\"type_specification\""
        );
    }

    #[test]
    fn element_kind_clauses() {
        assert!(!ElementKind::ExecStatement.is_clause());
        assert!(!ElementKind::ProofStatement.is_clause());
        assert!(ElementKind::RequiresClause.is_clause());
        assert!(ElementKind::DecreasesClause.is_clause());
    }

    #[test]
    fn trusted_base_reason_shape() {
        let r = TrustedBaseReason::UnsupportedFeature {
            cause: UnsupportedCause::UnknownAttribute {
                attribute_text: "#[verifier::new_thing]".into(),
                span: None,
            },
        };
        let json = serde_json::to_string(&r).unwrap();
        assert_eq!(
            json,
            r##"{"kind":"unsupported_feature","cause":{"kind":"unknown_attribute","attribute_text":"#[verifier::new_thing]","span":null}}"##
        );
        assert_eq!(serde_json::from_str::<TrustedBaseReason>(&json).unwrap(), r);
        assert_eq!(
            serde_json::to_string(&TrustedBaseReason::ExternalBody).unwrap(),
            r#"{"kind":"external_body"}"#
        );
    }

    #[test]
    fn source_model_lookup_after_normalize() {
        let func = |id: &str| SourceFunction {
            bit_vector: false,
            literal_true_ensures: false,
            id: f(id),
            rust_path: format!("crate::{id}"),
            module_path: "crate".into(),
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
        };
        let mut m = SourceModel {
            functions: vec![func("f2"), func("f0"), func("f1")],
            ..Default::default()
        };
        m.normalize();
        assert_eq!(m.function(&f("f1")).unwrap().rust_path, "crate::f1");
        assert!(m.function(&f("f9")).is_none());
        let back: SourceModel = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert_eq!(back, m);
    }

    #[test]
    fn exclusion_set() {
        let set: ExclusionSet = [f("b"), f("a"), f("b")].into_iter().collect();
        assert_eq!(set.len(), 2);
        assert!(set.contains(&f("a")));
        assert!(!set.contains(&f("c")));
        assert_eq!(serde_json::to_string(&set).unwrap(), r#"["a","b"]"#);
    }

    #[test]
    fn function_trust_membership() {
        let mut t = FunctionTrust {
            class: FunctionClass::Verified,
            missing_ensures: None,
            trusted_base_reasons: vec![],
            assuming_attributes: vec![],
        };
        assert!(!t.in_trusted_base());
        t.trusted_base_reasons
            .push(TrustedBaseReason::ContainsAssume);
        assert!(t.in_trusted_base());
    }
}
