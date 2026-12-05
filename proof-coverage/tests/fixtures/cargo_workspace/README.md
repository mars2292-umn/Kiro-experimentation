# cargo_workspace fixture

A Cargo workspace for `cargo verus-cov` (Requirement 24): the Verus package
`app` uses the Verus package `lemmas` with its feature `wide`, the ordinary
package `plain`, its own default feature `checked`, and
`env!("CARGO_PKG_VERSION")`. `app` verifies only when all of them reach the
Verus command line.

`Cargo.lock` pins vstd and Verus's macro crates at the versions of the
pinned Verus; the tests run offline, so those crates must be in Cargo's
local cache (any `cargo verus` build of the pinned version puts them there).

Used by `crates/verus-cov-cli/tests/integration/cargo_wrapper.rs`. It is not
a member of this repository's workspace.
