# Spike 2: per-check resource accounting and limits (OQ-7, D-13, D-25)

Verus 0.2026.10.04.426d8b0 (commit `426d8b01`), Z3 4.16.0, macOS arm64.
Source references are `path:line` in `$VERUS_SRC` at that commit. Each claim is
marked **[observed]** (I ran it; the evidence file is named) or **[source]**
(read from the code). `./run.sh` regenerates every evidence file in about
4 minutes.

## What was run

- **Corpus.** Twelve crates: three written for this spike (`crates/basic`:
  arithmetic, branches, short loops; `crates/seqs`: quantified loop invariants,
  recursive spec functions, inductive lemmas; `crates/maps`: Set/Map with
  broadcast lemmas, a trait, bit-vector and nonlinear assertions), plus nine
  Verus examples read from `$VERUS_SRC/examples` (mergesort, doubly_linked,
  bitmap, imo_1988_6, multiset, power_of_2, vectors, set_from_vec,
  recursion). That gives 152 Verus queries with 776 goals. Unlabeled costs
  range from 2 to 1,869,305 rlimit units (median 8,761). A fourth crate,
  `crates/limits`, shows where Verus puts the limit.
- **Capture.** `verus --log smt --log smt-transcript`. The `.smt2` log is a
  complete replayable script. The transcript also holds Z3's answers, so it
  shows the per-query cost Verus itself observed.
- **Replay.** `scripts/replay.py` replays a whole log in one `z3 -smt2 -in`
  session, the way Verus runs a module. In place of each Verus `check-sat` it
  runs the spike's checks, each bracketed by `(get-info :all-statistics)`.
- **Labeled form (text rewriting; an approximation of Spike 1's labels).**
  The following were guarded with fresh Bool constants, enabled by
  `check-sat-assuming`, with `:produce-unsat-cores true` as the session's
  first command:
  1. every top-level `assert` of the query other than the negated goal
     (requires clauses, parameter type invariants, `fuel_defaults`), as
     `(assert (=> L A))`;
  2. every hypothesis on the weakest-precondition spine of the negated goal,
     as `(=> (=> L H) P)`. These are the `H` of each `(=> H P)` reached through
     `and`, `=>` and `let`, except Verus goal labels `%%location_label%%n`. They
     cover body assumes, callee ensures, let-bindings, branch conditions, and
     asserted facts reused later;
  3. every global `assert` in a log section of the crate under test
     (`;; Function-Specs <crate>::f`, `Function-Axioms`, `Broadcast`, ...), as
     `(assert (=> G A))`.

  Each hypothesis gets one label, so there are more labels than Source_Elements
  would give: median 28, max 95 per query. `evidence/sample_query_add2.smt2`
  shows one query in both forms.
- **Per-obligation pipeline.** For each goal: the Initial_Check enables all
  labels and disables the other goals with `(not %%location_label%%k)`, under
  the Verus limit. Then the Confirmation_Check and a cumulative Shrinking_Pass
  run under `ceil(3 × Baseline_Cost)`, each Check in its own `push`/`pop`. Any
  Check that hit the limit was re-run under 30,000,000 to find what it would
  have returned.

## 1. Is the Normal_Verus_Run limit per query or per function?

**Per query (per `check-sat`). The value is chosen per function and every
query of that function gets the full value.**

- [source] Before every `check-sat`, `smt_check_assertion` sends
  `(set-option :rlimit <context.rlimit>)` (`source/air/src/smt_verify.rs:215-217`).
  Right after Z3 answers it sends `(set-option :rlimit 0)` (`:270-272`). The
  function is called once per query (`smt_check_query`, `:561`) and once per
  `--multiple-errors` re-check (`check_valid_again`,
  `source/air/src/context.rs:527`). So each re-check gets the full limit too;
  this only happens for functions that fail.
- [source] `context.rlimit` is `--rlimit` × 3,000,000 (`RLIMIT_PER_SECOND_Z3`,
  `source/rust_verify/src/verifier.rs:50`). The product is computed in `f32`,
  truncated, and clamped to `u32::MAX` (`:1139`). `infinity` becomes 0, and 0
  means no limit (`:1136-1137`). The CLI default is 10, i.e. 30,000,000
  (`source/rust_verify/src/config.rs:6,718`). `--rlimit 0` is rejected
  (`config.rs:719-720`). The `Default` impl of the argument struct says
  infinity (`config.rs:145`), but the CLI does not use it.
- [source] `#[verifier::rlimit(x)]` (`x` is a number or `infinity`,
  `source/rust_verify/src/attributes.rs:429-435`) is applied to the query
  context before each of the function's command batches. That includes loop
  queries, nonlinear and bit-vector spinoff contexts, and spec termination
  checks. The default is restored afterwards (`verifier.rs:1605-1616, 1663-1665`).
- [observed] `evidence/limits_in_log.txt`. Every `check-sat` in every log is
  preceded by its own `(set-option :rlimit N)`:

  | Case | Logged limit |
  |---|---|
  | Default | 30000000 |
  | `--rlimit 5` | 15000000 |
  | `--rlimit infinity` | 0 |
  | `#[verifier::rlimit(2)]` on `looped` | 6000000 on both of its queries and on its nonlinear spinoff |
  | `rlimit(3)` on spec fn `tri` | 9000000 on its termination query |
  | `rlimit(0.0001)` | 300 |
  | `rlimit(infinity)` | 0 |

  The attribute wins over `--rlimit`.
- [observed] `limits::looped_split` has limit 12,600 and three queries costing
  10,666 + 1,925 + 689 = 13,280. That sum is over its limit, and it verifies.
- [observed] Many functions have several queries: loops, spinoffs, termination.
  imo_1988_6 has a function with 9 and power_of_2 one with 8
  (`limits_in_log.txt`).
- [observed] When an earlier version of `looped_split` hit its limit on its
  first query, Verus went on to run the function's second query and its
  spinoff.

**For Verus_Cov:** the limit that Requirement 7.2 refers to is the
`(set-option :rlimit N)` value that precedes the `check-sat` of the query
containing the goal. It can be read straight from the log, or from
`context.rlimit` in a patched Verus. There is no need to re-derive it from
attributes. 0 means the Normal_Verus_Run had no limit.

## 2. How Verus measures consumption, and what Verus_Cov can read

- [source] Verus reads `rlimit-count` three times per query: before the
  query-local declarations, before `check-sat`, and after it
  (`smt_verify.rs:509, 550, 565`). It adds the init and run deltas into
  per-function and per-module totals (`:569-571`; `verifier.rs:1641-1648`).
  The `--multiple-errors` re-checks fall outside the run delta.
- [source] `--time --output-json` reports these totals per module and per
  function (`source/rust_verify/src/main.rs:383-406`). **Per-query values
  appear nowhere except the `--log smt-transcript` file.**
- [observed] Replaying the log reproduces the cost Verus saw in the transcript
  for 149 to 150 of 152 queries across three runs. Two replays in the same run
  agree on 149 to 151 of 152 (`evidence/summary.txt`, "Replay fidelity").
  - Every difference was in a nonlinear spinoff (`smt.arith.solver 6`):
    `maps::lemma_square_sum`, `imo_1988_6::is_perfect_square`, `_wlog`.
  - The differences are 6 to 28 units. Verus itself observed 39,927 in one run
    and 39,907 in another for `lemma_square_sum`.
  - So `rlimit-count` is not fully repeatable for these queries even on one
    machine. Handed to Spike 3.

## 3. Z3 `rlimit` semantics in a session whose count is cumulative

All of the following are [observed], from `evidence/semantics.txt`, on
`seqs/root.smt2`.

- **`rlimit-count` is cumulative over the process.** It grows from about
  54,000 before the first query to 635,000 before the last. Per-check
  consumption is a difference of two readings.
- **Bookkeeping costs nothing.** `get-info :all-statistics`, `echo`,
  `set-option` and `get-info :version` consume 0. `get-unsat-core` consumed 0
  on all 152 queries.
- **`push` costs rlimit,** because it processes pending assertions.
- **The limit is relative to the count at the start of each command.** Example:
  - query q8 costs 190,416 with 148,133 already counted before it;
  - under `:rlimit 190416` it returns unsat;
  - the same holds for q14, q15 and q10, each with a cumulative count far
    above its own cost.
  - The labeled form with `check-sat-assuming` inside `push` behaves the same
    (section 7).
- **The threshold is at or slightly below the measured cost.**
  - The smallest limit giving unsat is 184,476 for a check that consumes
    190,416. The others: 119,945 for 120,030; 45,762 for 45,794; 3,412 for
    3,412; 3,513 for 3,535.
  - A Check whose consumption is within its limit never hits the limit.
- **When the limit is hit**, the result is `unknown` and
  `(get-info :reason-unknown)` returns `(:reason-unknown "canceled")`. The
  reported consumption equals the limit exactly.
  - Z3 4.16 never returned `"max. resource limit exceeded"` here.
  - Verus accepts both strings, plus `"unknown"`, as a limit hit
    (`smt_verify.rs:122-127, 302-305`).
- **Limit 0 means no limit; limit 1 cancels at 1 unit.**
- **Session state after a limit hit:**
  - After a canceled `check-sat`, the session is fine: the next query costs
    exactly what it costs in an uncanceled session.
  - But if the limit is left set while a `push` runs, the `push` is canceled
    (`(error "... push canceled")`), and every later `check-sat` returns
    `unknown "canceled"` until the matching `pop`, even after
    `(set-option :rlimit 0)` (section 1).
  - Verus sets the limit only around `check-sat`; Verus_Cov must do the same.
- **SIGINT gives a different reason.** It returns `unknown` with
  `(:reason-unknown "interrupted from keyboard")`, and the session stays
  usable (section 8). So a Verus_Cov interrupt (`Stopped`, task 21.2) can be
  told apart from a limit hit by the reason string, not only by Verus_Cov's
  own bookkeeping.
- **A check can be nearly free.**
  - Observed costs: `check-sat` on an empty context 2; `check-sat-assuming`
    with one literal 33; per-goal Initial_Checks as low as 2.
  - Spun-off nonlinear and bit-vector assertions leave the main query almost
    empty: `maps::lemma_square_sum` costs 2 and `limits::tiny` costs 2.
  - A cost of 0 was not observed. It cannot be ruled out, and
    `ceil(3 × 0) = 0` would mean *no* limit in Z3.

## 4. Labeled vs unlabeled consumption (D-25)

All [observed], from `evidence/summary.txt` and `evidence/queries.csv`.
U = unlabeled as Verus ran it; UC = U with unsat cores on; L = labeled with
cores off; LC = labeled with cores on (the Initial_Check form, all goals
enabled).

| Ratio over 152 queries | min | median | p90 | max |
|---|---|---|---|---|
| UC/U (cores on, no labels) | 0.498 | 1.000 | 1.147 | 3.198 |
| L/U (labels, cores off) | 0.043 | 1.154 | 1.614 | 305.5 |
| LC/L (cores on, given labels) | 0.997 | 1.000 | 1.001 | 1.008 |
| **LC/U** | 0.043 | **1.154** | 1.624 | **305.5** |
| LC/U for queries with U ≥ 100,000 (n=23) | 0.528 | 1.040 | 1.520 | 1.683 |

- **Labeling is what changes the cost.**
  - The labeled form needs `check-sat-assuming` and guarded axioms.
  - Once labels are present, unsat-core production adds nothing measurable
    (LC/L ≈ 1.000), and `get-unsat-core` costs 0.
  - Cores alone, without labels, change some queries in either direction
    (0.5× to 3.2×; mergesort, vectors, set_from_vec). I take this as Z3
    switching solver paths, not as a cost of the cores themselves.
- **The worst ratios come from two kinds of query.**
  1. Near-empty queries. A fixed overhead of a few hundred units dominates:
     `lemma_square_sum` goes from U=2 to LC=611, and `lemma_mul_mono` from 57
     to 565.
  2. Bit-vector spinoffs, which Verus runs as one non-incremental `check-sat`
     with no `push` (`verifier.rs:1588-1590`). The labeled form puts them
     into incremental mode: `maps::mask_low` goes from 2,172 to 14,650 (6.7×),
     and `power_of_2::left_shift_by_one_is_mul2` per goal from 19,195 to
     87,763 (4.6×).
- **The Initial_Check of a Proof_Obligation is per goal,** with the other
  goals disabled. That makes it much cheaper than the whole query:
  - per-goal Initial cost / query U: min 0.000, median **0.116**, p90 0.762,
    max **6.684**;
  - Baseline_Costs range from 2 to 469,723 (median 5,125); 29 of 776 are
    below 100.

**Divergences under the Verus limit (Requirement 7.2):**

- **Default limit (30,000,000): 0 of 776** per-goal Initial_Checks exceed it.
  The largest per-goal cost is 469,723, which is 1.6% of the limit.
- **Computed, limit = h × U** (U is the smallest limit Verus would pass with):

  | h | per-goal Initial > h·U | whole-query LC > h·U |
  |---|---|---|
  | 1.0 | 32 (4.1%) | 108 (71%) |
  | 1.1 | 22 | |
  | 1.25 | 19 | |
  | 1.5 | 16 | |
  | 2.0 | 8 (1.0%) | |
  | 3.0 | 5 (0.6%) | |

- **Observed with real tight limits** (`evidence/tight.txt`). Every function
  of all 12 crates got `#[verifier::rlimit(x)]` with x × 3,000,000 = k × the
  cost of its most expensive query. Verus was re-run, and each per-goal
  Initial_Check was replayed under the logged limit L:

  | k | per-goal RLE under L | per-goal RLE under max(2L, L + 100,000) |
  |---|---|---|
  | 1.1 | 15 / 776 | **0 / 776** |
  | 1.25 | 11 / 776 | **0 / 776** |
  | 1.5 | 10 / 776 | **0 / 776** |
  | 2.0 | 6 / 776 | **0 / 776** |

  - Each limit setting was replayed separately, so every check runs once.
  - Verus verifies every crate at each of these k.
  - At k=1.0 Verus itself fails some queries, because the `f32` value
    truncates just below the cost. Those runs are not analyzable.
  - A purely multiplicative headroom does not work, because of the
    fixed-overhead cases. The additive term is sized from the data: the
    largest excess of a per-goal Initial over U is 76,947 units, for a goal
    where B/U = 1.55.

## 5. Per-Check limits at ceil(3 × Baseline_Cost): near-zero baselines (D-13)

All [observed], from `evidence/summary.txt` and `evidence/rle_checks.csv`.
5,921 Checks were run: 776 Confirmation_Checks and 5,145 Shrink_Checks.

- **Confirmation_Checks:** all 776 returned unsat.
- **Shrink_Checks:**

  | Result | Count |
  |---|---|
  | unknown | 3,914 |
  | unsat | 1,047 |
  | resource_limit_exceeded | 178 |
  | sat | 6 |

- **No limit hit was spurious.** All 178 Shrink_Checks that hit the limit
  returned `unknown (incomplete quantifiers)` when re-run under 30,000,000.
  None of them would have been unsat, so no Redundant status was lost.
  None would have been sat, so no Necessary status was lost.
- **Small baselines hit the limit more often, but harmlessly:**

  | Baseline_Cost | Checks | Limit hits | Re-run gave unsat or sat |
  |---|---|---|---|
  | < 100 | 49 | 19 | 0 |
  | 100–999 | 483 | 100 | 0 |
  | 1k–9.9k | 2,091 | 37 | 0 |
  | ≥ 10k | 3,298 | 22 | 0 |

- **Headroom actually used by unsat Checks.** The true cost of an unsat
  Confirmation or Shrink check is at most **2.892 × B**. For B < 100 it is at
  most 1.0 × B.
  - Lowering the Cost_Multiplier would lose unsat results: 6 of 1,823 unsat
    Checks would hit the limit at m = 2.5, and 20 at m = 2.
  - The tightest case is a Confirmation_Check with B = 623 that cost 1,746
    (2.80 ×).
- **Cost depends on session history.**
  - The same Initial_Check run twice in one session (each run in its own
    `push`/`pop`) costs 0.075× to 7.09× on the second run (median 0.986).
  - In absolute terms the increase is up to +3,796 units for B < 1,000, and
    up to +7,873 for B < 10,000.
  - So a Baseline measured once predicts later Checks of the same obligation
    only loosely; small baselines are the most volatile in ratio.
  - Re-runs after a limit hit are therefore also approximate: one Shrink_Check
    hit 1,869, then finished at 1,255 when re-run later in the session.
- **Budget context for Requirement 22 / D-2.** Summed over the corpus, in
  rlimit units relative to Verus's own query cost: Initial_Checks 1.36×,
  Confirmation_Checks 1.23×, Shrink_Checks 10.68×.

## Corrections to design.md F2 and F3 (for this commit)

- **F2 is correct on the numbers:** default 10, 3,000,000 units per "second",
  30,000,000 by default, 0 = unlimited, limit set per query. It is incomplete:
  - The limit is sent as `(set-option :rlimit N)` immediately before each
    `check-sat` and reset to 0 immediately after. A limit left set governs
    every command, including `push`.
  - `#[verifier::rlimit(x | infinity)]` overrides it for every query of the
    function: loops, spinoffs, termination checks.
  - Values above about 1,431 "seconds" clamp to 4,294,967,295.
  - `--rlimit 0` is rejected.
  - `--multiple-errors` re-checks each get the full limit again.
- **F3 is correct that Verus brackets queries with `get-info :all-statistics`
  and computes init and run deltas.** It is incomplete or wrong on:
  - **Granularity.** Verus only aggregates per function and per module. Per
    query, the values exist only in the transcript.
  - **Session dependence.** The counter is cumulative over the process. A
    Check's consumption also depends on what the session did before it
    (section 5); F3's "deterministic resource measure" holds only for an
    identical command sequence.
  - **Repeatability.** Not even an identical sequence is enough for nonlinear
    spinoffs, which differed by up to 28 units between runs.
  - **The proposed use is not supported.** "Verus_Cov reads the same statistic
    to measure Baseline_Cost": Verus's own count is the unlabeled whole-query
    cost, which is a poor scale for per-goal labeled Checks (median 0.116×,
    up to 6.7×).
- **The design's reason-string rule needs updating** (Solver_Driver,
  "canceled/max resource → ResourceLimitExceeded"). Z3 4.16 reports `canceled`
  for a limit hit, `interrupted from keyboard` for SIGINT, and
  `(incomplete quantifiers)` or `(incomplete (theory arithmetic))` for
  unknown.

## What stays unknown

- **Real labels, larger crates.** These are text-level labels, not Spike 1's
  per-Source_Element labels, which will be fewer and grouped. The ratios
  should be re-measured on the patched Verus. The corpus is small-to-medium:
  the largest query is 1.9M units, against a 30M default. Crates whose queries
  sit near 30M were not available.
- **Run-to-run variation of nonlinear spinoffs.** Its cause and its effect on
  Requirement 19.5 are for Spike 3. Also unexplained: why cores alone change
  unlabeled cost (0.5× to 3.2×).
- **How to label bit-vector spinoff queries without leaving non-incremental
  mode.** The labeled form costs up to 6.7× there. For Spike 1 and task 21.
- **Cross-machine behaviour.** Not tested (Spike 3).
- **Whether a check can consume exactly 0.** Not observed; the minimum seen
  was 1–2.
- **The Necessary/unknown split (OQ-9).** Not this spike's question, but the
  data matter for Requirement 8.7/8.8: 3,914 of the 3,920 Shrink_Checks that
  did not return unsat (or hit the limit) returned unknown, and only 6 returned
  sat. Under Verus's settings (`smt.mbqi false`), Necessary will be rare and
  most Covered statuses will be Assumed_Necessary(unknown).

## Decision

1. **Where Baseline_Cost is measured.**
   - On the labeled **per-goal Initial_Check**, as Requirement 7.3 states.
   - Take two `rlimit-count` readings, one immediately before and one
     immediately after the `check-sat-assuming` command, after the
     `set-option` and inside the Check's `push`. Their difference is the
     Baseline_Cost.
   - Do not use the unlabeled Verus query's cost. It covers every goal of the
     query, runs in a different solver mode, and is not reported per query.
   - Record the consumption of a Check that hit its limit as the limit (Z3
     reports exactly that).
2. **Per-Check limit mechanism.**
   - Send `(set-option :rlimit N)` immediately before each
     `check-sat-assuming`, and `(set-option :rlimit 0)` immediately after
     Z3's answer, before any `get-info`, `get-unsat-core`, `push` or `pop`.
   - N is consumption allowed *during that command*, independent of the
     cumulative count.
   - Never let a limit be in force during `push`, `pop` or `assert`.
   - Never send a computed 0 as a limit, because 0 means unlimited. Represent
     "no Resource_Limit" in the Check_Record as null, not 0.
   - Classify the result:
     - `unknown` + `"canceled"`, `"max. resource limit exceeded"` or
       `"unknown"` → resource_limit_exceeded (Verus's set);
     - `unknown` + `"(incomplete …"` → unknown;
     - `unknown` + `"interrupted from keyboard"` → stopped, when Verus_Cov
       sent the interrupt.
   - The Initial_Check's limit L is the `(set-option :rlimit N)` that Verus
     logged before the `check-sat` of the query containing the goal. 0 means
     none.
3. **D-13 minimum Resource_Limit: needed.**
   - At least a floor of 1 is required, so that `ceil(m × 0)` never becomes
     "no limit".
   - Recommended value: **10,000 rlimit units** (about 3 ms of Z3 work at
     Verus's 3,000,000 per "second"), i.e. Resource_Limit =
     max(10,000, ceil(m × B)).
   - No spurious limit hit was observed without a floor (0 of 5,921 Checks).
     The floor covers the history noise measured at small baselines (up to
     +7,873 units below B = 10,000; the tightest unsat Confirmation was
     2.80 × B at B = 623) and costs nothing measurable.
   - This changes the glossary definition of Resource_Limit. Set it in
     `defaults.rs` (task 2.8).
4. **D-25 Initial_Check headroom (a recommendation for the user; adopting it
   changes Requirement 7.2).**
   - Recommended Initial_Check limit: **max(2 × L, L + 100,000)** when the
     Normal_Verus_Run limit L > 0, and no limit when L = 0.
   - Evidence:
     - With limits as tight as 1.1× to 2× each function's cost, the headroom
       of 1 that Requirement 7.2 implies produced 6 to 15 Instrumentation_Divergences
       out of 776 per-goal Initial_Checks.
     - With the recommended formula, there were 0 at every k.
     - With Verus's default limit, there are 0 divergences either way.
   - Why not the alternatives:
     - A multiplicative factor alone does not suffice. Near-empty queries
       carry a fixed overhead of a few hundred units, and bit-vector spinoffs
       cost up to 6.7× when labeled.
     - Removing the limit entirely is not recommended. Initial_Checks are
       outside the Time_Budget (Requirement 7.10), so an unbounded labeled
       check could stall the run.
   - Cost of adopting it: a check that diverges anyway can take up to twice
     the resources Verus allowed for the query.
   - If the user keeps a headroom of 1, expect a few percent of obligations in
     crates that run close to their limits to become Instrumentation_Divergences.
     That is sound, but less precise.
