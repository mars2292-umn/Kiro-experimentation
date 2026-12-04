# verified_basic fixture

The crate of the integration smoke test (task 25.1), also used by the
determinism test (task 25.10). `src/lib.rs` verifies with the pinned Verus
(`verification results:: 7 verified, 0 errors`) and has:

| Construct | Function |
|---|---|
| recursive spec function with decreases | `triangle` |
| proof lemma with requires, ensures and decreases, proven by induction | `lemma_triangle_monotonic` |
| exec function with requires and ensures | `add_small` |
| loop with invariant and decreases, and an assert in the loop body | `sum_to` |
| call, lemma call in a `proof` block, and an assert | `bounded` |
| ensures clauses with no requires clause | `max_of` |

It is not a Cargo package and not a workspace member. The integration
harness (`crates/verus-cov-cli/tests/integration/harness.rs`) copies this
directory to a temporary directory and runs `verus-cov src/lib.rs
--crate-type=lib` there. To check it by hand, from `proof-coverage/`:

```sh
. .tools/env.sh
"$VERUS" tests/fixtures/verified_basic/src/lib.rs --crate-type=lib
```
