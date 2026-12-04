//! The Verus attributes known to the Trust_Mapper (Requirement 3.12), for
//! Verus 0.2026.10.04.426d8b0 (commit
//! `426d8b01e7ffb910a36c15e1f870ff985bb61eef`).
//!
//! The table is `spikes/07-source-model/known_attributes.txt` (Spike 7, from
//! `rust_verify/src/attributes.rs` `parse_attrs` and the attributes the
//! syntax macros consume). A test checks that the two agree. Adding a
//! supported Verus version means regenerating both.
//!
//! An attribute is identified by its key:
//!
//! - the normalized path, such as `verifier::external_body` (the old form
//!   `verifier(external_body)` has the same path);
//! - `verus::internal(<name>)` for the internal attributes the syntax macros
//!   generate, whose path alone is `verus::internal`;
//! - `verus_verify` for the attribute-syntax macro, whose arguments are
//!   checked against [`VERUS_VERIFY_ARGUMENTS`].

use verus_cov_model::source::SourceAttribute;

/// The trust effect the Spike 7 list gives an attribute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trust {
    /// Function_Class External.
    External,
    /// Function_Class External_Body.
    ExternalBody,
    /// A trusted assumption that is neither an assume statement nor
    /// external_body (Requirement 3.15 covers two of them).
    TrustedOther,
    /// A trusted type model; not a function.
    TrustedType,
    /// Verus still checks everything.
    None,
    /// The effect depends on the arguments (`verus_verify`).
    SeeArgs,
}

/// One row of the known-attribute list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KnownAttribute {
    pub key: &'static str,
    pub trust: Trust,
}

const fn known(key: &'static str, trust: Trust) -> KnownAttribute {
    KnownAttribute { key, trust }
}

/// Every known attribute key, in the order of the Spike 7 list.
pub const KNOWN_ATTRIBUTES: &[KnownAttribute] = &[
    known("verifier::external", Trust::External),
    known("verifier::external_body", Trust::ExternalBody),
    known("verifier::external_fn_specification", Trust::ExternalBody),
    known("verifier::external_type_specification", Trust::TrustedType),
    known(
        "verifier::external_trait_specification",
        Trust::ExternalBody,
    ),
    known("verifier::external_trait_extension", Trust::ExternalBody),
    known(
        "verifier::external_trait_private_bound",
        Trust::TrustedOther,
    ),
    known("verifier::external_derive", Trust::External),
    known("verifier::assume_termination", Trust::TrustedOther),
    known("verifier::assume", Trust::TrustedOther),
    known("verifier::deny", Trust::None),
    known("verifier::verify", Trust::None),
    known("verifier::verus_macro", Trust::None),
    known("verifier::spec", Trust::None),
    known("verifier::proof", Trust::None),
    known("verifier::exec", Trust::None),
    known("verifier::proof_note", Trust::None),
    known("verifier::custom_err", Trust::None),
    known("verifier::trigger", Trust::None),
    known("verifier::auto_trigger", Trust::None),
    known("verifier::all_triggers", Trust::None),
    known("verifier::opaque", Trust::None),
    known("verifier::opaque_outside_module", Trust::None),
    known("verifier::inline", Trust::None),
    known("verifier::ext_equal", Trust::None),
    known("verifier::proof_block", Trust::None),
    known("verifier::ghost_block_wrapped", Trust::None),
    known("verifier::tracked_block_wrapped", Trust::None),
    known("verifier::tracked_block", Trust::None),
    known("verifier::ghost_wrapper", Trust::None),
    known("verifier::proof_in_spec", Trust::None),
    known("verifier::reject_recursive_types", Trust::None),
    known("verifier::maybe_negative", Trust::None),
    known(
        "verifier::reject_recursive_types_in_ground_variants",
        Trust::None,
    ),
    known("verifier::accept_recursive_types", Trust::None),
    known("verifier::strictly_positive", Trust::None),
    known("verifier::broadcast_forall", Trust::None),
    known("verifier::prune_unless_this_module_is_used", Trust::None),
    known(
        "verifier::broadcast_use_by_default_when_this_crate_is_imported",
        Trust::None,
    ),
    known("verifier::no_auto_trigger", Trust::None),
    known("verifier::when_used_as_spec", Trust::None),
    known("verifier::allow_in_spec", Trust::None),
    known("verifier::atomic", Trust::None),
    known("verifier::invariant_block", Trust::None),
    known("verifier::open_au_block", Trust::None),
    known("verifier::atomic_call", Trust::None),
    known("verifier::bit_vector", Trust::None),
    known("verifier::decreases_by", Trust::None),
    known("verifier::recommends_by", Trust::None),
    known("verifier::returns", Trust::None),
    known("verifier::integer_ring", Trust::None),
    known("verifier::nonlinear", Trust::None),
    known("verifier::spinoff_prover", Trust::None),
    known("verifier::loop_isolation", Trust::None),
    known(
        "verifier::deprecated_postcondition_mut_ref_style",
        Trust::None,
    ),
    known("verifier::allow_complex_invariants", Trust::None),
    known("verifier::auto_ext_equal", Trust::None),
    known("verifier::memoize", Trust::None),
    known("verifier::rlimit", Trust::None),
    known("verifier::allow", Trust::None),
    known("verifier::truncate", Trust::None),
    known("verifier::sealed", Trust::None),
    known("verifier::internal_trait", Trust::None),
    known("verifier::prophetic", Trust::None),
    known("verifier::type_invariant", Trust::None),
    known("verifier::invalid_trigger_attribute", Trust::None),
    known("verifier::impls_cannot_extend_spec", Trust::None),
    known("verifier::exec_allows_no_decreases_clause", Trust::None),
    known("verifier::tracked_swap_primitive", Trust::None),
    known("verifier::tracked_take_option_primitive", Trust::None),
    known("verus::trusted", Trust::None),
    known("verus::internal(spec)", Trust::None),
    known("verus::internal(proof)", Trust::None),
    known("verus::internal(exec)", Trust::None),
    known("verus::internal(infer_mode)", Trust::None),
    known("verus::internal(infer_proph)", Trust::None),
    known("verus::internal(trigger)", Trust::None),
    known("verus::internal(auto_trigger)", Trust::None),
    known("verus::internal(all_triggers)", Trust::None),
    known("verus::internal(verus_macro)", Trust::None),
    known("verus::internal(proof_block)", Trust::None),
    known("verus::internal(external_body)", Trust::ExternalBody),
    known("verus::internal(external_trait_blanket)", Trust::None),
    known("verus::internal(open)", Trust::None),
    known("verus::internal(closed)", Trust::None),
    known("verus::internal(uninterp)", Trust::None),
    known("verus::internal(returns)", Trust::None),
    known("verus::internal(reveal_group)", Trust::None),
    known("verus::internal(header_unwrap_parameter)", Trust::None),
    known("verus::internal(reveal_fn)", Trust::None),
    known("verus::internal(const_body)", Trust::None),
    known("verus::internal(broadcast_use_reveal)", Trust::None),
    known("verus::internal(broadcast_forall)", Trust::None),
    known("verus::internal(for_loop)", Trust::None),
    known("verus::internal(auto_decreases)", Trust::None),
    known("verus::internal(auto_loop_ensures)", Trust::None),
    known("verus::internal(prover)", Trust::None),
    known("verus::internal(via)", Trust::None),
    known("verus::internal(unwrapped_binding)", Trust::None),
    known("verus::internal(size_of)", Trust::None),
    known("verus::internal(item_broadcast_use)", Trust::None),
    known("verus::internal(get_field_many_variants)", Trust::None),
    known("verus::internal(size_of_broadcast_proof)", Trust::None),
    known(
        "verus::internal(external_fn_specification)",
        Trust::ExternalBody,
    ),
    known("verus::internal(open_visibility_qualifier)", Trust::None),
    known("verus::internal(unerased_proxy)", Trust::None),
    known("verus::internal(uses_unerased_proxy)", Trust::None),
    known("verus::internal(encoded_const)", Trust::None),
    known("verus::internal(encoded_static)", Trust::None),
    known("verus::internal(structural_const_wrapper)", Trust::None),
    known("verus::internal(loop_isolation_boundary)", Trust::None),
    known("trigger", Trust::None),
    known("via_fn", Trust::None),
    known("verus_spec", Trust::None),
    known("verus_verify", Trust::SeeArgs),
    known("auto", Trust::None),
    known("all_triggers", Trust::None),
];

/// The arguments of `#[verus_verify(..)]` (`builtin_macros/src/attr_rewrite.rs`),
/// with the trust effect of each.
pub const VERUS_VERIFY_ARGUMENTS: &[KnownAttribute] = &[
    known("external", Trust::External),
    known("external_body", Trust::ExternalBody),
    known("external_type_specification", Trust::TrustedType),
    known("rlimit", Trust::None),
    known("spinoff_prover", Trust::None),
    known("external_derive", Trust::None),
    known("ext_equal", Trust::None),
    known("reject_recursive_types", Trust::None),
    known("reject_recursive_types_in_ground_variants", Trust::None),
    known("accept_recursive_types", Trust::None),
    known("dual_spec", Trust::None),
    known("open", Trust::None),
    known("closed", Trust::None),
    known("opaque", Trust::None),
];

/// The known attribute with this key.
pub fn lookup(key: &str) -> Option<&'static KnownAttribute> {
    KNOWN_ATTRIBUTES.iter().find(|a| a.key == key)
}

/// The key of an attribute (module documentation).
pub fn attribute_key(attr: &SourceAttribute) -> String {
    if attr.path == "verus::internal"
        && let Some(name) = attribute_arguments(attr).first()
    {
        return format!("verus::internal({})", argument_name(name));
    }
    attr.path.clone()
}

/// Whether the Trust_Mapper knows the attribute: its key is in the list and,
/// for `verus_verify`, every argument is a known argument.
pub fn is_known(attr: &SourceAttribute) -> bool {
    let key = attribute_key(attr);
    if lookup(&key).is_none() {
        return false;
    }
    key != "verus_verify"
        || attribute_arguments(attr)
            .iter()
            .all(|a| verus_verify_argument(a).is_some())
}

/// The known `verus_verify` argument that `arg` names.
pub fn verus_verify_argument(arg: &str) -> Option<&'static KnownAttribute> {
    let name = argument_name(arg);
    VERUS_VERIFY_ARGUMENTS.iter().find(|a| a.key == name)
}

/// The top-level arguments of an attribute as written, such as `["g"]` for
/// `#[verifier::when_used_as_spec(g)]` or `["external_body", "rlimit(20)"]`
/// for `#[verus_verify(external_body, rlimit(20))]`. Empty when the text has
/// no argument list after the attribute's last path segment.
pub fn attribute_arguments(attr: &SourceAttribute) -> Vec<String> {
    let last = attr.path.rsplit("::").next().unwrap_or(&attr.path);
    let Some(at) = attr.text.find(last) else {
        return Vec::new();
    };
    let rest = attr.text[at + last.len()..].trim_start();
    let Some(inner) = rest.strip_prefix('(') else {
        return Vec::new();
    };
    let mut args = Vec::new();
    let mut depth = 0usize;
    let mut current = String::new();
    for c in inner.chars() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' if depth == 0 => break,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                args.push(std::mem::take(&mut current));
                continue;
            }
            _ => {}
        }
        current.push(c);
    }
    args.push(current);
    args.into_iter()
        .map(|a| a.trim().to_owned())
        .filter(|a| !a.is_empty())
        .collect()
}

/// The name of an argument: the text before its own argument list or `=`.
pub fn argument_name(arg: &str) -> &str {
    let end = arg.find(['(', '=', ' ']).unwrap_or(arg.len());
    &arg[..end]
}

#[cfg(test)]
mod tests {
    use super::*;
    use verus_cov_model::source::AttributeOrigin;

    fn attr(path: &str, text: &str) -> SourceAttribute {
        SourceAttribute {
            path: path.into(),
            text: text.into(),
            origin: AttributeOrigin::Function,
            span: None,
        }
    }

    /// The table equals the Spike 7 list, when the repository has it.
    #[test]
    fn table_matches_the_spike_list() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../spikes/07-source-model/known_attributes.txt");
        let Ok(text) = std::fs::read_to_string(&path) else {
            eprintln!("skipped: {} not found", path.display());
            return;
        };
        let rows: Vec<(String, String)> = text
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .map(|l| {
                let cols: Vec<&str> = l.split('\t').collect();
                (cols[0].to_owned(), cols[2].to_owned())
            })
            .collect();
        assert_eq!(rows.len(), KNOWN_ATTRIBUTES.len());
        for ((key, trust), known) in rows.iter().zip(KNOWN_ATTRIBUTES) {
            assert_eq!(key, known.key);
            let expected = match trust.as_str() {
                "external" => Trust::External,
                "external_body" => Trust::ExternalBody,
                "trusted_other" => Trust::TrustedOther,
                "trusted_type" => Trust::TrustedType,
                "none" => Trust::None,
                "see_args" => Trust::SeeArgs,
                other => panic!("unknown trust column {other}"),
            };
            assert_eq!(known.trust, expected, "{key}");
        }
    }

    #[test]
    fn keys_are_unique() {
        let mut keys: Vec<&str> = KNOWN_ATTRIBUTES.iter().map(|a| a.key).collect();
        keys.sort();
        let n = keys.len();
        keys.dedup();
        assert_eq!(keys.len(), n);
    }

    #[test]
    fn keys_and_arguments() {
        let a = attr("verus::internal", "#[verus::internal(external_body)]");
        assert_eq!(attribute_key(&a), "verus::internal(external_body)");
        assert!(is_known(&a));
        let a = attr("verus::internal", "#[verus::internal(made_up)]");
        assert!(!is_known(&a));

        let a = attr("verus_verify", "#[verus_verify(external_body, rlimit(20))]");
        assert_eq!(attribute_arguments(&a), ["external_body", "rlimit(20)"]);
        assert!(is_known(&a));
        let a = attr("verus_verify", "#[verus_verify(made_up)]");
        assert!(!is_known(&a));
        let a = attr("verus_verify", "#[verus_verify]");
        assert!(attribute_arguments(&a).is_empty());
        assert!(is_known(&a));

        let a = attr(
            "verifier::when_used_as_spec",
            "#[verifier::when_used_as_spec(spec_f)]",
        );
        assert_eq!(attribute_arguments(&a), ["spec_f"]);
        // The old form normalizes to the same path and has no arguments.
        let a = attr("verifier::external_body", "#[verifier(external_body)]");
        assert!(attribute_arguments(&a).is_empty());
        assert!(is_known(&a));
        assert!(!is_known(&attr(
            "verifier::new_thing",
            "#[verifier::new_thing]"
        )));
        assert_eq!(argument_name("rlimit(20)"), "rlimit");
    }
}
