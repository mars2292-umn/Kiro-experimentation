# cargo_workspace fixture

A Cargo workspace for `cargo verus-cov` (Requirement 24): the Verus package
`app` uses the Verus package `lemmas` with its feature `wide`, the ordinary
package `plain`, its own default feature `checked`, and
`env!("CARGO_PKG_VERSION")`. `app` verifies only when all of them reach the
Verus command line.

Two more packages cover build scripts and binaries (Requirement 24.10,
24.11). `generated` has a build script that writes a `verus!` file into
`OUT_DIR` (included by `src/lib.rs`), sets a cfg and a variable that the
library uses, and a binary `gen-tool` that calls the library. `tool` has a
binary and no library.

`Cargo.lock` pins vstd and Verus's macro crates at the versions of the
pinned Verus; the tests run offline, so those crates must be in Cargo's
local cache (any `cargo verus` build of the pinned version puts them there).

For the uses of one crate's ensures clauses in another (Requirement 27),
`lemmas` has a closed spec function `hidden` and two lemmas about it.
`app::hidden_positive` calls `lemma_hidden` and needs its first ensures
clause, which no proof of `lemmas` uses; it does not need the second, and
nothing calls `lemma_never_called`. `lemma_hidden_above` has a clause whose
expression the macro `above!` writes; `app::twice` unfolds the open body of
`double`; and the package `broadcasts` has a broadcast lemma that
`app::sealed_by_broadcast` brings into use without calling it.
`Low::fits` and `High::fits` are two methods of one name in one module;
`app::low_fits` unfolds the first only.

Used by `crates/verus-cov-cli/tests/integration/cargo_wrapper.rs`. It is not
a member of this repository's workspace.
