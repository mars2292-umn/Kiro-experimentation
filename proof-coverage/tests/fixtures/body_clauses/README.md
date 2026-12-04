# body_clauses fixture

The crate of the integration test for requires clauses inside a function
body (`crates/verus-cov-cli/tests/integration/body_clauses.rs`).
`src/lib.rs` verifies with the pinned Verus (`verification results:: 6
verified, 0 errors`) and has:

| Construct | Function | Marker |
|---|---|---|
| `assert ... by (nonlinear_arith)` with a needed and an unneeded requires clause | `nl_bound` | `// NL_ASSERT`, `// NL_NEEDED`, `// NL_DEAD` |
| `assert ... by (bit_vector)` with a needed requires clause | `bv_mask` | `// BV_ASSERT`, `// BV_NEEDED` |
| proof function checked `by (bit_vector)`, with a needed and an unneeded requires clause | `bv_lemma` | `// BV_FN_NEEDED`, `// BV_FN_DEAD` |
| closure whose requires clause the overflow check of its body needs | `closure_inc` | `// CLOSURE_NEEDED` |

Verus checks a `nonlinear_arith` or `bit_vector` assert-by proof in a query
of its own, whose hypotheses are the proof's requires clauses; a closure's
requires clauses are assumed in its body. Each such clause is a
Source_Element of its own, and those hypotheses are attributed to it, not to
the enclosing statement. A proof function checked `by (bit_vector)` is one
bit-vector query whose hypotheses are its own requires clauses, guarded by
their Labels like those of any other query. Its goal is a postcondition,
although Verus gives it the same note as the assert-by's goal in `bv_mask`
(an assertion), and it gets no body-independence warning, since Verus does
not use its body (Requirements 6.10, 15.8). The test finds each clause by the marker comment at
the end of its line, so keep each marker on the line of its clause.

It is not a Cargo package and not a workspace member. The integration
harness copies this directory to a temporary directory and runs `verus-cov
src/lib.rs --crate-type=lib` there. To check it by hand, from
`proof-coverage/`:

```sh
. .tools/env.sh
"$VERUS" tests/fixtures/body_clauses/src/lib.rs --crate-type=lib
```
