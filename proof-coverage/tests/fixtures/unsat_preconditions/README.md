# unsat_preconditions fixture

The crate of the unsatisfiable-preconditions integration test (task 25.8,
`crates/verus-cov-cli/tests/integration/unsat_preconditions.rs`).
`src/lib.rs` verifies with the pinned Verus (`verification results:: 3
verified, 0 errors`) and has:

| Function | Requires clauses | Expected |
|---|---|---|
| `contradictory` | `x > 10` and `x < 5`, which contradict each other; its assertion verifies vacuously | one unsatisfiable_preconditions warning with both clause spans and an unsat Precondition_Check |
| `consistent` | `x < 5`, satisfiable | a Precondition_Check that is not unsat, no warning |
| `unconstrained` | none | no Precondition_Check |

`contradictory` has no ensures clause, so it has no postcondition and the
fixture gives no body_independent_postcondition warning. The test finds
lines by the `// @<name>` markers at their ends.

It is not a Cargo package and not a workspace member. The integration
harness (`crates/verus-cov-cli/tests/integration/harness.rs`) copies this
directory to a temporary directory and runs `verus-cov src/lib.rs
--crate-type=lib` there. To check it by hand, from `proof-coverage/`:

```sh
. .tools/env.sh
"$VERUS" tests/fixtures/unsat_preconditions/src/lib.rs --crate-type=lib
```
