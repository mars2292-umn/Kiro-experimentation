//! `tests/fixtures/spec_fn_bodies` (Requirements 5.10, 10.2, 21.1): a spec
//! function's body is Prelude and never under a Label, so no goal that uses
//! one has an Unattributed_Hypothesis; the statements that make a body
//! available, `reveal` and `reveal_with_fuel`, are proof statements whose
//! status says whether the proof needed the body.
//!
//! Elements are found by the marker comment on their source line.

use crate::dead_assert::{element_on_line, element_status, marker_line, run};
use crate::harness::{Fixture, require_tools};
use verus_cov_model::obligation::{ObligationCategory, ObligationKind};
use verus_cov_model::source::ElementKind;
use verus_cov_model::status::ElementStatus;

#[test]
fn reveals_are_elements_and_bodies_are_prelude() {
    let tools = require_tools!();
    let fixture = Fixture::copy("spec_fn_bodies");
    let report = run(&fixture, &tools);
    let obligations = report.obligations.as_ref().expect("obligations");

    // Every goal, `tri`'s termination goal among them, has its Hypotheses
    // attributed: the definition axioms of `tri` and `big` are Prelude.
    assert!(
        obligations
            .iter()
            .any(|o| o.kind == ObligationKind::Termination),
        "no termination goal for tri"
    );
    for o in obligations {
        assert_eq!(o.unattributed_hypotheses, 0, "{}", o.id);
    }

    let at = |marker| {
        element_on_line(
            &report,
            marker_line(&fixture, marker),
            ElementKind::ProofStatement,
        )
    };
    // The fuel and the needed reveal: without them the postconditions fail.
    for marker in ["// FUEL", "// REVEAL"] {
        assert_eq!(
            element_status(&report, &at(marker), ObligationCategory::Spec),
            ElementStatus::Necessary,
            "{marker}"
        );
    }
    // The spare reveal: the requires clause proves the postcondition.
    let spare = element_status(&report, &at("// SPARE"), ObligationCategory::Spec);
    assert!(
        matches!(
            spare,
            ElementStatus::Redundant | ElementStatus::Unused { .. }
        ),
        "{spare:?}"
    );
}
