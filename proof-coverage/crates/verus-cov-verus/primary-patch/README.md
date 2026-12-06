# The patched Verus of the primary Verus_Driver (task 22.6)

`verus.patch` applies to Verus commit
`426d8b01e7ffb910a36c15e1f870ff985bb61eef` (the version pinned in
`src/pinned.rs`); `build.sh` fetches that commit into `.tools/verus-src`,
applies the patch, builds it with the commit's own toolchain and installs the
release files in `.tools/verus-cov-patched/`. `.tools/env.sh` then sets
`VERUS_COV_PATCHED_VERUS`.

The directory sits in `crates/verus-cov-verus` because the patch and the
driver that reads its output (`src/primary/`) change together; it holds no
Cargo package, is not a workspace member, and nothing in the workspace links
Verus. The patched Verus depends on `crates/verus-cov-model` by path for the
sidecar types (`verus_cov_model::sidecar`).

## What the patch does

It extends Spike 1's prototype (`spikes/01-hypothesis-labeling/verus.patch`).
Everything is off unless `VERUS_COV_DIR` names the sidecar directory; with it
unset the SMT sent to Z3 is byte-identical to the release's.

- **vir** (`vir/src/cov.rs`, `sst_to_air.rs`, `sst_to_air_func.rs`,
  `bitvector_to_air.rs`): the Source_Elements of each function from VIR,
  including the requires and ensures clauses of closures and the requires
  clauses of assert-by proofs with a query of their own (kinds
  `body_requires`, `body_ensures`), one Bool Label `cov%v<span id>` each;
  each requires axiom of a bit-vector query is guarded as `(=> L r)`; every SST statement is wrapped in a `CovLabel` of its owning elements
  (the statement's owner plus the owners of the hypothesis's expressions);
  requires axioms and local callees' ensures inside `ens%` are guarded; a
  user's `assume(false)` becomes `assume (not L)`.
- **air** (`var_to_const.rs`, `cov.rs`, `emitter.rs`, `smt_verify.rs`,
  `context.rs`): each assumption inside a `CovLabel` becomes `(=> L h)` or
  `(=> (and L1 .. Ln) h)` with the Labels in `sidecar::guard_set` order, the
  core Labeler's guard rule (`tests/primary_guard_rule.rs` compares the two).
  The definition `(= tmp%.. e)` of a Verus temporary stays unguarded: it is
  part of the goals that use the temporary (Requirement 5.10), recorded as
  Prelude with origin `temporary`. Every assertion is classified (Prelude by Requirement 5.10, control flow,
  Hypothesis with its Labels, or Uncertain). The text sent to Z3 is captured
  per solver scope, and each query is recorded at its first `check-sat` with
  its goals (label, note, callee, span) and `rlimit`.
- **rust_verify** (`verifier.rs`): enables the recording per AIR context,
  passes the section and query names, and writes `elements.json` (elements
  with spans, `source_callsite` and expansion chains, and for a trait method
  implementation whose declaration is in another crate the number of
  requires clauses it inherits, `outside_trait_requires`) and one
  `queries-<bucket>.json` per AIR context (spun-off queries get their own
  file, named as the SMT log names them). Each goal gets its span's
  `source_callsite` and expansion chain too: rustc's syntax contexts can be
  read only on the rustc thread, so before verification the patch reads the
  chain of every VIR span of the crate's functions that comes from an
  expansion (`vir::cov::function_spans`) into a table keyed by the span's
  text, which the query files look the goal's span up in.

Verus built from the patched tree reports its version with a `.dirty`
suffix; the commit it reports is the pinned one.

## The second supported version

`verus-0.2026.12.05.6b7d896.patch` is the same patch ported to Verus commit
`6b7d8968a571dbbd0bf17b812a20c444e8b849eb` (`PORTING.md` says what the port
took). `build.sh` builds it with its overrides, into directories of its own:

```sh
P=crates/verus-cov-verus/primary-patch
VERUS_COV_COMMIT=6b7d8968a571dbbd0bf17b812a20c444e8b849eb \
VERUS_COV_PATCH=$PWD/$P/verus-0.2026.12.05.6b7d896.patch \
VERUS_COV_SRC=$PWD/.tools/verus-port VERUS_COV_OUT=$PWD/.tools/verus-cov-port \
$P/build.sh
```

Point `VERUS_COV_PATCHED_VERUS` (or `VERUS_COV_ROOT` for `cargo verus-cov`)
at `.tools/verus-cov-port` to use it. The preflight accepts a build only
with the patch hash of its own version (`SUPPORTED_VERUS` in
`src/pinned.rs`). This version bundles the same Z3 4.16.0.

## Moving to another Verus version

`port.sh <commit>` applies the patch to another commit with a three-way
merge and reports the conflicts; `PORTING.md` describes the rest of a move,
the drift measured on 2026-12-05 and what upstream's `AirObserver` covers.

## Tracked crates

With `VERUS_COV_TRACK` set to crate names separated by commas (and
`VERUS_COV_DIR` set), `req_ens_to_air` also guards each ensures clause of
each imported function of those crates, with the Label `cov%v<id>` where
`id` is `((n + 1) << 40) | span id` and `n` is the crate's position in the
variable (`vir::cov::extern_id`; span ids are unique within one crate only).
`elements.json` lists them under `external`, with the crate, the function,
the clause's position and its span text, and the variable's crates under
`tracked_crates`. The sidecar version is 7. Without the variable the patched
Verus emits what it did before. Requirement 27 says what verus-cov does with
these Labels.

The same variable guards two more things of a tracked crate where another
crate imports them, each with one Label and each listed in `external` with
its `kind`: the axioms `func_axioms_to_air` derives from the body of a spec
function (`spec_body`; the Label id has bit 38 set, `vir::cov::extern_body_id`),
and the fact of a broadcast lemma (`broadcast`; bit 39,
`vir::cov::extern_broadcast_id`). The id's low bits are the function's span
id; a function without one gets no Label.
