//! The Trust_Mapper: builds the [`TrustMap`] from the [`SourceModel`]
//! (Requirements 3 and 4).
//!
//! Task 14.1 fills, for every function, the Function_Class, the Trusted_Base
//! reasons and the attributes of Requirement 3.15; the Trusted_Items; and the
//! notes of Requirements 3.12, 3.14 and 3.16. Task 14.4 adds the
//! Trust_Class of every Source_Element (`TrustMap::elements`, see
//! [`crate::trust_class`]), the only part that depends on the ExclusionSet.
//! Task 14.6 adds the Missing_Ensures_Flag (`FunctionTrust::missing_ensures`)
//! and the Requirement 4.4 note, see [`crate::missing_ensures`].
//!
//! Everything is read from the SourceModel, which the Verus_Driver builds
//! before any Check, so the result does not depend on the Verus_Cov_Options
//! or on any Check (Requirement 3.2).

use crate::function_class::{
    AttributeEffect, ParentContext, assuming_attributes, attribute_effects, function_class,
    unknown_attributes,
};
use crate::known_attributes::attribute_arguments;
use crate::missing_ensures::{ModelIndex, missing_ensures, trait_not_located_note};
use crate::trust_class::map_elements;
use std::collections::BTreeMap;
use verus_cov_model::ids::FunctionId;
use verus_cov_model::source::{
    AssumingAttribute, ExclusionSet, FunctionClass, FunctionTrust, SourceFunction, SourceModel,
    TrustMap, TrustNote, TrustNoteKind, TrustedBaseReason, UnsupportedCause,
};

/// Classifies a Target_Crate by trust (design, Trust_Mapper).
pub trait TrustMapper {
    fn classify(&self, source: &SourceModel, exclusions: &ExclusionSet) -> TrustMap;
}

/// The Trust_Mapper over a SourceModel.
#[derive(Debug, Clone, Copy, Default)]
pub struct SyntaxTrustMapper;

impl TrustMapper for SyntaxTrustMapper {
    fn classify(&self, source: &SourceModel, exclusions: &ExclusionSet) -> TrustMap {
        // The ExclusionSet decides Trust_Classes (Requirement 3.11), never a
        // Function_Class: the functions are classified without it.
        let mut map = map_functions(source);
        map.elements = map_elements(source, &map.functions, exclusions);
        map
    }
}

/// The Function_Class part of the TrustMap (task 14.1).
pub fn map_functions(source: &SourceModel) -> TrustMap {
    let by_id: BTreeMap<&FunctionId, &SourceFunction> =
        source.functions.iter().map(|f| (&f.id, f)).collect();
    let mut contexts: BTreeMap<FunctionId, ParentContext> = BTreeMap::new();
    let mut map = TrustMap::default();
    let index = ModelIndex::new(source);
    let mut ids: Vec<&FunctionId> = by_id.keys().copied().collect();
    ids.sort();
    for id in ids {
        let f = by_id[id];
        let ctx = context_of(f, &by_id, &mut contexts, 0);
        let mut trust = function_trust(f, ctx.class);
        trust.missing_ensures = missing_ensures(&index, f, ctx.class);
        map.notes.extend(notes_for(f, ctx.class));
        map.notes.extend(trait_not_located_note(&index, f));
        map.functions.insert(f.id.clone(), trust);
    }
    map.trusted_items = source.trusted_items.clone();
    map.trusted_items
        .sort_by(|a, b| a.rust_path.cmp(&b.rust_path));
    map
}

/// The verification state and class of `f`, computing its parents' first.
/// A parent that is missing from the model, or a cycle (never produced by a
/// real crate), is treated as no parent.
fn context_of(
    f: &SourceFunction,
    by_id: &BTreeMap<&FunctionId, &SourceFunction>,
    memo: &mut BTreeMap<FunctionId, ParentContext>,
    depth: usize,
) -> ParentContext {
    if let Some(c) = memo.get(&f.id) {
        return *c;
    }
    let parent = match &f.parent_function {
        Some(p) if depth < by_id.len() => by_id
            .get(p)
            .map(|pf| context_of(pf, by_id, memo, depth + 1)),
        _ => None,
    };
    let (state, class) = function_class(f, parent);
    let ctx = ParentContext { state, class };
    memo.insert(f.id.clone(), ctx);
    ctx
}

/// The FunctionTrust of one function, with every Trusted_Base reason that
/// applies (Requirement 13.1).
fn function_trust(f: &SourceFunction, class: FunctionClass) -> FunctionTrust {
    let mut reasons = Vec::new();
    match class {
        FunctionClass::ExternalBody => reasons.push(TrustedBaseReason::ExternalBody),
        FunctionClass::External => reasons.push(TrustedBaseReason::External),
        FunctionClass::ContainsAssume => reasons.push(TrustedBaseReason::ContainsAssume),
        FunctionClass::Verified => {}
    }
    for a in unknown_attributes(f) {
        reasons.push(TrustedBaseReason::UnsupportedFeature {
            cause: UnsupportedCause::UnknownAttribute {
                attribute_text: a.text.clone(),
                span: a.span.clone(),
            },
        });
    }
    if checks_inspection(class) {
        for c in f.uninspected.iter().filter(|c| !c.covered_by_front_end) {
            reasons.push(TrustedBaseReason::UnsupportedFeature {
                cause: UnsupportedCause::UninspectedConstruct {
                    description: c.description.clone(),
                    span: c.span.clone(),
                },
            });
        }
    }
    let assuming_attributes = if class == FunctionClass::ContainsAssume {
        assuming_attributes(f)
            .map(|a| AssumingAttribute {
                attribute_text: a.text.clone(),
                span: a.span.clone(),
            })
            .collect()
    } else {
        Vec::new()
    };
    FunctionTrust {
        class,
        missing_ensures: None,
        trusted_base_reasons: reasons,
        assuming_attributes,
    }
}

/// Requirement 3.14 applies to functions marked neither external nor
/// external_body: those Verus verifies.
fn checks_inspection(class: FunctionClass) -> bool {
    matches!(
        class,
        FunctionClass::Verified | FunctionClass::ContainsAssume
    )
}

/// The notes of one function: an Unsupported_Feature note per unknown
/// attribute (3.12) and per uninspected construct (3.14), and a spec_alias
/// note per `when_used_as_spec` attribute (3.16), in that order.
fn notes_for(f: &SourceFunction, class: FunctionClass) -> Vec<TrustNote> {
    let mut notes = Vec::new();
    let path = &f.rust_path;
    for a in unknown_attributes(f) {
        notes.push(TrustNote {
            kind: TrustNoteKind::UnsupportedFeature,
            function: f.id.clone(),
            message: format!(
                "function `{path}`: the Verus attribute `{}` is not in the known-attribute list \
                 of the supported Verus version; the function is in the Trusted_Base",
                a.text
            ),
            span: a.span.clone(),
        });
    }
    if checks_inspection(class) {
        for c in f.uninspected.iter().filter(|c| !c.covered_by_front_end) {
            notes.push(TrustNote {
                kind: TrustNoteKind::UnsupportedFeature,
                function: f.id.clone(),
                message: format!(
                    "function `{path}`: cannot tell whether {} contains an assume or admit \
                     statement; the function is in the Trusted_Base",
                    c.description
                ),
                span: c.span.clone(),
            });
        }
    }
    for a in f
        .attributes
        .iter()
        .filter(|a| attribute_effects(a).contains(&AttributeEffect::SpecAlias))
    {
        let alias = attribute_arguments(a)
            .into_iter()
            .next()
            .unwrap_or_else(|| "an unnamed spec function".to_owned());
        notes.push(TrustNote {
            kind: TrustNoteKind::SpecAlias,
            function: f.id.clone(),
            message: format!(
                "function `{path}` is used in specifications as `{alias}` ({}); Verus does not \
                 check that the two agree",
                a.text
            ),
            span: a.span.clone(),
        });
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;
    use verus_cov_model::ids::FunctionId;
    use verus_cov_model::source::{
        AssumeKind, AssumeSite, AttributeOrigin, DeclarationForm, FunctionMode, SiteSource,
        SourceAttribute, SourceTrustedItem, SpanCandidates, TrustedItemKind, UninspectedConstruct,
    };
    use verus_cov_model::span::SourceSpan;

    fn func(id: &str) -> SourceFunction {
        SourceFunction {
            bit_vector: false,
            literal_true_ensures: false,
            id: FunctionId::new(id),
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
        }
    }

    fn attr(path: &str, text: &str, origin: AttributeOrigin, line: u32) -> SourceAttribute {
        SourceAttribute {
            path: path.into(),
            text: text.into(),
            origin,
            span: Some(SourceSpan::new("src/lib.rs", line, 1, line, 5).unwrap()),
        }
    }

    fn model(functions: Vec<SourceFunction>) -> SourceModel {
        let mut m = SourceModel {
            functions,
            ..Default::default()
        };
        m.normalize();
        m
    }

    fn classify(m: &SourceModel) -> TrustMap {
        SyntaxTrustMapper.classify(m, &ExclusionSet::new())
    }

    #[test]
    fn every_function_gets_one_class_and_its_reasons() {
        let mut ext_body = func("b");
        ext_body.attributes.push(attr(
            "verifier::external_body",
            "#[verifier::external_body]",
            AttributeOrigin::Function,
            1,
        ));
        let mut assume = func("c");
        assume.assume_sites.push(AssumeSite {
            kind: AssumeKind::Admit,
            element: None,
            source: SiteSource::FrontEnd,
            span: SpanCandidates::default(),
        });
        let mut plain = func("d");
        plain.in_verus_macro = false;
        let m = model(vec![func("a"), ext_body, assume, plain]);
        let t = classify(&m);
        assert_eq!(t.functions.len(), 4);
        let class = |id: &str| t.functions[&FunctionId::new(id)].class;
        assert_eq!(class("a"), FunctionClass::Verified);
        assert_eq!(class("b"), FunctionClass::ExternalBody);
        assert_eq!(class("c"), FunctionClass::ContainsAssume);
        assert_eq!(class("d"), FunctionClass::External);
        assert!(!t.functions[&FunctionId::new("a")].in_trusted_base());
        assert_eq!(
            t.functions[&FunctionId::new("b")].trusted_base_reasons,
            [TrustedBaseReason::ExternalBody]
        );
        // Exec functions with a body and no ensures clause are flagged,
        // except the External one (Requirement 4.5).
        let flag = |id: &str| t.functions[&FunctionId::new(id)].missing_ensures;
        for id in ["a", "b", "c"] {
            assert_eq!(
                flag(id),
                Some(verus_cov_model::source::FlagReason::NoEnsures)
            );
        }
        assert_eq!(flag("d"), None);
    }

    #[test]
    fn nested_items_follow_their_parent_in_any_order() {
        // The child sorts before its parent, so the parent is computed first
        // through the recursion.
        let mut parent = func("z_parent");
        parent.attributes.push(attr(
            "verifier::external_body",
            "#[verifier::external_body]",
            AttributeOrigin::Function,
            1,
        ));
        let mut child = func("a_child");
        child.parent_function = Some(FunctionId::new("z_parent"));
        let mut orphan = func("orphan");
        orphan.parent_function = Some(FunctionId::new("missing"));
        let t = classify(&model(vec![parent, child, orphan]));
        assert_eq!(
            t.functions[&FunctionId::new("a_child")].class,
            FunctionClass::External
        );
        assert_eq!(
            t.functions[&FunctionId::new("orphan")].class,
            FunctionClass::Verified
        );
    }

    #[test]
    fn unknown_attributes_add_a_note_and_a_reason_per_attribute() {
        let mut f = func("f");
        f.attributes.push(attr(
            "verifier::new_thing",
            "#[verifier::new_thing]",
            AttributeOrigin::Module,
            2,
        ));
        f.attributes.push(attr(
            "verifier::other_thing",
            "#[verifier::other_thing]",
            AttributeOrigin::Statement,
            3,
        ));
        let t = classify(&model(vec![f]));
        let ft = &t.functions[&FunctionId::new("f")];
        assert_eq!(ft.class, FunctionClass::Verified, "class unchanged (3.12)");
        assert_eq!(ft.trusted_base_reasons.len(), 2);
        assert!(matches!(
            &ft.trusted_base_reasons[0],
            TrustedBaseReason::UnsupportedFeature {
                cause: UnsupportedCause::UnknownAttribute { attribute_text, span: Some(_) }
            } if attribute_text == "#[verifier::new_thing]"
        ));
        assert_eq!(t.notes.len(), 2);
        assert!(
            t.notes
                .iter()
                .all(|n| n.kind == TrustNoteKind::UnsupportedFeature)
        );
        assert!(t.notes[0].message.contains("crate::f"));
        assert!(t.notes[0].message.contains("#[verifier::new_thing]"));
    }

    #[test]
    fn uninspected_constructs_count_only_when_not_covered_and_verified() {
        let construct = |covered| UninspectedConstruct {
            description: "macro invocation my_macro!".into(),
            span: Some(SourceSpan::new("src/lib.rs", 9, 5, 9, 20).unwrap()),
            covered_by_front_end: covered,
        };
        let mut f = func("f");
        f.uninspected.push(construct(false));
        f.uninspected.push(construct(true));
        let mut ext = func("g");
        ext.attributes.push(attr(
            "verifier::external",
            "#[verifier::external]",
            AttributeOrigin::Function,
            1,
        ));
        ext.uninspected.push(construct(false));
        let t = classify(&model(vec![f, ext]));
        let f = &t.functions[&FunctionId::new("f")];
        assert_eq!(
            f.class,
            FunctionClass::Verified,
            "class from inspectable code"
        );
        assert_eq!(f.trusted_base_reasons.len(), 1);
        assert!(matches!(
            &f.trusted_base_reasons[0],
            TrustedBaseReason::UnsupportedFeature {
                cause: UnsupportedCause::UninspectedConstruct { span: Some(_), .. }
            }
        ));
        let g = &t.functions[&FunctionId::new("g")];
        assert_eq!(g.trusted_base_reasons, [TrustedBaseReason::External]);
        assert_eq!(t.notes.len(), 1);
        assert_eq!(t.notes[0].function, FunctionId::new("f"));
    }

    #[test]
    fn assuming_attributes_are_recorded() {
        let mut f = func("f");
        f.attributes.push(attr(
            "verifier::assume_termination",
            "#[verifier::assume_termination]",
            AttributeOrigin::Function,
            4,
        ));
        let t = classify(&model(vec![f]));
        let ft = &t.functions[&FunctionId::new("f")];
        assert_eq!(ft.class, FunctionClass::ContainsAssume);
        assert_eq!(ft.trusted_base_reasons, [TrustedBaseReason::ContainsAssume]);
        assert_eq!(ft.assuming_attributes.len(), 1);
        assert_eq!(
            ft.assuming_attributes[0].attribute_text,
            "#[verifier::assume_termination]"
        );
        assert!(ft.assuming_attributes[0].span.is_some());
    }

    #[test]
    fn spec_alias_note_names_both_functions() {
        let mut f = func("f");
        f.attributes.push(attr(
            "verifier::when_used_as_spec",
            "#[verifier::when_used_as_spec(spec_f)]",
            AttributeOrigin::Function,
            6,
        ));
        let t = classify(&model(vec![f]));
        assert_eq!(t.notes.len(), 1);
        let n = &t.notes[0];
        assert_eq!(n.kind, TrustNoteKind::SpecAlias);
        assert!(n.message.contains("crate::f") && n.message.contains("spec_f"));
        assert!(n.span.is_some());
        assert!(!t.functions[&FunctionId::new("f")].in_trusted_base());
    }

    #[test]
    fn trusted_items_are_copied_sorted() {
        let item = |path: &str, kind| SourceTrustedItem {
            rust_path: path.into(),
            kind,
            module_path: "crate".into(),
            span: SpanCandidates::default(),
        };
        let m = SourceModel {
            trusted_items: vec![
                item("crate::Z", TrustedItemKind::Datatype),
                item("crate::A", TrustedItemKind::Constant),
            ],
            ..Default::default()
        };
        let t = classify(&m);
        let paths: Vec<&str> = t
            .trusted_items
            .iter()
            .map(|i| i.rust_path.as_str())
            .collect();
        assert_eq!(paths, ["crate::A", "crate::Z"]);
    }

    #[test]
    fn result_does_not_depend_on_exclusions() {
        // Only the Trust_Classes of the elements read the ExclusionSet
        // (Requirement 3.11); this model has no elements.
        let m = model(vec![func("a"), func("b")]);
        let excluded: ExclusionSet = [FunctionId::new("a")].into_iter().collect();
        let with = SyntaxTrustMapper.classify(&m, &excluded);
        let without = SyntaxTrustMapper.classify(&m, &ExclusionSet::new());
        assert_eq!(with.functions, without.functions);
        assert_eq!(with.notes, without.notes);
        assert_eq!(with.trusted_items, without.trusted_items);
        assert_eq!(with, without);
    }

    #[test]
    fn missing_ensures_flag_and_note_are_mapped() {
        use verus_cov_model::source::{FlagReason, TraitDeclaration, TraitLink};
        let plain = func("plain");
        let mut spec = func("spec");
        spec.mode = FunctionMode::Spec;
        let mut imp = func("imp");
        imp.implements = Some(TraitLink {
            trait_path: "other::Tr".into(),
            method: "m".into(),
            declaration: TraitDeclaration::Unknown,
        });
        let mut ext = func("ext");
        ext.in_verus_macro = false;
        let t = classify(&model(vec![plain, spec, imp, ext]));
        let flag = |f: &str| t.functions[&FunctionId::new(f)].missing_ensures;
        assert_eq!(flag("plain"), Some(FlagReason::NoEnsures));
        assert_eq!(flag("spec"), None);
        assert_eq!(flag("imp"), Some(FlagReason::TraitSpecUnknown));
        assert_eq!(
            t.functions[&FunctionId::new("ext")].class,
            FunctionClass::External
        );
        assert_eq!(flag("ext"), None);
        let notes: Vec<&str> = t
            .notes
            .iter()
            .filter(|n| n.kind == TrustNoteKind::TraitDeclarationNotLocated)
            .map(|n| n.function.as_str())
            .collect();
        assert_eq!(notes, ["imp"]);
    }
}
