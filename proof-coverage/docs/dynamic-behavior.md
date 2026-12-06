# verus-cov: dynamic behavior

This document describes what happens when `verus-cov` runs: the stages of
one run from the command line to the exit code, how each Proof_Obligation is
checked and shrunk under the Time_Budget, how statuses are decided, what the
Vacuity_Checker does, and how a hypothesis gets its Label inside the patched
Verus and reaches Z3. It is for engineers who will maintain or extend the
tool. The crates, components, traits, sidecar format and data types named
here are described in the companion document,
[static-architecture.md](static-architecture.md).

All paths are relative to `proof-coverage/`. Names in `code` are the names
used in the code; requirements terms (Initial_Check, Shrinking_Pass, ...)
are defined in the glossary of `.kiro/specs/verus-cov/requirements.md`, and
"Requirement 10.2" and the like refer to that file.

## 1. One run, end to end

`crates/verus-cov-cli/src/main.rs` collects the arguments, builds the
process `Context` (current directory, system clock, file reader, platform)
and calls `pipeline::run` with `tools::SystemTools`. The pipeline goes
through its stages in order and stops at the first one that ends the run.
The run is split here into two diagrams: up to the Verus result, and the
verified path after it.

### 1.1 Arguments, preflight and the Verus run

```mermaid
sequenceDiagram
    autonumber
    participant M as main.rs
    participant P as pipeline.rs
    participant A as args.rs
    participant T as SystemTools
    participant F as preflight.rs
    participant D as PrimaryDriver
    participant V as patched verus
    participant Z as z3

    M->>P: run(argv, tools, ctx, stdout, stderr)
    P->>A: split_arguments(argv)
    A-->>P: VerusCovOptions and Verus_Arguments
    P->>P: find_denied_arguments(verus_args)
    P->>T: prepare(verus_args)
    T->>F: preflight(verus_args, env)
    F->>V: verus --version --output-json
    V-->>F: version and commit
    F->>Z: (get-info :version)
    Z-->>F: Z3 version
    F->>F: sha256_file(z3), patch_sha256_beside(verus), check_versions
    F-->>T: Preflight with versions, build and approach
    T-->>P: Prepared with a PrimaryDriver
    P->>D: added_arguments(verus_args)
    P->>D: run(verus_args, cfg)
    D->>V: run_patched, VERUS_COV_DIR and VERUS_Z3_PATH set
    V->>Z: Verus's own proof run
    V-->>D: exit code, --output-json, JSON diagnostics,<br/>sidecar and dep-info files
    D->>D: runner::classify
    alt verified
        D->>D: source_model::extract, read_sidecar, verified_run
        D-->>P: VerusResult::Verified(VerifiedRun)
    else verification failed
        D->>D: source_model::extract
        D-->>P: VerusResult::VerificationFailed
    else other error
        D-->>P: VerusResult::VerusError or CannotStartVerus
    end
```

What to notice:

- Nothing runs before the arguments are checked. Arguments starting with
  `--verus-cov-` are options; everything else, and everything after a bare
  `--`, goes to Verus unchanged.
- The deny-list is checked before any process starts (in the pipeline, and
  again at the start of `preflight::preflight`). The preflight then finds
  `verus` on `PATH`, reads its version, finds Z3 in Verus's own order
  (`VERUS_Z3_PATH`, beside `verus`, on `PATH`), asks Z3 for its version,
  hashes the Z3 executable, and checks the version pair and the build
  against `pinned.rs`. A `.dirty` Verus must have a `PATCH_SHA256` file
  beside it that names the committed patch.
- Verus runs exactly once, in a private temporary directory
  (`runner::CaptureDir`), with the added arguments `--output-json`
  (unless the user gave it), `--error-format=json` and
  `--emit=dep-info=<path>`. `runner::classify` decides the outcome from the
  exit code, the JSON output and the diagnostics: exit 0 with no error is
  verified; exit 1 where every error is a goal failure is a verification
  failure; anything else is a Verus error.
- For a verified crate the driver builds the SourceModel from the files the
  dep-info names, reads the sidecar, maps its VIR elements to the
  SourceModel and enumerates the goals into `RawObligation`s
  (`PrimaryQueries::new`). If the sidecar cannot be read, the run becomes a
  Verus error.
- The wall-clock time of `driver.run` is the base of the default
  Time_Budget: 10 times that time, at most 30 minutes, unless
  `--verus-cov-time-budget` is given.

### 1.2 The verified path

```mermaid
sequenceDiagram
    autonumber
    participant P as pipeline.rs
    participant TM as SyntaxTrustMapper
    participant SS as SpanSelector
    participant CA as CoreAnalyzer
    participant ZP as Z3Provider
    participant W as writer.rs
    participant AT as atomic.rs
    participant S as summary.rs

    P->>P: target(): crate root, crate name, exclusion_set
    P->>TM: classify(source, exclusions)
    TM-->>P: TrustMap
    P->>SS: SpanSelector::new, then SelectedSpans::new<br/>selects goal, element and function spans
    P->>P: AnalyzerInput::of_run, TimeBudget::new(limit, clock)
    P->>ZP: tools.solver(versions, query_access)
    P->>CA: analyze(input, solver, budget)
    loop each Proof_Obligation, ascending id
        CA->>ZP: open(QueryRef::Obligation)
        CA->>CA: Initial_Check, Confirmation_Check,<br/>Shrinking_Pass, Obligation_Statuses
    end
    CA->>CA: Element_Statuses, body-independence check
    loop each function with requires clauses
        CA->>ZP: open(QueryRef::Precondition), one Check, no Label
    end
    CA-->>P: Analysis
    P->>W: build_report(ReportInput, selector)
    W-->>P: CoverageReport
    P->>AT: write_report(report, path, source_files, cwd)
    alt write failed
        P->>P: message on stderr, ReportWriteFailure, no summary
    else written
        P->>S: terminal_summary(report, path)
        S-->>P: summary text, printed on stdout
    end
```

What to notice:

- The Trust_Mapper reads only the SourceModel and the ExclusionSet (from
  `--verify-*` and `--no-verify` arguments, by Verus's `user_filter.rs`
  rules). It runs before any Check, so trust classes never depend on a
  Check result.
- Spans are selected once, up front, through one `SpanSelector`, so the
  analysis and the report agree on every span and each unmapped-span
  Diagnostic is recorded under the right subject. The same selector is then
  handed to `build_report`.
- The Core_Analyzer is the only stage that talks to Z3. Obligations run one
  after another in ascending `ObligationId` order (`defaults::OBLIGATION_ORDER`).
  Every Check gets the same seed. Sections 3 to 8 below go inside it.
- `build_report` adds the Trusted_Base_Section and the Rollups
  (`rollup::build_rollups`), sorts every array by its schema sort key, and
  runs `check_integrity` before returning. A `BuildError` is an internal
  error.
- `write_report` writes a temporary file in the destination directory and
  renames it over the output path, so a run that stops early leaves the old
  report in place. It refuses a path that names a source file.
- The Terminal_Summary is computed from the finished report only, and is
  the only thing written to standard output.

### 1.3 The verification-failed path

When Verus reports failed goals, the pipeline takes the same `target()` and
`SyntaxTrustMapper` steps, then calls `build_report` with
`RunOutcome::VerificationFailed` (the writer's enum, not the runner's). The
report holds the functions, source elements, trusted base and the
Failed_Obligations with Verus's messages, ordered by span with Verus's order
as the tie-break. No Check runs. The run exits with status 1 even when the
report cannot be written; in that case the reason goes to standard error and
the summary is still printed.

## 2. Exit statuses

`crates/verus-cov-cli/src/exit.rs` is the only place the codes are defined.

```mermaid
flowchart TD
    S(["argv"]) --> A{"split_arguments ok?"}
    A -->|no| E2["UsageError, 2"]
    A -->|yes| B{"denied Verus argument?"}
    B -->|yes| E4["UnsupportedConfiguration, 4"]
    B -->|no| C{"Tools::prepare"}
    C -->|"cannot start Verus"| E3["VerusError, 3"]
    C -->|"wrong version, build or patch"| E4
    C -->|ok| D{"driver.run result"}
    D -->|"VerusError or CannotStartVerus"| E3
    D -->|VerificationFailed| F{"target and report built?"}
    F -->|no| E6["InternalError, 6"]
    F -->|yes| E1["VerificationFailure, 1<br/>summary printed, also if the write failed"]
    D -->|Verified| G{"target, analysis<br/>and report built?"}
    G -->|no| E6
    G -->|yes| H{"write_report ok?"}
    H -->|no| E5["ReportWriteFailure, 5"]
    H -->|yes| E0["Success, 0<br/>summary printed"]
```

What to notice:

- Only exits 0 and 1 print a Terminal_Summary. The error statuses print
  messages prefixed `verus-cov:` on standard error.
- For a Verus error, Verus's error output is copied to standard error byte
  for byte before the tool's own one-line message.
- `InternalError` also covers a panic anywhere in the pipeline: `main.rs`
  wraps `pipeline::run` in `catch_unwind`. An `AnalyzerError` (a violated
  invariant, such as two elements sharing a Label in one query, or a status
  without unsat backing) is an internal error, never a status.
- Check results never end a run. A Z3 failure on one obligation becomes a
  `solver_error` Check and Assumed_Necessary statuses, and the analysis
  continues with the next obligation.

## 3. Inside the Core_Analyzer

`CoreAnalyzer::analyze` in `crates/verus-cov-core/src/analyzer.rs` runs
these steps in order.

```mermaid
flowchart TD
    I["identify_obligations<br/>drop goals of excluded functions,<br/>kind and category, goal spans"] --> O["sort by ObligationId"]
    O --> U["note Requirement 11.7 constructs<br/>(none today, both drivers leave the list empty)"]
    U --> L{"next obligation?"}
    L -->|"owner has an unsupported construct"| UN["unsupported: hypotheses only, no Check,<br/>Assumed with unsupported_feature"]
    L -->|"otherwise"| CH["checked: Initial_Check, Confirmation_Check,<br/>Shrinking_Pass, Obligation_Statuses (section 4)"]
    UN --> L
    CH --> L
    L -->|"none left"| ES["assign_element_statuses (section 7)"]
    ES --> TB["time_budget_exhausted =<br/>shrinking enabled and budget exhausted"]
    TB --> BI["check_body_independence<br/>over every postcondition (section 8)"]
    BI --> PC["run_precondition_checks (section 8)"]
    PC --> CR["check_run: whole-run invariants"]
    CR --> R(["Analysis"])
```

What to notice:

- The obligation's kind comes from the driver: classification is by Verus's
  goal note (`pinned::classify_goal`), except that a bit-vector goal whose
  owning function is checked in bit-vector mode (`by (bit_vector)`) is a
  postcondition. An unlisted note gives `unclassified` and one Diagnostic.
- Each obligation is finished, statuses included, before the next one
  starts. Only the Shrink_Checks share state across obligations: the one
  `TimeBudget` of the run.
- The vacuity checks run after every status is assigned and change none.
  The Precondition_Checks run whatever the Time_Budget.
- `check_run` re-checks the whole run (one Initial_Check per checked
  obligation, none for the others, distinct Check ids) before the result
  goes to the report.

## 4. Per-obligation analysis

`CoreAnalyzer::checked` in `analyzer.rs`, with
`checks::run_initial_and_confirmation` and `shrink::run_shrinking_pass`.

```mermaid
flowchart TD
    H["query_access.hypotheses(id)<br/>HypothesisMap"] -->|error| SE["Initial_Check recorded as solver_error,<br/>resources 0, plus a Diagnostic"]
    H -->|ok| CL["check_labels: distinct Labels"]
    CL --> OP["solver.open(QueryRef::Obligation)"]
    OP -->|error| SE
    OP -->|ok| IC["Initial_Check: every Label on, core requested<br/>limit = initial_check_limit(normal rlimit)"]
    IC --> R1{"result"}
    R1 -->|"unsat, core within the enabled Labels"| CC["Confirmation_Check: only the Initial_Core on<br/>limit = check_limit(cost multiplier, Baseline_Cost)"]
    R1 -->|"unsat, core missing or foreign"| RW["result rewritten to solver_error"]
    R1 -->|"anything else"| DV["NextStep::Divergence<br/>InstrumentationDivergence recorded"]
    RW --> DV
    CC --> R2{"unsat?"}
    R2 -->|no| NC["NextStep::CoreNotConfirmed<br/>Final_Core undefined"]
    R2 -->|yes| SP["NextStep::Confirmed<br/>Shrinking_Pass, enabled or disabled (section 5)"]
    SE --> ST["assign_obligation_statuses (section 6)"]
    DV --> ST
    NC --> ST
    SP --> ST
```

What to notice:

- The Initial_Check limit is the Normal_Verus_Run limit of the goal's query
  with headroom: the larger of twice the limit and the limit plus 100,000,
  or no limit when Verus used none (`defaults::initial_check_limit`).
- The Baseline_Cost is the `rlimit-count` the Initial_Check consumed. Every
  later Check of the obligation runs under `check_limit`: the cost
  multiplier (default 3) times the Baseline_Cost, rounded up, at least
  10,000.
- An unsat Initial_Check must return a core of enabled Labels. If it does
  not, its result is recorded as `solver_error`, so it can only lead to
  Assumed_Necessary. Elements outside a confirmed Initial_Core are Unused,
  backed by the Confirmation_Check.
- Initial and Confirmation_Checks always run, even with the budget
  exhausted, and their time is not charged to it.

## 5. The Shrinking_Pass and the Time_Budget

### 5.1 The pass

`shrink::run_shrinking_pass` tries each Initial_Core Label once, removing it
from the Working_Core for good when the goal is still proved without it.

```mermaid
flowchart TD
    S["processing_order: Initial_Core Labels by recorded span,<br/>then element id, null spans last"] --> M{"shrinking enabled?"}
    M -->|no| DIS["every Label: ShrinkingDisabled<br/>Final_Core = Initial_Core"]
    M -->|yes| W["working = Initial_Core<br/>limit = check_limit(multiplier, baseline)"]
    W --> N{"next Label L?"}
    N -->|"L"| B{"budget.begin_shrink_check"}
    B -->|"None, budget exhausted"| NS["L: NotStarted"]
    NS --> N
    B -->|permit| C["check_with_labels(working minus L)"]
    C --> E["budget.end_shrink_check(permit, duration)<br/>record the Shrink_Check"]
    E --> R{"result"}
    R -->|unsat| RM["working = working minus L<br/>L: Completed, later Redundant"]
    R -->|"sat or incomplete"| KN["keep L<br/>L: Completed, later Necessary"]
    R -->|"unknown, resource_limit_exceeded,<br/>solver_error"| KA["keep L<br/>L: Completed, later Assumed with that reason"]
    R -->|stopped| KS["keep L<br/>L: Stopped, later Assumed budget_exhausted"]
    RM --> N
    KN --> N
    KA --> N
    KS --> N
    N -->|"none left"| FIN["Final_Core = working<br/>check_invariants"]
    DIS --> FIN
```

What to notice:

- The pass is cumulative: a Label removed on unsat stays off for the rest of
  the pass, so all Redundant elements of one obligation were removed
  together in its last unsat Check. Only the processed Label is removed,
  whatever core Z3 returns.
- At most one Shrink_Check per Initial_Core Label, and none outside it.
  An empty Initial_Core runs no Shrink_Check.
- The pass assigns no status. `LabelOutcome::status` says what each outcome
  will become, and `assign_obligation_statuses` decides (section 6).
- `check_invariants` checks, from the records alone, that the Final_Core is
  the Initial_Core minus the unsat Labels, and that some unsat Check had
  exactly the Final_Core enabled (the Confirmation_Check, or the last unsat
  Shrink_Check). That Check is `final_core_check`, which the
  body-independence warning cites. A violation is an internal error.
- Once the budget is exhausted, every remaining Label of this obligation,
  and every Initial_Core Label of later obligations, is `NotStarted`. The
  later obligations still get their Initial and Confirmation_Checks.
- In a Fallback_Pass (the pass over every Label of a query whose core Z3
  could not confirm) the Labels outside that unconfirmed core go first and
  in groups (Requirement 8.16): one Check disables a whole group; the group
  starts at one Label, doubles after an unsat Check and halves after any
  other. A failed group of two or more settles nothing and its Labels are
  taken again in smaller groups. The group that would leave exactly the
  unconfirmed core enabled is not tried: the Confirmation_Check was that
  Check. The Labels of the core follow one at a time. A regular pass does
  not group: its Labels come from a confirmed core, most are needed, and
  groups would cost more Checks than they save.

### 5.2 Stopping a Shrink_Check when the budget runs out

The Time_Budget bounds the sum of all Shrink_Check durations of the run,
counting the Check in progress (`crates/verus-cov-core/src/budget.rs`).

```mermaid
sequenceDiagram
    autonumber
    participant SP as run_shrinking_pass
    participant TB as TimeBudget
    participant CL as Clock
    participant ZS as Z3Session
    participant SC as StopControl
    participant Z as z3 process

    SP->>ZS: interrupt_handle()
    ZS->>SC: handle()
    SC-->>SP: fresh InterruptHandle
    SP->>TB: begin_shrink_check(handle)
    TB->>CL: schedule(start + remaining budget, action)
    TB-->>SP: ShrinkPermit
    SP->>ZS: check_with_labels(enabled, limit, seed)
    ZS->>Z: (reset), options, query, statistics
    ZS->>Z: check-sat-assuming enabled Labels
    alt budget runs out while Z3 solves
        CL->>TB: timer fires, budget marked exhausted
        CL->>SC: handle.interrupt(), request_stop
        SC->>Z: SIGINT
        Z-->>ZS: unknown
        Note over SC,Z: killed instead if no answer within<br/>half of TIME_BUDGET_STOP_LATENCY (1 s)
        ZS-->>SP: CheckOutcome, result Stopped
    else Check finishes first
        Z-->>ZS: verdict
        ZS-->>SP: CheckOutcome with Z3's result
    end
    SP->>TB: end_shrink_check(permit, duration)
    Note over TB: dropping the permit cancels the timer,<br/>duration is added to the spent time
```

What to notice:

- `StopControl` (`crates/verus-cov-solver/src/interrupt.rs`) acts on what
  Z3 is doing. While Z3 solves, SIGINT makes it answer `unknown` and keep
  running, and the Check is `Stopped` with its measured resources. While the
  session is still sending the query, the process is killed and the Check
  is `Stopped` with 0 resources; the next Check starts a new process. While
  the verdict is being read, nothing happens and the Check completes.
- A stop request that arrives between Checks stops exactly the next Check.
  The session stays usable for the next obligation's Initial and
  Confirmation_Checks.
- The budget charges each Check the duration its Check_Record records, so
  the charged sum equals the recorded sum. With `SimulatedClock` the timer
  fires when a test advances the clock, so these paths are tested without
  real time.

### 5.3 The External_Pass

With `VERUS_COV_TRACK` set (by `cargo verus-cov --track` or `--workspace`),
the patched Verus guards each ensures clause of the named crates' imported
functions with a Label of its own. Every Check above runs with those Labels
on, so the Coverage_Report is what it is without tracking. After all of
them, `external::run_external_pass` runs for each obligation that has a
Final_Core and such Labels in its query, with the Final_Core enabled:

1. One Check with every external Label off. Unsat: the proof uses none of
   them.
2. Otherwise a Check of the whole query for Z3's core, and a Check of the
   Final_Core with the external Labels of that core. If it is unsat, the
   external clauses outside the core are unused. A query holds the clauses
   of every function Verus kept for it, called or not, so this step is what
   keeps an uncalled lemma's clauses from coming out `redundant`.
3. One Check per external clause left, as in a Shrinking_Pass: unsat is
   `redundant`, sat or incomplete `necessary`.

The same holds for two more things of a tracked crate, each under one
Label: the body of a spec function the crate can see, and a broadcast
lemma. The pass treats them like a clause.

The results go to the External_Uses file beside the report
(`<report>.external.json`), never into the report. `workspace::merge` in the
CLI joins the files of a workspace's crates: an external clause is matched
to the declaring crate's `ensures_clause` element by file and position, or
failing that by its function and its place among the clauses (a clause a
macro writes); a body to the statements of its spec function; a broadcast
lemma to its clauses; and
the element's status over the workspace is the strongest of its own and
its users'.

### 5.4 The Replacement_Pass

With `--verus-cov-replaceable=enabled`, after the External_Pass,
`replace::run_replacement_pass` runs for each obligation that has a
Necessary element. It opens the Obligation_Query and makes one Check per
such element, in identifier order, with every Label enabled but that
element's; nothing stays disabled from one Check to the next. Unsat is
Replaceable, sat or incomplete Needed, anything else Undecided. An
obligation whose Final_Core is every Label runs none: its Shrink_Checks
were these Checks. The Checks count against the Time_Budget as
Shrink_Checks do and run on the workers. The results go to the
Replacement file; no status of the Coverage_Report changes.

## 6. Obligation_Status precedence

`obligation_status::assign_obligation_statuses` gives one status to each
element that has a Label or is unlabelable in the obligation's query, by the
first condition that holds (Requirement 10.2), then applies the
Unattributed_Hypothesis replacement (Requirement 10.5).

```mermaid
flowchart TD
    S(["element e, obligation o"]) --> A{"a: o's function has an<br/>unsupported construct?"}
    A -->|yes| SA["Assumed unsupported_feature"]
    A -->|no| B{"b: e unlabelable in o?"}
    B -->|yes| SB["Assumed unlabelable"]
    B -->|no| C{"c: Initial_Check not unsat?"}
    C -->|yes| SC["Assumed instrumentation_divergence<br/>check: Initial_Check"]
    C -->|no| D{"d: Confirmation_Check not unsat?"}
    D -->|yes| SD["Assumed core_not_confirmed<br/>check: Confirmation_Check"]
    D -->|no| E{"e: Label outside the Initial_Core?"}
    E -->|yes| SE["Unused<br/>check: Confirmation_Check"]
    E -->|no| F{"f: shrinking disabled?"}
    F -->|yes| SF["Assumed shrinking_disabled"]
    F -->|no| G{"g: its Shrink_Check completed?"}
    G -->|"unsat"| SG1["Redundant<br/>check: that Shrink_Check"]
    G -->|"sat or incomplete"| SG2["Necessary<br/>check: that Shrink_Check"]
    G -->|"unknown, resource limit, solver error"| SG3["Assumed with that result<br/>check: that Shrink_Check"]
    G -->|"no: stopped or not started"| SH["h: Assumed budget_exhausted"]
    SE --> X{"o has an<br/>Unattributed_Hypothesis?"}
    SG1 --> X
    X -->|yes| RX["Assumed unattributed_hypothesis<br/>same supporting check"]
    X -->|no| KEEP(["status stands"])
```

What to notice:

- Conditions (a) to (d) come before anything that can give Redundant or
  Unused. A not-covered claim therefore needs an unsat Initial_Check, an
  unsat Confirmation_Check and a labelable element.
- Only Redundant and Unused are replaced under 10.5. Necessary and
  Assumed_Necessary stand.
- The trust class of the element is not an input: trusted and not-verified
  elements get Obligation_Statuses by the same rules.
- Before returning, `check_status_invariants` checks every Redundant and
  Unused status against the Check_Records: its supporting Check must be an
  unsat Check of the same obligation with the element's Label disabled, the
  obligation must have no Unattributed_Hypothesis, and a stopped Check is
  never evidence.

## 7. Element_Status aggregation

`element_status::assign_element_statuses` gives each Source_Element three
Element_Statuses, one per category (spec, safety, unclassified), from all
Obligation_Statuses of that category in the whole run.

```mermaid
flowchart TD
    S(["element e, category k"]) --> T{"trust class"}
    T -->|trusted| ST["Trusted"]
    T -->|not_verified| SN["NotVerified<br/>excluded_by_arguments if set"]
    T -->|checked| N{"a Necessary status in k?"}
    N -->|yes| SNe["Necessary"]
    N -->|no| A{"an Assumed status in k?"}
    A -->|yes| SA["Assumed, reason first in<br/>ASSUMED_REASON_PRECEDENCE"]
    A -->|no| U{"some obligation of k has an<br/>Unattributed_Hypothesis?"}
    U -->|yes| SU["Assumed unattributed_hypothesis"]
    U -->|no| V{"some obligation of k is unsupported<br/>or had a non-unsat Initial_Check?"}
    V -->|yes| SV["Assumed unsupported_feature<br/>or instrumentation_divergence"]
    V -->|no| R{"a Redundant status in k?"}
    R -->|yes| SR["Redundant"]
    R -->|no| UU{"an Unused status in k?"}
    UU -->|yes| SUU["Unused"]
    UU -->|no| SNH["Unused no_hypothesis_occurrence"]
```

What to notice:

- An element is Necessary for a category if it is necessary for any one
  obligation of that category.
- The overrides look at every obligation of the category in the run, not
  only those of the element's function. One unattributed hypothesis
  anywhere in the spec obligations therefore makes every not-otherwise-used
  element Assumed_Necessary for spec.
- `no_hypothesis_occurrence` means the element appears in none of the
  category's queries at all.
- `check_element_invariants` re-checks the element-soundness rule before
  returning.

## 8. Vacuity checks, rollups and the report

### 8.1 Body independence

`vacuity::body_independence::check_body_independence` runs no Check. It
looks at each postcondition's Final_Core.

```mermaid
flowchart TD
    P(["postcondition obligation"]) --> BV{"owner checked in<br/>bit-vector mode?"}
    BV -->|yes| SKIP(["nothing, no Diagnostic"])
    BV -->|no| F{"Final_Core defined?"}
    F -->|no| D1["Diagnostic:<br/>body_independence_check_not_possible"]
    F -->|yes| B{"Unattributed_Hypothesis, or an unlabelable<br/>element that is not an owner requires clause?"}
    B -->|yes| D1
    B -->|no| C{"every Final_Core element is a<br/>requires clause of the owning function?"}
    C -->|no| OK(["no warning"])
    C -->|yes| W{"any requires clause named?"}
    W -->|no| WP["warning body_independent_postcondition<br/>detail prelude_only"]
    W -->|yes| WR["warning body_independent_postcondition<br/>detail requires_only"]
```

What to notice:

- The warning cites `final_core_check`, the unsat Check that had exactly the
  Final_Core enabled, so a reader can verify it from the Check_Records.
- Functions checked in bit-vector mode (`by (bit_vector)`) are exempt from
  this warning: Verus never uses their body.
- The requires clauses named are those in the Final_Core plus those of the
  owner that were unlabelable in the query.

### 8.2 Precondition_Checks

`vacuity::precondition::run_precondition_checks` selects every function of
class verified or contains_assume, not excluded, with a body and at least one
requires clause (written, or inherited from a trait method declared in
another crate). For each, it opens a session on `QueryRef::Precondition`:
the function's main body query (its last `Function-Def` query outside the
spun-off files of `nonlinear_arith` and `bit_vector` proofs) up to the
negated goal, with every Label
enabled in the script and none listed. It runs one `check_with_labels` with
an empty set under the function's largest Normal_Verus_Run limit. Unsat
gives an `unsatisfiable_preconditions` warning; sat gives satisfiable;
`unknown`, `incomplete`, `resource_limit_exceeded` and `solver_error` give
unknown satisfiability with that reason. A function whose query cannot be
opened is reported as not checked, with a Diagnostic. These Checks are not
charged to the Time_Budget and change no status.

### 8.3 Rollups and report assembly

After the analysis, `writer::build_report` assembles the report in one pass.
It selects the spans of functions, elements and trusted items through the
same `SpanSelector`, collects the Diagnostics of every stage (deduplicated),
builds the Trusted_Base_Section, and, for a verified run, adds the
obligations, Check_Records (the analysis's and the Precondition_Checks'),
statuses, vacuity warnings, precondition results and the Rollups.
`rollup::build_rollups` folds Element_Statuses into counts per function,
per module (the sum of its functions) and per crate (the sum of its modules
plus elements with no known function), and computes each coverage ratio as
(necessary + assumed_necessary) / (necessary + assumed_necessary + redundant
+ unused), null when the denominator is zero.

## 9. How a hypothesis gets its label

The primary driver depends on the patched Verus to guard each hypothesis
with the Labels of the Source_Elements it comes from. This section follows
one assumption from VIR to a Z3 Check. The patch is
`crates/verus-cov-verus/primary-patch/verus.patch`; its README summarizes
it.

### 9.1 Inside the patched Verus

```mermaid
sequenceDiagram
    autonumber
    participant RV as rust_verify verifier.rs
    participant VC as vir cov.rs
    participant SA as vir sst_to_air.rs
    participant VT as air var_to_const.rs
    participant SV as air smt_verify.rs
    participant FS as sidecar directory

    RV->>RV: per AIR context: cov_section, cov_query_info,<br/>cov_enable(crate) when VERUS_COV_DIR is set
    SA->>VC: cov_function_owner: function_elements, owner_map
    VC-->>SA: elements, and span id to owning element
    SA->>SA: declare one Bool const cov%vN per element<br/>(ensures Labels are global, with the ens% axiom)
    loop each SST statement, stm_to_stmts
        SA->>SA: owner of the statement's span pushed on cov_stack
        SA->>SA: assume, assign or call: add owners of its expressions
        SA->>SA: wrap the AIR result in StmtX::CovLabel(labels, stmt)
        SA->>SA: a user's assume(false) becomes assume (not L)
    end
    SA->>VT: AIR query with CovLabel statements
    loop lower_stmt
        VT->>VT: CovLabel: remember its Labels for the statements inside
        VT->>VT: assume h or assignment equality: cov_guard gives<br/>(=> L h) or (=> (and L1 .. Ln) h)
        VT->>VT: control-flow assume false and tmp% definitions stay unguarded
        VT->>VT: record each assumption in CovStats
    end
    VT->>SV: lowered query and CovStats
    SV->>SV: cov_begin_query: mark where the body starts
    SV->>SV: smt_add_decl: collect cov% consts in scope,<br/>cov_record_axiom classifies each axiom
    SV->>SV: cov_goals: goal labels, notes, callees
    SV->>SV: at the first check-sat, cov_end_query records<br/>context prefix, body, goal_offset, hypotheses, goals, rlimit
    SV->>SV: log check-sat-assuming with every Label enabled
    RV->>FS: cov_write_queries: queries-bucket.json per AIR context
    RV->>FS: cov_write_elements: elements.json
```

What to notice:

- An element is identified by the span id of its VIR node, and its Label is
  `cov%v` followed by that id (`vir::cov::label_of`). A span belongs to the
  innermost element whose VIR subtree contains it (`owner_map`).
- The attribution rule is "the statement's owner plus the owners of the
  hypothesis's expressions", so one assumption can be guarded by several
  Labels; disabling any one of them frees it.
- The guard is applied in AIR's `var_to_const` pass, where assignments
  become equalities. The definitions of Verus temporaries (`tmp%...`) are
  left unguarded because they are part of the goals that use them, and the
  control-flow `assume false` that AIR uses for return and break is left
  unguarded. A user's `assume(false)` was already turned into
  `assume (not L)` in vir, so it is guarded.
- Requires axioms, local callees' ensures inside `ens%` definitions, and the
  requires of bit-vector queries (`bitvector_to_air.rs`) are guarded too.
- Each query is recorded as it stood at its first `check-sat`, so re-checks
  add nothing. Verus's goal labels (`%%location_label%%N`) are recorded with
  their notes; each becomes one Proof_Obligation.
- With the sidecar directory unset, none of this runs and the SMT sent to Z3
  is byte-identical to the release's.

### 9.2 From the sidecar to a Check

```mermaid
sequenceDiagram
    autonumber
    participant PD as PrimaryDriver
    participant PQ as PrimaryQueries
    participant LB as labeler.rs
    participant CA as CoreAnalyzer
    participant ZP as Z3Provider
    participant ZS as Z3Session
    participant Z as z3 process

    PD->>PQ: verified_run: PrimaryQueries::new(sidecar, model)
    PQ->>PQ: map_elements: VIR elements to SourceModel elements by span
    PQ->>PQ: rename map: cov%vN to label_for(element)
    PQ->>PQ: obligations::enumerate the query records
    CA->>PQ: hypotheses(obligation)
    PQ->>LB: label_query(AttributedQuery)
    LB-->>PQ: LabeledQuery with its HypothesisMap
    PQ-->>CA: HypothesisMap
    CA->>ZP: open(QueryRef::Obligation)
    ZP->>PQ: query(QueryRef::Obligation)
    PQ->>PQ: context prefix plus body, Labels renamed,<br/>Labels declared, Labels of other elements enabled,<br/>the query's other goals disabled
    PQ-->>ZP: SmtQuery with script and Labels
    ZP->>ZS: Z3Session::start(z3_path, query)
    CA->>ZS: initial_check(limit, seed)
    ZS->>Z: (reset), seed options, script
    ZS->>Z: get-info all-statistics, set-option rlimit
    ZS->>Z: check-sat-assuming with every Label
    Z-->>ZS: unsat
    ZS->>Z: get-info all-statistics, get-unsat-core
    Z-->>ZS: rlimit-count and core Labels
    ZS-->>CA: CheckOutcome
```

What to notice:

- The patch's Labels are renamed to the core Labeler's names, `cov%`
  followed by the escaped element id (`labeler::label_for`), so the same
  element has the same Label name in every query and in every driver.
  The Label of a VIR element that maps to no SourceModel element is dropped
  from the queries, so its hypotheses are unguarded and count as
  unattributed.
- `label_query` does not change the primary driver's text: the patch already
  guarded it. The driver uses the Labeler to compute the attribution
  (`HypothesisMap`) by the same rule the fallback driver uses to guard its
  text.
- A query with several goals is served once per goal: the other goals'
  labels are disabled, so each Proof_Obligation is checked alone.
- Every Check runs in a fresh context: `(reset)`, the options (unsat cores
  on, the seed for both `smt.random_seed` and `sat.random_seed`), and the
  whole script again. Resources consumed are the `rlimit-count` difference
  across the check command; an unknown answer at or above the limit is
  `resource_limit_exceeded`, and an unknown with an incomplete reason is
  `incomplete`. A Z3 error or a dead process gives `solver_error`, and the
  process is restarted for the next Check.
- The Confirmation_Check, Shrink_Checks and Precondition_Checks take the
  same path through `check_with_labels`, listing only the enabled Labels
  and asking for no core.
