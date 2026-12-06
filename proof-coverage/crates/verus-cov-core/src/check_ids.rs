//! Deterministic Check_Record identifiers (Requirements 16.9, 19.5).
//!
//! An identifier is built only from the Proof_Obligation or function
//! identifier, the Check kind, and for Shrink_Checks the position of the
//! Check in the Shrinking_Pass. Two runs over the same input therefore give
//! the same identifiers, and distinct Checks get distinct identifiers: the
//! prefix names the kind, and a Shrink_Check's position is the last `:`
//! segment, which is always decimal digits.

use verus_cov_model::ids::{CheckId, FunctionId, ObligationId};

/// The Initial_Check of `obligation`.
pub fn initial(obligation: &ObligationId) -> CheckId {
    CheckId::new(format!("check:initial:{}", obligation.as_str()))
}

/// The Confirmation_Check of `obligation`.
pub fn confirmation(obligation: &ObligationId) -> CheckId {
    CheckId::new(format!("check:confirmation:{}", obligation.as_str()))
}

/// The Shrink_Check at position `index` (from 0) of the Shrinking_Pass of
/// `obligation`.
pub fn shrink(obligation: &ObligationId, index: usize) -> CheckId {
    CheckId::new(format!("check:shrink:{}:{index}", obligation.as_str()))
}

/// The Check at position `index` (from 0) of the External_Pass of
/// `obligation` (Requirement 27).
pub fn external(obligation: &ObligationId, index: usize) -> CheckId {
    CheckId::new(format!("check:external:{}:{index}", obligation.as_str()))
}

/// The Check at position `index` (from 0) of the Replacement_Pass of
/// `obligation` (Requirement 28).
pub fn replacement(obligation: &ObligationId, index: usize) -> CheckId {
    CheckId::new(format!("check:replacement:{}:{index}", obligation.as_str()))
}

/// The Precondition_Check of `function`.
pub fn precondition(function: &FunctionId) -> CheckId {
    CheckId::new(format!("check:precondition:{}", function.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn identifiers_are_distinct_across_kinds_and_tricky_names() {
        let names = ["a", "a:1", "a:12", "initial:a", "check:shrink:a", "1"];
        let mut seen = HashSet::new();
        for n in names {
            let o = ObligationId::new(n);
            let f = FunctionId::new(n);
            for id in [initial(&o), confirmation(&o), precondition(&f)]
                .into_iter()
                .chain((0..13).map(|i| shrink(&o, i)))
            {
                assert!(seen.insert(id.clone()), "{id:?} repeated");
            }
        }
    }
}
