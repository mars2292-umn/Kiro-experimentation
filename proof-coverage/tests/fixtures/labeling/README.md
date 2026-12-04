# Labeling-preservation fixture

The crate of task 22.8: `src/lib.rs` has one of each construct whose
Hypotheses a Verus_Driver labels, and every function verifies with the pinned
Verus (`verification results:: 12 verified, 0 errors`).

| Construct | Function |
|---|---|
| requires and ensures | `add_small` |
| loop with invariant and decreases, and a `macro_rules` invocation | `count_up` (`check_lt!`) |
| assert, nonlinear assert-by, lemma call | `uses_lemma` |
| local lemma with ensures | `lemma_sq_nonneg` |
| spec function | `sq` (used by `uses_lemma`) |
| bit-vector assert-by | `low_bits` |
| trait declaration with requires and ensures, and its impl | `Halver::halve`, `Exact::halve`, `use_halver` |
| closure with requires and ensures | `apply_closure` |

It is not a Cargo package and not a workspace member. The tests in
`crates/verus-cov-verus/tests/labeling_preservation.rs` copy `src/lib.rs` to
a temporary directory and run Verus on it with `--crate-type=lib`. To check it
by hand, from `proof-coverage/`:

```sh
. .tools/env.sh
"$VERUS" tests/fixtures/labeling/src/lib.rs --crate-type=lib
```
