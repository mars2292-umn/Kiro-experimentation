//! Function_Class from syntax and attributes (task 14.1; Requirements 3.1 to
//! 3.6, 3.15).
//!
//! The rule follows Verus's own `rust_verify/src/external.rs` (Spike 7,
//! table 3.2):
//!
//! 1. A verification state is computed as Verus does: `Default`, `Verify` or
//!    `External`. Enclosing modules, impl blocks and traits apply first, then
//!    the enclosing function (an item nested in an External or External_Body
//!    function is External, one nested in a verified function inherits
//!    `Verify`), then the function's own attributes. `external` moves any
//!    state to `External`, which nothing undoes; an opt-in attribute, or being
//!    written inside the Verus syntax macro, moves `Default` to `Verify`.
//! 2. A function whose final state is not `Verify` is External: marked
//!    external, nested in an External or External_Body function, or outside
//!    the Verus syntax macro with no opt-in attribute (Requirement 3.3).
//! 3. Otherwise it is External_Body when marked external_body or declared by
//!    a form Verus treats as external_body (Requirement 3.4).
//! 4. Otherwise it is Contains_Assume when its body has an assume or admit
//!    site, or it carries `assume_termination` or
//!    `assume(externals_available_without_declaration)` (Requirements 3.5,
//!    3.15), and Verified when not (Requirement 3.6).

use crate::known_attributes::{
    Trust, attribute_arguments, attribute_key, is_known, verus_verify_argument,
};
use verus_cov_model::source::{
    AttributeOrigin, DeclarationForm, FunctionClass, SourceAttribute, SourceFunction,
};

/// What one attribute does to the function it applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AttributeEffect {
    /// Marks the item external (Requirement 3.3).
    External,
    /// Opts the item in to verification (`external.rs` `opts_in_to_verus`).
    OptIn,
    /// Marks the function external_body (Requirement 3.4).
    ExternalBody,
    /// `external_trait_specification` or `external_trait_extension` on the
    /// enclosing trait: its methods carry trusted specs (Requirement 3.4).
    TrustedTraitSpecification,
    /// Verus assumes the function terminates (Requirement 3.15).
    AssumesTermination,
    /// Calls to external functions without a Verus declaration are allowed
    /// (Requirement 3.15).
    AssumesExternals,
    /// Specifications use a spec function in place of this one
    /// (Requirement 3.16).
    SpecAlias,
}

/// The effects of one attribute. Attributes written on statements affect
/// nothing here; the mapper checks them only against the known list.
pub fn attribute_effects(attr: &SourceAttribute) -> Vec<AttributeEffect> {
    use AttributeEffect as E;
    if attr.origin == AttributeOrigin::Statement {
        return Vec::new();
    }
    let key = attribute_key(attr);
    match key.as_str() {
        "verifier::external" => vec![E::External],
        "verifier::external_body" | "verus::internal(external_body)" => {
            vec![E::OptIn, E::ExternalBody]
        }
        "verifier::external_fn_specification" | "verus::internal(external_fn_specification)" => {
            vec![E::OptIn, E::ExternalBody]
        }
        "verifier::external_trait_specification" => {
            vec![E::OptIn, E::TrustedTraitSpecification]
        }
        "verifier::external_trait_extension" => vec![E::TrustedTraitSpecification],
        "verifier::external_type_specification"
        | "verifier::verify"
        | "verifier::verus_macro"
        | "verus::internal(verus_macro)"
        | "verifier::spec"
        | "verifier::proof"
        | "verifier::exec"
        | "verus::internal(spec)"
        | "verus::internal(proof)"
        | "verus::internal(exec)"
        | "verus::internal(size_of)"
        | "verus_spec" => vec![E::OptIn],
        "verus_verify" => {
            // `#[verus_verify]` adds `verifier::verify`; its arguments act as
            // the verifier:: attributes of the same name.
            let mut effects = vec![E::OptIn];
            for arg in attribute_arguments(attr) {
                match verus_verify_argument(&arg).map(|a| a.trust) {
                    Some(Trust::External) => effects.push(E::External),
                    Some(Trust::ExternalBody) => effects.push(E::ExternalBody),
                    _ => {}
                }
            }
            effects
        }
        "verifier::assume_termination" => vec![E::AssumesTermination],
        "verifier::assume" => vec![E::AssumesExternals],
        "verifier::when_used_as_spec" => vec![E::SpecAlias],
        _ => Vec::new(),
    }
}

/// Verus's verification state of an item (`external.rs` `VerifState`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifState {
    Default,
    Verify,
    External,
}

impl VerifState {
    /// One step of Verus's state machine for an item with these markings.
    pub fn step(self, external: bool, opt_in: bool) -> VerifState {
        match self {
            VerifState::External => VerifState::External,
            _ if external => VerifState::External,
            VerifState::Default if opt_in => VerifState::Verify,
            s => s,
        }
    }
}

/// What the class rule needs to know about the function that contains a
/// nested function item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParentContext {
    pub state: VerifState,
    pub class: FunctionClass,
}

impl ParentContext {
    /// The state Verus gives items nested in the parent's body: External
    /// inside an External_Body function (Requirement 3.3, `external.rs`
    /// "all its *nested* items are ignored") and inside a function marked
    /// external; otherwise the parent's state. A function that is External
    /// only by default leaves its nested items in the `Default` state, where
    /// they can still opt in.
    pub fn state_inside(self) -> VerifState {
        if self.class == FunctionClass::ExternalBody {
            VerifState::External
        } else {
            self.state
        }
    }
}

/// The final verification state of a function.
pub fn verif_state(f: &SourceFunction, parent: Option<ParentContext>) -> VerifState {
    let has = |origins: &[AttributeOrigin], effect: AttributeEffect| {
        f.attributes
            .iter()
            .filter(|a| origins.contains(&a.origin))
            .any(|a| attribute_effects(a).contains(&effect))
    };
    use AttributeOrigin as O;
    let enclosing = [O::Module, O::Impl, O::Trait];
    let mut state = VerifState::Default.step(
        has(&enclosing, AttributeEffect::External),
        has(&enclosing, AttributeEffect::OptIn),
    );
    if let Some(p) = parent {
        let inside = p.state_inside();
        state = state.step(inside == VerifState::External, inside == VerifState::Verify);
    }
    state.step(
        has(&[O::Function], AttributeEffect::External),
        f.in_verus_macro || has(&[O::Function], AttributeEffect::OptIn),
    )
}

/// Whether a function Verus verifies is External_Body: marked external_body,
/// or declared by a form Verus treats as external_body (Requirement 3.4).
pub fn is_external_body(f: &SourceFunction) -> bool {
    let form = !matches!(f.form, DeclarationForm::FnItem | DeclarationForm::ConstItem);
    let marked = f.attributes.iter().any(|a| {
        let effects = attribute_effects(a);
        (a.origin == AttributeOrigin::Function && effects.contains(&AttributeEffect::ExternalBody))
            || (a.origin == AttributeOrigin::Trait
                && effects.contains(&AttributeEffect::TrustedTraitSpecification))
    });
    form || marked
}

/// The attributes by which Verus assumes something about the function
/// (Requirement 3.15).
pub fn assuming_attributes(f: &SourceFunction) -> impl Iterator<Item = &SourceAttribute> {
    f.attributes.iter().filter(|a| {
        attribute_effects(a).iter().any(|e| {
            matches!(
                e,
                AttributeEffect::AssumesTermination | AttributeEffect::AssumesExternals
            )
        })
    })
}

/// The Function_Class of `f` with its verification state, given the context
/// of the function whose body contains it, if any.
pub fn function_class(
    f: &SourceFunction,
    parent: Option<ParentContext>,
) -> (VerifState, FunctionClass) {
    let state = verif_state(f, parent);
    let class = if state != VerifState::Verify {
        FunctionClass::External
    } else if is_external_body(f) {
        FunctionClass::ExternalBody
    } else if !f.assume_sites.is_empty() || assuming_attributes(f).next().is_some() {
        FunctionClass::ContainsAssume
    } else {
        FunctionClass::Verified
    };
    (state, class)
}

/// The attributes absent from the known-attribute list (Requirement 3.12).
pub fn unknown_attributes(f: &SourceFunction) -> impl Iterator<Item = &SourceAttribute> {
    f.attributes.iter().filter(|a| !is_known(a))
}

#[cfg(test)]
mod tests {
    use super::*;
    use verus_cov_model::ids::FunctionId;
    use verus_cov_model::source::{
        AssumeKind, AssumeSite, FunctionMode, SiteSource, SpanCandidates,
    };

    pub(crate) fn func(id: &str) -> SourceFunction {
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

    fn attr(path: &str, origin: AttributeOrigin) -> SourceAttribute {
        SourceAttribute {
            path: path.into(),
            text: format!("#[{path}]"),
            origin,
            span: None,
        }
    }

    fn site() -> AssumeSite {
        AssumeSite {
            kind: AssumeKind::Assume,
            element: None,
            source: SiteSource::Syntax,
            span: SpanCandidates::default(),
        }
    }

    fn class(f: &SourceFunction) -> FunctionClass {
        function_class(f, None).1
    }

    use AttributeOrigin as O;
    use FunctionClass as C;

    #[test]
    fn plain_verus_functions() {
        let mut f = func("f");
        assert_eq!(class(&f), C::Verified);
        f.has_body = false;
        assert_eq!(class(&f), C::Verified, "no body (3.6)");
        f.has_body = true;
        f.assume_sites.push(site());
        assert_eq!(class(&f), C::ContainsAssume);
    }

    #[test]
    fn external_by_marking_and_by_default() {
        for origin in [O::Function, O::Module, O::Impl, O::Trait] {
            let mut f = func("f");
            f.attributes.push(attr("verifier::external", origin));
            f.assume_sites.push(site());
            assert_eq!(class(&f), C::External, "{origin:?}");
        }
        // Outside verus! with no opt-in: external by default.
        let mut f = func("f");
        f.in_verus_macro = false;
        assert_eq!(class(&f), C::External);
        for opt_in in [
            "verifier::verify",
            "verifier::proof",
            "verus_spec",
            "verus_verify",
        ] {
            let mut g = f.clone();
            g.attributes.push(attr(opt_in, O::Function));
            assert_eq!(class(&g), C::Verified, "{opt_in}");
        }
        // An opt-in on the enclosing module also counts.
        let mut g = f.clone();
        g.attributes.push(attr("verifier::verify", O::Module));
        assert_eq!(class(&g), C::Verified);
        // external on an enclosing module cannot be undone inside.
        let mut g = func("f");
        g.attributes.push(attr("verifier::external", O::Module));
        g.attributes.push(attr("verifier::verify", O::Function));
        assert_eq!(class(&g), C::External);
        // A statement attribute marks nothing.
        let mut g = func("f");
        g.attributes.push(attr("verifier::external", O::Statement));
        assert_eq!(class(&g), C::Verified);
    }

    #[test]
    fn external_body_by_marking_and_by_form() {
        let mut f = func("f");
        f.attributes
            .push(attr("verifier::external_body", O::Function));
        f.assume_sites.push(site());
        assert_eq!(class(&f), C::ExternalBody);
        // external_body opts in on its own, outside verus!.
        f.in_verus_macro = false;
        assert_eq!(class(&f), C::ExternalBody);
        // external wins over external_body (3.4: "that criterion 3 does not
        // make External").
        f.attributes.push(attr("verifier::external", O::Module));
        assert_eq!(class(&f), C::External);

        for form in [
            DeclarationForm::AxiomFn,
            DeclarationForm::AssumeSpecification,
            DeclarationForm::ExternalFnSpecification,
            DeclarationForm::ExternalTraitSpecificationMethod,
        ] {
            let mut f = func("f");
            f.form = form;
            assert_eq!(class(&f), C::ExternalBody, "{form:?}");
        }
        for (path, origin) in [
            ("verifier::external_fn_specification", O::Function),
            ("verus::internal(external_body)", O::Function),
            ("verifier::external_trait_specification", O::Trait),
            ("verifier::external_trait_extension", O::Trait),
        ] {
            let mut f = func("f");
            let mut a = attr(path, origin);
            if let Some(arg) = path.strip_prefix("verus::internal") {
                a.path = "verus::internal".into();
                a.text = format!("#[verus::internal{arg}]");
            }
            f.attributes.push(a);
            assert_eq!(class(&f), C::ExternalBody, "{path}");
        }
        let mut f = func("f");
        f.attributes.push(SourceAttribute {
            path: "verus_verify".into(),
            text: "#[verus_verify(external_body)]".into(),
            origin: O::Function,
            span: None,
        });
        f.in_verus_macro = false;
        assert_eq!(class(&f), C::ExternalBody);
    }

    #[test]
    fn nested_items() {
        let child = func("child");
        let ctx = |class| {
            Some(ParentContext {
                state: VerifState::Verify,
                class,
            })
        };
        assert_eq!(function_class(&child, ctx(C::ExternalBody)).1, C::External);
        let marked_external = Some(ParentContext {
            state: VerifState::External,
            class: C::External,
        });
        assert_eq!(function_class(&child, marked_external).1, C::External);
        // In a function that is External only by default, a nested item can
        // still opt in, as in Verus.
        let by_default = Some(ParentContext {
            state: VerifState::Default,
            class: C::External,
        });
        let mut plain = func("child");
        plain.in_verus_macro = false;
        assert_eq!(function_class(&plain, by_default).1, C::External);
        plain.attributes.push(attr("verifier::verify", O::Function));
        assert_eq!(function_class(&plain, by_default).1, C::Verified);
        assert_eq!(function_class(&child, ctx(C::Verified)).1, C::Verified);
        // A nested item outside verus! inherits Verify from its parent.
        let mut plain = func("child");
        plain.in_verus_macro = false;
        assert_eq!(
            function_class(&plain, ctx(C::ContainsAssume)).1,
            C::Verified
        );
        // The parent's assume sites are not the child's.
        assert_eq!(
            function_class(&child, ctx(C::ContainsAssume)).1,
            C::Verified
        );
    }

    #[test]
    fn assuming_attributes_make_contains_assume() {
        for path in ["verifier::assume_termination", "verifier::assume"] {
            let mut f = func("f");
            f.attributes.push(attr(path, O::Function));
            assert_eq!(class(&f), C::ContainsAssume, "{path}");
            assert_eq!(assuming_attributes(&f).count(), 1);
            // Not on an external_body function.
            f.attributes
                .push(attr("verifier::external_body", O::Function));
            assert_eq!(class(&f), C::ExternalBody);
        }
        let mut f = func("f");
        f.attributes.push(attr(
            "verifier::exec_allows_no_decreases_clause",
            O::Function,
        ));
        assert_eq!(class(&f), C::Verified);
    }

    #[test]
    fn unknown_attributes_are_found_at_every_origin() {
        let mut f = func("f");
        for origin in [O::Function, O::Module, O::Impl, O::Trait, O::Statement] {
            f.attributes.push(attr("verifier::new_thing", origin));
        }
        f.attributes.push(attr("verifier::opaque", O::Function));
        assert_eq!(unknown_attributes(&f).count(), 5);
        assert_eq!(class(&f), C::Verified, "3.12 leaves the class unchanged");
    }
}
