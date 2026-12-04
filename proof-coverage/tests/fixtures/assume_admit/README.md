# assume_admit fixture

The crate of the assume-and-admit integration test (task 25.6,
Requirements 3.5, 3.7, 3.8, 13.1, 13.2, 13.4). `src/lib.rs` verifies with the
pinned Verus (`verification results:: 6 verified, 0 errors`) and has:

| Construct | Function | Function_Class |
|---|---|---|
| `assume` the overflow check needs | `with_assume` | Contains_Assume |
| `admit()` proving a postcondition | `with_admit` | Contains_Assume |
| `assume` in a `proof` block in a loop body | `assume_in_loop` | Contains_Assume |
| no assume or admit | `plain` | Verified |
| `assume` in the submodule `inner` | `inner::assume_in_module` | Contains_Assume |

The submodule gives the per-module Trusted_Base counts a second module.
Lines the test looks for carry a `// MARK: <name>` comment.

It is not a Cargo package and not a workspace member. The integration
harness (`crates/verus-cov-cli/tests/integration/harness.rs`) copies this
directory to a temporary directory and runs `verus-cov src/lib.rs
--crate-type=lib` there. To check it by hand, from `proof-coverage/`:

```sh
. .tools/env.sh
"$VERUS" tests/fixtures/assume_admit/src/lib.rs --crate-type=lib
```
