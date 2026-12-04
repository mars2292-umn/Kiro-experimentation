# review_regressions fixture

The crate of the integration test for the first wave of fixes from the code
review of 2026-12-04
(`crates/verus-cov-cli/tests/integration/review_regressions.rs`).
`src/lib.rs` verifies with the pinned Verus and has:

| Construct | Function | Marker | Before the fix |
|---|---|---|---|
| contradictory requires and a `nonlinear_arith` assert-by | `contradictory_nl` | `// @nl-assert` | the Precondition_Check used the spun-off query: no warning |
| one macro_rules invocation expanding to an assert and a lemma call | `macro_two` | `// @macro-call` | both statements mapped to the assert, which was reported necessary |
| an array literal, whose proof uses the prelude's named axiom | `array_index` | `// @array-assert` | the axiom's name in the core gave an Initial_Check of solver_error |
| an assume inside a `calc!` step | `assume_in_calc` | `// @calc` | the function was reported verified |

The test finds each line by the marker at its end, so keep each marker on
its line. It is not a Cargo package and not a workspace member. The
integration harness copies this directory to a temporary directory and runs
`verus-cov src/lib.rs --crate-type=lib` there.
