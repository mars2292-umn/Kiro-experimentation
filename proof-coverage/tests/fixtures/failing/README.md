# failing fixture

The crate of the integration test for verification failure (task 25.3).
`src/lib.rs` does not verify with the pinned Verus (`verification results::
1 verified, 2 errors`):

| Construct | Function | Verus's message |
|---|---|---|
| requires and ensures that hold | `double` | (verifies) |
| postcondition that fails for `x == 0` | `decrement` | `postcondition not satisfied` |
| assert that does not follow from the requires clause | `check_bound` | `assertion failed` |

The test finds each failing goal by the `// FAILS` marker at the end of its
line and works out its span from the goal expression on that line, so keep
each marker on the line of its goal.

It is not a Cargo package and not a workspace member. The integration
harness (`crates/verus-cov-cli/tests/integration/harness.rs`) copies this
directory to a temporary directory and runs `verus-cov src/lib.rs
--crate-type=lib` there. To check it by hand, from `proof-coverage/`:

```sh
. .tools/env.sh
"$VERUS" tests/fixtures/failing/src/lib.rs --crate-type=lib
```
