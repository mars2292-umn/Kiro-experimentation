# verus-cov: proof coverage for Verus

`verus-cov` shows which parts of a [Verus](https://github.com/verus-lang/verus)
crate its proofs actually depend on. You run it in place of `verus`, or as
`cargo verus-cov` on a package or a whole Cargo workspace. When the crate
verifies, it reports, for every statement and every `requires`, `ensures`,
`invariant` and `decreases` clause, whether some proof needed it or whether
every proof went through without it.

Test coverage asks "which code did the tests run?". Proof coverage asks
"which code did the proofs use?". A part of the code that no proof uses is
one of three things: dead proof text you can delete, code your
specifications do not describe, or a sign that a specification is weaker than
you meant.

## What it finds

- **Proof text no proof needs**: asserts, lemma calls and loop invariants
  that can be deleted without breaking verification.
- **Code no specification constrains**: statements whose behavior no
  `ensures` clause depends on, and exec functions with no `ensures` clause at
  all.
- **Vacuous proofs**: functions whose `requires` clauses contradict each
  other (so everything about them "verifies"), and `ensures` clauses proved
  without looking at the function body.
- **The trusted base**: every `external_body` and `external` function, every
  `assume` and `admit`, and for each trusted assumption the proofs that rely
  on it.
- **Uses across crates**: with `cargo verus-cov --workspace`, the `ensures`
  clauses, spec function bodies and broadcast lemmas of one crate that only
  the proofs of another crate use, so that they are not reported unused.
- **Needed or merely used**: on request, which of the elements a proof uses
  it could not do without, and which another element could replace.
- **Totals for CI**: coverage per function, module and crate, in a versioned
  JSON report, plus a short summary for the job log.

Results are kept apart for two kinds of goal: **spec** goals (your `ensures`
clauses, asserts, loop invariants and the `requires` of called functions) and
**safety** goals (arithmetic overflow, division by zero, index bounds and
termination). A statement needed only to avoid an overflow is therefore not
counted as support for your specification.

## Setup

`verus-cov` supports two Verus versions, both with Z3 `4.16.0`:
`0.2026.10.04.426d8b0`, on which it was developed and measured and which
these steps install, and `0.2026.12.05.6b7d896`, to which the patch was
ported (see [Limitations](#limitations)). It runs a slightly patched build
of that Verus, which marks each part of the SMT queries with the source
element it came from.

1. **Rust.** Install [rustup](https://rustup.rs). The workspace pins its
   toolchain in `rust-toolchain.toml`.

2. **The Verus release, for its Z3.** Download Verus `0.2026.10.04.426d8b0`
   for your platform from the
   [Verus releases page](https://github.com/verus-lang/verus/releases) and
   unpack it. Point `VERUS_Z3_PATH` at the `z3` inside it:

   ```sh
   export VERUS_Z3_PATH=/path/to/verus-release/z3
   ```

3. **The patched Verus.** From this directory:

   ```sh
   crates/verus-cov-verus/primary-patch/build.sh
   ```

   This fetches the pinned Verus commit into `.tools/verus-src`, applies
   `primary-patch/verus.patch`, builds it and installs it in
   `.tools/verus-cov-patched`. A first build takes about five minutes and
   about 1.1 GB of disk. `.tools/` is git-ignored.

4. **verus-cov itself.**

   ```sh
   cargo install --path crates/verus-cov-cli
   ```

5. **Optional: the faster check solver.** On macOS and Linux:

   ```sh
   crates/verus-cov-solver/fork-helper/build.sh
   export VERUS_COV_Z3_FORK=$PWD/.tools/verus-cov-z3fork/z3fork
   ```

   With this variable set, the checks run on a helper that reads each
   goal's query once instead of once per check. Runs take about half the
   time on crates Verus checks quickly, with the same statuses (see
   [its README](crates/verus-cov-solver/fork-helper/README.md)).

`verus-cov` runs the first `verus` on your `PATH`, and refuses to run with
the unpatched release build (exit code 4). Put the patched build first:

```sh
export PATH="$PWD/.tools/verus-cov-patched:$PATH"
verus --version      # should report  Version: 0.2026.10.04.426d8b0.dirty
```

The `.dirty` suffix is expected: Verus's build tool adds it to any build of a
modified source tree.

## Tutorial

The crate in [`examples/tutorial`](examples/tutorial/src/lib.rs) verifies,
and each of its functions shows one kind of finding. The line numbers below
refer to that file.

### 1. Run it

Run `verus-cov` from the crate's directory with the arguments you would give
`verus`:

```sh
cd examples/tutorial
verus-cov src/lib.rs --crate-type=lib
```

`verus-cov` first runs Verus normally. If the crate does not verify, it stops
there and tells you which goals failed. If it verifies, it re-checks each
goal with Z3 to work out what the proof used, and prints:

```text
verus-cov: verified
Spec coverage: 58.62% (necessary 17, redundant 0, assumed_necessary 0, unused 12, trusted 2, not_verified 1)
Safety coverage: 20.69% (necessary 6, redundant 0, assumed_necessary 0, unused 23, trusted 2, not_verified 1)
Trusted base functions: external_body 1, external 0, contains_assume 1
Vacuity warnings: 4
Diagnostics: 0
Time budget exhausted: no
Report: verus-cov-report.json
Note: Covered statuses (necessary and assumed_necessary) over-approximate ...
```

The crate has 32 source elements. "Spec coverage 58.62%" means that, of the
29 elements that are neither trusted nor unverified, 17 were needed by at
least one spec goal and 12 by none. The full details are in
`verus-cov-report.json`.

### 2. List what the proofs did not use

The report is JSON, so `jq` works well with it. This lists every element that
no spec goal needed, in source order:

```sh
jq -r '(.source_elements | map({key: .id, value: .}) | from_entries) as $e
  | [.element_statuses[]
     | select(.category == "spec" and (.status == "unused" or .status == "redundant"))
     | {span: $e[.element].span, kind: $e[.element].kind, status, reason}]
  | sort_by(.span.file, .span.start_line)[]
  | "\(.span.file):\(.span.start_line)\t\(.kind)\t\(.status)\(if .reason then " (" + .reason + ")" else "" end)"' \
  verus-cov-report.json
```

```text
lib.rs:21   ensures_clause          unused
lib.rs:26   proof_statement         unused
lib.rs:32   requires_clause         unused
lib.rs:34   ensures_clause          unused
lib.rs:45   ensures_clause          unused
lib.rs:51   loop_invariant_clause   unused
lib.rs:52   decreases_clause        unused
lib.rs:63   ensures_clause          unused
lib.rs:65   exec_statement          unused
lib.rs:73   ensures_clause          unused
lib.rs:79   ensures_clause          unused
lib.rs:94   exec_statement          unused (no_hypothesis_occurrence)
```

Change `"spec"` to `"safety"` for the safety view. File paths in the report
are relative to the directory of the crate root file (here `src/`).

### 3. Read the findings

**`square` (lines 17–28): an assert nothing needs.** The `assert(v < 20)` on
line 26 is unused: every goal in `square` was proved without it. You can
delete it. The lemma call on line 24 is necessary: without
`lemma_square_bound` neither the overflow check of `v * v` nor the
postcondition can be proved.

**`clamp` (lines 30–41): a `requires` the function does not need.** `hi > 0`
on line 32 is unused, because the body is correct for `hi == 0` too. Either
drop it, so callers have one less thing to prove, or keep it as a deliberate
restriction on callers.

**`count_up` (lines 43–57): an invariant that adds nothing.** `i >= 0` on
line 51 is unused for both categories: a `u32` is never negative, so Z3 knows
this already. `i <= n` on line 50 is needed for the postcondition. The
`decreases` on line 52 is unused for spec goals but **necessary for safety**,
because it proves the loop terminates. This is why the two categories are
reported separately.

**`next` (lines 59–66): an `ensures` that says nothing about the result.**
`ensures x < 10` follows from `requires x < 5` alone. The report has a
`body_independent_postcondition` warning for it, and the body `x + 1` on
line 65 is unused for spec goals: no specification describes what `next`
returns. (The `requires` is still necessary for safety, because it rules out
overflow in `x + 1`.)

**`impossible` (lines 68–75): contradictory preconditions.**
`x > 5 && x < 3` can never hold, so `ensures false` "verifies". The report
has an `unsatisfiable_preconditions` warning naming both clauses.

**`increment_unchecked` (lines 77–83): a proof that rests on an `assume`.**
The function is classed `contains_assume`, and the `assume` on line 81 is
**trusted**. The report's trusted-base section lists the goals that rely on
it: here the overflow check of `x + 1`.

**`read_sensor` (lines 85–91): an `external_body`.** Verus takes its
`ensures` on trust and never looks at its body. The `ensures` is **trusted**
and the body is **not_verified**.

**`log_value` (lines 93–95): an exec function with no `ensures`.** It is
flagged `missing_ensures` (reason `no_ensures`). Its statement is unused with
reason `no_hypothesis_occurrence`: it does not appear in any proof at all.

**Unused `ensures` clauses (lines 21, 34, 45, 63, 73, 79).** An `ensures`
clause is the *goal* of its own function. It counts as used only when another
proof in the crate relies on it, which normally means a caller. Nothing in
this crate calls `square`, `clamp` and the rest, so their `ensures` are
unused. `lemma_square_bound`'s `ensures` is necessary, because `square`
calls it. In a library, the public API's `ensures` clauses are often unused
for this reason. That is not a defect, so do not aim for 100%.

**The fourth warning** is a `body_independent_postcondition` on
`lemma_square_bound`. A lemma proved directly by the solver from its
`requires` is supposed to be body-independent, so for proof functions this
warning is usually expected.

### 4. Look at the warnings, flags and trusted base

```sh
# Vacuity warnings
jq -r '.vacuity_warnings[] | "\(.kind)\t\(.function)\t\(.detail // "")"' verus-cov-report.json

# Exec functions with no ensures clause
jq -r '.functions[] | select(.missing_ensures) | "\(.rust_path)\t\(.flag_reason)"' verus-cov-report.json

# Trusted elements and how many goals rely on each
jq -r '.trusted_base.elements[]
  | "\(.span.file):\(.span.start_line)\t\(.kind)\t\(.covered_obligations | length) goals rely on it"' \
  verus-cov-report.json
```

```text
unsatisfiable_preconditions      crate::impossible
body_independent_postcondition   crate::impossible            requires_only
body_independent_postcondition   crate::lemma_square_bound    requires_only
body_independent_postcondition   crate::next                  requires_only

crate::log_value   no_ensures

lib.rs:81   proof_statement   1 goals rely on it
lib.rs:88   ensures_clause    0 goals rely on it
```

### 5. When the crate does not verify

Change `r < 100` on line 21 to `r < 50` and run again:

```text
verus-cov: verification_failed
Failed obligations: 1
  lib.rs:21:9-21:15
Report: verus-cov-report.json
Coverage was not computed because the Target_Crate does not verify.
```

The exit code is 1. The report then lists only the failed goals, each with
Verus's message, and no coverage, because coverage of an unproved crate would
be meaningless.

## What the statuses mean

Each element gets one status per goal it could have helped prove. These are
then summarized into one status per category (spec, safety, unclassified).
For the summary, an element counts as necessary if it is necessary for *any*
goal of that category.

| Status | Meaning | What to do |
|---|---|---|
| `necessary` | With this element removed, Z3 could not prove some goal. | Nothing: the proof uses it. |
| `assumed_necessary` | The tool could not decide, and errs on the side of "needed". The `reason` field says why (see below). | Usually nothing; consider rerunning with a larger time budget. |
| `redundant` | Z3's first proof used it, but the goal was still proved after it was removed. | Candidate for deletion, or a weak spot in the spec. |
| `unused` | Z3 proved every goal of the category without it. | Candidate for deletion, or a weak spot in the spec. |
| `trusted` | Taken on trust: an `assume`/`admit`, or the `requires`/`ensures` of an `external_body` function. | Review it; the trusted-base section shows which goals rely on it. |
| `not_verified` | Verus never checks it: the body of an `external_body` function, all of an `external` function, or a function the Verus arguments exclude. | Review it as unverified code. |

**Deleting versus specifying.** An unused *proof* element (an assert, a
lemma call, an invariant, a `requires`) can usually be deleted. An unused
*exec* statement should not be deleted just because no proof used it. It
means no `ensures` describes what that statement does: the code is unchecked
by your specification, and the fix is usually a stronger `ensures`.

**How far to trust each answer.**

- `redundant` and `unused` are always backed by a Z3 run that returned
  `unsat` (proved) with that element removed. The report records that run in
  `check_records`, and each status points to it in `supporting_check`. For
  each goal, all of its redundant and unused elements were removed *together*
  in that run.
- "Removed" means the element's assumption was switched off, not that its
  text was deleted. Its expressions stay in the query, and Z3 can still use
  them as trigger terms to instantiate a `forall`. So an assert whose only
  job is to mention a term (for example `assert(f(x))` that makes Z3 apply a
  quantified fact about `f`) can show as `redundant` or `unused` and still
  break the proof when deleted. Deleting the elements one at a time on a
  15,000-line crate, 143 of 144 such deletions verified; the one that did not
  was an assert of this kind. Rerun Verus after deleting.
- Safety coverage is usually low, and that is expected. An overflow or
  bounds goal usually needs only a few facts about the values involved, so
  most elements are not needed by any safety goal; and 29% to 51% of the elements of seven real crates
  appear in no safety query at all (their functions have no arithmetic or
  indexing to check). Deleting 133 elements that two of those crates (a
  20,000-line kernel crate and a 10,000-line crate of its logic) reported
  safety-`unused` or safety-`redundant`, one at a time, caused no safety
  error in Verus; deleting 41 safety-`necessary` ones caused 22.
- `necessary` and `assumed_necessary` **over-approximate**. An element marked
  necessary may still not be needed, for example when some other element
  could have taken its place. The terminal summary repeats this note.
  `--verus-cov-replaceable=enabled` settles that case (next section).
- `unused` with reason `no_hypothesis_occurrence` means the element appears
  in none of the category's queries at all.

**`assumed_necessary` reasons.**

| Reason | Cause |
|---|---|
| `shrinking_disabled` | `--verus-cov-shrinking=disabled`: the tool did not try removing elements one at a time. |
| `budget_exhausted` | The time budget ran out before this element was tried. |
| `unknown`, `resource_limit_exceeded`, `solver_error` | Z3 gave no clear answer when this element was removed. |
| `core_not_confirmed` | Z3's first answer could not be reproduced, and shrinking was disabled, so nothing was ruled out for that goal. With shrinking on, the tool instead tries removing each of the goal's elements in turn, starting from all of them, after every other goal. |
| `instrumentation_divergence` | Verus proved the goal but the instrumented query did not. Also listed in `instrumentation_divergences`. |
| `unattributed_hypothesis` | The goal's query contained an assumption the tool could not trace back to source, so nothing in it is claimed unused. |
| `unlabelable`, `unsupported_feature` | A construct the tool cannot instrument; a diagnostic names it. |

**Coverage ratio** is (necessary + assumed_necessary) ÷ (necessary +
assumed_necessary + redundant + unused) for one category and one scope.
Trusted and not_verified elements are left out. When the denominator is zero
the ratio is `null` (the summary prints "undefined").

### Necessary, and needed whatever else there is

The removal pass takes elements away one at a time from a set that
shrinks, so `necessary` means: the proof the tool ended with needs this
element. Another element, removed earlier, might have done the same job.

With `--verus-cov-replaceable=enabled` the tool goes back over every
`necessary` element once the removal pass is done, puts every other
element back, and checks the goal without that one element alone. It
writes the answers to `<report>.replacement.json`, beside the report:

| Result | Meaning |
|---|---|
| `needed` | Z3 does not prove the goal without it even with everything else available. Delete it and expect the proof to fail. |
| `replaceable` | The goal is proven without it: other elements can take its place. It is used by the proof the tool found, and not required. |
| `undecided` | Z3 gave no clear answer within the limit, or the time budget ran out. |

An element gets one result per category: `needed` if any goal needs it,
otherwise `undecided` if any goal's answer is, otherwise `replaceable`.
The report itself, its statuses and its coverage figures do not change: a
replaceable element is still one the proof uses. The summary adds:

```text
Necessary elements, with every other element available (needed / replaceable / undecided):
  spec: 2715 / 334 / 189
  safety: 239 / 54 / 15
```

Those are the figures of a 20,000-line kernel crate, where the pass added
7% to the run (1,282 s against 1,198 s): 84% of its spec-`necessary`
elements are needed whatever else there is, 10% are replaceable, and for
6% Z3 used up its limit. `needed` is still an answer from Z3, not a proof
that no proof exists: it says Z3 did not find one without the element.

## Warnings and flags

- **`unsatisfiable_preconditions`**: the function's `requires` clauses
  (including any inherited from a trait method) contradict each other, so
  every goal in the function is proved vacuously. Each function with
  `requires` clauses gets a precondition check, recorded in
  `precondition_satisfiability`. A result of `unknown` (often with reason
  `incomplete`) is common and normal: Z3 cannot always show that a
  precondition *can* hold. Only `unsatisfiable` produces a warning.
- **`body_independent_postcondition`**: an `ensures` was proved without using
  any part of the function body. `detail` is `requires_only` (it follows from
  the `requires`) or `prelude_only` (it follows from types and library facts
  alone, with no `requires` needed). Expected for many lemmas; suspicious
  for exec functions. Proof functions checked `by (bit_vector)` never get
  it: Verus proves them from their `requires` alone and ignores their body
  by design.
- **`missing_ensures`** (on an entry of `functions`): an exec function with a
  body and no `ensures`. The reason is `no_ensures`, or `trait_spec_unknown`
  when it implements a trait method declared outside the crate.

## Options

Arguments starting with `--verus-cov-` are for `verus-cov`; everything else
goes to Verus unchanged. Anything after a `--` goes to Verus, even if it
starts with `--verus-cov-`.

| Option | Default | Meaning |
|---|---|---|
| `--verus-cov-output=<path>` | `verus-cov-report.json` | Where to write the report. |
| `--verus-cov-shrinking=enabled\|disabled` | `enabled` | `disabled` skips the one-at-a-time removal pass. Much faster; elements in Z3's first proof are reported `assumed_necessary` instead of `necessary` or `redundant`. |
| `--verus-cov-time-budget=<n>s\|m\|h` | 10 × the time Verus took, at most 30 minutes | Wall-clock time for the removal pass: time during which at least one removal check is running. When it runs out, the rest is reported `assumed_necessary` with reason `budget_exhausted`. |
| `--verus-cov-cost-multiplier=<n>` | `3` | Z3 effort allowed for each removal check, as a multiple of what the goal's first proof cost. Larger values give fewer `unknown` and `resource_limit_exceeded` results, at the cost of time. |
| `--verus-cov-seed=<n>` | `0` | The Z3 random seed for every check (0 to 2147483647). |
| `--verus-cov-jobs=<n>` | the number of CPUs | How many goals are checked at once, each in its own Z3 process (1 to 1024). The report does not depend on it unless the time budget runs out. |
| `--verus-cov-replaceable=enabled\|disabled` | `disabled` | `enabled` adds a pass that retests each `necessary` element with every other element available, and writes `<report>.replacement.json` (see "Necessary, and needed whatever else there is"). The report itself does not change. |

Some Verus arguments conflict with how the tool drives Verus and Z3, and are
refused (exit code 4): `--log-dir`, `--error-format`, `--profile`,
`--profile-all`, `--no-lifetime`, `--no-erasure-check`,
`--no-external-by-default`, the `-V` options `capture-profiles`, `debug`,
`axiom-usage-info`, `cvc5`, `no-solver-version-check`, `allow-inline-air` and
`ignore-unexpected-smt`, and an SMT `random_seed` option (use
`--verus-cov-seed` instead). The message names each one and says why.

`verus-cov` runs the `verus` command, not `cargo verus`. Give it the
arguments you would pass to `verus` directly.

### Crates with dependencies

A crate that depends only on vstd needs only its root file. For a package of
a Cargo workspace, `cargo verus-cov` builds the command line for you:

```sh
export VERUS_COV_ROOT=/path/to/proof-coverage/.tools/verus-cov-patched
cargo verus-cov -p <package> [--bin <name>] [-F <features>] [--no-default-features] \
    [--target-dir <dir>] [-- <verus-cov options and Verus arguments>]
```

`cargo install --path crates/verus-cov-cli` (Setup, step 4) installs it
beside `verus-cov`. Set `VERUS_Z3_PATH` as for `verus-cov`.

It reads the workspace with `cargo metadata`, resolves the package's
features as Cargo does, picks the patched Verus whose vstd has the same
features (see step 1 below; build that one first), builds the ordinary
dependencies with `cargo verus check`, exports the Verus dependencies, and
runs `verus-cov` in the package's directory. A build script runs as part of
that build: its `cargo::rustc-cfg` values, its `cargo::rustc-env` variables
and `OUT_DIR` reach the crate's run, so code it generates and includes is
analyzed. It analyzes the library target; `--bin <name>` picks a binary
instead (with the package's library as a dependency), and a package with no
library and one binary needs no `--bin`. Everything it builds goes under
`<target-dir>/verus-cov/`; `Cargo.lock` is not changed. The report goes to
`verus-cov-report.json` in the package's directory unless you pass
`-- --verus-cov-output=<path>`. Its exit codes are `verus-cov`'s: 2 for a
package it cannot run on (not a Verus crate, an unknown feature), 3 when a
build step fails, 4 when the patched Verus it needs is not built.

`VERUS_COV_ROOT` is the patched Verus with the full vstd (Setup, step 3);
the ones with a smaller vstd are the same directory with `-nostd` or
`-alloc` appended, or `VERUS_COV_NOSTD_ROOT` and `VERUS_COV_ALLOC_ROOT`.
Without `VERUS_COV_ROOT` it uses the directory of `VERUS_COV_PATCHED_VERUS`.

#### A whole workspace

A report covers one crate, so an `ensures` that only another crate's proofs
use is `unused` in the report of the crate that declares it. To see those
uses:

```sh
cargo verus-cov --workspace [--target-dir <dir>] [--workspace-output <path>] \
    [-- <verus-cov options and Verus arguments>]
```

This runs every Verus package of the workspace, each with its usual report
in its own directory, and writes `verus-cov-workspace.json` in the
workspace root. While it checks a package it also asks, for every goal that
calls a function of another workspace crate, which of that function's
`ensures` clauses the proof needs, and likewise which spec function bodies
and broadcast lemmas of that crate it needs. The summary lists every
element whose status changes once those uses are counted (for example
`unused` in its own crate, `necessary` in the workspace, with the crates
that use it), and each crate's counts and coverage before and after. It
prints the same in text. A use is joined to the declaring crate's report
like this:

| Used from another crate | Counted for |
|---|---|
| an `ensures` clause | that clause; one whose expression a macro writes is found by its function and its place among the clauses |
| the body of a spec function | every statement of the function: the body counts as a whole |
| a broadcast lemma | every `ensures` clause of the lemma: the lemma counts as a whole |
| the value of a `const` | nothing: a `const` has no element in a report. Listed under `const_values`. |
| a function a macro or a `#[derive]` writes whole | nothing: it has no elements in its crate's report. Listed under `unmatched`, with its status. |

The options after `--` go to every package's run; the time budget is per
package. `--workspace` does not take `-p`, `--bin`, features or
`--verus-cov-output`; `--workspace-report-dir <dir>` puts the reports
(`<package>.json`) and the summary in a directory of your choice instead of
in the workspace. If one package's run fails, the others still run, and the
summary covers them and names the one that failed.

`cargo verus-cov -p <package> --track` does the per-package half alone: it
writes `<report>.external.json` beside the report (for
`verus-cov-report.json`, `verus-cov-report.external.json`) with the status
of each `ensures` clause, spec function body and broadcast lemma of the
workspace crates the package depends on, as this package's proofs use it.
The report has the same form and verdict with and without `--track`. A few
statuses can differ, as they can with another seed, because the tracked
elements change the text Z3 reads; on a 20,000-line kernel crate none of
15,498 did. The extra checks run last and count against the time budget;
on that crate they were 5,567 checks for 256 clauses and 194 spec function
bodies of one dependency, and the run took no longer than without them
(1,158 s against 1,198 s).

#### By hand

What `cargo verus-cov` does, step by step, for a crate outside a Cargo
workspace or one it cannot handle. The `verus` command line needs what
`cargo verus` would give the crate:

1. **The vstd features.** `verus` takes vstd from its own directory, built
   with the `std` feature. If the crate's `Cargo.toml` takes vstd with
   `default-features = false`, `cargo verus` verifies it against a smaller
   vstd, and its proofs may need that one: the larger vstd adds lemmas and
   broadcast groups, which change what Z3 does. Build a patched Verus with
   the smaller vstd and put it first on `PATH` for that crate:

   ```sh
   crates/verus-cov-verus/primary-patch/build-nostd-root.sh   # --alloc for features = ["alloc"]
   export PATH="$PWD/.tools/verus-cov-patched-nostd:$PATH"
   ```

2. **Verified dependencies** (`[package.metadata.verus] verify = true`).
   Export each one with the same `verus`, a dependency before the crates
   that use it, into a directory of your choice (`$DEPS`). This compiles it
   and writes its Verus metadata, without verifying it:

   ```sh
   (cd ../dep && verus src/lib.rs --crate-type=lib --crate-name=dep --edition=2021 \
       --no-verify --compile --export "$DEPS/dep.vir" --out-dir "$DEPS")
   ```

   Then pass `--extern dep=$DEPS/libdep.rlib --import dep=$DEPS/dep.vir`.
   Pass `--import` also for a verified crate that the crate reaches only
   through a dependency's re-export.

3. **Other dependencies** (`serde_json`, proc macros). Build them with the
   patched `cargo verus`, which compiles every crate with the patched
   Verus's compiler, into a target directory of their own:

   ```sh
   CARGO_TARGET_DIR=/tmp/vc-target cargo verus check -p <crate> -- --no-verify
   ```

   Then pass `-L dependency=/tmp/vc-target/debug/deps` and, for each,
   `--extern name=/tmp/vc-target/debug/deps/libname-<hash>.rmeta` (for a
   proc macro, its `.dylib` or `.so`).

4. **Features and environment.** Pass each enabled feature, the default ones
   included, as `--cfg 'feature="name"'`, and set the `CARGO_PKG_*`
   variables the crate reads with `env!`.

For example, a crate `kernel` that uses the verified crate `logic`, both
taking vstd without its default features:

```sh
export PATH="$PWD/.tools/verus-cov-patched-nostd:$PATH"
(cd ../logic && verus src/lib.rs --crate-type=lib --crate-name=logic --edition=2021 \
    --no-verify --compile --export "$DEPS/logic.vir" --out-dir "$DEPS")
CARGO_PKG_VERSION=0.1.0 verus-cov src/lib.rs --crate-type=lib --crate-name=kernel \
    --edition=2021 --cfg 'feature="board-a"' \
    --extern logic="$DEPS/liblogic.rlib" --import logic="$DEPS/logic.vir"
```

Check the command with `verus` first (the same arguments without the
`--verus-cov-` ones): it should report the same counts as `cargo verus focus
-p <crate>`, which verifies the crate without its dependencies.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Verified; report written. |
| 1 | The crate does not verify; report lists the failed goals. |
| 2 | Invalid `--verus-cov-` option (nothing was run). |
| 3 | Verus could not run, or failed with an error other than a failed proof. Verus's output is passed through. |
| 4 | Unsupported configuration: wrong Verus or Z3 version, unpatched Verus, or a refused Verus argument. No report is written. |
| 5 | The report could not be written. |
| 6 | Internal error. |

## Using it in CI

Runs are reproducible. Given the same sources, arguments, options, tool
versions and machine, two runs produce the same report except for the fields
the schema marks as timing fields, provided the time budget was not
exhausted. The number of jobs does not change the report either, so a CI
machine with fewer cores gives the same answer, only later. The report
records everything that went into the run in `run_metadata`: tool versions,
the Z3 binary's SHA-256, arguments, seed and settings.

To fail a job when spec coverage drops below a threshold:

```sh
verus-cov src/lib.rs --crate-type=lib
jq -e '.rollups.target_crate.counts.per_category.spec.coverage_ratio >= 0.55' \
  verus-cov-report.json
```

For a stable number, pass an explicit `--verus-cov-time-budget`: the default
depends on how long Verus took. Check that `time_budget_exhausted` is
`false`.

## In your editor

The VS Code extension in [`editors/vscode/`](editors/vscode/) shows the
report in the editor. It highlights in red the exec code no `ensures` clause
depends on and the code Verus never checks, in orange the trusted elements,
and in grey the proof text no proof needed. Hovering a highlight explains it,
and a file that may be newer than its report has its highlights dimmed. It
works in VS Code 1.131 and later and in Kiro. Its
[README](editors/vscode/README.md) covers installing it, the commands and the
settings.

## The report

The report is one JSON document. Its format is described in full, field by
field, by the JSON Schema in
[`crates/verus-cov-report/schema/`](crates/verus-cov-report/schema/). The
current version is `2.2.0`, and each report states its version in
`schema_version`.

| Field | Contents |
|---|---|
| `result_status` | `verified` or `verification_failed`. |
| `run_metadata` | Tool versions, arguments, options, timings. |
| `functions` | Every function: path, trust class (`verified`, `external_body`, `external`, `contains_assume`), span, `missing_ensures`. |
| `source_elements` | Every statement and clause: id, kind, owning function, span. |
| `obligations` | Every goal Verus sent to Z3: kind (`postcondition`, `assertion`, `loop_invariant`, `callee_precondition`, `arithmetic_overflow`, `division_by_zero`, `bounds`, `termination`), category, goal span, and the elements Z3 used before (`initial_core`) and after (`final_core`) the removal pass. |
| `obligation_statuses` | One status per element per goal, with `supporting_check`. |
| `element_statuses` | One status per element per category. |
| `rollups` | Counts and coverage ratio per function, module and crate. |
| `vacuity_warnings`, `precondition_satisfiability` | See [Warnings and flags](#warnings-and-flags). |
| `trusted_base` | Trusted functions, elements and items, counts, line counts. |
| `check_records` | Every Z3 check the tool ran: which elements were enabled, result, resource limit and use. |
| `diagnostics` | Anything the tool could not handle, with its location. |
| `failed_obligations` | Only when `result_status` is `verification_failed`. |

A run can write three more files. None of them changes the report.

| File | Written by | Contents |
|---|---|---|
| `<report>.external.json` | `cargo verus-cov --track` and `--workspace` | The elements of other workspace crates this crate's proofs use, with their statuses and checks. |
| `<report>.replacement.json` | `--verus-cov-replaceable=enabled` | For each `necessary` element, `needed`, `replaceable` or `undecided`, per goal and per category, with counts and checks. |
| `verus-cov-workspace.json` | `cargo verus-cov --workspace` | Per crate, counts and coverage before and after the uses from other crates; the elements whose status changes and who uses them; `unmatched`, `const_values` and `failed_packages`. |

The first two carry the SHA-256 of the report they belong to, so a file
left by an earlier run can be told from a current one. `<report>` is the
report's name without a final `.json`.

Spans are 1-based lines and columns, with columns counted in Unicode scalar
values. A goal or element produced by a `macro_rules!` macro is reported at
the macro call in your source (`span_mark: "macro_invocation_site"`), and its
position inside the macro definition is given in `definition_span`. An
element with no location in the crate's source has a `null` span and is
marked `unmapped`.

## How it works

1. Verus runs, with the labels described next. If any goal fails, Verus runs
   again without them, because on a large crate the labels can change
   Verus's answer on a goal. That second run decides: if it fails too, the
   tool stops and reports its failures. If it verifies, the tool goes on,
   prints how many goals failed only with labels, and analyzes those goals
   like the others (most become instrumentation divergences: their elements
   are `assumed_necessary`).
2. The patched Verus records, for every assumption in every SMT query, the
   source element it came from. Each element in a query is given an on/off
   switch (a *label*). Verus's own background facts and library definitions
   have no switch and always stay on.
3. For each goal, Z3 is asked to prove it with every switch on, and to report
   an *unsat core*: the labels it used. Elements outside the core are
   `unused` for that goal. The core is then confirmed with only those labels
   on. Two things can go wrong here, and each has a second try. If Z3 gives
   up when asked for a core, the goal is checked again without that
   question; if that works, every label counts as the core. If the core
   cannot be confirmed, the removal pass for that goal starts from every
   label, after all other goals, and takes the labels outside Z3's core
   away in groups first.
4. The removal pass tries turning off each label in the core, one at a time.
   If the goal is still proved, the element is `redundant` and stays off. If
   not, it is `necessary` and goes back on. Unclear answers give
   `assumed_necessary`.
5. Separately, each function's `requires` clauses are checked for
   contradiction, and each postcondition's final core is checked for body
   independence.
6. With `--track` or `--workspace`, the elements of other crates have labels
   too, switched on throughout the steps above. Afterwards, for each goal
   whose query holds some, they are tested the same way with the goal's
   final core kept on: first all off at once, then the ones in Z3's core
   one at a time.
7. With `--verus-cov-replaceable=enabled`, each `necessary` element is then
   tested once more, with every label on but its own.

Every check runs under a Z3 resource limit derived from the goal's original
cost, with a fixed seed, in a fresh Z3 context, so its answer does not
depend on the checks before it. Goals are checked in parallel, one Z3
process per worker (`--verus-cov-jobs`). Every check and its result is
recorded in the report.

## Limitations

- Only two Verus versions with Z3 `4.16.0`, and only their patched builds:
  each version needs its own patch. `0.2026.10.04.426d8b0` is the one every
  measurement here was made on. The patch for `0.2026.12.05.6b7d896`
  (`primary-patch/verus-0.2026.12.05.6b7d896.patch`) passes the real-tool
  tests on the fixture crates. It has not been run on a large crate, and the
  `cargo verus-cov` tests skip on it, because their fixture names the
  registry crates of the older version; the labels for another crate's
  spec function bodies and broadcast lemmas were checked on it by hand on
  two small crates, and the replaceable pass was not run on it.
  `crates/verus-cov-verus/primary-patch/port.sh` tries a patch on a newer
  Verus; [`PORTING.md`](crates/verus-cov-verus/primary-patch/PORTING.md) has
  the rest of a move. Two months of upstream changes left 16 hunks to merge
  by hand and four further fixes.
- A report is per crate: in it, an `ensures` used only by callers in *other*
  crates shows as unused. `cargo verus-cov --workspace` joins the crates'
  reports and corrects that (see "A whole workspace"). On a workspace of
  nine Verus packages it took 36 minutes and changed 466 statuses of the
  crate the others build on. It also counts the
  use of a spec function's body and of a broadcast lemma from another
  crate, each as a whole: it does not say which part of a body or which
  clause of a broadcast lemma was needed. A function that a macro or a
  derive writes has no elements in its own crate's report, so a use of it
  is listed in the summary as unmatched, with its status. The value of a
  `const` has no element either; its uses are listed apart, as
  `const_values`, and change no status. For a use in
  another crate, `redundant` says only that the caller's proof did not need
  the element given the others it kept.
- `necessary` is an over-approximation (see above). The removal pass is one
  bounded pass, not a search for the smallest set of needed elements.
  `--verus-cov-replaceable=enabled` separates the elements needed whatever
  else is available from the replaceable ones, in a file of its own; the
  workspace summary and the editor extension do not read that file.
- Do not run it on a tree that is being edited. The tool reads the source
  files after Verus has; a file saved in between leaves spans that do not
  fit it, and the report is then wrong throughout (thousands of
  `assumed_necessary` with reason `unattributed_hypothesis`, and
  `discarded_span` diagnostics). Nothing else warns of it. Run on a copy
  when someone else is working in the tree.
- Goals Verus proves without Z3 (`by (compute)`, `integer_ring`) are not
  analyzed, and neither are the goals of code Verus generates for a
  standard-library `#[derive]` (such as a derived `clone`).
- A crate where a goal fails only with the labels costs one more Verus run.
  Z3 gives up on some goals when it is asked which assumptions it used;
  such a goal is checked again without that question, and if that works
  its elements come out `necessary` or `redundant`, never `unused`. A goal
  that fails either way has its elements `assumed_necessary`
  (`instrumentation_divergence`): 3 of 3,436 goals on a 20,000-line kernel
  crate.
- It is slow: each goal costs two checks plus one per element in its first
  proof, and with the `z3` program each check re-sends the whole query (Z3
  cannot reuse a parsed query without letting earlier checks change later
  answers). The checks run on `--verus-cov-jobs` workers, one per core by
  default. On a 14-core laptop, runs on eight real crates took from 4 to 25
  times as long as Verus alone; with the optional helper of Setup step 5,
  which forks a Z3 per check from one parsed copy of the query, 3 to 11
  times. The helper does not help a crate whose checks are slow to solve:
  a 20,000-line kernel crate that Verus checks in about 3 minutes takes
  about 20 minutes, 6 to 8 times as long, to finish every removal check,
  inside the default time budget. (It took 31
  minutes until the pass over a goal whose first proof Z3 could not confirm
  began to remove elements in groups: one goal went from 146 checks and
  1,290 s to 74 checks and 652 s.)
- `redundant` and `unused` are about switching an element's assumption off,
  not deleting its text: an assert that only supplies a trigger term can be
  reported unused and still be needed (see "How far to trust each answer").

## Repository layout

| Path | Contents |
|---|---|
| `crates/verus-cov-cli` | The `verus-cov` and `cargo verus-cov` commands, and the workspace summary. |
| `crates/verus-cov-verus` | Running Verus, the patch (`primary-patch/`), reading its queries. |
| `crates/verus-cov-core` | Cores, the removal pass, the passes for other crates' elements and for replaceable ones, statuses, vacuity checks. |
| `crates/verus-cov-solver` | The Z3 session, and the optional forking helper (`fork-helper/`). |
| `crates/verus-cov-trust` | Trust classes from source syntax. |
| `crates/verus-cov-report` | Report writer, parser, JSON Schemas, terminal summary. |
| `crates/verus-cov-model` | Shared data types. |
| `crates/verus-cov-testkit` | Test helpers. |
| `examples/tutorial` | The crate this README walks through. |
| `tests/fixtures` | Verus crates used by the integration tests. |
| `bench/overhead` | Overhead measurement. |
| `editors/vscode` | The VS Code extension (TypeScript; `npm test`). |
| `docs` | The static architecture and the run's behaviour, step by step. |
| `spikes` | Experiments and the dated decision log (`DECISIONS.md`), with the measurements behind the figures here. |
| `.kiro/specs/verus-cov` | Requirements, design and tasks. |

Tests: `cargo test --workspace`. The tests that run the real Verus need the
patched Verus set up as above and `VERUS_COV_INTEGRATION=1`; without it they
skip. The editor extension's tests are separate: `npm test` and
`npm run test:extension` in `editors/vscode/` (see its README).
