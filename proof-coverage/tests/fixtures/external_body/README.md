# external_body fixture

The crate of the external_body integration test (task 25.7, Requirements
3.4, 3.9, 3.13, 13.5). `src/lib.rs` verifies with the pinned Verus
(`verification results:: 1 verified, 0 errors`: Verus does not count
external_body functions) and has:

| Construct | Function | Function_Class |
|---|---|---|
| `#[verifier::external_body]` exec function with requires and ensures, a body with a blank line and a comment line | `ext_add` | External_Body |
| `#[verifier::external_body]` proof function with ensures and a decreases clause | `ext_lemma` | External_Body |
| a verified caller of `ext_add` | `caller` | Verified |
| `#[verifier::external_body]` function in the submodule `inner` | `inner::ext_in_module` | External_Body |

Each external_body body's opening and closing brace lines carry
`// MARK: <function> body open` and `body close`, from which the test
computes the body line counts. Other lines the test looks for carry a
`// MARK: <name>` comment.

It is not a Cargo package and not a workspace member. The integration
harness (`crates/verus-cov-cli/tests/integration/harness.rs`) copies this
directory to a temporary directory and runs `verus-cov src/lib.rs
--crate-type=lib` there. To check it by hand, from `proof-coverage/`:

```sh
. .tools/env.sh
"$VERUS" tests/fixtures/external_body/src/lib.rs --crate-type=lib
```
