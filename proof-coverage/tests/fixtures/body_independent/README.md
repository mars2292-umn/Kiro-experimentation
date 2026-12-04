# body_independent fixture

The crate of the body-independent-postcondition integration test (task
25.9, `crates/verus-cov-cli/tests/integration/body_independent.rs`).
`src/lib.rs` verifies with the pinned Verus (`verification results:: 3
verified, 0 errors`) and has:

| Function | Postcondition | Expected |
|---|---|---|
| `prelude_only` | `x == x`, true whatever the body does | a body_independent_postcondition warning with detail prelude_only |
| `requires_only` | `x > 3`, which follows from its requires clause `x > 5` | a warning with detail requires_only naming that clause |
| `uses_body` | `r == x + 1`, which needs the body | no warning |

All three are plain exec functions, so their queries have no
Unattributed_Hypothesis and no unlabelable element, and no
body-independence check is blocked (Requirement 15.5). The test finds lines
by the `// @<name>` markers at their ends.

It is not a Cargo package and not a workspace member. The integration
harness (`crates/verus-cov-cli/tests/integration/harness.rs`) copies this
directory to a temporary directory and runs `verus-cov src/lib.rs
--crate-type=lib` there. To check it by hand, from `proof-coverage/`:

```sh
. .tools/env.sh
"$VERUS" tests/fixtures/body_independent/src/lib.rs --crate-type=lib
```
