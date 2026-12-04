# inherited_requires fixture

The crate of the inherited-requires integration test
(`crates/verus-cov-cli/tests/integration/inherited_requires.rs`;
Requirements 14.1, 14.3, 15.7). `src/lib.rs` verifies with the pinned Verus
(`verification results:: 6 verified, 0 errors`) and implements vstd's
`ResourceAlgebra` twice. The trait declares

```rust
proof fn valid_op(a: Self, b: Self)
    requires Self::op(a, b).valid(),
    ensures a.valid();
```

so each `valid_op` inherits one requires clause that is not a Source_Element
of this crate.

| Function | Inherited requires | Expected |
|---|---|---|
| `<Never as ResourceAlgebra>::valid_op` | `valid` is always false: unsatisfiable | one unsatisfiable_preconditions warning whose requires spans are `[null]`, backed by an unsat Precondition_Check |
| `<Always as ResourceAlgebra>::valid_op` | `valid` is always true: satisfiable | a Precondition_Check that is not unsat, no warning |

The other trait methods have no requires clause and get no
Precondition_Check. Their postconditions follow from the definitions alone,
so the report also has body_independent_postcondition warnings for
`associative` and `commutative`; the test does not count them. Goals of the
inherited ensures clauses have their spans in vstd and are unmapped.

It is not a Cargo package and not a workspace member. The integration
harness (`crates/verus-cov-cli/tests/integration/harness.rs`) copies this
directory to a temporary directory and runs `verus-cov src/lib.rs
--crate-type=lib` there. To check it by hand, from `proof-coverage/`:

```sh
. .tools/env.sh
"$VERUS" tests/fixtures/inherited_requires/src/lib.rs --crate-type=lib
```
