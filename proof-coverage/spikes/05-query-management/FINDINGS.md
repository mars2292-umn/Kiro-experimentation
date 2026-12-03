# Spike 5: interaction with Verus query management (OQ-12, part of OQ-13)

Verus 0.2026.10.04.426d8b0 (commit `426d8b01e7ffb910a36c15e1f870ff985bb61eef`), Z3 4.16.0, macOS arm64. Source references are to that commit (`$VERUS_SRC/source/...`). Each claim is marked **[observed]** (from the reproducer; evidence file named) or **[source]** (read from the code, not tested).

## Reproducer

- `src/qm.rs`: one crate with five modules:
  - `lemmas`: spec fns, two broadcast lemmas, a broadcast group, and a spec fn and lemma nobody references.
  - `m1`: uses them (pruning).
  - `m2`: calls `m1::plain` (cross-module reach).
  - `m3::split_queries`: `by (nonlinear_arith)`, two `by (bit_vector)` (one on `usize`), `by (compute)`, an `assert ... by { }` block and a `while` loop; `m3::sum_to` has a `decreases`.
  - `m4`: failing, rlimit-starved and `spec(checked)` functions.
  - Lines tagged `// [tag]` are switched on per variant by `scripts/variant.py`.
- `scripts/analyze.py`: lists sections and `(check-sat)`s of a `--log smt` file, extracts standalone queries from a shared-session log, normalizes for diffs, reads `rlimit-count` deltas.
- `scripts/z3wrap.sh`: stand-in Z3 (via `VERUS_Z3_PATH`) that records each launch.
- `scripts/timeit.py`: median wall-clock of 5 Verus runs per configuration.
- `run.sh` regenerates `evidence/` (about 56 KB) in about one minute; bulky output goes to `logs/`.

## Answers in brief

1. **Pruning never removes a hypothesis from the query Verus actually checks**, because the pruned query is the query Verus checks.
   - It works on whole declarations per bucket: spec fn axioms, callee requires/ensures axioms, broadcast lemmas, datatypes, trait impls.
   - It never touches the verified function's own requires clauses or statement facts.
   - So a Source_Element's contribution to the checked query is always visible in the captured query.
   - Because pruning depends on the whole bucket, a statement in function `g` can put a lemma into the query of `f`. That is a dependency through reachability, not through a hypothesis, and no Label in `f`'s query records it (section 2).
2. **In a run that verifies, every goal label is checked by exactly one `(check-sat)`.** Re-checks of the same query happen only after a non-unsat result: multiple-errors, only-check-earlier, recommends follow-up, expand-errors, profile rerun. **One exception: a `by (bit_vector)` whose expression depends on `usize`/`isize` is checked in two queries, one for 32-bit and one for 64-bit.**
3. **Query splitting goes further than design.md F5 says.** One function produces:
   - a body query;
   - one query per `while` loop (loop isolation);
   - one per `by (nonlinear_arith)`;
   - one or two per `by (bit_vector)`;
   - a termination query per recursive spec fn;
   - a recommends query for `spec(checked)`.

   The nonlinear and bit_vector queries run in fresh Z3 processes.
4. **Z3 processes:** one per bucket that has a non-spun-off query, plus one per spun-off query. `--num-threads` changes only how many buckets run at once. The logs are byte-identical for 1 and 8 threads.
5. **Standalone replay:** take every top-level command before the query's `(push)`, then the push block. The result is command-for-command identical to the file Verus writes for that query with `-V spinoff-all` (11 of 11). So no Verus flag is needed to capture a standalone Obligation_Query. Z3's incremental state differs, though: standalone, the same query used 0 to 3.5% more `rlimit-count` in the run phase than inside the session.
6. **Pinned flags:** none of the four mechanisms needs a Verus_Cov flag, and pruning cannot be turned off at this commit. See the Decision section.

## 1. How Verus organizes queries at 426d8b0

**Buckets** [source].
- `rust_verify/src/buckets.rs:88-123` (`get_buckets`): one bucket per module, except that each function with `#[verifier::spinoff_prover]` gets its own bucket (`BucketId::Fun`, `buckets.rs:97`).
- Each bucket is pruned separately: `verifier.rs:1930`, `prune_krate_for_module_or_krate(..., Some(module), bucket_id.function(), ...)`.
- Each bucket has its own AIR context and its own Z3 process (`verify_bucket`, `verifier.rs:1318`ff).
- Log files are named after the bucket: `m1.smt2`, and `m1__plain.smt2` for a spinoff_prover bucket.

**Session layout of one bucket** [source + observed, `evidence/e1_pruning.txt`, `e2_queries.txt`]:
1. Solver options (`air_recommended_options`), the Prelude, then `;; MODULE '...'`.
2. The bucket context (`verifier.rs:1385-1441`):
   - `Fuel`, `Trait-Decls`, `Associated-Type-Decls`;
   - `Datatypes`, including builtin array/float/bytestr axioms when the pruned bucket uses them (`vir/src/datatype_to_air.rs:714-872`);
   - `Trait-Bounds`, `Associated-Type-Impls`, `Opaque-Type-Constructors`;
   - a `Function-Decl` for every function left after pruning.
3. Then, per strongly connected component (SCC) of the call graph, callees first (`rust_verify/src/commands.rs:137-248`):
   - the `Function-Specs` (requires/ensures axioms) of the SCC;
   - its `Spec-Termination` queries;
   - the `Function-Def` body queries of its functions that are in the bucket;
   - then the `Function-Axioms` (spec fn definitions) and `Broadcast` axioms, which come "only at the end of the SCC, after obligations have been satisfied" (`commands.rs:158-159`);
   - then the `Trait-Impl-Axiom`s.

   Context items are top-level commands and accumulate.
4. Each query is `(push)` … `(check-sat)` … `(pop)` (`air/src/smt_verify.rs:497-508`, `air/src/context.rs:549-557`). Inside, in order:
   - query-local declarations and assumptions;
   - one declared `%%location_label%%N` per goal;
   - the single negated wp assertion;
   - three `(get-info :all-statistics)`;
   - `(set-option :rlimit N)` / `(check-sat)` / `(set-option :rlimit 0)`.

So a query sees the Prelude, the bucket context, and the context items of the SCCs handled before it. A spec fn whose SCC comes later is declared but has no axioms yet.

## 2. Pruning (does it drop hypotheses a Source_Element contributes?)

**What the code does** [source, `vir/src/prune.rs`].
- The header (lines 1-2) calls pruning an optimization that "should not affect the SMT validity".
- Roots: every function owned by the bucket's module, or the one function of a spinoff_prover bucket (lines 923-950).
- Reachability follows calls, spec fn bodies, types, trait impls and `broadcast use`.
- Root functions are kept whole (lines 1102-1112).
- For other functions, the body is removed if it is not visible, is opaque and not revealed, or is not spec (lines 1116-1131).
- Unreached functions, datatypes, trait impls and reveal groups are dropped (lines 1352-1380).
- Broadcast lemmas:
  - A lemma named directly in a module-level `broadcast use` is reached unconditionally (lines 1051-1057). So is a `broadcast use` inside a root function's body (line 523).
  - A member of a broadcast group, including vstd's default groups, is reached only if all the functions and types of one of its triggers are reached (`reach_function_via_reveal`, lines 200-226).

**What I observed** [observed, `evidence/e1_pruning.txt`]:

| Construct | Kept in the queries of bucket `m1`? |
|---|---|
| `lemmas::lonely`, `lemmas::lemma_lonely` (other module, unreferenced) | No: 0 occurrences in `m1.smt2`, `m2.smt2`, … |
| `m1::unused_local` (same module, unreferenced) | Yes. It is a root, so its axioms are in every `m1` query. |
| `lemma_quad_gt`, named in `broadcast use {lemma_triple_gt, lemma_quad_gt}` | Yes, though no `m1` function mentions `quad` (variant `direct`). |
| `lemma_quad_gt`, reached through `broadcast use group_lemmas` | No (variant `group`). |
| The same, after adding `mentions_quad` (another `m1` function that mentions `quad`) | Yes, and also in the query of `m1::plain`, which never mentions `quad` (variant `group_quad`). |
| The same, with `#[verifier::spinoff_prover]` on `plain` | `plain`'s bucket `m1__plain` keeps only `double` and `plain`'s own spec. `triple`, `quad`, both lemmas, `unused_local` and the other functions' specs are gone (variant `group_quad_spin`). |
| `m2` (calls `m1::plain` only) | `double`, `plain`'s spec and `calls_plain`. Nothing from `lemmas`. |
| `plain`'s second requires clause `x < 1000` and statement `let y = x + 1` (neither is needed) | Yes, in every variant (`evidence/e1_plain_query_block.smt2`). |

**Conclusions.**

- **The function's own facts are never pruned.** Requires, ensures, loop invariants and statement facts of the function being verified always stay [source: roots are kept whole; observed for `plain`]. When a query lacks such a fact, the cause is Verus's encoding, not pruning:
  - The loop-body query lacks the function's `requires n < 100` because of loop isolation (`evidence/e2_m3_loop_query_block.smt2`).
  - The nonlinear query holds only the variables' type invariants and the `by` clause's own requires (`evidence/e2_m3_nonlinear_query_block.smt2`).

  Both are semantics: the requires cannot help those goals, so "no occurrence" is the correct result.
- **Pruning hides no contribution to the checked query.** Whatever it drops is absent from the query Verus checked, and the replayed Obligation_Query is that same pruned query, so the dropped item cannot be in any unsat core. An element pruned from every query gets `no_hypothesis_occurrence`, which is accurate: it contributed nothing in this run.
- **Caveat: a dependency that no Label records.**
  - Pruning is per bucket. Element `S` in function `g` can make a declaration `D` reachable, and `D`'s axioms then appear in the query of every function `f` in the bucket (the `mentions_quad` row above).
  - If `f`'s proof used `D`, the core marks `D`'s Label Necessary for `f` and shows nothing for `S`. Deleting `S` would prune `D` and change `f`'s query.
  - For that to break `f` logically, `f`'s query would need terms that trigger `D` while `D`'s trigger symbols are unreachable from `f`. I could not construct such a case. Reachability follows calls, spec fn bodies and trigger terms, which is why the header claims validity is preserved. It is **not proven**.
  - Separately, the bucket context changes Z3's search, so deleting `S` can change whether `f` verifies within its rlimit. That performance dependency is invisible to any unsat core.
  - Consequence for the spec: the claim that all Not_Covered elements "can be removed together" (Requirement 21, D-1) holds per Obligation_Query. Across functions it holds only modulo pruning (assumed validity-preserving) and solver performance. The report should say so.
- **`#[verifier::spinoff_prover]` changes what a query contains** (a smaller, function-rooted context), not just which process runs it. Verus_Cov must never add it, and must not change buckets through `--verify-*` on its own. It must capture each bucket's log as Verus ran it. `--verify-only-module m1 --verify-function plain` gives the same query for `plain` as the full run [observed, `e4_threads_and_filters.txt`; source comment `verifier.rs:2068-2090`].
- **Pruning cannot be disabled** [source: no `prune` option in `rust_verify/src/config.rs`; `verifier.rs:1930` prunes unconditionally]. Disabling it would need a patched Verus and would move the queries away from the Normal_Verus_Run.

## 3. Query splitting: which query checks which goal

[observed, `evidence/e2_queries.txt`; source `vir/src/sst_to_air.rs`] `m3::split_queries` produced 6 `(check-sat)`s in 5 Z3 processes; `m3::sum_to` produced one more.

| Construct | Query | Z3 process | Source |
|---|---|---|---|
| Function body (asserts, callee requires, overflow, postconditions, loop invariant *before* the loop) | "function body check", 7 labels | Bucket session | `sst_to_air.rs:3297` |
| `while` body (overflow, invariant *at end of body*, decreases) | "while loop", 3 labels | Bucket session, before the body query | `sst_to_air.rs:2912-2924` |
| `assert(P) by (nonlinear_arith)` | Its own query, with P as the goal | Fresh process, `smt.arith.solver 6` | `sst_to_air.rs:2274-2287`, `verifier.rs:1534-1600, 1255-1276` |
| `assert(P) by (bit_vector)` | Its own query: no Prelude, no bucket context, no push/pop | Fresh process | `sst_to_air.rs:2294-2316`, `verifier.rs:1228, 1588-1591` |
| `assert(P) by (bit_vector)` on `usize` | **Two** queries, `(_ BitVec 32)` and `(_ BitVec 64)`, same span | Two fresh processes | `vir/src/bitvector_to_air.rs:27-43, 126-170` |
| `assert(P) by (compute)` | Goal in the body query is the interpreter's result (`true` here); the original P is assumed afterwards | Bucket session | `ast_to_sst.rs:2582-2603`, `sst_elaborate.rs:128-147` |
| `assert(P) by (compute_only)` | No Z3 goal at all | None | Same |
| `assert(P) by { ... }` | Inline in the body query, scoped | Bucket session | |
| Recursive spec fn `decreases` | "Spec-Termination" query | Bucket session | `commands.rs:213-224` |
| `spec(checked)` fn | "Function-Recommends" query, even in a verifying run. A failure is only a warning; the run still reports success. | Bucket session | `verifier.rs:1504, 1820-1837`; observed in `e5_retries.txt` |

Further points:
- **Placeholder goals.** For each `by (nonlinear_arith)` or `by (bit_vector)`, the body query keeps a goal `(=> %%location_label%%k true)` with the message "requires not satisfied". It stands for the `by` clause's requires, which is `true` when absent; the asserted fact is assumed after it (`evidence/e2_m3_body_query_block.smt2`, labels 0-2). A `by (compute)` that simplifies fully also leaves a goal `true` (label 3).
- **Loop invariants.** One invariant clause yields two goals in two queries: "not satisfied before loop" in the body query and "at end of loop body" in the loop query. These are distinct goals, not a repeated goal.

**Repeated goals.** In a run that verifies, each `CheckValid` is answered by its first `(check-sat)`: a `Valid` result ends the loop (`verifier.rs:840-852`). So no goal label is checked twice [source + observed: no re-check lines in any verifying run]. The one goal checked in more than one query is the arch-dependent `bit_vector` assertion (32 and 64); both queries must be unsat for Verus to succeed.

## 4. Retries and re-checks (only after a non-unsat result)

[observed, `evidence/e5_retries.txt`; source `verifier.rs:743-1009`, `air/src/smt_verify.rs`]

- **Invalid result, then a model, then the next error.**
  - After `sat` (or `unknown` with an "incomplete" reason), `smt_get_model` asserts `(not %%location_label%%k)` for the label that is true in the model, inside the same `(push)` scope (`smt_verify.rs:455-458`). Then `check_valid_again` re-runs `(check-sat)`.
  - This repeats up to `--multiple-errors` times per *query*, not per function. A final "only check earlier" round disables every label after the first failing one (`smt_verify.rs:153-176`).
  - Observed on `three_failures` (three failing asserts): 1, 1, 2 and 3 errors reported with `--multiple-errors` 0, 1, 2 and 10. Goals after the reported ones are never decided.
  - The `(assert (not label))` is emitted even with `--multiple-errors 0`.
- **Recommends follow-up:** after an invalid result, a "Function-Recommends" query (`verifier.rs:1788-1795`). It is skipped with `--no-auto-recommends-check` or after an rlimit timeout.
- **`--expand-errors`:** after an invalid result, "Function-Expand-Errors" queries over the failing assertion split into parts (observed: three extra check-sats for `expandable`).
- **rlimit exceeded (`Canceled`):** reported as an error, with no re-check and no recommends retry. With `--profile`, the function is re-run as "Function-Def-Profile-Rerun" spun-off queries (`verifier.rs:1757-1766`). **Observed problems:**
  - The rerun reuses the spun-off log file names, so `m4qm!m4.starved._01.smt2` was overwritten.
  - With two timed-out queries in one function, Verus panicked at `verifier.rs:1557` (`assertion failed: !profile_file_name.exists()`).
- **None of these happens in a run that verifies.** In a failing run, a re-check is the same Obligation under the same label, never a new one.

## 5. Z3 processes, threads, seeds (OQ-13 part)

- **Launch** [source]:
  - `air/src/smt_process.rs:103-110` starts `z3 -smt2 -in`, found through `VERUS_Z3_PATH`.
  - Start is lazy, at the first command sent. `Drop` closes stdin and waits (lines 235-243).
  - A spun-off context is created and dropped around its single query (`verifier.rs:1563-1601`).
- **Count** [observed, `e2_queries.txt`]:
  - 9 Z3 processes: 5 buckets plus 4 spun-off queries (1 nonlinear, 3 bit_vector). Same count with `--num-threads 1` and `8`.
  - With `-V spinoff-all`: 15, one per query; the bucket processes are never started.
- **Threads** [source `verifier.rs:2111-2203`]:
  - Workers take whole buckets from a queue. Each worker verifies a bucket with its own `GlobalCtx` copy (`vir/src/context.rs:746-776`; the copies differ only in diagnostic maps), its own AIR context and its own Z3 process.
  - A bucket's spun-off processes run one at a time within that bucket's thread.
- **Determinism** [observed, `e4_threads_and_filters.txt`]: SMT and AIR logs are byte-identical for `--num-threads 1` vs `8`, and between two runs with `8` (18 files).
- **Seeds** [observed]: Verus sets no `random_seed` in any log, so every process uses Z3's default unless the user passes `--smt-option`. The thread count cannot change results: limits are rlimit, not time, and each process sees the same command stream.

## 6. Replaying a captured query standalone

**Extraction rule** [observed, `e3_extraction.txt`]:
- For a query in a bucket log, take every top-level command before its `(push)` (skipping the contents of earlier push/pop blocks), then the commands inside its own block.
- This is exactly what Verus sends to a fresh process with `-V spinoff-all`: the spun-off context is built from the same `bucket_context` list, extended with every context item so far (`verifier.rs:1385-1441, 1488-1492, 1278-1316`).
- Compared after removing comments, `(push)` and `(pop)`, **11 of 11 queries are identical**: all the bucket-session queries of the `group_quad` variant.
- Spun-off nonlinear and bit_vector logs are already standalone files. A bit_vector query has no Prelude and no push.
- The query's resource limit is the `(set-option :rlimit N)` just before its `(check-sat)`:
  - 30,000,000 by default;
  - set per function by `#[verifier::rlimit]` (`verifier.rs:1605-1607`);
  - 0 means unlimited.

  This answers "the resource limit the Normal_Verus_Run applies to the query" in Requirement 7.2.

**The solver state differs** [observed, `e3_extraction.txt`]. Replaying the whole shared-session log in one Z3 reproduces exactly the `rlimit-count` sequence Verus read (checked with `--log smt-transcript`). Replayed standalone, the first query of a bucket matches but later ones do not:

| Query | Run-phase rlimit in session | Standalone |
|---|---|---|
| `m1::uses_triple` (first in bucket) | 580 | 580 |
| `m1::mentions_quad` | 603 | 622 |
| `m1::plain` | 1099 | 1129 |
| `m3::sum_to` termination (first) | 976 | 976 |
| `m3` loop query | 2305 | 2320 |
| `m3` body query | 5259 | 5352 |

All were unsat both ways. Z3 keeps learned state across `(pop)`, so the verdict Verus reports for a query in a shared session comes from a different solver state than any standalone replay. A query near its limit can verify in the session and fail standalone, or the reverse. Under Requirement 7.6 that shows up as an Instrumentation_Divergence: sound, but less precise. `-V spinoff-all` would remove the difference, at the cost below (Decision, item 1).

**Cost of `-V spinoff-all`** [observed, `e7_cost.txt`; small single-module Verus examples, medians of 5 runs]:

| Example | Default | `-V spinoff-all` |
|---|---|---|
| syntax.rs | 0.44 s | 1.37 s (3.1×) |
| power_of_2.rs | 0.48 s | 0.55 s |
| doubly_linked.rs | 0.58 s | 0.97 s |

- Each query reloads the Prelude and bucket context, about 20-25 ms per query here; larger vstd contexts will cost more.
- `--num-threads 1` cost nothing on these examples, but each has a single bucket. On a multi-module crate it serializes the buckets, up to min(threads, buckets)× the wall time [source, not measured].

## 7. Where design.md is wrong or incomplete for this commit

- **F5.**
  - "A function body becomes one AIR query" is wrong: a function produces several queries (section 3).
  - "Verus itself does this with … a `confirm_label` routine that re-runs `check-sat` with the other labels negated": there is no `confirm_label` at 426d8b0 (grep over `air/`, `vir/`, `rust_verify/`: no match).
  - What Verus actually does: after a model, it disables labels one at a time with `(assert (not label))` inside the push scope (`smt_verify.rs:455`), plus the only-check-earlier round. It never uses `check-sat-assuming`.
- **F9.**
  - `#[verifier::spinoff_prover]` does not just spin functions off to separate Z3 processes: it makes a separate **bucket** with its own pruning, so the query content changes.
  - `-V spinoff-all` spins off each **query**, with unchanged content.
  - `--multiple-errors` issues extra `check-sat`s per **query**, and only after a failure.
  - The open part of F9 (whether pruning can drop a hypothesis) is answered in section 2.
- **Determinism strategy and Verus_Driver bullet.** Both say Verus runs "with one thread and a fixed spinoff/pruning/multiple-errors configuration … so the captured Obligation_Query is stable". None of these settings affects the captured query text (sections 2, 4, 5), and pruning cannot be configured. Stability comes from the extraction rule plus Verus's determinism; forcing one thread would only cost time.
- **Spike 5 bullet** ("record the chosen pinned configuration in the Coverage_Report metadata"): there is nothing to record beyond the Verus_Arguments and any arguments Verus_Cov adds for capture (D-9).

## 8. Consequences for the requirements

- **Requirement 6.1 cannot hold as written for arch-dependent `bit_vector` assertions.** One goal (one Goal_Element and span) is checked in two queries, but the glossary defines the Obligation_Query as *the* query of one Proof_Obligation. A choice is needed (Decision, item 5).
- **Requirement 6.1 and `spec(checked)`.** "Each goal that Verus checks with Z3 in the run" includes recommends goals: Verus checks them, but they cannot fail the run (warnings only). They should be excluded explicitly or get their own kind.
- **Placeholder goals** (`(=> label true)` for `by` clauses without requires, and `by (compute)` goals simplified to `true`) are goals Verus checks. Under Requirement 6.1 each becomes a Proof_Obligation with an empty core: harmless, but it inflates counts. Spike 4 should decide whether a constant-`true` goal is a Proof_Obligation.
- **Requirement 7.1** ("exactly one Initial_Check for each Proof_Obligation") holds with the rule in Decision item 4, because a verifying run has one check-sat per goal per query.
- **Requirement 7.2:** the limit is read per query from the log (section 6). The replay uses the same limit but not the same solver state, so a query that verified near its limit can become an Instrumentation_Divergence. Spike 2 measures how often (D-25).
- **Requirement 19.5:** not threatened by threads, buckets or spinoff. Captured queries are byte-stable across thread counts and runs.
- **Requirement 21 / D-1** ("remove all Not_Covered elements together"): holds per query. Across the functions of one bucket it holds only modulo pruning reachability and solver performance (section 2 caveat).

## Unknowns

- Whether trigger-based pruning truly preserves validity. The source comment states it as the intent; I found no proof and could not build a counterexample.
- How large the session-vs-standalone difference is on real crates. Only 6 small queries were measured (0 to 3.5%). Spike 2 or 3 should measure it on a Benchmark_Set crate.
- The cost of `-V spinoff-all` and `--num-threads 1` on a large multi-module crate; only small examples were measured.
- The effect of `-V axiom-usage-info` on captured queries; not tested. It sets `produce-unsat-cores` and requests `(get-unsat-core)` after every unsat (`air/src/context.rs:302-306`, `smt_verify.rs:340-365`).
- Not exercised: closures; `proof fn` with `by (integer_ring)` (Singular, not compiled into this build); `#[verifier::loop_isolation(false)]`. By source, the last one inlines the loop into the body query (`sst_to_air.rs:2912, 2939-2942`).

## Decision

1. **Verus_Cov adds no flags for query management.**
   - **Threads: do not add `--num-threads`.**
     - Effect: none on query text (byte-identical logs for 1 vs 8) or on results (rlimit-based, one Z3 process per bucket).
     - Cost of adding `--num-threads 1`: lost bucket parallelism, up to min(threads, buckets)× wall time on multi-module crates.
   - **Spinoff: do not add `-V spinoff-all`** (recommendation; this trade-off is the user's).
     - Effect if added: Verus checks every query in a fresh process, so its verdict and per-query `rlimit-count` come from exactly the standalone script Verus_Cov replays. That removes the 0 to 3.5% session-vs-standalone drift.
     - Cost: 1.1-3.1× Verus time on the examples measured, and a run whose verdict can differ from a plain Normal_Verus_Run near rlimits (D-9).
     - Without it, the drift shows up as Instrumentation_Divergences, which is sound.
     - Never add or remove `#[verifier::spinoff_prover]`, `--verify-*`, or anything else that changes buckets.
   - **Pruning:** nothing to add; there is no switch at 426d8b0. Capture each bucket's log as is.
   - **Multiple errors: do not add `--multiple-errors`.** It has no effect in a run that verifies, the only run Verus_Cov analyzes. In a failing run, the user's value decides how many Failed_Obligations Verus reports per query (Requirement 2 reports what Verus reports).
   - **Capture** (not a query-management setting; spikes 1 and 4 decide the details):
     - The fallback integration needs `--log smt --log-dir <private temporary dir>`; Requirement 1.5 needs `--output-json`.
     - Effect: logs only, with no change to the queries.
     - Cost: disk, about 70 KB per bucket query here, growing with the vstd context.
     - Pass `--log-dir` explicitly: Verus deletes the log directory when it starts (`verifier.rs:627-655`), so the default `.verus-log` in the user's working directory would be wiped.
2. **Obligation_Query composition.**
   - For a query in a bucket log: every top-level command before its `(push)`, plus the commands of its block.
   - A spun-off nonlinear or bit_vector log is used whole.
   - The resource limit is that query's `(set-option :rlimit N)`.
   - Replay in a fresh solver, as spike 3 decides, not inside Verus's session.
3. **Pruning rule:** treat pruning as part of the query.
   - An element pruned from every query of a category gets `no_hypothesis_occurrence`.
   - The Coverage_Report should state that coverage is relative to the pruned queries, and that cross-function dependencies through pruning reachability are not attributed (section 2 caveat).
4. **Rule for repeated goals.** A goal's Obligation_Query is the `CheckValid` query that declares the goal's label, as it stood at its first `(check-sat)`, before any `(assert (not %%location_label%%k))` re-check addition.
   - Verus_Cov ignores the `Function-Recommends`, `Function-Expand-Errors` and `*-Profile-Rerun` queries, and the re-check rounds of a failing query. In a verifying run none of these exist except `Function-Recommends` from `spec(checked)`.
   - Re-checks are never extra Proof_Obligations.
   - A loop invariant's "before loop" and "end of body" goals are two Proof_Obligations.
5. **Arch-dependent `bit_vector`** (recommendation; the user decides, since either option changes Requirement 6.1 or the Obligation_Query definition).
   - Option A: one Proof_Obligation per specialization query (32 and 64), sharing the Goal_Element and carrying a width tag. Each gets its own Initial_Check, and element statuses aggregate as for any two obligations. Simplest and sound, but counts can exceed the number of source goals.
   - Option B: one Proof_Obligation with two Obligation_Queries; an element is Covered if Covered in either. Needs a glossary change.
   - Recommended: Option A.
6. **Recommends goals** (recommendation): exclude `Function-Recommends` queries from Proof_Obligations, since they cannot fail the run, and say so in Requirement 6.1.
7. **Deny-list candidates from this spike (Requirement 20.2):**
   - `--log-dir`: conflicts with the capture flag, and Verus rejects the duplicate ("Option 'log-dir' given more than once", `e6_duplicate_options.txt`). The alternative to denying it is to adopt the user's directory instead of adding one.
   - `--output-json`: duplicates are rejected the same way, but it is **not** deny-listed; Verus_Cov adds it only when it is absent.
   - `--profile`, `--profile-all`, `-V capture-profiles` (recommended deny): reruns overwrite spun-off logs, `--profile` made Verus panic (observed), and the profile options add `trace` settings to every query.
   - `-V debug` (deny): AIR lowering of assert-by queries is `unimplemented!` in debugger mode (`sst_to_air.rs:2253, 2296`).
   - `-V axiom-usage-info` (recommended deny until tested): it adds unsat-core production and `(get-unsat-core)` to Verus's own session.
   - `-V cvc5`: not a Z3 run. Spike 3 or 7 decides; listed here for completeness.
   - **No deny needed:** `--num-threads`, `--multiple-errors`, `--expand-errors`, `--no-auto-recommends-check`, `--rlimit`, `-V spinoff-all`, `--verify-module`, `--verify-only-module`, `--verify-function`, `--log`/`--log-all` (multi-valued; duplicates are accepted), `--smt-option` (but see spike 3 for `random_seed`).
   - If a later decision makes Verus_Cov add `--num-threads` or `--multiple-errors`, a user's own copy would become a duplicate error, and those flags would have to move to the deny-list or be merged.
