# Spike decisions

The Decision sections of the seven spikes (tasks 2.1 to 2.7), for Verus
0.2026.10.04.426d8b0 (commit `426d8b01e7ffb910a36c15e1f870ff985bb61eef`) and
Z3 4.16.0 on macOS arm64. Each spike's `FINDINGS.md` has the evidence, and
anything there that disagrees with this summary wins.

## Status

On 2026-12-03 the user adopted every spike recommendation, including the ones
each spike marked as the user's call. The changes are already in place:

- **Requirements:** `requirements.md`, with the Decisions Needed entries D-5,
  D-6, D-13, D-15, D-17, D-22 and D-25 marked resolved.
- **Design:** `design.md`, including the "Corrections from the spikes" block
  after F11.
- **Defaults:** `crates/verus-cov-model/src/defaults.rs` (task 1.2).
- **Pinned configuration:** `crates/verus-cov-verus/src/pinned.rs` (task 2.8).

Later the same day, at checkpoint 3, the user confirmed this document and
adopted the recommendations for the items that were still open. Those are
listed under "Decided at checkpoint 3".

Where the spikes disagreed, or left a choice open, the following were chosen
on the same go-ahead:

| Question | Chosen | Alternative not taken |
|---|---|---|
| Span of a macro_rules element (Spike 1, Spike 7) | the outermost invocation site, with the definition span kept | the span inside the macro definition |
| Solver context per Check (Spike 2 measured with push/pop, Spike 3) | a fresh context, using `(reset)` and re-sending the query | push/pop in a shared session |
| Arch-dependent `bit_vector` goals (Spike 5) | Option A: one Proof_Obligation per pointer width | Option B: one obligation with two queries |
| Division by zero (Spike 4) | a new Safety kind, `division_by_zero` | folding it into arithmetic_overflow |
| `--no-external-by-default` (Spike 7) | deny-listed | honoured by the Trust_Mapper |
| Macro expansion gap in the Trust_Mapper (Spike 7, choice (b)) | front-end assume and admit sites used as input (Requirement 3.2) | syntax only, with a macro allow-list |

Two items were added while encoding `pinned.rs` and the CLI. The spikes did
not decide them:

- **`--error-format` is on the deny-list.** Verus_Cov adds
  `--error-format=json` (Spike 4). A user's own value would conflict with it.
  Whether Verus rejects the duplicate, as it does for `--log-dir`, was not
  tested.
- **The option names of D-9** are `--verus-cov-shrinking`,
  `--verus-cov-cost-multiplier`, `--verus-cov-time-budget`,
  `--verus-cov-seed` and `--verus-cov-output`, each written
  `--verus-cov-<name>=<value>`. See `crates/verus-cov-cli/src/args.rs`.

## Spike 1: hypothesis labeling (OQ-1, OQ-2, OQ-4, OQ-5, OQ-6)

- **Approach:** the primary approach, a patched Verus. The SMT-text fallback is
  documented, but not selected: no query carries a source location, so every
  hypothesis would be unattributed.
- **Labeling:**
  - Hypotheses are attributed through VIR span ids. A `StmtX::CovLabel` wrapper
    makes `var_to_const` emit `(=> L h)`, or `(=> (and L1 .. Ln) h)` when a
    hypothesis has several owners (about 5% of hypotheses).
  - Requires axioms are guarded, and so are local callees' ensures clauses,
    inside `ens%`.
  - A user's `assume(false)` becomes `assume (not L)`.
  - Verdicts are unchanged with every Label enabled, on the spike crate and 20
    Verus examples.
- **Granularity:**
  - `if`/`match`, loops, `return e` and tails are each one element.
  - Blocks, `proof {}` and macro wrappers are transparent.
  - A whole `&&` chain is one element, and each clause of a comma-separated
    list is its own element.
  - The decreases clause is a Source_Element.
  - `let` statements use rustc's span for the whole statement.
- **Macros:** the span is the invocation site (`source_callsite`). The
  definition span and the expansion chain are kept.

## Spike 2: resource accounting (OQ-7, D-13, D-25)

- **Baseline_Cost:** measured on the labeled per-goal Initial_Check, as the
  `rlimit-count` difference across `check-sat-assuming`.
- **Per-Check limit:**
  - Send `(set-option :rlimit N)` just before `check-sat-assuming`, and
    `(set-option :rlimit 0)` just after Z3 answers.
  - Never send a computed limit of 0, because Z3 reads 0 as unlimited. "No
    limit" is recorded as null.
  - The Initial_Check's L is the `rlimit` that Verus set for the query.
- **Results from `:reason-unknown`:**
  - `canceled`, `max. resource limit exceeded` or `unknown`:
    resource_limit_exceeded.
  - `(incomplete …`: unknown.
  - `interrupted from keyboard`: stopped.
- **D-13:** Minimum_Resource_Limit is 10,000, so the limit is
  max(10,000, ceil(m × B)).
- **D-25:** the Initial_Check limit is max(2L, L + 100,000). With tight limits
  it gave 0 divergences, against 6 to 15 out of 776 for a headroom of 1.

## Spike 3: determinism (OQ-8, OQ-13, OQ-18)

- **Fresh context per Check:**
  - Use `(reset)` and re-send the query. It was identical to a new process in
    every measurement and costs 15 to 25 ms per Check.
  - The labeled query is never inside `push`.
- **Solver settings:** no `smt.threads` and no Z3 `timeout`. The Time_Budget
  is enforced by stopping the process.
- **Seed:**
  - Only `smt.random_seed` matters. Seeds s and s + 2^31 give identical runs,
    so the accepted range is 0 to 2,147,483,647.
  - The default is 0, which is also the Normal_Verus_Run's seed.
- **Requirement 19.5:** guaranteed for the same machine and the same Z3
  binary. The report records the Z3 SHA-256 and the OS and architecture.
- **Not measured:** cross-machine agreement.

## Spike 4: goal kinds and result reporting (OQ-10, OQ-11, OQ-17)

- **Classifier:** by error note, plus the callee for `precondition not
  satisfied`. Index callees count as bounds (D-6). The table is
  `GOAL_NOTE_RULES` and `INDEX_CALLEES` in `pinned.rs`.
- **Goals and queries:**
  - A goal is a (query, goal label) pair. Its Obligation_Query disables the
    query's other goal labels, and the goal label never enters a core.
  - Recommends and expand-errors queries yield no Proof_Obligations.
- **Result classification:**
  - Verified: exit 0, parseable JSON and no errors.
  - Verification failure: exit 1, and every error diagnostic is a goal note
    or an rlimit message.
  - Anything else is a Verus error.
  - `--output-json` alone cannot tell a failure from a Verus error, so
    `--error-format=json` is added.
- **rlimit failures:** a whole-query rlimit failure has the function as its
  Goal_Element (Requirement 2.3).

## Spike 5: query management (OQ-12)

- **Added flags:** no thread, spinoff, pruning or multiple-errors flag. Only
  capture arguments are added: `--output-json` when it is absent,
  `--error-format=json` and `--emit=dep-info=<path>`. The fallback also adds
  `--log smt` and `--log-dir <dir>`.
- **Repeated goals:** a goal's query is the `CheckValid` query as it stood at
  its first `check-sat`. Re-checks, recommends, expand-errors and
  profile-rerun queries are ignored.
- **Pruning:** treated as part of the query.
- **Deny-list:**
  - `--log-dir`, `--profile`, `--profile-all`.
  - `-V capture-profiles`, `-V debug`, `-V axiom-usage-info`, `-V cvc5`.

## Spike 6: Prelude and Precondition_Checks (OQ-3, OQ-14)

- **Prelude rule:** Requirement 5.10, including `fuel_defaults` and type
  invariants. It left 0 Unattributed_Hypotheses per query on the spike crate.
- **Precondition_Check:** the function's main body query without the negated
  goal (Requirement 14.1). `satisfiable` will almost never be reported:
  unknown with reason "incomplete quantifiers" is the normal outcome.

## Spike 7: source model and trust (OQ-5, OQ-15, OQ-16)

- **SourceModel:**
  - The Source_File set comes from `--emit=dep-info`.
  - Each file is parsed with `verus_syn` pinned to the Verus commit, falling
    back to `syn` where needed.
  - The macro-expansion gap is closed with the front end's assume and admit
    sites.
- **Known attributes:** `known_attributes.txt`.
- **ExclusionSet:** the `user_filter.rs` rules applied to the Verus arguments.
- **Supported versions:**
  - Verus: exactly the pinned one, matched on version and commit.
  - Z3: exactly 4.16.0, checked with `(get-info :version)` before Verus starts.
    Verus itself only panics at its first query.
- **Locating Z3:** in Verus's order: `VERUS_Z3_PATH`, then `z3` beside
  `verus`, then `PATH`. The same binary is passed to Verus and used for every
  Check.
- **Deny-list:**
  - `-V no-solver-version-check`, `-V allow-inline-air`,
    `-V ignore-unexpected-smt`.
  - `--no-lifetime`, `--no-erasure-check`, `--no-external-by-default`.

## Decided at checkpoint 3

The user adopted these recommendations on 2026-12-03.

- **Unlisted goal notes count as Failed_Obligations.** Verus checks some
  goals that the classifier gives no kind: type invariants, union variants,
  `open_invariant` blocks, `no_unwind`, atomic updates and invariant masks.
  `UNCLASSIFIED_GOAL_NOTES` in `pinned.rs` lists their notes, and
  `is_goal_note` accepts them. In a run that exits with status 1, an error
  with such a note is a Failed_Obligation, so the run is a verification
  failure. An error whose note is in neither list still makes the run a
  Verus error.
- **A user's Z3 seed is deny-listed.** The deny-list has a new form,
  `DeniedForm::SmtOption("random_seed")`. It refuses `--smt-option NAME=VALUE`
  when NAME ends with `random_seed`, after `-` is read as `_` and letters are
  lower-cased. Users set the seed with `--verus-cov-seed`, so every Check
  uses one Solver_Seed (Requirement 19.1).
- **The report records every Verus argument exactly.** Each one is written
  as a JSON string when it is valid Unicode. Otherwise it is written as
  `{"non_utf8_hex": "<bytes>"}` (`RecordedArgument` in `report.rs`). Temporary
  paths in the arguments Verus_Cov adds, such as the dep-info file and the
  fallback's log directory, are written as `<temporary path>`. Otherwise two
  runs would record different arguments, against Requirement 19.5.
- **Some detail fields are left out instead of written as null**, because
  Requirement 16.14 does not list them as nullable:
  - the `reason` and `check` of a Precondition_Satisfiability where they do
    not apply;
  - the per-obligation list of a Trusted element in a verification_failed
    report.
- **The fixed statements of Requirements 21.4, 21.5 and 21.7** are the
  constants in `report.rs`. Task 17.1 copies them into the schema.
- **Kept as built:**
  - the D-9 option names;
  - the strict decimal and duration grammar;
  - the rule that the first `--` is consumed;
  - the `--error-format` deny-list entry.

## Decided in wave 6

- **A clause records whether it belongs to the body** (`in_body` on
  `SourceModelElement`): a loop's decreases clause, and the requires and
  ensures clauses of closures and assert-by proofs, are Body_Elements; the
  function declaration's own clauses are not. The driver's syntax walk knows
  which it parsed, so the Trust_Mapper does not infer it from spans. The
  report's element kinds are unchanged (Requirement 5.9). Body clauses are
  Not_Verified in an External_Body function and are not counted as the
  function's requires for Precondition_Check selection. The glossary's
  Body_Element and Requirement 3.13 say so.
- **The correction term of the aggregation invariant counts every
  Source_Element with an unknown enclosing function**, mapped or unmapped
  (Requirements 12.7, 12.9, 17.10), since no module Rollup can hold it. The
  crate Rollup field is renamed `unknown_function_elements`.
- **A function Rollup includes the function's own decreases clause**
  (Requirement 12.8), as `rollup.rs` already did; otherwise that clause
  would be in no function Rollup.
- **Only consulted candidate spans are checked** (Requirement 17.9): a bad
  span that the selection never reaches, because an earlier candidate
  decided the Source_Span, gives no discarded-span Diagnostic.
- **SourceModel extraction gaps accepted:** `recommends`, `opens_invariants`
  and `no_unwind` are not Source_Elements (they are not in the glossary's
  list, and Verus does not assume recommends); `returns` and
  `default_ensures` are ensures clauses, as Requirement 4.6 treats them; a
  macro the walk cannot expand is recorded as uninspected (Requirement
  3.14).
- **An External_Body function's own decreases clause is Not_Verified**, not
  Checked. Verus does not check the termination of a function whose body it
  does not verify, so Checked would overclaim. Requirement 3.9 now names
  each decreases clause of an External_Body function along with its
  Body_Elements.

## Decided 2026-12-04: incomplete shows necessity

- **Evidence.** The first real runs found no Necessary element. On
  `tests/fixtures/labeling` (task 23.6) all 38 Shrink_Checks and all 4
  Precondition_Checks returned unknown with the reason
  `(incomplete quantifiers)`, well within their Resource_Limits: 0
  necessary, 40 assumed_necessary in Spec. On `tests/fixtures/verified_basic`
  (task 25.1) Spec had 0 necessary, 26 assumed_necessary, 13 unused. Verus
  runs Z3 with model-based quantifier instantiation off, so on its queries Z3
  gives up instead of answering sat (OQ-9).
- **Decision.** A new Check result `incomplete`: Z3 answered unknown with an
  incomplete reason (`incomplete`, or a reason holding `(incomplete …)`:
  Z3 4.16 gives `(incomplete quantifiers)` and `smt tactic failed to show
  goal to be sat/unsat (incomplete quantifiers)`) without using up the
  Resource_Limit. A Shrink_Check with that result makes the element
  Necessary and keeps its Label, exactly as sat does (Requirements 8.7,
  10.2 (g), glossary Check and Necessary). For the Initial, Confirmation and
  Precondition_Checks it is one more non-unsat result (Instrumentation
  Divergence, core_not_confirmed, unknown satisfiability with reason
  incomplete). Any other unknown reason stays `unknown`, and a used-up limit
  stays resource_limit_exceeded whatever the reason.
- **Rationale.** Verus reports a goal as failing for sat and for incomplete
  alike, so in both cases removing the element makes the Verus proof fail.
  An incomplete answer can also come from an unsat query Z3 did not refute,
  so Necessary after incomplete over-approximates, as covered statuses
  already do (the 21.5 statement now says so). Soundness of Not_Covered
  claims rests on unsat Check_Records and is unchanged.
- **Report format.** The meaning of `unknown` and of `necessary` changed, so
  the Schema_Version is now 2.0.0 (Requirement 16.5): the Check result enum
  and the unknown-satisfiability reasons gain `incomplete`, and the
  necessary statement is rewritten. Schema 1.0.0 stays published and
  registered, so 1.0.0 reports are still read.
- **Result.** Rerun on the same fixtures after the change. verified_basic:
  Spec 26 necessary, 0 assumed_necessary, 13 unused; Safety 14 necessary,
  25 unused; Shrink_Checks 61 incomplete and 6 unsat, none unknown.
  labeling: Spec 24 necessary, 16 assumed_necessary; Safety 6 necessary,
  34 assumed_necessary; all 38 Shrink_Checks incomplete. Every
  assumed_necessary left on labeling has the reason
  unattributed_hypothesis, not unknown. All four Precondition_Checks of
  each fixture are now unknown with reason incomplete.

## Decided 2026-12-04: goal temporaries and goal macro chains

- **Asserts covered their own goals.** Verus evaluates an asserted
  expression into a temporary (`tmp%1 = (< v! 20)`) and asserts the
  temporary. The patch guarded that definition with the assert's Label, so
  with the Label disabled the goal had no definition and failed: every
  assert was Necessary for its own goal, and no assert could be Not_Covered
  in Spec (found by the `dead_assert` integration test, task 25.2).
- **Decision.** Requirement 5.10 now treats the definitions of Verus's
  temporaries (`tmp%…`, which no user name can match) like the definitions
  of precondition predicates: part of the goals that use them, not
  Hypotheses. The patch leaves them unguarded and records them as Prelude
  with origin `temporary`; the fallback driver no longer counts them among a
  query's Unattributed_Hypotheses. The fact an assert adds for the code
  after it stays guarded by the assert's Label.
- **Soundness.** A temporary is defined once on each path, so its definition
  is a conservative extension: it cannot make a query unsat on its own, and
  only the goal and the guarded hypotheses of the statement that defines it
  mention it. A Not_Covered assert is one whose asserted fact follows from
  the rest of the proof, which is what removing it would test.
- **Goal macro chains.** The patched Verus recorded a goal's span without
  its expansion chain, so a goal written inside a crate's macro_rules macro
  was reported `direct` at its line in the definition, and vstd macro goals
  were unmapped (Requirements 17.4, 17.5). The patch now computes the chain
  of every expanded span of the crate's functions on the rustc thread and
  writes it with each goal (sidecar version 2); the driver passes it to the
  Report_Writer's span selection, which already applied 17.4 and 17.5.
- **Report format 2.1.0.** Proof_Obligations gain `goal_definition_span` and
  Failed_Obligations `definition_span` (Requirements 2.3, 16.7, 16.14,
  17.4). An added field is not a major change under Requirement 16.5, so
  the minor number goes up (D-23); 1.0.0 and 2.0.0 stay registered and
  readable.
- **Result.** Patch SHA-256 `efa06d64…`. verified_basic: Spec 25
  necessary, 1 redundant, 13 unused (was 26, 0, 13); Safety 12 necessary,
  27 unused (was 14, 25). dead_assert: the dead assert is Unused or
  Redundant for every obligation, its own included. The two macro-span
  integration tests that were ignored now pass: the crate-macro goal is at
  its invocation with the definition span kept, and the
  `assert_seqs_equal!` goals are at that invocation.

## Decided 2026-12-04: the remaining open items

- **Inherited requires of traits from other crates.** Neither driver filled
  `outside_trait_requires`, so a function implementing a trait method
  declared outside the Target_Crate (such as vstd's
  `ResourceAlgebra::valid_op`) got no Precondition_Check: with no requires
  span the Vacuity_Checker skipped it (Requirements 14.1, 15.7). The patch
  now writes, per function, the number of requires clauses of the trait
  method declaration it implements when that declaration is in another
  crate (sidecar version 3), and the primary driver fills the map.
  The fallback finds the declaration by name in the log's `Function-Specs`
  sections and counts the conjuncts of its `req%` definition; when the name
  matches more than one path of another crate, or a definition is not fully
  labeled, it leaves the function out. New fixture
  `tests/fixtures/inherited_requires`; patch SHA-256 `5229c8c2…`.
- **Unsupported constructs stay empty, on purpose.** Requirement 11.7 covers
  a construct for which no per-obligation Checks can be produced. In the
  pinned Verus every goal sent to Z3 is captured with its query and can be
  checked, in both drivers: hypotheses that cannot be attributed are
  Unattributed_Hypotheses (5.7), not unsupported. Goals Verus proves
  without Z3 (`integer_ring` through Singular, `by (compute)`) are not
  Proof_Obligations (6.1). So no construct triggers 11.7 today; the field
  stays as the place for one if a future Verus version needs it.
- **Verus's error output is passed through as bytes.** The error variant
  held a String, so non-UTF-8 bytes became U+FFFD; it now holds the bytes,
  and the CLI writes them unchanged (Requirement 1.5).
- **Smaller items.** The two unit-level proptests that ran 64 cases now run
  at least 100. The generator check now catches a writer that drops the
  definition spans of Failed_Obligations. A deliberate regression in the
  patch (the temporaries rule turned off) was built and caught by
  `dead_assert::the_dead_assert_is_not_covered` and
  `primary_driver::goals_carry_temporaries_and_expansion_chains`; the real
  build was restored.

## Decided 2026-12-04: requires clauses inside a function body

- **The bug.** The requires clause of an `assert ... by (nonlinear_arith)`
  proof was reported Unused with reason no_hypothesis_occurrence, although
  the nonlinear query cannot prove its goal without it: a wrong
  Not_Covered claim. The SourceModel holds the requires and ensures clauses
  of closures and of assert-by proofs as Body_Elements (5.1), but the patch
  made no VIR element for them, so no query carried their Labels. Their
  hypotheses went to the enclosing statement instead: the nonlinear query's
  to the assert statement, which so covered its own goal; a closure's
  requires to its `let` statement. A `bit_vector` proof's requires (an
  assert-by's, or a whole proof function's) were unguarded axioms of the
  bit-vector query, so every such query had an Unattributed_Hypothesis,
  which made every Spec element of the crate Assumed_Necessary and hid the
  bug in crates that also used `bit_vector`.
- **The fix, in the patch.** `vir::cov::function_elements` makes an element
  of each requires clause of an assert-by proof with its own query (kind
  `body_requires`) and of each requires and ensures clause of a closure
  (`body_requires`, `body_ensures`); the owner map then gives their spans
  to them, as the innermost elements. `bv_to_queries` guards each requires
  axiom of a bit-vector query as `(=> L r)` with its element's Label,
  declared in the query; the function-level `by (bit_vector)` path computes
  the owner map before its early return (`cov_function_owner`). Sidecar
  version 4 adds the two kinds; the primary driver maps them to the
  SourceModel's requires and ensures clauses. Patch SHA-256 `8f3c5146…`.
- **The fallback needs no change.** It never attributed these clauses: a
  nonlinear query's requires are body hypotheses inside the negated goal
  (Unattributed_Hypotheses), and a bit-vector query's are bit-vector
  expressions that never equal the `req%` conjuncts it matches. Both stay
  unattributed, which claims nothing Not_Covered.
- **Tests.** New fixture `tests/fixtures/body_clauses` and integration test
  `body_clauses.rs`: each needed clause is Necessary, two unneeded ones are
  Redundant or Unused with unsat backing, no query has an unattributed
  hypothesis, and the nonlinear assert's own goal does not have the assert
  in its Final_Core. A patch mutant without the new elements was built and
  failed all three tests; the real build was restored.
- **Seen, then changed** (next entry). Verus reports the ensures goal of a
  proof function checked `by (bit_vector)` as "bitvector assertion not
  satisfied", so the goal was classified as an assertion, not a
  postcondition, and got no body-independence check (Requirement 15).

## Decided 2026-12-04: bit-vector functions' goals and the body exemption

- **Classification.** A goal's note alone cannot tell a `bit_vector`
  assert-by's goal from the ensures goal of a proof function checked
  `by (bit_vector)` (or `#[verifier::bit_vector]`): Verus gives both
  "bitvector assertion not satisfied". The SourceModel now records
  `SourceFunction::bit_vector` from the signature's `by (bit_vector)` or the
  attribute, `obligations::enumerate` takes the model, and
  `pinned::classify_goal` takes whether the owning function is in
  bit-vector mode: there a bit-vector note gives postcondition, elsewhere
  assertion as before. An owner that does not resolve counts as not in
  bit-vector mode. Requirement 6.10 is amended to allow this.
- **Exemption.** Verus proves such a function's ensures clauses from its
  requires clauses alone, in one bit-vector query, and never uses its
  body. Classified as postconditions, they would get a requires_only or
  prelude_only body-independence warning every time, which says nothing.
  New Requirement 15.8: no warning and no Diagnostic for a postcondition
  owned by a bit-vector function. A `by (nonlinear_arith)` function is not
  exempt: its body is part of its query.
- **Tests.** Unit tests for the source model flag, the classifier, the
  enumeration and the check; Property 35's generator now makes a quarter of
  its functions bit-vector functions and its oracle expects nothing for
  their postconditions; the `body_clauses` integration test checks the
  lemma's postcondition, the assert-by's assertion and the absence of a
  warning. With the exemption disabled, the unit test and Property 35
  failed.

## Decided 2026-12-04: the first wave of the code review

A review of the whole workspace found these; each now has a regression
test, and each test failed with its fix reverted.

- **Precondition_Check query.** Verus checks a `nonlinear_arith` or
  `bit_vector` assert-by in a spun-off AIR context whose query carries the
  function's `Function-Def` comment, and its file name sorts after the
  bucket's. The "last `Function-Def` query" was that query, which holds the
  assert-by's requires, not the function's, so contradictory requires went
  unwarned. Sidecar version 5 marks spun-off files (`QueryFile::spinoff`,
  set by the patch); a function's main query comes from a spun-off file
  only when it has no other.
- **Named assertions in the unsat core.** Z3's core lists `:named`
  assertions with the assumptions; every query holds the prelude's
  `prelude_axiom_array_index`, so a proof using it got a core outside the
  Labels and an Initial_Check of solver_error. The session keeps only the
  enabled Labels of the core, which is still a core, since named
  assertions are asserted in every Check.
- **Elements of one macro_rules expansion.** All statements of one
  invocation share its anchor, so every VIR statement mapped to the first.
  Among elements tied on the anchor, the one whose own span in the macro
  definition holds the VIR element's own span start is chosen; the first,
  as before, when none does (the `proof!` wrapper).
- **Assumes in known-safe macro arguments.** `calc!`,
  `open_atomic_invariant!`, `assert_by_contradiction!` and the others were
  never looked into, so an assume in them was missed (Requirements 3.5,
  3.14). The brace blocks of a known-safe macro's arguments are now walked
  for assume and admit sites and macros, folded into the macro's statement:
  they give no elements, since Verus anchors their code at the macro call.
- **Resource_Limit past 2^32.** Z3's `rlimit` is 32-bit and takes a larger
  value modulo 2^32 (measured: 4294967297 acts as 1). New
  Maximum_Resource_Limit (2^32 - 1); the glossary's limit and 7.2 are capped
  at it, and the session refuses a larger limit as solver_error.
- **Seen, then explained (second wave).** In the fixture, the ensures
  clause of `macro_two` has a Label in the queries of other functions of
  the module: its `ens%` definition is in the module's shared context, as
  designed. It was Assumed_Necessary there only because those queries had
  Unattributed_Hypotheses, fixed in the second wave below.

## Decided 2026-12-04: the second wave of the code review

- **`#[cfg]` on expression statements** removes the statement. On an
  assignment, binary operation or cast the parser puts the attributes on
  the left operand, and rustc refuses a false `#[cfg]` there ("removing an
  expression is not supported in this position"), so only the statement's
  own attributes are read.
- **Trait paths with path arguments** (`Tr<a::B>`, `Fn(a::B) -> c::D`) are
  stripped of their arguments before the path is split at `::`.
- **The syn fallback** keeps the file's, modules' and impls' Verus
  attributes, and names a trait impl's methods `<T as Tr>::m`.
- **`#[path]` on an inline module** names the directory of its file modules,
  as rustc reads it.
- **Integers written `2057.0`** validate (JSON Schema counts them as
  integers), so the Report_Parser reads them as integers (Requirement
  16.11).
- **Nested impls and traits** in a function body keep their own
  attributes; the impl of the enclosing function no longer reaches them.
- **Inner macro_rules sites** are not checked once an outer one is usable,
  so they no longer give a discarded_span Diagnostic.
- **A Time_Budget past the largest `Duration`** is the largest, and the
  budget's deadline saturates, instead of a panic.
- **The patch's `;; cov-core:` comment** is logged only for a query with
  Labels, so a run without Verus_Cov logs what an unpatched Verus logs.
- **A literal `true` ensures clause** makes the fallback's `ens%` matching
  Uncertain (`SourceFunction::literal_true_ensures`): Verus drops it from
  the definition, which shifted the match.
- **Long report names**: the temporary file's name is cut to fit NAME_MAX.
- **Unattributed_Hypotheses in the fixture**, three causes:
  - AIR's array-literal axiom (`__AIR_ARRAY_QID__`) is Prelude, as
    Requirement 5.10 already says, in the patch and the fallback.
  - An element of another crate's macro whose spans are all outside the
    crate (the `calc!` statement, spanned in vstd and not marked
    macro_rules) maps at its call site in the crate (Requirement 17.5).
  - An assert-by with no requires gets `requires true` from rust_to_vir,
    spanned as the whole assert; the patch makes no element of it.

## Decided 2026-12-04: Unattributed_Hypotheses of a real crate

A run on a verified ELF reader of about 1,900 lines found two kinds of
assertion that Requirement 5.10 already makes Prelude but the tool counted
as Unattributed_Hypotheses. Together they put every obligation of the crate
at `assumed_necessary` (`unattributed_hypothesis`).

- **The axiom AIR gives a `choose`** (`closure::simplify_choose`):
  `forall holes {%%choose%%N(holes)}. (exists ..) ==> (exists .. &&
  %%choose%%N(holes) == x)`, with no qid. It defines the fresh function
  `%%choose%%N` and constrains nothing else, so it is a closure background
  axiom: Prelude, in the patch (`air/src/cov.rs`, `is_choose_definition`)
  and in the fallback (`is_choose_axiom`). Only this shape is accepted: one
  pattern, a single `%%choose%%` application, no qid.
- **The `clone` that Verus synthesizes for `#[derive(Clone)]`**: its ensures
  (`%return == self`) gets a patch Label, but the SourceModel has no element
  for it, so the Label is unmapped and the Hypothesis has no owner, in every
  query of the module. It is "a function that Verus synthesizes", so an
  assertion guarded only by Labels of elements from a `core` derive
  (`ElementMapping::derived`) is Prelude. A derive defined outside `core`
  (a user's proc macro) is not covered: its code may be the user's own
  specification. The fallback has the same gap and keeps it: nothing in
  Verus's SMT log says that a function came from a derive.

## Decided 2026-12-04: crates in a Cargo workspace

- A crate whose `Cargo.toml` takes vstd with `default-features = false` is
  verified by `cargo verus` against a vstd without `std` and `alloc`; a direct
  `verus` run takes the root's vstd, which has both. A 20,000-line kernel
  crate failed a loop invariant under the larger vstd that it proves under
  the smaller one. `primary-patch/build-nostd-root.sh` makes a second
  patched root with the smaller vstd; the README gives the rest of the
  command line (exported Verus dependencies, `--extern`, `--import`,
  features, `CARGO_PKG_*`).
- A failing run whose standard error also holds Z3's own warnings
  (`WARNING: (l,c): 'not' cannot be used in patterns.`) is a verification
  failure (exit 1), not a Verus error (exit 3): the runner skips those lines.

## Decided 2026-12-04: the verdict run, divergences per query, derived Clone

Three follow-ups from running the tool on a real Cargo workspace, on the user's word.

- **The verdict is the unlabelled run's** (Requirement 2.9; glossary
  Labelled_Run, Verdict_Run). With the sidecar on, a 20,000-line kernel crate
  fails two goals that the release proves, on every run: in one module the
  release verifies all 229 queries and the labelled run 227 (a loop
  invariant, Z3 unknown, and a loop query over its rlimit). Replaying the
  logged query, Z3 4.16 proves the invariant only with the Labels asserted
  and unsat cores off, and asserting them makes another function's
  postconditions fail instead. Removing the guards from what Z3 sees does
  not give the release's text either: a guarded `assume true` is no longer
  folded away, and a user's `assume(false)` is `assume (not L)`. So when the
  labelled run reports failures, the primary driver runs the same patched
  Verus again with `VERUS_COV_DIR` unset, which turns the patch off, and
  takes the verdict from that run. If it verifies, the result is built from
  the labelled run's sidecar (the patch writes it for a failing run too),
  the CLI says on standard error how many goals failed only with Labels,
  and those goals are analyzed like the others: an Initial_Check that does
  not return unsat makes one an Instrumentation_Divergence (7.6). No new
  Diagnostic kind, so the schema stays 2.1. A crate that fails in both runs
  pays for two Verus runs; a crate that verifies pays for one.
- **A divergence promotes nothing outside its own query** (Requirements
  11.3, 11.9 to 11.11). Requirement 11.11 used to make every element of a
  category Assumed_Necessary (instrumentation_divergence) when one
  obligation of the category had a non-unsat Initial_Check. On a
  4,000-element generator crate one `incomplete` Initial_Check of a loop
  invariant masked 697 elements that way. Requirement 7.6 already makes
  every element labelled in that query Assumed_Necessary for it, and an
  element with no Hypothesis in the query is not among the facts its proof
  can use, so the promotion is dropped from 11.3, 11.10 and 11.11. One case
  needs it still: an obligation whose query cannot be obtained has no known
  Hypotheses, so 11.9 now counts it, like an unsupported obligation's, as
  having an Unattributed_Hypothesis, which keeps its category from
  Redundant and Unused through 11.4.
- **Goals of a standard-library derive are not Proof_Obligations**
  (Requirement 6.1). Verus synthesizes a `clone` for `#[derive(Clone)]` and
  checks its goals; with no Source_Element of the user's in them, every one
  got a Vacuity_Warning on a real crate. A goal whose expansion chain holds
  a `#[derive]` defined in `core` is now left out of the enumeration, the
  same test that makes such assertions Prelude (2026-12-04, above).

## Decided 2026-12-04: inherited trait requires, deletion testing, `cargo verus-cov`

Follow-ups from the run on a real Cargo workspace, on the user's word.

- **A trait method implementation's inherited requires are labelled.**
  Verus lowers an implementation's requires clauses from the trait method's
  declaration (`ast_to_sst_func`, `lo_inheritance`), so they carry the
  declaration's span ids. The patch's owner map for the implementation did
  not hold those ids, so each of them was an Unattributed_Hypothesis. On a
  20,000-line kernel crate that put 298 obligations at
  `assumed_necessary` (`unattributed_hypothesis`) and, through 11.4, kept
  4,074 safety and 1,290 spec elements from Redundant and Unused. When the
  declaration is in the Target_Crate, `cov_function_owner`
  (`vir/src/sst_to_air.rs`) now maps those span ids to the declaration's
  requires elements and declares their Labels in the implementation's
  queries (fixture `local_trait_requires`). A declaration in another crate
  has no Source_Element, and its clauses stay unattributed, as before.
  With this and the fixes below, the kernel crate has no Unattributed
  Hypothesis left: 1,345 spec and 3,976 safety elements are now reported
  Redundant or Unused (none in safety before), in 53 minutes with a
  30-minute Time_Budget that ran out.
- **Six more sources of Unattributed_Hypotheses**, found on the other
  crates of the workspace (a 10,000-line kernel-logic crate, a protocol
  checker, a timing analyzer, a Partition API crate), each of which
  reported every element covered:
  - A `broadcast use` statement in a function body. Verus guards the
    broadcast facts it brings in with that statement's Label, but the
    SourceModel had no element for it, so the Label was unmapped. It is now
    a proof statement (glossary, Source_Element; fixture
    `body_broadcast_use`), and can be reported unused like any other.
  - The axiom AIR gives a closure (`closure::simplify_lambda`):
    `forall holes params. cond ==> %%apply%%K(f(holes), params) == body`
    with `f` a fresh `%%lambda%%N`. Requirement 5.10 already makes closure
    axioms Prelude; the patch (`is_lambda_definition`) and the fallback
    (`is_lambda_axiom`) now recognize it, by its exact shape: the equation's
    left side is the first trigger and every argument of `f` is bound, so a
    user's quantifier that mentions a closure does not match (fixture
    `prelude_axioms`). The term is compared by structure: a later pass
    copies it, so pointer equality never held on a real query.
  - The type constraint of a `char` parameter, `(charInv c!)`: the fallback
    already made it Prelude, the patch's list of Prelude heads lacked it.
  - The associated type binding of a type-parameter bound,
    `(= BOOL (proj%..FnOnce./Output F ..))` for `F: FnOnce(&S) -> bool`: a
    type-parameter bound by 5.10, and a user cannot write a `proj%` term.
    Prelude in the patch and the fallback (fixture `prelude_axioms`).
  - The value of a `const` item inside `verus!`. Verus checks it (for
    arithmetic overflow, say) as a function body and labels it as the
    tail, but the SourceModel had no function for a const. On the
    kernel-logic crate seven such goals, in one module, kept 3,978 safety
    elements from Redundant and Unused: each module's queries share a
    context holding that module's labelled facts, so one goal with an
    Unattributed_Hypothesis covers all of them (11.4). A const with a value
    is now a function (glossary, Function_Class) of the new
    `DeclarationForm::ConstItem`, whose elements are its ensures clauses
    and the statements of its value; it is never flagged for a missing
    ensures clause. Associated consts in impls are not yet handled
    (fixture `const_item`).
  - A block's tail that Verus spans as the whole block, which it does for a
    body that is one expression (a call taking a closure). Its span starts
    at the `{`, inside no statement, so it mapped to nothing. Such a tail
    now maps to the last outermost statement within its span, the tail
    expression; other element kinds keep the start rule.
  One kind is left: a termination proof given with `decreases .. via f`
  inlines `f`'s lemma calls into the spec function's termination query
  without Labels, so their ensures are unattributed (one spec function of
  the protocol checker).
- **Not_Covered is about disabling a Label, not deleting text.** Each
  element reported `redundant` or `unused` on a 15,000-line generator crate
  was deleted from a copy of the crate, one at a time, and the copy
  verified with plain Verus: 143 of the 144 deletions that left the crate
  compiling verified. The one that did not was
  an `assert(f(..))` inside `if !r { .. }`: the postcondition needs a
  quantified fact about `f` to fire, and the assert supplies the term.
  With its Label disabled the term is still in the query (`L => f(..)`),
  so Z3 still instantiates the quantifier;
  replacing the assert with a ghost `let` of the same term verifies. The
  check behind the status is right, and the report's statement (21.7)
  says only that the Label was disabled; D-1's sentence that all
  Not_Covered elements "can be removed together" now says Labels, and the
  README warns that such an assert can be reported unused and still be
  needed. Removing the terms too would mean a query per shrink step
  rewritten by the tool, not a Label, which the design avoids (Spike 1).
  As a control, 34 of 38 deletions of elements reported `necessary` broke
  the proof.
- **`cargo verus-cov` (Requirement 24).** The README recipe for crates with
  dependencies took six manual steps per crate. The wrapper resolves the
  package's features from `cargo metadata` (resolver 2, normal
  dependencies), picks the patched root from vstd's `std`/`alloc`
  features, builds ordinary dependencies with `cargo verus check
  --message-format=json` into its own target directory and takes their
  artifacts from the `compiler-artifact` messages, exports Verus crates (a
  normal dependency on vstd) in dependency order with the chosen root, and
  runs `verus-cov` in the package directory with `--cfg feature=..` and the
  `CARGO_PKG_*` variables. `cargo verus` refuses its own options (`-p`,
  `--target-dir`, `--manifest-path`, features) after Cargo-only ones such as
  `--message-format`, so they go first. Build scripts' `OUT_DIR` and binary
  targets are not handled; the README keeps the recipe for them.

## Decided 2026-12-05: Jobs, a busy-time Time_Budget, `via` and impl consts

The items left open by the previous entry, on the user's word.

- **Jobs (Requirement 25).** Each Check already ran in a fresh Z3 context
  (Spike 3), so contexts cannot be reused to save time, but obligations can
  be checked at the same time. `--verus-cov-jobs=<n>` (default: the
  machine's available parallelism, 1 to 1,024) runs whole obligations on
  `n` workers. Each worker's solver comes from `SolverProvider::fork`; a
  provider that cannot fork runs one job. Obligations start in ascending
  identifier order and their results merge in that order, so a report
  whose Time_Budget was not exhausted is the same for any number of jobs
  (property 44 now draws 1, 2 or 4 jobs). On a 15,000-line generator crate
  the run took 87 s instead of 646 s, and its 11,092 Check results were
  identical. A 20,000-line kernel crate took 654 s instead of 3,201 s, and
  its 30-minute Time_Budget no longer ran out.
- **The Time_Budget is busy time (9.2 changed).** It counts wall-clock time
  during which at least one Shrink_Check runs. With one job that is the old
  sum of durations. Charging the sum on many jobs would cut each job's
  shrinking by the number of jobs. When the budget runs out, every Shrink
  Check in progress is interrupted. The deadline is scheduled outside the
  budget's lock and acts only in the busy period it was set for: another
  worker can move the clock past it before it is scheduled, and the
  simulated clock then runs it at once. Scheduled under the lock, that
  hung property 44 (test `a_deadline_due_when_scheduled_exhausts_the_budget`).
  D-3 is partly resolved: with several
  jobs, the unshrunk obligations are the last ones started on every job,
  not the tail of one sequence.
- **Measured overhead** (14-core laptop, total run over Verus's own wall
  time): kernel crate 3.7x, link checker 3.9x, kernel-logic crate 6.6x,
  Partition API crate 8.2x, configuration checker 12.7x, protocol checker
  18.4x, generator 24x, timing analyzer 24.6x. The ratio is high where
  Verus itself takes only a few seconds. The README gives the range.
- **`decreases .. via f` is attributed.** Verus inlines the `via` function's
  body into the spec function's termination query (`ast_to_sst_func`,
  `decrease_by`), with that function's span ids. When `f` is in the
  Target_Crate, `cov_function_owner` now declares the Labels of `f`'s
  non-ensures elements in the spec function's queries and maps their span
  ids (fixture `via_decreases`). The protocol checker had 6,537 elements at
  `assumed_necessary` from the one such termination goal (11.4). It now
  reports 76.00% spec and 18.55% safety coverage, with 251 spec and 91
  safety elements Redundant and 1,237 and 4,959 Unused. A `decreases ..
  when c` condition is a requires in VIR, so it is now a RequiresClause
  element in the SourceModel.
- **A const's value is Prelude (5.10), and associated consts are handled.**
  Last round made a const's value statements Source_Elements. That was
  wrong: Verus puts a const's value into every query that uses the const
  as its definition, so reporting a value statement as unused would invite
  deleting the definition. Like a spec function's body, the value is now
  Prelude. A const's elements are its ensures clauses only, and the
  Body-Independence check exempts `ConstItem` like `bit_vector`. A const
  in an `impl` block (`impl S { const K: T = ..; }`) is now a function of
  form ConstItem like a free one (fixture `impl_const`).
- **The flaky solver test** (`fake_z3_session`, interrupt cases, 2 failures
  in 40 under load) polled the fake Z3's log, and under load the poll
  could miss the 0.5 s window before the session's SIGINT watchdog fired.
  The fake now traps the interrupt around a `wait` on a child `sleep`, and
  logs that it is solving only after the trap is set; the test waits for
  that line. 0 failures in 40 runs at load 45, and the file's tests take
  0.8 s instead of 5.2 s.
- **State of the seven workspace crates after these changes** (the generator
  was measured earlier the same day). None records an
  `unattributed_hypothesis` reason, and none exhausted its Time_Budget.
  Spec coverage is 69% to 76%, safety coverage 3% to 26%. The reasons left
  are unconfirmed cores, resource limits, instrumentation divergences and
  incomplete checks, not missing Labels.

## Decided 2026-12-05 (afternoon): unconfirmed cores, safety coverage, porting, `cargo verus-cov` targets

Items 1, 2, 4 and 5 of the review after the previous entry, on the user's
word.

- **Safety coverage is low but not under-credited.** On the seven crates,
  29% to 51% of the scored elements appear in no safety query at all, so
  they are `unused` (reason `no_hypothesis_occurrence`) for safety. Among
  the elements that do appear, safety coverage is 7% to 37%. Deletion test
  (a scratch copy of the crate, one element deleted at a time, plain
  Verus): of 133 valid deletions of elements reported safety-`unused` or
  safety-`redundant` (95 on a 10,000-line logic crate, 38 on a 20,000-line
  kernel crate), none caused a safety error (overflow, bounds, division,
  termination, or an index precondition). Every failure was in an element
  reported spec-`necessary`, apart from two. In those two, deleting one of a
  function's own ensures clauses made that function's body check exceed its
  resource limit: Z3 instability on a changed goal, not a used assumption.
  Control: 22 of 41 deletions of safety-`necessary` elements caused a safety
  error. Documented in the README ("How far to trust each answer").
- **A core Z3 cannot confirm is shrunk from every Label (Requirement 8.15,
  the Fallback_Pass).** Earlier, a Confirmation_Check that was not unsat
  left every Label of the goal `assumed_necessary` (`core_not_confirmed`).
  With shrinking enabled, such a goal now gets a Shrinking_Pass that starts
  from every Label of its query, backed by the Initial_Check (unsat with
  all Labels on). Nothing is marked Unused. These passes run in a second
  round after every other goal, because their cores are the largest and
  should not take the Time_Budget first. `core_not_confirmed` remains only
  when shrinking is disabled. The report schema is 2.2.0, because
  `final_core` may now be an array when the Confirmation_Check was not
  unsat; 2.1.0 reports are still read. Measured (logic crate with 6 jobs;
  protocol and kernel crates with 14 jobs; 15-minute budget):

  | Crate | Unconfirmed statuses resolved | Spec coverage | Safety coverage | Run time |
  |---|---|---|---|---|
  | logic | 303 | 74.3% → 73.5% | 10.3% (no change) | not comparable (6 jobs, alongside the deletion test) |
  | protocol | 3,484 | 76.0% → 74.9% | 18.5% (no change) | 263 s → 285 s |
  | kernel | 694 | 72.2% → 72.0% | 16.1% → 6.6% | 654 s → 1,130 s, budget exhausted |

  On the kernel crate, the 441 safety elements that were
  `core_not_confirmed` all came out `redundant`. Its earlier 16% safety
  figure was mostly elements the tool could not decide on. That run
  exhausted its 15-minute budget in the Fallback_Passes, leaving 64 goal
  statuses `budget_exhausted`, and took 73% longer. A larger
  `--verus-cov-time-budget` or `--verus-cov-shrinking=disabled` restores
  the old cost.
- **Porting the patch (`primary-patch/port.sh`, `PORTING.md`).** Upstream
  `main` was 335 commits past the pinned commit. A three-way apply merged
  19 of the patch's 25 files and left 16 conflicting hunks in 6 files, all
  where VIR statements become AIR or AIR assumptions become SMT. Upstream's
  new `AirObserver` (observe-only callbacks) could replace part of the
  recording hooks, but not the guards, which change the SMT. `PORTING.md`
  lists everything else a move changes. It also has a draft of a smaller
  upstream hook set, not sent. `build.sh` takes `VERUS_COV_COMMIT`,
  `VERUS_COV_PATCH`, `VERUS_COV_SRC` and `VERUS_COV_OUT` for a ported build.
- **`cargo verus-cov` handles build scripts and binaries (24.10, 24.11).**
  The `build-script-executed` messages of the dependency build give each
  Verus crate's cfgs, environment and `OUT_DIR`. `--bin <name>` analyzes a
  binary target, with the package's library as an `--extern`, and a
  package with no library and one binary needs no `--bin`.
- **Spec function bodies under Labels are tested**
  (`tests/fixtures/spec_fn_bodies`). A reveal of an opaque spec function,
  and a `reveal_with_fuel` of a recursive one, that a proof needs are spec
  `necessary`. A spare reveal is not. The recursive function's termination
  goal has no unattributed hypothesis.
- **Overhead: a fork-per-check Z3 was tried and not adopted** (superseded
  later the same day, see the next section: the difference in resource
  counts had a cause, and it was removed). Reading the
  query is about half of each check on the fast crates (55% on the timing
  analyzer by the per-goal minimum). A helper linked against the Z3 4.16.0
  release's `libz3.a` read a captured query once and forked a child per
  check: six checks took 0.09 s instead of 0.58 s, with the same results.
  But its resource counts differed from the `z3` executable's (17,356 vs
  17,355 before the first check, 201,772 vs 202,313 after it), and the
  difference was already there through the library without forking. Its
  answers under a resource limit would then not be the ones Verus's `z3`
  gives. Doing it inside the `z3` executable would mean building and
  patching Z3 as well as Verus. The README states the measurement.

## Decided 2026-12-05 (evening): the forking solver, the default Time_Budget, a second Verus version

- **The forking solver is adopted as an option (Requirement 26).** The
  afternoon's entry said the Z3 library counts resources differently from
  the `z3` executable. That was wrong about the cause. Verus's queries set
  global parameters (`auto_config`, and module parameters such as
  `smt.mbqi`) with `set-option`. The executable applies them before it
  creates its context; through the library they must be set with
  `Z3_global_param_set` before `Z3_mk_context`, or they have no effect. With
  that, the helper (`crates/verus-cov-solver/fork-helper/`) gives the
  executable's verdicts and statuses: on three crates (65,649 checks) no
  verdict and no Element_Status differed, and 189 checks differed in their
  resource count (by at most 305 units on the crate where the largest
  difference was taken), for a cause not found. On the kernel crate
  one verdict and eight statuses differed, where the Time_Budget ran out at
  a different point. The library also prints `WARNING` lines into its
  answers; the helper turns them off.
  It is opt-in (`VERUS_COV_Z3_FORK=<helper>`), because it is a second
  binary to build and its counts are not bit-for-bit the executable's. The
  report's `z3_sha256` is then the helper's. Verus's own run still uses `z3`.
  Measured total time over Verus time, 14 cores: 4.7x, 2.8x, 9.4x, 5.9x,
  8.5x, 10.7x, 8.1x on seven crates (4x to 25x with `z3`), and no gain on
  the kernel crate (8.4x), where solving, not reading, is the cost.
- **The default Time_Budget is 10 times the Verus time, capped at 30
  minutes** (was 6 times, capped at 15 minutes). With the Fallback_Pass the
  Shrinking_Passes need 4 to 9 times the Verus time on the measured crates,
  so the old default ran out on most of them. The kernel crate still does
  not finish under the cap: it needs about 31 minutes in all with a
  60-minute budget, 1,290 s of it on one goal's 146 fallback checks. With
  the budget exhausted it loses the statuses of 64 goals (3 elements).
- **A second Verus version is supported**: `0.2026.12.05.6b7d896`, upstream
  `main` on the day, 335 commits past the pinned one. `PORTING.md` has what
  the port took. Each `SUPPORTED_VERUS` entry now carries its own patch
  hash. It is checked on the fixture crates only; the pinned version stays
  the one that is installed by default and measured.
- **A user's `--emit` does not conflict.** Three forms were run
  (`a_users_emit_argument_does_not_stop_the_run`); rustc takes the union,
  and the user's dep-info file is not written, as with Verus itself.
- **The unlisted goal notes were audited** against the pinned Verus source
  (every `error(...)` and note string reaching an assertion). Four were
  missing (three about opening invariants, one about an atomic
  precondition) and are added. The audit is a reading of one commit, not a
  proof; the ported version renamed one note, which the fixtures caught.

## Decided 2026-12-05 (night): groups in the Fallback_Pass, uses in other crates

- **A Fallback_Pass removes the Labels outside Z3's unconfirmed core in
  groups (Requirement 8.16).** The kernel crate's longest goal has 146
  Labels, Z3's core of 22 could not be confirmed, and the pass removed 124
  Labels one Check at a time, 5 to 13 s each. Now the group doubles after an
  unsat Check and halves after any other, and the group that would repeat
  the Confirmation_Check is skipped. Replayed on the recorded runs of two
  crates, the Fallback_Passes take 70 to 78 % fewer Checks. The same groups
  in the regular Shrinking_Pass would cost 5 to 12 % more Checks, since
  most Labels of a confirmed core are needed, so the regular pass is
  unchanged. Measured on the kernel crate, forking solver, 14 cores: that
  goal 146 Checks and 1,290 s before, 74 Checks and 652 s after; the run
  1,852 s before (60-minute budget), 1,155 s after, 7.5 times the Verus
  time, and it finishes inside the default budget. The crate changed
  between the two runs (3,396 and 3,436 goals), so the totals are not of
  the same source.
- **The uses of a crate's ensures clauses in other crates are recorded
  beside the report, not in it (Requirement 27).** The patched Verus guards
  the ensures clauses of the crates named in `VERUS_COV_TRACK` where they
  are imported; an External_Pass after every other Check decides which of
  them each proof needs; the results go to `<report>.external.json`; and
  `cargo verus-cov --workspace` joins the crates' files into
  `verus-cov-workspace.json`. The Coverage_Report schema stays 2.2.0: the
  report is about one crate, and a file per using crate can be joined in
  any combination. The sidecar version is 6 and both patches changed.
- **The External_Pass asks Z3 for a core.** A query holds the ensures
  clauses of every imported function Verus kept for it, called or not. The
  first version tried each in turn, and on the fixture an uncalled lemma's
  clause came out `redundant`. Now, when disabling all of them fails, the
  pass takes Z3's core of the whole query, confirms that the Final_Core
  with the core's external clauses suffices, and gives the rest `unused`.
- **Measured on the kernel crate with its one Verus dependency tracked:**
  256 external clauses, 2,804 Checks (207 s of solver time over the
  workers), the run 1,204 s against 1,155 s without tracking. 99 clauses are
  necessary to some proof, and 157 are `assumed_necessary` because one of
  the 7 goals (of 3,436) whose first check fails with the Labels in place holds them. The
  Coverage_Report differs from the untracked run's in 4 of 15,456
  Element_Statuses: the guards change the query text, and Z3 finds another
  core.
- **Not covered:** a use of a spec function's body or of a broadcast lemma
  from another crate; an ensures clause that a macro of the declaring crate
  writes. `--workspace` was run on the fixture workspace only, not on a
  real one, and tracking was not exercised on the second Verus version
  (its `cargo verus-cov` tests skip).

## Decided 2026-12-05 (late night): a workspace run, plain Checks, a smaller External_Uses file

- **`--workspace` was run on a real workspace of nine Verus packages**
  (forking solver, 14 cores, default budget): 41 minutes, every package's
  run succeeded. Three packages recorded clauses of a dependency. In the
  crate most others build on, 230 Element_Statuses change once the uses
  are counted: 110 from `unused` to `necessary`, the rest to
  `assumed_necessary`; its spec coverage goes from 73.9 % to 78.9 %. Ten
  clauses could not be joined: the ensures clauses of derived `clone`
  implementations, which are not Source_Elements of their crate
  (2026-12-04). Three packages that depend on a Verus package recorded no
  clause of it; they call it from code outside `verus!`, as far as a
  reading of their sources shows. The sources were being edited by another
  session during the run.
- **`--workspace-report-dir <dir>`** puts every report and the summary in
  one directory and writes nothing in the workspace. **A package whose run
  fails no longer stops the summary**: it is of the others, and names the
  one that failed.
- **The External_Uses file leaves out the `unused` pairs** of a clause and
  a goal: on the kernel crate they were 120,165 of 121,129, and the file
  goes from 50 MB to 10 MB.
- **An Initial_Check on which Z3 gives up is run again as a plain Check
  (Requirement 7.11).** The kernel crate has
  7 goals (of 3,436) whose Initial_Check is not unsat. Two use up their
  limit. On the other five Z3 answers `incomplete` in a fraction of a
  second. Their queries were saved and posed to Z3 4.16 in nine ways. With
  unsat cores on, or with the Labels as assumptions, Z3 gives up on all
  five, also with the Labels asserted and inside `push`. With cores off and
  each Label *defined* as `true` where it is declared, it proves four (two
  goals of each of two functions); the fifth it proves in none. The option
  is also in the query text the patched Verus writes, which the first
  attempt missed. So an Initial_Check that returns sat, unknown or
  incomplete is run once more that way, and if it is unsat every Check of
  that goal is posed that way: the enabled Labels defined true, the others
  free, the query sent again each time (in fork mode, in a fork of a
  process that has read only the options). Z3 names no core, so the
  Initial_Core is every Label and the pass removes them in groups
  (8.16): for the goal with 448 Labels, 63 Shrink_Checks. A goal that
  used its limit up is not run again: tried on one, its plain Checks used
  a 20-minute budget for 48 Labels. Measured on the kernel crate, tracking
  on: 3 diverging goals instead of 7, 41 elements `assumed_necessary` for
  that reason instead of 94, the run 1,145 s against 1,204 s. The
  tracked clauses held by a diverging goal go from 157 to 155: the three
  goals left hold nearly all of them. Not tried: the `z3` executable
  without the helper on the whole crate (the queries were posed to it by
  hand), and why the fifth goal fails in every form.

## Decided 2026-12-06: spec function bodies, broadcast lemmas and macro-written clauses from other crates

On the user's word, the three uses Requirement 27 did not cover (27.11,
27.12; task 45).

- **A spec function's body and a broadcast lemma are each one
  External_Element.** In `sst_to_air_func.rs` the axioms Verus derives from
  the body of an imported spec function, and the axiom of an imported
  broadcast lemma, are each put under one Label (`guard_axioms`); the Label
  is the function's span id with one bit set for the kind. The sidecar's
  external elements carry a `kind` (sidecar version 7), the External_Uses
  file an `ExternalKind` (1.1.0). The External_Pass is unchanged: it treats
  them as it treats a clause. Not done: a Label per conjunct of a body or
  per clause of a broadcast lemma, so the result says the body or the lemma
  was needed, not which part.
- **The join.** A clause the position does not find is joined by the
  function's module and name and its place among the clauses, which finds a
  clause whose expression a macro writes. A body goes to every statement
  element of the function, a broadcast lemma to every ensures clause. Of
  two methods with one name in one module (two impls) the one the element
  starts in is taken; the first workspace run below left two such bodies
  unmatched, and the fixture now has the case.
- **What has nothing to join to** is listed as unmatched with its status:
  a function that a macro or a derive writes whole, and the value of a
  `const` (it has no statement element in its crate's report).
- **Measured on the 20,000-line kernel crate, on a frozen copy of its
  workspace.** Tracking on against tracking off, same build: 0 of 15,498
  statuses of the crate's own report differ, the same 3 diverging goals,
  1,158 s against 1,198 s. 450 External_Elements (256 clauses, 194 bodies,
  no broadcast lemma is used there), 5,567 Checks in the External_Pass.
  Two earlier runs looked badly wrong (thousands of
  `unattributed_hypothesis`, 1,471 goal spans discarded): a source file of
  the crate was saved by another session during the run, so the spans
  Verus reported no longer fitted the file the tool read. A run on a tree
  that is being edited is not to be trusted; nothing in the tool detects it
  beyond the `discarded_span` diagnostics.
- **The workspace run** (nine packages, 36 minutes, none failed): 466
  statuses of the crate the others build on change (230 with clauses
  only), 31 of the kernel crate (18). 69 unmatched: 57 values of consts,
  10 derived `clone` clauses, and the 2 same-named methods fixed
  afterwards (not rerun on that workspace; the fixture test covers it).
- **Values of consts are listed apart** (same day, on the user's word):
  a body whose function is in the declaring crate's report with no
  statement is put under `const_values` in the Workspace_Summary (version
  1.1.0), with one line of text giving the count, so that the unmatched
  list holds only the joins that failed. Giving a const's value a
  Source_Element of its own was considered and not done.
- **Both supported Verus versions** carry the change. The suite passes on
  both (885 tests); the workspace fixture names the pinned version's
  registry crates and is skipped on the second, where a body and a
  broadcast lemma were checked by hand on two small crates.

## Decided 2026-12-06 (later): needed or replaceable (Requirement 28)

On the user's word, after the question whether Necessary can be made
exact.

- **Two causes of the over-approximation, one of them removable.** A
  Shrinking_Pass tests each element against the set it has kept so far, so
  Necessary is relative to the proof found. Testing each Necessary element
  once more against every Label of the query removes that: the
  Replacement_Pass (`--verus-cov-replaceable=enabled`, off by default).
  The other cause stays: sat or incomplete says Z3 did not find a proof,
  not that there is none.
- **A file beside the report, no new status.** The results (Needed,
  Replaceable, Undecided) go to `<report>.replacement.json`. A new
  Element_Status was considered and not taken: it would change the report
  schema, the rollups, the editor extension and the workspace summary, and
  a Replaceable element is covered all the same, so the Coverage_Ratio
  would not move.
- **Measured on the 20,000-line kernel crate** (frozen copy, 60-minute
  budget, not exhausted): 11,621 Checks, the run 1,282 s against 1,198 s
  without the pass (7%; the estimate given beforehand was a doubling: the
  Checks run on all workers and most return quickly). Per pair of goal and
  element: 9,148 Needed, 1,534 Replaceable, 948 Undecided (every one
  `resource_limit_exceeded`). Per element, spec: 2,715 Needed, 334
  Replaceable, 189 Undecided; safety: 239, 54, 15. The report's coverage
  figures are those of the run without the pass.
- **The file's Checks do not list the enabled Labels.** With them the
  kernel's file was 267 MB; each record names the one element disabled.
- **Not done:** the Workspace_Summary and the editor extension do not read
  the file; the External_Elements are not retested; the second Verus
  version was not run with the option (the pass does not touch the patch).

## Still open

- **Cross-machine determinism** of `rlimit-count` (Spike 3). It needs a
  second machine or operating system; none was available, so nothing new is
  known.
- **The list of unlisted goal notes** is audited for the pinned commit, not
  proven complete, and not audited for the second version beyond what the
  fixtures exercise.
- **The second Verus version on a large crate**, and byte-identity of its
  SMT with `VERUS_COV_DIR` unset.
- **The few-unit differences in resource counts** between the forking
  helper and the `z3` executable.
