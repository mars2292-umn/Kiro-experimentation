# Spike 1: per-element hypothesis labeling (OQ-1, OQ-2, OQ-4, OQ-5, OQ-6)

Verus 426d8b0 (`0.2026.10.04.426d8b0`), Z3 4.16.0, 2026-12-03. **[obs]** = observed in this spike's runs, with the evidence file named. **[src]** = read from the Verus source at 426d8b0, paths relative to `source/`.

## What was built
- **`verus.patch`** (19 files, +654/−16 by `git apply --stat`; `build.sh <dir>` builds it in about 5 min and 1.1 GB). With `VERUS_COV_DIR` unset, the SMT it emits is byte-identical to the release [obs: run.sh §1]. With it set, the patch:
  - **Collects Source_Elements per local function from VIR** (`vir/src/cov.rs`): requires, ensures and decreases clauses (one per comma-separated clause), body statements (`stmt_decl`, `stmt_expr`, `stmt_expr_assume`), block tails, loop invariant clauses and loop decreases clauses.
    - An element is a VIR node with a span id. Each VIR node is owned by the innermost element containing it.
  - **Declares one Bool const `cov%<id>` per element.**
  - **Wraps each SST statement during SST→AIR** (`vir/src/sst_to_air.rs`, `stm_to_stmts` wrapper) in a new `StmtX::CovLabel(labels, stmt)`. The labels are the statement-span owner plus the owners of the hypothesis's expressions.
    - `air/src/var_to_const.rs` `cov_guard` then turns every assume and every assignment equality inside into `(=> L h)`, or `(=> (and L1..Ln) h)` for several owners.
  - **Guards the other hypotheses:**
    - Requires axioms become `(=> L e)`.
    - A local callee's ensures clauses are guarded inside the global `ens%` axiom (`vir/src/sst_to_air_func.rs`).
  - **Changes the solver calls:** emits `(check-sat-assuming (labels))` and logs the label part of the unsat core as `;; cov-core:` (`air/src/smt_verify.rs`).
  - **Writes the sidecar in-process** (`rust_verify/src/verifier.rs` `cov_write_elements`):
    - `elements.jsonl`: id, label, function, kind, span, `source_callsite`, expansion chain.
    - `hyps.jsonl`: each hypothesis with its owners and guard.
- **`crate/src/lib.rs`** exercises:
  - an opaque spec fn, and a lemma with two ensures clauses;
  - a lemma call followed by an assert;
  - a while loop with two invariants and a decreases clause;
  - a `&&` requires and a comma-separated requires list;
  - `bump!` (macro_rules defined outside `verus!`), and `check_gt!` (an assert) and `trust_me!` (an assume), both defined inside;
  - an if with an early return, a block expression, a match tail, a dead let, and `assume(false)`.
- **`run.sh`** runs:
  - the crate with the release, patched-off and patched-cov;
  - a failing variant;
  - the Z3 replay (`replay.py`): all labels, no labels, the confirmation check, drop-one, cumulative shrinking, and per-goal cores;
  - `stats.py`;
  - 20 examples;
  - the fallback scan.

  It takes about 1 min.

## OQ-1: how Verus exposes its queries
**`--log smt` writes exactly the text sent to Z3.**
- [src] `Emitter::log_node` writes the same string to the pipe and to the log (`air/src/emitter.rs:80-92`). The log items are defined in `rust_verify/src/config.rs:345-346, 364-365`.
- [obs] Replaying the logged queries in a separate z3 process reproduces the results. All 7 crate queries are unsat with all labels, and each replay core equals the core from the Verus run (`replay.txt`).

**Log layout:**
- One log file per module, with each query inside push/pop.
- The `;; Function-Def` comment, which carries the function's span, sits before the `(push)`.
- `assert … by (nonlinear_arith)` queries go to separate files, e.g. `rootpower_of_2!left_shift_is_pow2._02.smt2`.

The patch writes labeled SMT only through `--log smt`. It does not yet write one file per function.

## OQ-2: do labels survive, and where should they be inserted?
**Yes, if they are inserted inside Verus.** They have to go in at SST→AIR plus `var_to_const`; inserting them into the SMT text does not work.
- [obs] **Verdicts are unchanged:**
  - crate 7/7 with all builds;
  - the failing variant gives 6 verified and 1 error ("invariant not satisfied before loop") with both;
  - the 20 examples give equal verdicts (`verdicts.txt`, `examples.txt`).
- [obs] **Structural check.** Take the labeled log, remove the label declarations, strip the guards, redo AIR's constant folding above each stripped guard, and renumber the surviving goal labels. The result equals the unlabeled log for every module log.
  - The unmodified Verus orders some fuel declarations nondeterministically (`datatypes`), so `run.sh` reruns it on a mismatch.
- [obs] **Cores:** `get-unsat-core` after `check-sat-assuming` returns the labels. Per-goal cores (one `%%location_label%%` enabled, the others negated) work.
  - Example: `assert(double(x) > x)` after a lemma call has core {callee ensures cov%40, call cov%68, assert cov%76}.

**Why it must be inside Verus:**
- [src] Assignments become `assume (= x@n e)` only in `var_to_const` (`air/src/var_to_const.rs:140-154`), after SST→AIR. The labels are carried down by the new `StmtX::CovLabel`.
- [src] AIR folds constants (`air/src/ast_util.rs:206-260`), and `assume false` encodes control flow (`vir/src/sst_to_air.rs:2249, 2494, 2896`). These stay unguarded and are not hypotheses (12 in the examples).
- [obs] A user `assume(false)` or `admit()` (24 in the examples) would also have been unguarded. They now become `assume (not L)` (crate `assumes_false`, core {cov%264}).
  - Consequence: goals after such a statement remain in the labeled query but are folded away in the unlabeled one. The labeled query has extra goal labels; the verdict is the same.

## OQ-4: mapping hypotheses to spans
**Every function-local hypothesis can be mapped, through VIR span ids.**
- [src] Each VIR node gets a fresh `Span.id` (`rust_verify/src/spans.rs:286-296`), and SST copies spans.
- [obs] Crate: all 24 hypothesis-producing SST statements have an owner (`stats.txt`).
- [obs] Examples: 2,442 AIR assumptions guarded, 461 unguarded (`examples-stats.txt`). The unguarded ones are all generated by Verus:

  | Category | Count | Contents |
  |---|---|---|
  | fuel_defaults | 178 | one in every query |
  | type invariants | 228 | `uInv`, `iInv`, `has_type` |
  | other axioms | 55 | `sized` bounds, `nat` ≥ 0, `%%hole%%` closure and array axioms |

  - The 19 assert-by-nonlinear requires that an earlier run left unguarded are now guarded by the enclosing element.

**One hypothesis can combine several elements:**
- [obs] Crate: 3 of 24 statements:
  - the decreases snapshot at the while header: {while, decreases};
  - `let d = { let t = c; t }`: {let d, let t, tail t};
  - the match tail: {match, arm tails}.
- [obs] Examples: 99 of 1,800 statements (5.5%); 111 of 2,442 AIR assumptions (4.5%).
- The patch guards such a hypothesis with the conjunction of all its owners.

**What Verus keeps of a span:**
- [src] `Span = {raw_span, id, data, as_string}` (`vir/src/messages.rs:15-22`). `raw_span` is `serde(skip)` and valid only in-process.
- [obs] `as_string` has the form `file:l:c: l:c (#ctxt)`: 1-based, end exclusive.

**Ids and spans are not stable identities:**
- [obs] Appending one function at the end of the crate renumbered every element (requires cov%29 became cov%32).
- [obs] Distinct elements can share a span (the two `check_gt!` invocations).

## OQ-5: spans of macro-expanded code
- [obs] **`verus!`:** user tokens keep their source spans at `#0`. Only synthesized tokens get another context; the while header's decreases snapshot is `62:5: 62:16 (#29)`.
- [obs] **User `macro_rules!`:** the element span is the macro definition (`bump!` → 7:9; `check_gt!` → 23:18). Both `check_gt!` invocations get the same span.
- [obs] **Expansion chain:** rustc's `source_callsite` and `outer_expn_data` recover the full chain in-process, e.g. `proof at 23:9 <- check_gt at 86:5` (`elements.jsonl`).
- [obs] **Wrappers:** `proof!{assert}` yields three nested statements, and only the innermost owns hypotheses. These wrappers are 6 of the 7 non-ensures elements that guard nothing; the seventh is spec fn `double`'s tail, and spec bodies are unlabeled.
- [obs] **Syntax-only Trust_Mapper:** it cannot see the assume behind `trust_me!(x < 100)` at the invocation. In VIR that assume is cov%242 `stmt_expr_assume`, span 16:18 (the definition), `source_callsite` 104:5.
  - **Recommendation:** take assume and admit sites from the element list.

## OQ-6: compound constructs [obs: replay.txt, stats.txt]
| Construct | What the spike saw |
|---|---|
| **if** | Element cov%170 owns the condition assumes. Drop-one was unsat (redundant), but cumulative shrinking after dropping `a < 100` (cov%143) gave unknown. Order dependence (D-1). |
| **match tail** | The match and each arm tail are elements; the result equation combines them. |
| **loop** | Element cov%136 owns the condition and its negation after the loop. Invariants and the decreases clause are their own elements. The body is a separate query. Invariant `i <= n` is redundant in the body query but in the core of the post-loop query. |
| **early return** | `return a` (cov%166) owns the return equation; the patch gives Return the returned expression's span. |
| **blocks / `proof!`** | Own nothing. A block used as a value combines its parts. |
| **tails** | Elements of their own (kind `tail`). |
| **calls** | The call owns `assume ens%f(..)`. The callee's ensures clauses are guarded in the global `ens%` axiom, and both reach the core. For vstd callees only the call is attributed. |
| **`&&` clause** | One guard. |
| **comma-separated list** | One element per clause; `n != 7` is never in a core. |
| **let** | The VIR span covers only the pattern (`mut i`). |
| **assert** | Appears in its own goal's core, because of its temporaries. |

## Other observations
- **OQ-9 [obs]:** every non-unsat check returned unknown, never sat: 66 drop-one/shrink checks plus 7 no-label checks.
  - [src] Cause: `smt.mbqi false` (`air/src/context.rs:341`).
- **Determinism:** some fuel declarations are emitted in a nondeterministic order.
- **Goal kinds:**
  - [src] No `AssertIdKind` exists. `AssertId = Arc<Vec<u64>>` (`air/src/ast.rs:228`) and `StmX::Assert(Option<AssertId>, Option<Message>, Exp)` (`vir/src/sst.rs:233`).
  - The kind is available only from the message comment before each goal label.

## F-findings
| Finding | Status at 426d8b0 |
|---|---|
| F1 | Holds. |
| F3 | Holds [src: `air/src/smt_verify.rs:381, 407-414`]. |
| F4 | Holds: `label_asserts` `air/src/smt_verify.rs:13`; core `:341` only with usage info (`air/src/context.rs:302`; `rust_verify/src/verifier.rs:1237-1238`). |
| F5 | The wp encoding holds (`air/src/block_to_assert.rs:9-10`), but "one query" is wrong: there are extra queries for isolated loops and nonlinear/bit-vector asserts. |
| F6 | **False.** |
| F7 | **False.** None of the observers, `SpanResolver` or `observers.rs` exist. |
| F8 | No `SpanResolver`, but attribution is possible through span ids. |
| F10, F11 | Hold. (Spike 3 qualifies F11: Verus itself never uses `check-sat-assuming`.) |
| F2, F9 | Not checked. |

## Unknown
- Spec function bodies and broadcast lemmas (OQ-3).
- Bit-vector queries.
- Exec vs proof kind.
- Closures, nested functions and trait impls; recommends and expand-errors queries; `--multiple-errors`; spinoff and pruning.
- rlimit effect of the labels.
- Byte vs character columns.
- Other Verus versions.

## Spec text that cannot hold
- **Design Primary and F6–F8:** they assume an observer and `SpanResolver` that do not exist.
- **Design F5:** "one query" per function is wrong.
- **Requirement 11 with D-15 as written:** `fuel_defaults` is in every query, so no element could ever be Redundant or Unused.
- **Necessary:** it needs a sat result, but Shrink_Checks return unknown.
- **Source_Element definition (requirements.md:53):** misses tails, decreases clauses and the loop condition.
- **Requirement 17.4 default:** gives distinct elements identical spans.

## Decision
1. **Primary (patched Verus).**
   - Why not the fallback: no source location appears inside any query (`fallback.txt`: 0 of 21 comments), so every hypothesis would be unattributed.
   - The sidecar must add: labeled SMT per query, a goal-label map, and stable element keys.
2. **Attribution rule.**
   - Guard set: the innermost owner of the producing SST statement's span, plus the owners of the hypothesis's expressions.
   - Guard form: `(=> L h)`, or `(=> (and L..) h)` when there are several owners.
   - Requires: guarded axioms. Local callee ensures: guarded inside `ens%`. Invariants: guarded at loop entry and in the body query.
   - Nested queries carry the enclosing element's label.
   - User `assume(false)` becomes `assume (not L)`. Control-flow false stays unguarded.
   - **Recommendation (D-15/OQ-3):** classify as Prelude: `fuel_defaults`, type invariants, `sized`, and `%%hole%%` axioms.
3. **Granularity (recommendations).**
   - **if / match:** one element; inner statements and arm tails are their own elements.
   - **Loops:** one loop element; one per invariant clause and for the decreases clause (user's choice to extend the definition).
   - **return e:** its own element.
   - **Blocks, `proof{}` and macro wrappers:** transparent. A value block goes to its `let` or tail.
   - **Tails:** their own elements (user's choice).
   - **Calls:** the call is the caller's element; a local callee's ensures clauses are the callee's elements.
   - **`&&`:** one element (user's choice).
   - **Comma-separated lists:** one element per clause.
   - **let:** use rustc's whole statement span.
   - **An assert in its own core:** treat it as the Goal_Element (D-12).
4. **Macros and identity (recommendation, D-17).**
   - Source_Span = the invocation site (`source_callsite`). Keep the definition span and chain as secondary fields.
   - Element key = function path + kind + invocation span + ordinal.
