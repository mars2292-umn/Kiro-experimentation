# via_decreases fixture

A recursive spec function `down` whose termination is proven `via` the
proof function `down_decreases`, which calls the lemma `lemma_step`. Verus
checks the `via` function's body inside the termination query of `down`,
so the body's statements carry `down_decreases`'s span ids. The patched
Verus must guard them with the Labels of `down_decreases`'s elements, so
that the termination goal of `down` has no Unattributed_Hypothesis and the
lemma call is an element of its query (Requirements 5.2, 11.4).

Used by `crates/verus-cov-verus/tests/primary_driver.rs`
(`a_via_function_body_is_attributed_to_its_elements`). `src/lib.rs`
verifies with the pinned Verus. It is not a Cargo package and not a
workspace member.
