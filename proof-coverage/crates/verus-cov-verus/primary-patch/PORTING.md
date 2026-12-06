# Moving the patch to another Verus version

The primary Verus_Driver runs a Verus built from one pinned commit plus
`verus.patch`. This file says what a move to another commit involves, what it
cost when measured, and what a smaller upstream change would remove.

## Where the pinned version is named

A move changes all of these together:

- `build.sh`: `COMMIT`.
- `../src/pinned.rs`: an entry in `SUPPORTED_VERUS` (version string, commit
  and the new patch's hash) and, if the bundled Z3 changes,
  `SUPPORTED_Z3_VERSIONS`. Goal notes that upstream renamed go in the rule
  table there too.
- `.tools/env.sh` and the README's install section, which name the release
  Verus and its Z3.
- The recorded Verus outputs under `../tests/data/` (version JSON and the
  stdout fixtures), re-recorded from the new release.
- `verus.patch` itself.

`SUPPORTED_VERUS` is a list, so two versions can be supported side by side
while a move is checked.

## How to port

1. `port.sh <commit>` fetches the pinned commit and the target into
   `.tools/verus-port`, applies the patch with `git apply --3way` and reports
   the upstream drift and the conflicting hunks per file. It exits 0 if the
   patch merged cleanly.
2. Resolve the conflicts in `.tools/verus-port`, then write the new patch
   with `git -C .tools/verus-port diff <commit>`.
3. Build it with `build.sh` and the overrides that `port.sh` documents
   (`VERUS_COV_COMMIT`, `VERUS_COV_PATCH`, `VERUS_COV_SRC`, `VERUS_COV_OUT`).
   The pinned install in `.tools/verus-cov-patched` is left alone.
4. Run the real-tool tests against the new build:
   `VERUS_COV_PATCHED_VERUS=$PWD/.tools/verus-cov-port/verus
   VERUS_COV_INTEGRATION=1 cargo test` (after `. .tools/env.sh`, which would
   otherwise point that variable at the pinned build).
   `tests/primary_guard_rule.rs` checks that the patch's guard rule still
   matches the core Labeler's. The fixtures under `tests/fixtures/` cover
   each element kind.
5. Then update the places listed above.

## Measured drift (2026-12-05)

Upstream `main` was 335 commits past the pinned commit (2026-10-04 to
2026-12-05). Upstream had changed 18 of the 25 files that the patch touches;
the larger changes were 677 lines in `verifier.rs`, 666 in `sst_to_air.rs`,
193 in `smt_verify.rs` and 139 in `sst_to_air_func.rs`. A three-way apply
merged 19 files cleanly and left 16 conflicting hunks in 6 files:

| File | Conflicting hunks |
|---|---|
| `vir/src/sst_to_air.rs` | 5 |
| `vir/src/sst_to_air_func.rs` | 5 |
| `air/src/var_to_const.rs` | 3 |
| `air/src/context.rs` | 1 |
| `rust_verify/src/verifier.rs` | 1 |
| `vir/src/lib.rs` | 1 |

The two-month drift is a few hours of hand merging, then a test run. The
conflicts sit where the patch has to be: where VIR statements become AIR,
and where AIR assumptions become SMT.

## The port that was made (2026-12-05)

The patch was then ported to that commit
(`6b7d8968a571dbbd0bf17b812a20c444e8b849eb`, version `0.2026.12.05.6b7d896`,
Rust toolchain 1.100.1, the same Z3 4.16.0). The result is
`verus-0.2026.12.05.6b7d896.patch`, a second entry in `SUPPORTED_VERUS`.
Beyond the 16 conflicting hunks it needed:

- Three compile fixes for upstream changes outside the conflicts: a new
  exhaustive match over SST statements (`vir_observer.rs`) needed an arm for
  `CovLabel`, and two types changed in `verifier.rs` (the source map's path,
  a message string that is now an `Arc<str>`).
- One behaviour fix that no compiler found. Upstream stopped wrapping a
  const's value in a block, so the value was no longer a block's tail and
  got no Source_Element: its overflow and shift hypotheses came out
  unattributed. `vir/src/cov.rs` now makes a body that is not a block an
  element itself. The fixture `const_item` caught this.
- One change on Verus_Cov's side: upstream renamed the bit-vector goal note
  to "`bit_vector` assertion not satisfied". `pinned.rs` accepts both.

With these, the real-tool tests of `verus-cov-verus` and `verus-cov-cli`
pass on the ported build, except the four `cargo verus-cov` tests. Those
skip, because their fixture workspace locks the registry crates (vstd and
the macro crates) of the older version. The port was not run on a large
crate for the same reason: the measured crates depend on the older vstd.
It was also not checked that the SMT is byte-identical to the unpatched
commit's when `VERUS_COV_DIR` is unset.

The whole port took one working session. Most of the time went to the const
change, which only a test could find.

## What the patch hooks, by kind

| Hook | Files | Changes the SMT? |
|---|---|---|
| Source_Elements and their Labels from VIR, with spans and expansion chains | `vir/src/cov.rs`, `rust_verify/src/verifier.rs` | No |
| `CovLabel` statements: each SST statement wrapped with the Labels of its owning elements | `vir/src/sst_to_air.rs`, `sst_to_air_func.rs`, `bitvector_to_air.rs` | No; it carries Labels to AIR |
| Guards: each assumption in a `CovLabel` becomes `(=> L h)`; requires axioms and callee ensures are guarded; `assume(false)` becomes `assume (not L)` | `air/src/var_to_const.rs`, `air/src/cov.rs`, `vir/src/sst_to_air*.rs` | Yes, when `VERUS_COV_DIR` is set |
| Recording: assertion classification, the text per solver scope, each query with its goals and `rlimit` | `air/src/context.rs`, `emitter.rs`, `smt_verify.rs` | No |
| Sidecar output: `elements.json`, `queries-<bucket>.json` | `rust_verify/src/verifier.rs` | No |

With `VERUS_COV_DIR` unset, the SMT is byte-identical to the release's.

## Upstream's `AirObserver`

Upstream added `air::air_observer::AirObserver` after the pinned commit (PR
#2965). It has observe-only callbacks: a query's start, the lowered query
with its snapshots, each variable version, and lambda, choose and axiom
declarations. It could replace part of the recording hooks (the query and
its lowered form). It cannot replace the other hooks:

- The guards change the assumptions sent to Z3, and an observer cannot.
- The `CovLabel` statements carry ownership from VIR to AIR. No callback sees
  VIR statements.
- The goals' spans and expansion chains need rustc's syntax contexts, which
  can be read only on the rustc thread, before verification.

Moving the recording onto `AirObserver` would shrink the conflict surface in
`context.rs` and `smt_verify.rs`. It would leave the hunks in
`sst_to_air*.rs` and `var_to_const.rs`, which are most of the measured
conflicts.

## A smaller upstream change (draft, not proposed)

Three additions upstream would let the patch shrink to an external crate:

1. An optional label on AIR assumption statements (`StmtX::Assume` with
   `Option<Ident>`), set from VIR by a callback that is given the
   statement's span and its owning function. `var_to_const` would emit
   `(=> L h)` for a labelled assumption, and nothing changes when no label is
   set.
2. A callback over each function's VIR before SST lowering, on the rustc
   thread, for the element table and the span chains.
3. `AirObserver::on_smt_text(scope, text)`, for the text sent per solver
   scope.

This is a draft for discussion with the user. It has not been sent upstream.
