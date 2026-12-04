# macro_spans fixture

The crate of the macro-span integration test (task 25.5, Requirements
17.4 to 17.7). `src/lib.rs` verifies with the pinned Verus
(`verification results:: 4 verified, 0 errors`) and has:

| Construct | Function |
|---|---|
| requires clause and assert written directly inside `verus!` (Span_Mark direct) | `direct` |
| an assert produced by one `macro_rules!` invocation (`arith_fact!()`) | `one_level` |
| the same assert produced through nested invocations (`two_facts!()` invokes `arith_fact!()`) | `nested` |
| a vstd macro (`assert_seqs_equal!`) whose goals lie in vstd's source | `seqs` |

The two crate macros have no `$` metavariables, so the Source_Model walk
expands them; their asserts are constant facts because `macro_rules!`
hygiene keeps a transcriber from naming the caller's variables. Lines the
test looks for carry a `// MARK: <name>` comment.

It is not a Cargo package and not a workspace member. The integration
harness (`crates/verus-cov-cli/tests/integration/harness.rs`) copies this
directory to a temporary directory and runs `verus-cov src/lib.rs
--crate-type=lib` there. To check it by hand, from `proof-coverage/`:

```sh
. .tools/env.sh
"$VERUS" tests/fixtures/macro_spans/src/lib.rs --crate-type=lib
```
