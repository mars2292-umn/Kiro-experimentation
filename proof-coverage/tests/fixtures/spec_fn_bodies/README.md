# spec_fn_bodies fixture

A spec function's body is Prelude (Requirement 5.10): Verus states it as a
definition axiom, which no Label guards. What makes a body available to a
proof is a statement: `reveal` for an opaque function, `reveal_with_fuel`
for more unfoldings of a recursive one. Those are proof statements, and their
status says whether the proof needed the body.

| Function | Statement | Expected status |
|---|---|---|
| `tri_two` | `reveal_with_fuel(tri, 3)` (`// FUEL`) | necessary |
| `five_is_big` | `reveal(big)` (`// REVEAL`) | necessary |
| `big_stays_big` | `reveal(big)` (`// SPARE`) | redundant or unused |

Deleting the `FUEL` or `REVEAL` line makes the crate fail with the pinned
Verus; deleting `SPARE` does not. Used by
`crates/verus-cov-cli/tests/integration/spec_fn_bodies.rs`. It is not a
member of this repository's workspace.
