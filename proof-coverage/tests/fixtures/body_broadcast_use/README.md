# body_broadcast_use fixture

A lemma with a `broadcast use` statement in its body. Verus guards the
broadcast facts the statement brings into the lemma's queries with the
statement's Label, so the statement must be a Source_Element (a proof
statement); otherwise each of those facts is an Unattributed_Hypothesis and
nothing in the lemma's queries can be reported Redundant or Unused
(Requirements 3, 5.2).

Used by `crates/verus-cov-verus/tests/primary_driver.rs`
(`a_broadcast_use_in_a_body_is_an_element`). `src/lib.rs` verifies with the
pinned Verus. It is not a Cargo package and not a workspace member.
