# dead_assert fixture

The crate of the integration test for Necessary and Not_Covered statuses
(task 25.2). `src/lib.rs` verifies with the pinned Verus (`verification
results:: 3 verified, 0 errors`) and has:

| Construct | Function | Marker |
|---|---|---|
| lemma proven with `nonlinear_arith`, in a query of its own | `lemma_square_bound` | |
| lemma call in a `proof` block, needed by the overflow check of `v * v` and by the postcondition | `square` | `// NEEDED` |
| assert that no other goal needs | `square` | `// DEAD` |

The test finds each element by the marker comment at the end of its line,
so keep each marker on the line of its statement.

The assert is Necessary for its own assertion obligation: Verus evaluates
the asserted expression into a temporary and asserts the temporary, and the
assignment of the temporary is attributed to the assert. For every other
goal it is Unused, backed by an unsat Confirmation_Check without its Label.

It is not a Cargo package and not a workspace member. The integration
harness (`crates/verus-cov-cli/tests/integration/harness.rs`) copies this
directory to a temporary directory and runs `verus-cov src/lib.rs
--crate-type=lib` there. To check it by hand, from `proof-coverage/`:

```sh
. .tools/env.sh
"$VERUS" tests/fixtures/dead_assert/src/lib.rs --crate-type=lib
```
