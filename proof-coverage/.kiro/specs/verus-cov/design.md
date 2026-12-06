# Design Document

## Overview

Verus_Cov is a command-line proof coverage tool for crates verified with [Verus](https://github.com/verus-lang/verus). For a crate that verifies, it reports, per Proof_Obligation, which Source_Elements the proof depends on, and flags Source_Elements that were verified without constraining any proof. It approximates coverage with Z3 unsat cores: every Source_Element's hypotheses in the SMT query are guarded by a Boolean Label, an Initial_Core is read per obligation, and one bounded Shrinking_Pass tries to drop each Label. The output is a versioned JSON Coverage_Report plus a short Terminal_Summary.

This document describes:

- how Verus_Cov integrates with Verus and Z3 to capture per-obligation queries, insert Labels, run checks under resource limits, and read unsat cores (the central technical risk, [Open Questions OQ-1 through OQ-18](#verus-and-z3-integration-research-findings));
- the component structure matching the glossary (CLI, Trust_Mapper, Labeler, Core_Analyzer, Vacuity_Checker, Report_Writer, Report_Parser) plus the integration and solver layers;
- the data models, including the Coverage_Report JSON;
- a VS Code extension that highlights, from a Coverage_Report, the elements no proof needed ([Editor Extension](#editor-extension));
- the status-assignment and shrinking algorithms;
- determinism, error handling, the performance budget against the 10x target, and the testing strategy.

The design keeps every default that `requirements.md` leaves to the user under Decisions Needed (D-1 cumulative shrinking, and so on). Where the design must choose to be buildable, or recommends a value, it says so explicitly in [Design Decisions](#design-decisions-and-rationale).

### Implementation language and stack

Verus_Cov is built in **Rust**. The choice is not arbitrary:

- **Verus is a Rust program** whose verifier, VIR, and AIR layers are Rust crates ([`rust_verify`](https://github.com/verus-lang/verus/tree/main/source/rust_verify), [`vir`](https://github.com/verus-lang/verus/tree/main/source/vir), [`air`](https://github.com/verus-lang/verus/tree/main/source/air)). The primary integration approach patches these crates, and the patch is Rust. The Verus_Cov workspace does **not** link against them: `rust_verify` depends on the compiler's internal crates and on the Rust toolchain that the pinned Verus revision requires, which would tie every Verus_Cov crate to that toolchain. Instead the patched Verus is built as a separate executable with its own toolchain and runs as a child process. It writes a sidecar (labeled SMT-LIB per function, the Label-to-element map, and the goal-label map), and Verus_Cov reads that sidecar and drives Z3 itself. The sidecar format is defined once, as serde types in `verus-cov-model`, which the patched Verus build depends on by path; to keep that possible, `verus-cov-model` depends only on `serde` and `serde_json` and compiles with both toolchains.
- **Deterministic, dependency-light distribution** matters for a CI tool; a single static binary is easy to ship.
- **serde** ([`serde`](https://serde.rs/), `serde_json`) gives a direct data-model-to-JSON mapping and the round-trip the report requires (Requirement 16.11, 16.12).
- **JSON Schema**: author the schema by hand and validate with [`jsonschema`](https://crates.io/crates/jsonschema) in tests, so the Report_Writer output is checked against the published schema (Requirement 16.4).
- **Property-based testing** uses [`proptest`](https://crates.io/crates/proptest), which supports shrinking of counterexamples and a configurable case count (the [Testing Strategy](#testing-strategy) sets at least 100 cases per property).

The alternative stacks (Python, OCaml) were rejected: the Verus patch must be Rust in any case, and with Rust the patch and Verus_Cov share the sidecar types in `verus-cov-model` instead of keeping two definitions of the format in step; another language would also add a third toolchain beside Verus's and Verus_Cov's.

### Verus and Z3 integration: research findings

Integration is the core risk. The findings below come from reading the Verus source (`main` branch) and Z3 documentation. Each states what it resolves or narrows, with sources. Content from the Verus source and third-party pages was rephrased for compliance with licensing restrictions.

**F1 — Verus can emit the exact SMT-LIB queries it sends to Z3 (narrows OQ-1).**
`--log smt` writes the SMT queries and `--log smt-transcript` writes a full transcript into the log directory (default `.verus-log`), per the log-item table and the log wiring in the verifier ([`config.rs`](https://github.com/verus-lang/verus/blob/main/source/rust_verify/src/config.rs), [`verifier.rs`](https://github.com/verus-lang/verus/blob/main/source/rust_verify/src/verifier.rs)). So the queries are recoverable as text without patching Verus. This underpins the fallback integration approach.

**F2 — The solver is Z3 by default; rlimit is a Z3 resource limit, not wall-clock (narrows OQ-7).**
Verus sets the Z3 `rlimit` option per query. Verus's default `--rlimit` is 10, scaled by a constant of 3,000,000 resource units per "second" for Z3, so the default Z3 rlimit is 30,000,000 units ([`verifier.rs` `set_rlimit`, `RLIMIT_PER_SECOND_Z3`](https://github.com/verus-lang/verus/blob/main/source/rust_verify/src/verifier.rs)). A zero rlimit means "unlimited" for both solvers.

**F3 — Z3 exposes a per-check resource counter that Verus already reads (resolves OQ-7).**
Verus brackets each query with `(get-info :all-statistics)` and reads the `rlimit-count` statistic, computing the init-phase and run-phase deltas per query ([`air/src/smt_verify.rs` `smt_get_rlimit_count`, `smt_check_query`](https://github.com/verus-lang/verus/blob/main/source/air/src/smt_verify.rs)). Verus_Cov reads the same statistic to measure Baseline_Cost and to set each Resource_Limit as Cost_Multiplier × Baseline_Cost. The counter is Z3's own deterministic resource measure, intended to be reproducible across machines for a fixed Z3 build — which is exactly why rlimit, not time, bounds a check. We treat cross-machine determinism of `rlimit-count` as *expected but unverified* (OQ-8) and pin it with a spike.

**F4 — AIR already guards assertions and axioms with named Boolean constants, and reads unsat cores (resolves OQ-2, narrows OQ-1/OQ-3).**
AIR's `label_asserts` rewrites each checked assertion `A` into `(=> label A)` with a fresh Boolean const `label` named `%%location_label%%<n>`, and each error-carrying axiom into `(=> glabel A)` named `%%global_location_label%%<n>` ([`air/src/smt_verify.rs`, `air/src/def.rs`](https://github.com/verus-lang/verus/blob/main/source/air/src/smt_verify.rs)). When usage reporting is on (`-V axiom-usage-info`), Verus requests `(get-unsat-core)` and parses the returned names ([`smt_verify.rs`](https://github.com/verus-lang/verus/blob/main/source/air/src/smt_verify.rs)). This proves the Label technique survives the Verus→Z3 encoding and that cores are recoverable. **But** these existing labels guard *goals* and *axioms*, not the *hypotheses attributed to each Source_Element*. Verus_Cov must insert its own per-element guards; the existing machinery shows the encoding is sound and the names come back in the core.

**F5 — A function body becomes one AIR query whose assertion is a weakest-precondition conjunction of labeled goals; hypotheses enter as `assume` statements (narrows OQ-10).**
`block_to_assert.rs` lowers a block-structured query to a single assertion via `wp`: `assume Q` becomes `Q ==> P`, `assert Q` becomes a `LabeledAssertion` conjoined with `P` ([`air/src/block_to_assert.rs`](https://github.com/verus-lang/verus/blob/main/source/air/src/block_to_assert.rs)). So several goals live in one `check-sat`, each under its own location label. To check one goal in isolation, disable the other goal labels — Verus itself does this with an "only check earlier" pass and a `confirm_label` routine that re-runs `check-sat` with the other labels negated ([`smt_verify.rs`](https://github.com/verus-lang/verus/blob/main/source/air/src/smt_verify.rs)). Verus_Cov forms an Obligation_Query the same way: enable exactly one goal label, disable the rest.

**F6 — Goal kinds are partly tagged at lowering time (narrows OQ-11).**
The SST→AIR lowering tags assertions with an `AssertIdKind` of `Ensures`, `LoopInvariant`, or `DecreasesCheck`, while call-site preconditions and user `assert`s already carry unique SST ids; each assertion carries an error `Message` and an `AxiomInfoFilter` naming the function ([`vir/src/vir_observer.rs`, `vir/src/sst_to_air.rs`](https://github.com/verus-lang/verus/blob/main/source/vir/src/vir_observer.rs)). This maps cleanly to Obligation_Kind `postcondition`, `loop_invariant`, `termination`, `callee_precondition`, and `assertion`. Arithmetic-overflow and bounds goals are not distinguished by `AssertIdKind`; they must be told apart from the error message or the originating VIR expression, which is the part of OQ-11 that stays open.

**F7 — Verus has a built-in observer framework, but observers are registered at compile time (constrains OQ-1).**
`VirObserver`, `AirObserver`, and `QueryResultObserver` expose query start, query lowering, assertion ids, a `SpanResolver` (Span → file+line), and per-query results including the unsat-core usage info ([`vir/src/vir_observer.rs`, `air/src/air_observer.rs`, `air/src/query_result_observer.rs`](https://github.com/verus-lang/verus/blob/main/source/air)). However, available observers are a fixed match in `create_observer` (`test`, `air-only`, …); a third party cannot register one without building a patched Verus ([`rust_verify/src/observers.rs`](https://github.com/verus-lang/verus/blob/main/source/rust_verify/src/observers.rs)). The observers also only *observe*; they do not rewrite the query, so they cannot by themselves insert the hypothesis guards. This is why the primary integration approach is a Verus build that Verus_Cov controls.

**F8 — Spans exist for goals and statements, but there is no per-hypothesis span API (keeps OQ-4 open).**
The `SpanResolver` resolves a `Span` to a source location, and SST statements carry spans, but the AIR `Assume` expression that a hypothesis lowers to carries no label or span by default ([`vir/src/vir_observer.rs`](https://github.com/verus-lang/verus/blob/main/source/vir/src/vir_observer.rs)). Attributing a hypothesis to its Source_Element must therefore happen where the span is still attached — at the SST/AIR lowering — not on the emitted SMT text. This is the strongest argument for the SST/AIR-level (patched-Verus) approach over pure text rewriting.

**F9 — Query splitting, spinoff, and context pruning are real and configurable (narrows OQ-12).**
Verus prunes the crate per module/function before lowering ([`vir/src/prune.rs`](https://github.com/verus-lang/verus/blob/main/source/vir/src/prune.rs)), can spin individual functions off to separate Z3 processes (`-V spinoff-all` or `#[verifier::spinoff_prover]`), and uses `--multiple-errors` to decide whether to issue extra queries to find more than one error per function ([`verifier.rs`](https://github.com/verus-lang/verus/blob/main/source/rust_verify/src/verifier.rs)). Verus_Cov runs with a pinned, documented configuration (single thread, known spinoff/multiple-errors settings) so the Obligation_Query it analyzes is the one Verus actually checked. Whether pruning can drop a hypothesis that a Source_Element contributed is the open part of OQ-12.

**F10 — Verus can report results as JSON (narrows OQ-17).**
`--output-json` emits verification results and timing as JSON ([`config.rs`](https://github.com/verus-lang/verus/blob/main/source/rust_verify/src/config.rs)). Verus_Cov uses this to tell a clean verification failure apart from a Verus error (Requirement 1.5, 2) rather than scraping human-readable output.

**F11 — Z3 supports assumption-based cores directly (supports the Labeler and Shrinking_Pass).**
Z3 implements `(check-sat-assuming (l1 l2 …))` with Boolean literals and `(get-unsat-core)` under `:produce-unsat-cores true`; literals act as retractable assumptions and the core is the subset of assumptions sufficient for unsat ([Z3 guide; SMT-LIB tracking of assertions](https://stackoverflow.com/questions/15060775/can-soft-constraints-be-implemented-via-named-expressions)). The random seed is `smt.random_seed` (and `sat.random_seed`), default 0 ([Z3 issue #1821](https://github.com/Z3Prover/z3/issues/1821), [SO](https://stackoverflow.com/questions/52175543/different-run-times-for-the-same-constraint-set-using-z3py)). **Caveat:** a reported Z3 issue shows repeated `check-sat-assuming` calls returning `unknown` nondeterministically even with a seed set ([Z3 issue #7525](https://github.com/Z3Prover/z3/issues/7525)), and older Z3 applied unsound simplifications when assumptions were passed without `push`/`pop` ([SO](https://stackoverflow.com/questions/13921799/bug-with-check-sat-when-passed-assumptions)). Verus_Cov therefore brackets each Check in its own `push`/`pop` scope, matching how Verus toggles labels.

**Corrections from the spikes (Verus 0.2026.10.04.426d8b0, Z3 4.16.0, 2026-12-03).** F1 to F11 were read from Verus `main`; the spikes checked them against the pinned commit (`spikes/*/FINDINGS.md`). Where they disagree, the spikes win:

- **F2** holds, and is incomplete. Verus sends `(set-option :rlimit N)` immediately before each `check-sat` and `(set-option :rlimit 0)` immediately after it, so the limit is per query. `#[verifier::rlimit(x)]` overrides it for every query of a function, and a limit left set also cancels `push` (Spike 2).
- **F3** holds only for an identical command sequence. In one session a Check's `rlimit-count` delta depends on the Checks before it (Spikes 2 and 3). Verus reports totals per function, and per-query values appear only in `--log smt-transcript`. Cross-machine stability is still unverified (OQ-8).
- **F5**: the wp encoding holds, but a function can have several queries: loop bodies, nonlinear and bit-vector spinoffs, termination checks, and one query per target pointer width for architecture-dependent `bit_vector` goals (Spikes 1 and 5). Verus has no `confirm_label` routine. It disables other goals by asserting `(not %%location_label%%k)` inside the query's scope (Spike 4).
- **F6 and F7 are false at this commit.** There is no `AssertIdKind`, no observer framework, and no `SpanResolver`: `AssertId` is `Arc<Vec<u64>>` (Spike 1). A goal's kind comes from the error note written before its label plus the callee, by the classifier table of Spike 4; a bit-vector note is a postcondition when the owning function is checked in bit-vector mode (Requirement 6.10).
- **F8**: hypotheses are attributed through VIR span ids. Every VIR node has an id, SST keeps it, and the patch carries the owning Source_Elements down to `var_to_const` (Spike 1).
- **F9**: Verus has no switch for pruning, and its thread count changes neither query text nor rlimit counts. Verus_Cov adds no thread, spinoff, or multiple-errors flags (Spike 5).
- **F10** holds only in part. `--output-json` does not by itself tell a verification failure from a Verus error: its summary is unreliable for filtered runs. Result classification uses the exit code, `--output-json`, and `--error-format=json` together (Spike 4).
- **F11**: Verus itself never uses `check-sat-assuming`. Z3 #7525 involved a wall-clock timeout, and push/pop did not avoid it there. Without a timeout, repeated checks never returned a spurious unknown, but push/pop still lets rlimit counts drift with session history. Verus_Cov therefore gives every Check a fresh solver context (Spike 3). Only `smt.random_seed` affects results, and seeds `s` and `s + 2^31` behave identically.

#### Integration approach: primary and fallback

**Primary — SST/AIR-level labeling in a Verus build Verus_Cov controls (the "Verus_Driver").**
Verus_Cov depends on a pinned Verus version and a patch to it (Spike 1's `verus.patch` is the prototype) that, when the sidecar directory is set: (a) collects the Source_Elements of each function from VIR, an element being a VIR node with a span id, each node owned by the innermost element that contains it; (b) wraps each SST statement during SST→AIR lowering in a label-carrying statement, so that `var_to_const` turns each assumption and assignment equality into `(=> L hyp)`, or `(=> (and L1 .. Ln) hyp)` when a hypothesis has several owning elements (about 5%), except the definition of a Verus temporary (`tmp%…`), which is part of the goals that use it and stays unguarded (Requirement 5.10); (c) guards requires axioms and the ensures clauses of local callees inside their `ens%` axioms; and (d) writes the sidecar: the elements with spans and expansion chains, the guarded hypotheses with their owners, the labeled SMT per query, the goal-label map with each goal's span and expansion chain, and the post-expansion assume and admit sites. With the directory unset, the patched build emits SMT byte-identical to the release. Per obligation, Verus_Cov drives the solver with `check-sat-assuming` over the Label set (F11) and reads the core (F4). This approach keeps spans attached (F8), reuses the proven labeling encoding (F4), and reuses rlimit accounting (F3). Spike 1 confirmed that verdicts are unchanged on its crate and 20 Verus examples. On a large crate they are not always: on a 20,000-line kernel crate the Labels made Verus fail two goals (an rlimit and a loop invariant) that the release proves. So when the labelled run fails, the primary driver runs the same patched Verus once more with the sidecar directory unset, which is Verus without Labels, and takes the verdict from that run (Requirement 2.9; DECISIONS.md, 2026-12-04). When that run verifies, the obligations and queries come from the labelled run's sidecar, which the patch writes for a failing run too, and the goals that failed only with Labels are analyzed like any other: their Initial_Check usually does not return unsat, which makes them Instrumentation_Divergences (Requirement 7.6). The patched Verus runs out of process, under the pinned Verus revision's own toolchain, and hands its results to Verus_Cov through the sidecar described under [Implementation language and stack](#implementation-language-and-stack); no Verus_Cov crate links a Verus crate.

**Fallback — SMT-text capture and replay (the "Solver_Driver" alone).**
Spike 1 found that no source location appears inside any logged query, so this approach would leave every hypothesis unattributed. It remains a documented fallback only. If patching Verus is impractical for a supported version, Verus_Cov runs Verus with `--log smt` (F1) and `--output-json` (F10), parses the emitted SMT-LIB per query, re-associates assertions with Source_Elements using Verus's query comments and the AIR log, inserts guards by text rewriting, and replays the queries against a standalone Z3. This avoids a fork but risks imperfect hypothesis attribution (F8); any hypothesis it cannot attribute becomes an Unattributed_Hypothesis (Requirement 5.7), which conservatively downgrades Not_Covered results to Assumed_Necessary — sound, but less informative.

Both approaches share the Core_Analyzer, status logic, and Report_Writer; they differ only in how the Obligation_Query and Labels are produced. See the [integration spike](#risks-and-investigation-spikes).

### Scope

Out of scope, per the requirements: the UI, mutation testing, exact minimal/minimum unsat-core enumeration, and IDE integration. The one exception, added on the user's word on 2026-12-04, is the [Editor Extension](#editor-extension) of Requirement 23: a separate reader of the Coverage_Report that changes nothing in the CLI or the report. Coverage is an over-approximation: a Covered Source_Element may not be needed; a Not_Covered result is always backed by an unsat Check with that Label disabled.

## Architecture

Verus_Cov is a pipeline. The CLI parses arguments and splits them into Verus_Cov_Options and Verus_Arguments, then runs Verus once to decide verified vs. failed. On a verifying crate, the integration layer produces one labeled Obligation_Query per Proof_Obligation; the Core_Analyzer runs the Initial_Check, Confirmation_Check, and bounded Shrinking_Pass through the Solver_Driver, assigns statuses, and the Vacuity_Checker adds warnings; the Report_Writer rolls everything up into the Coverage_Report and prints the Terminal_Summary. The Report_Parser is the inverse of the Report_Writer and exists so the report round-trips.

```mermaid
flowchart TD
    A[CLI] -->|Verus_Arguments| V[Verus_Driver<br/>run Verus once]
    A -->|Verus_Cov_Options| CFG[Run Config<br/>seed, cost multiplier,<br/>time budget, output path]
    V -->|verification result<br/>--output-json| DEC{Verified?}
    DEC -->|failed| RWF[Report_Writer<br/>verification_failed report]
    DEC -->|error / unsupported| ERR[Exit_Status mapping]
    DEC -->|verified| TM[Trust_Mapper<br/>syntax-only trust map]
    V -->|source + spans| TM
    TM --> LB[Labeler<br/>guard hypotheses per element]
    V -->|per-obligation queries<br/>SST/AIR or SMT text| LB
    LB -->|labeled Obligation_Queries| CA[Core_Analyzer]
    CFG --> CA
    CA <-->|Checks + unsat cores<br/>rlimit, seed| SD[Solver_Driver<br/>Z3 session]
    CA --> VC[Vacuity_Checker<br/>precondition + body-independence]
    VC <-->|Precondition_Checks| SD
    CA -->|Obligation/Element statuses| RW[Report_Writer]
    TM -->|trusted base, flags| RW
    VC -->|Vacuity_Warnings| RW
    RW -->|Coverage_Report JSON| OUT[(report output path)]
    RW --> TS[Terminal_Summary]
    OUT -.read.-> RP[Report_Parser]
    RP -.->|data model| DM[Coverage data model]
    RW -.serializes.-> DM
```

### Data flow

1. **Parse and classify arguments.** The CLI assigns every token to exactly one of Verus_Cov_Options or Verus_Arguments using a documented rule (Requirement 1.2; separator/prefix choice in D-9), validates Verus_Cov_Options (Requirement 1.4, 1.11), and fills absent options from Default_Settings (Requirement 1.3).
2. **Preflight.** Detect Verus and Z3 versions and reject unsupported ones or unsupported Verus_Arguments before any Check (Requirement 20).
3. **Run Verus.** The Verus_Driver runs Verus with the user's Verus_Arguments plus Verus_Cov's pinned configuration, capturing the verification result as JSON (F10). When that Labelled_Run fails, the primary driver runs Verus again without the Labels and takes the verdict from that run (Requirement 2.9). A verification failure short-circuits to a `verification_failed` report and starts no Check (Requirement 2.2). A Verus error maps to an Exit_Status (Requirement 1.5).
4. **Trust map.** On success (and also for the syntax-only part of a failed report, D-24), the Trust_Mapper classifies every function and Source_Element from syntax alone (Requirements 3, 4, 5.1).
5. **Capture and label queries.** For each Proof_Obligation, the integration layer yields the Obligation_Query; the Labeler guards each Source_Element's hypotheses with one Label (Requirement 5).
6. **Checks.** The Core_Analyzer runs the Initial_Check (all Labels enabled, core requested), the Confirmation_Check (only Initial_Core Labels), and the bounded Shrinking_Pass through the Solver_Driver, respecting rlimit, seed, and the Time_Budget (Requirements 7, 8, 9).
7. **Statuses.** The Core_Analyzer assigns one Obligation_Status per (obligation, element) pair, then one Element_Status per (element, category) (Requirements 10, 11).
8. **Vacuity.** The Vacuity_Checker runs Precondition_Checks and inspects postcondition Final_Cores (Requirements 14, 15).
9. **Report.** The Report_Writer builds Rollups, the Trusted_Base_Section, and metadata, writes the Coverage_Report atomically, and prints the Terminal_Summary (Requirements 12, 13, 16, 18).

### Determinism strategy

Reproducibility (Requirement 19) is built into the pipeline, not bolted on:

- **One seed everywhere.** The Solver_Driver passes the same Solver_Seed to Z3 for every Check via `smt.random_seed`, as a plain decimal integer; it also sets `sat.random_seed` to the same value, which is harmless (Spike 3). The accepted range is 0 to 2^31 − 1, because seeds `s` and `s + 2^31` behave identically. The default seed is 0, the seed of the Normal_Verus_Run, a fixed integer never derived from time, process, or machine (Requirement 19.2).
- **Single-threaded Z3, no Z3 timeout.** Z3's `smt.threads` stays unset (1), and no Z3 `timeout` is set, because either one makes `rlimit-count` nondeterministic (Spike 3). Verus's own thread count affects neither query text nor counts, so Verus_Cov does not change it (Spike 5).
- **Resource-based limits.** Limits are in Z3 `rlimit` units from `rlimit-count` (F3), not wall-clock, so the *decisions* a run makes do not depend on machine speed (subject to OQ-8).
- **Fresh context per Check.** Before each Check the Solver_Driver sends `(reset)` and re-sends the whole labeled query, with the query at base level and never inside `push`. In Spike 3 this matched a new Z3 process exactly. A Check is then a function of the query text, enabled Labels, Resource_Limit, seed, and Z3 executable only, independent of Check order and of earlier stopped Checks.
- **Jobs (Requirement 25).** The Core_Analyzer runs obligations on `--verus-cov-jobs` workers, each with a provider forked from the run's (`SolverProvider::fork`) and so its own Z3 process; a worker takes the next obligation in ascending identifier order. Each obligation's Check_Records, statuses, divergences and Diagnostics are merged in that order, so by the point above the report does not depend on the number of Jobs. Re-sending the query is most of a Check's cost (about three quarters on a 15,000-line crate's queries, measured 2026-12-05), but sharing a context between Checks changes results (Spike 3), so Jobs, not reuse, is how a run gets faster. A Check stopped for the Time_Budget is stopped by killing the Z3 process, and that process is not reused.
- **Timing isolation.** Every wall-clock value is a Timing_Field, marked as such in the schema; two runs that differ only in the output path and that did not exhaust the Time_Budget produce reports equal as JSON after Timing_Fields are removed (Requirement 19.5, 19.6).

## Components and Interfaces

Interfaces are given as Rust trait/function signatures to fix the contracts; types are defined in [Data Models](#data-models). The core algorithm components (Core_Analyzer, Report_Writer, Report_Parser) take their inputs as plain data so they can be tested against a mock solver with no Verus or Z3 present.

### CLI

Owns process entry, argument separation, option validation, orchestration, and the final Exit_Status.

```rust
struct CliOutcome { exit_status: ExitStatus }

trait Cli {
    /// Parse argv into Verus_Cov_Options and Verus_Arguments (Req 1.1, 1.2),
    /// validate options (Req 1.4, 1.11, 8.12, 9.5, 19.7), and run the pipeline.
    fn run(&self, argv: &[OsString]) -> CliOutcome;
}

/// Pure, testable split: never depends on which options the installed Verus accepts.
fn split_arguments(argv: &[OsString]) -> Result<(VerusCovOptions, Vec<OsString>), UsageError>;
```

- Argument separation (Requirement 1.1, 1.2) is a pure function so it is unit- and property-testable without a process. It preserves Verus_Argument bytes and order exactly, and routes nothing Verus_Cov-specific to Verus. The concrete syntax (separator token vs. reserved prefix) is D-9.
- The CLI maps every outcome to an Exit_Status (Requirement 1.6–1.13) per the [Error Handling](#error-handling) table and guarantees source files are never modified (Requirement 1.8) and the report file is written atomically (Requirement 1.13).

### Verus_Driver (integration layer)

Runs Verus and yields the verification result and, on success, the per-obligation queries and spans. This is the only component that differs between the primary and fallback approaches; both implement the same trait.

```rust
enum VerusResult {
    Verified(VerifiedRun),              // obligations + source model available
    VerificationFailed(Vec<FailedObligation>),
    VerusError { stderr: Vec<u8> },     // Req 1.5: the bytes, unchanged
    CannotStartVerus { os_error: String }, // Req 1.12
}

trait VerusDriver {
    fn detect_versions(&self) -> Result<SolverVersions, PreflightError>; // Req 20.1, 20.5, 20.6
    fn run(&self, verus_args: &[OsString], cfg: &RunConfig) -> VerusResult;
}

/// Produced on a verifying crate; feeds the Trust_Mapper and Labeler.
struct VerifiedRun {
    source_model: SourceModel,          // functions, source elements, spans, trust inputs
    obligations: Vec<RawObligation>,    // goal, kind hints, owning function, baseline query
    label_only_failures: Vec<FailedObligation>, // Req 2.9: failed only in the Labelled_Run
    query_access: Box<dyn QueryAccess>, // builds Obligation_Query with a chosen Label set
}

trait QueryAccess {
    /// Hypotheses attributed to each Source_Element, and those attributed to none (Req 5.7).
    fn hypotheses(&self, ob: ObligationId) -> HypothesisMap;
    /// A solver session preloaded with Prelude + negated goal + guarded hypotheses (Req 5.3–5.5).
    fn open_session(&self, ob: ObligationId, labels: &LabelSet) -> Box<dyn SolverSession>;
}
```

- The driver adds only capture arguments, each recorded in the Coverage_Report as a Verus_Cov-added argument (D-9): `--output-json` (when absent), `--error-format=json`, and `--emit=dep-info=<private temporary path>` (the Source_File set, Spike 7). In the fallback it also adds `--log smt --log-dir <private temporary directory>`. It adds no thread, spinoff, or multiple-errors flag (Spike 5), and passes Verus the `VERUS_Z3_PATH` of the Z3 executable it checked (Spike 7).
- A goal is (query, goal label). Its Obligation_Query is the query as Verus first sent it to `check-sat`, with every other goal label of that query disabled. Recommends, expand-errors, and profile-rerun queries yield no Proof_Obligations, and neither do the goals of code that Verus generates for a standard-library `#[derive]` (Requirement 6.1). The goal label stays out of the assumptions, so it never enters an Unsat_Core (Spikes 4 and 5).
- Result classification follows Spike 4. Verified means exit code 0, parseable JSON, no error, and no VIR error. A verification failure means exit code 1 with every error diagnostic either a goal note of the classifier table or an rlimit message. Anything else is a Verus error.
- It leaves the Prelude, negated goal, and unattributed hypotheses unguarded (Requirement 5.4); if it cannot guard a hypothesis it marks the Source_Element unlabelable for that obligation and records a Diagnostic (Requirement 5.6).

### Solver_Driver

Manages the Z3 session and executes one Check at a time, returning a Check result and resource usage. It is the single place that talks to Z3.

```rust
struct CheckOutcome {
    result: CheckResult,          // Unsat{core} | Sat | Unknown | Incomplete | ResourceLimitExceeded | SolverError | Stopped
    rlimit_consumed: u64,         // from (get-info :all-statistics) rlimit-count (F3)
    duration: Duration,           // Timing_Field only
}

trait SolverSession {
    /// Initial_Check: all labels enabled, unsat-core requested (Req 7.1, 7.3).
    fn initial_check(&mut self, rlimit: Option<u64>, seed: u32) -> CheckOutcome;
    /// A check over an explicit enabled Label set under a resource limit (Req 7.4, 8.3, 8.4).
    /// Runs in a fresh solver context: `(reset)`, then the labeled query re-sent (Spike 3).
    fn check_with_labels(&mut self, enabled: &LabelSet, rlimit: u64, seed: u32) -> CheckOutcome;
    /// Cooperative stop: causes an in-flight check to return `Stopped` within 1s (Req 9.2).
    fn interrupt_handle(&self) -> InterruptHandle;
}
```

- An `unknown` answer is classified in this order. A stop requested while the Check ran makes it `Stopped`. Otherwise, when the Check had a Resource_Limit and `rlimit-count` rose by at least that limit, it is `ResourceLimitExceeded`, whatever reason Z3 gives, because Z3 4.16 reports `(incomplete quantifiers)` when the limit runs out during its final check (found by the real-Z3 tests of task 21.3). Otherwise Z3's `(get-info :reason-unknown)` decides: `"canceled"`, `"max. resource limit exceeded"`, and `"unknown"` (the set Verus accepts) mean `ResourceLimitExceeded`; `"interrupted from keyboard"` means `Stopped`; an incomplete reason (`"incomplete"`, or a reason holding `"(incomplete …)"`, such as `"(incomplete quantifiers)"` or `"smt tactic failed to show goal to be sat/unsat (incomplete quantifiers)"`, both of which Z3 4.16 gives on Verus queries) means `Incomplete`; any other reason means `Unknown`. `Incomplete` is Z3 giving up without refuting the query, which Verus reports as a failure of the goal just as it does `sat`; Verus runs Z3 with model-based quantifier instantiation off, so on real queries a Shrink_Check that does not return unsat almost always returns `Incomplete` and almost never `Sat` (OQ-9; spikes/DECISIONS.md, 2026-12-04). `Stopped` is a Verus_Cov-side stop, never a Z3 verdict (Requirement 21.3).
- The Resource_Limit is sent as `(set-option :rlimit N)` immediately before `check-sat-assuming`, and `(set-option :rlimit 0)` immediately after Z3 answers, so no limit is in force during `push`, `pop`, or `assert` (Spike 2). N counts from the start of the command, not from the session total. A computed limit is never 0, which Z3 reads as unlimited: the Minimum_Resource_Limit guarantees this, and "no limit" is `None`. Nor is it above the Maximum_Resource_Limit, 2^32 - 1: Z3's `rlimit` is 32-bit and takes a larger value modulo 2^32, so the computed limits are capped and the session refuses a larger one as solver_error. The unsat core Z3 returns also names the query's `:named` assertions (the Verus prelude has one, `prelude_axiom_array_index`); they are asserted in every Check, so the session keeps only the core's enabled Labels.
- Consumption is the difference of two `rlimit-count` readings taken immediately before and after `check-sat-assuming`. The Baseline_Cost is the labeled per-goal Initial_Check's consumption (Requirement 7.3), never the unlabeled Verus query's. A Check that hits its limit has consumed exactly the limit.

### Trust_Mapper

Classifies functions and Source_Elements from source syntax and attributes only, before any Check (Requirement 3.2). Pure with respect to Check results.

```rust
struct TrustMap {                       // plain data in verus-cov-model::source
    functions: BTreeMap<FunctionId, FunctionTrust>, // class, Missing_Ensures_Flag, Trusted_Base reasons (Req 3, 4, 13.1)
    elements: BTreeMap<ElementId, ElementTrust>,    // Checked | Trusted | Not_Verified, excluded_by_arguments (Req 3.8–3.11)
    trusted_items: Vec<SourceTrustedItem>,          // Req 3.17
    notes: Vec<TrustNote>,              // become Diagnostics: unsupported_feature, spec_alias, trait not located (Req 3.12, 3.14, 3.16, 4.4)
}

trait TrustMapper {
    fn classify(&self, source: &SourceModel, verus_args: &VerusArgs) -> TrustMap;
}
```

- Function_Class is one of Verified, External_Body, External, Contains_Assume (Requirement 3.3–3.6, 3.15). It is found from a `verus_syn` parse of each Source_File (upstream `syn` for file structure where the Verus grammar rejects plain Rust), cfg evaluation, Verus's rules from `rust_verify/src/external.rs`, and the post-expansion assume and admit sites from the Verus front end (Requirement 3.2; Spike 7). The Source_File set comes from rustc dep-info.
- The ExclusionSet is computed from the Verus_Arguments by the rules of `user_filter.rs` (`--verify-module`, `--verify-only-module`, `--verify-root`, `--verify-function`, `--no-verify`), never from `--output-json`.
- The Trust_Mapper also records Trusted_Items (Requirement 3.17) and spec_alias Diagnostics (Requirement 3.16).
- Unknown Verus attributes and uninspectable constructs (e.g. opaque macro invocations) add the function to the Trusted_Base and record an Unsupported_Feature Diagnostic (Requirement 3.12, 3.14).
- Missing_Ensures_Flag logic follows Requirement 4, including the `trait_spec_unknown` case when a trait method declaration cannot be located in the Target_Crate.

### Labeler

Attaches one Label per Source_Element per Obligation_Query and guards that element's hypotheses (Requirement 5). In the primary approach it operates at the AIR level inside the Verus_Driver; its contract is stated independently so it can be mocked.

```rust
struct LabeledQuery {
    labels: HashMap<ElementId, Label>,     // one per labeled element (Req 5.2)
    unlabelable: HashSet<ElementId>,       // Req 5.6
    unattributed_hypotheses: usize,        // Req 5.7
}

trait Labeler {
    fn label(&self, ob: ObligationId, hyps: &HypothesisMap) -> LabeledQuery;
}
```

- Guarantees the labeling-preservation invariant (Requirement 5.5): with all Labels enabled the query is logically equivalent to the unlabeled query; disabling a Label is equisatisfiable with removing that element's hypotheses (Requirement 5.3).

### Core_Analyzer

The heart of the tool. Given labeled obligations and a solver, it runs the checks, applies the shrinking algorithm, and assigns statuses. Pure over the `SolverSession` abstraction, so it is tested with a mock solver.

```rust
trait CoreAnalyzer {
    fn analyze(
        &self,
        obligations: &[LabeledObligation],
        solver: &mut dyn SolverProvider, // opens one SolverSession per obligation
        cfg: &RunConfig,                 // cost multiplier, shrinking on/off, time budget, seed
        budget: &mut TimeBudget,
    ) -> AnalysisResult;                 // obligation statuses, element statuses, check records, cores
}
```

The algorithms are specified in [Core Algorithms](#core-algorithms).

### Vacuity_Checker

Runs one Precondition_Check per selected function and inspects postcondition Final_Cores for body-independence (Requirements 14, 15). Changes no status.

```rust
trait VacuityChecker {
    fn check_preconditions(&self, funcs: &[FunctionInfo], qa: &dyn QueryAccess,
                           solver: &mut dyn SolverProvider, cfg: &RunConfig) -> Vec<PreconditionResult>;
    fn check_body_independence(&self, postconditions: &[ObligationAnalysis]) -> Vec<VacuityWarning>;
}
```

- Precondition_Check query asserts only the function's requires clauses (written and trait-inherited), the parameter type constraints, and the Prelude (Requirement 14.1); it runs outside the Time_Budget under the function's largest normal resource limit (Requirement 14.2).
- Body-independence is a pure function of the Final_Core and the Obligation_Query's labelability (Requirement 15), so it is unit-testable. A function that Verus checks in bit-vector mode (`SourceFunction::bit_vector`) is exempt: Verus never uses its body (Requirement 15.8).

### Report_Writer

Builds Rollups and the Trusted_Base_Section, serializes the Coverage_Report, validates it against the JSON Schema in tests, writes it atomically, and prints the Terminal_Summary. Pure from data model to JSON.

```rust
trait ReportWriter {
    fn build(&self, analysis: &AnalysisResult, trust: &TrustMap,
             warnings: &[VacuityWarning], meta: &RunMetadata) -> CoverageReport;
    fn write_atomic(&self, report: &CoverageReport, path: &Path) -> Result<(), ReportWriteError>; // Req 1.13
    fn terminal_summary(&self, report: &CoverageReport) -> String; // Req 18
}
```

- Atomic write: serialize to a temporary file in the destination directory, then rename over the target, so a failed run leaves the prior file byte-for-byte or absent (Requirement 1.13). If the output path names a source file, refuse (Requirement 1.9).

### Report_Parser

Reads a Coverage_Report into the same data model the Report_Writer serializes. Its correctness is the report round-trip (Requirement 16.11, 16.12).

```rust
trait ReportParser {
    fn parse(&self, bytes: &[u8]) -> Result<CoverageReport, ParseError>; // Req 16.11, 16.15
}
```

- Validates UTF-8, presence of a known Schema_Version, schema conformance, and identifier integrity (Requirement 16.15); on any failure it returns an error naming one failing condition and produces no value.

## Data Models

Types are shown as Rust with the JSON shape they serialize to. All enums serialize as lower-snake-case strings. Every array has a documented sort key (Requirement 16.10). Maps are `BTreeMap`s keyed by a unit-variant enum, which serde_json writes as a string key in a fixed order; no map has a tuple or struct key, which JSON object keys cannot hold. `Option<T>` fields serialize to `null` exactly in the cases Requirement 16.14 lists, with one exception: the sections that exist for only one Result_Status (marked below) are omitted from the JSON, not written as `null`, with `#[serde(skip_serializing_if = "Option::is_none")]` (Requirement 16.13). `f64` fields (Coverage_Ratio, Cost_Multiplier, seconds) round-trip exactly because `serde_json` is built with its `float_roundtrip` feature (Requirement 16.12).

### Identifiers and spans

```rust
struct FunctionId(String);  // stable within one report (Req 16.9)
struct ElementId(String);
struct ObligationId(String);
struct CheckId(String);
struct Label(String);       // SMT Boolean const name, e.g. a %%location_label%% analogue (F4)

struct SourceSpan {
    file: String,           // relative to Target_Crate_Root, '/' separators, no '.'/'..' (Req 17.2)
    start_line: u32, start_col: u32,  // 1-based; end exclusive (Req 17.1, D-17)
    end_line: u32, end_col: u32,
}

enum SpanMark { Direct, MacroInvocationSite, Unmapped } // Req 17.4–17.6
```

### Source structure and trust

```rust
enum FunctionClass { Verified, ExternalBody, External, ContainsAssume } // Req 3

enum ElementKind { ExecStatement, ProofStatement, RequiresClause, EnsuresClause, LoopInvariantClause, DecreasesClause } // Req 5.9

enum TrustClass { Checked, Trusted, NotVerified } // Req 3.10

enum FlagReason { NoEnsures, TraitSpecUnknown } // Req 4

struct FunctionInfo {
    id: FunctionId, rust_path: String, class: FunctionClass,
    span: Option<SourceSpan>, span_mark: SpanMark,
    missing_ensures: bool, flag_reason: Option<FlagReason>, // Req 4.3, 16.14
}

struct SourceElement {
    id: ElementId, kind: ElementKind, owning_function: Option<FunctionId>, // null if unknown (Req 17.6)
    span: Option<SourceSpan>, span_mark: SpanMark, trust: TrustClass,
    definition_span: Option<SourceSpan>, // span inside a macro_rules definition (Req 17.4); null otherwise (Req 16.14)
}

enum TrustedItemKind { Constant, Datatype, TypeSpecification } // Req 3.17

struct TrustedItem {
    rust_path: String, kind: TrustedItemKind,
    span: Option<SourceSpan>, span_mark: SpanMark, // Req 13.6, 16.14
}
```

### Obligations, checks, cores

```rust
enum ObligationKind { Postcondition, Assertion, LoopInvariant, CalleePrecondition,
                      ArithmeticOverflow, DivisionByZero, Bounds, Termination, Unclassified } // Req 6.2

enum ObligationCategory { Spec, Safety, Unclassified } // Req 6.3, 6.4

enum CheckResult { Unsat, Sat, Unknown, Incomplete, ResourceLimitExceeded, SolverError, Stopped } // glossary Check

struct CheckRecord {
    id: CheckId,
    kind: CheckKind,                    // Initial | Confirmation | Shrink | Precondition
    obligation: Option<ObligationId>,   // null for a Precondition_Check (Req 14.7, 16.14)
    function: Option<FunctionId>,       // set for a Precondition_Check, null otherwise (Req 16.14)
    enabled_labels: Vec<ElementId>,     // elements whose Labels were enabled (Req 16.7)
    result: CheckResult,
    resource_limit: Option<u64>,        // rlimit units; null when the Check ran without a limit (Req 7.2, 16.14, 19.4)
    resources_consumed: u64,            // rlimit-count delta (F3, Req 19.4)
    duration_ms: u64,                   // Timing_Field (Req 19.6)
}

struct ProofObligation {
    id: ObligationId, kind: ObligationKind, category: ObligationCategory,
    owning_function: Option<FunctionId>, goal_span: Option<SourceSpan>, goal_span_mark: SpanMark,
    goal_definition_span: Option<SourceSpan>, // span inside a macro_rules definition (Req 17.4); null otherwise (Req 16.14)
    pointer_width: Option<u8>,          // 32 or 64 for a goal Verus checks once per width; null otherwise (Req 6.1, 16.14)
    initial_check: Option<CheckResult>, // null if not run (Req 16.14)
    baseline_cost: Option<u64>,         // null if Initial_Check not unsat (Req 16.14)
    initial_core: Option<Vec<ElementId>>,
    confirmation_check: Option<CheckResult>,
    final_core: Option<Vec<ElementId>>, // null when undefined (Req 16.14)
    unattributed_hypotheses: usize,
}

struct InstrumentationDivergence { // Req 7.6
    obligation: ObligationId, initial_check_result: CheckResult, initial_check: CheckId,
}

struct FailedObligation {          // Req 2.3, 2.6
    span: Option<SourceSpan>, span_mark: SpanMark,
    definition_span: Option<SourceSpan>, // as for goal_definition_span (Req 17.4)
    message: String,               // Verus's error text, unchanged
    verus_order: u32,              // tie-break among null spans
}
```

### Statuses

```rust
enum StatusReason { Unknown, ResourceLimitExceeded, SolverError, BudgetExhausted,
    ShrinkingDisabled, CoreNotConfirmed, InstrumentationDivergence, Unlabelable,
    UnattributedHypothesis, UnsupportedFeature, NoHypothesisOccurrence, ExcludedByArguments } // Req 10.6, glossary

enum ObligationStatus { Necessary, Redundant, Assumed { reason: StatusReason }, Unused } // Req 10

enum ElementStatus {
    Necessary, Redundant, Assumed { reason: StatusReason }, Unused { reason: Option<StatusReason> },
    Trusted, NotVerified { reason: Option<StatusReason> },
} // Req 11

struct ObligationStatusEntry {
    element: ElementId, obligation: ObligationId, status: ObligationStatus,
    supporting_check: Option<CheckId>, // Req 10.7, 10.8, 10.9, 21.1; null exactly where Req 10.9 records none (Req 16.14)
}

struct ElementStatusEntry {
    element: ElementId, category: ObligationCategory, status: ElementStatus,
}
```

### Report, rollups, trusted base, vacuity

```rust
enum ResultStatus { Verified, VerificationFailed } // Req 16.2

struct CoverageReport {
    schema_version: String,             // MAJOR.MINOR.PATCH (Req 16.2)
    result_status: ResultStatus,
    column_unit: ColumnUnit,            // Req 17.3, D-5
    target_crate_root: String,          // absolute (Req 17.8)
    over_approximation_notes: OverApproxNotes, // Req 21.4, 21.5, 21.7
    run_metadata: RunMetadata,          // Req 19.3
    diagnostics: Vec<Diagnostic>,       // Req 16.6, 20.3
    trusted_base: TrustedBaseSection,   // Req 13
    functions: Vec<FunctionInfo>,       // Req 16.6
    source_elements: Vec<SourceElement>,// Req 16.6
    // present only when result_status == verified; omitted, not null, otherwise (Req 16.13):
    obligations: Option<Vec<ProofObligation>>,
    instrumentation_divergences: Option<Vec<InstrumentationDivergence>>,
    check_records: Option<Vec<CheckRecord>>,
    element_statuses: Option<Vec<ElementStatusEntry>>,
    obligation_statuses: Option<Vec<ObligationStatusEntry>>,
    rollups: Option<Rollups>,
    vacuity_warnings: Option<Vec<VacuityWarning>>,
    precondition_satisfiability: Option<Vec<PreconditionResult>>,
    // present only when result_status == verification_failed; omitted otherwise (Req 2.3, 16.13):
    failed_obligations: Option<Vec<FailedObligation>>,
}

enum TimeBudgetSetting {       // Req 19.3: the same in two runs with the same options
    Seconds { seconds: f64 },  // supplied, or an absolute Default_Settings value; serialized with a "kind" tag
    DerivedFromVerusTime { multiple: f64, cap_seconds: f64 }, // the Default_Settings rule (D-2)
}

struct RunMetadata {           // Req 19.3
    verus_version: String, z3_version: String, verus_cov_version: String,
    z3_sha256: String,                    // the Z3 executable used in the run (Req 19.3)
    platform_os: String, platform_arch: String, // e.g. "macos", "aarch64" (Req 19.3)
    verus_arguments: Vec<RecordedArgument>,       // the user's, in order (Req 19.3); a string, or {"non_utf8_hex": ..} for an argument that is not UTF-8
    added_verus_arguments: Vec<RecordedArgument>, // the flags Verus_Cov appends (Spike 5), kept apart; temporary paths written as "<temporary path>" (Req 19.5)
    solver_seed: u32, cost_multiplier: f64, shrinking_enabled: bool,
    time_budget_setting: TimeBudgetSetting, // not a Timing_Field (Req 19.6)
    time_budget_in_effect_seconds: f64,     // Timing_Field (Req 19.8)
    time_budget_exhausted: bool,
    budget_exhausted_status_count: usize, // Req 9.4
    // Timing_Fields (Req 22.2, 22.3, 22.4):
    verus_wall_ms: u64, total_run_ms: u64,
    sum_initial_ms: u64, sum_confirmation_ms: u64, sum_shrink_ms: u64, sum_precondition_ms: u64,
}

struct Rollups {                          // Req 12.1
    functions: Vec<FunctionRollup>,       // sort key: function id
    modules: Vec<ModuleRollup>,           // sort key: module path; includes modules with no functions
    target_crate: CrateRollup,
}

struct FunctionRollup { function: FunctionId, rust_path: String, span: Option<SourceSpan>, counts: RollupCounts } // Req 12.10
struct ModuleRollup   { module_path: String, counts: RollupCounts }

struct CrateRollup {
    crate_name: String,
    counts: RollupCounts,
    // correction term of the aggregation invariant: unmapped elements with an unknown
    // enclosing function, per category (Req 12.7, 17.10)
    unknown_function_elements: BTreeMap<ObligationCategory, StatusCounts>,
    diagnostic_kind_counts: BTreeMap<DiagnosticKind, usize>, // every documented kind, 0 included (Req 20.4)
}

struct RollupCounts {                     // the part every scope shares
    element_count: usize,
    per_category: BTreeMap<ObligationCategory, CategoryCounts>, // all three keys always present (Req 6.6, 12.3)
    obligation_kind_counts: BTreeMap<ObligationKind, usize>,    // all nine keys, 0 included (Req 12.5)
    vacuity_warning_counts: BTreeMap<VacuityKind, usize>,       // Req 12.5
    missing_ensures_count: usize,                              // Req 12.5
    unmapped_element_count: usize,                             // excludes macro_invocation_site (Req 12.5)
}

struct CategoryCounts {
    obligation_kind_counts: BTreeMap<ObligationKind, usize>,  // Proof_Obligations of this category per kind (Req 6.6)
    statuses: StatusCounts,
    assumed_reason_counts: BTreeMap<StatusReason, usize>,     // reasons that occur on an Assumed_Necessary Element_Status (Req 12.5)
    coverage_ratio: Option<f64>,                              // null when denominator 0 (Req 12.4, 16.14)
}

struct StatusCounts {
    necessary: usize, redundant: usize, assumed_necessary: usize,
    unused: usize, trusted: usize, not_verified: usize, // six Element_Statuses (Req 12.3, 12.6)
}
```

The six-status counts obey the count invariant (sum equals the scope's element count, Requirement 12.6) and the aggregation invariant (Requirement 12.7); Coverage_Ratio is Covered/(Covered+Not_Covered) excluding Trusted and Not_Verified (glossary). A `Diagnostic` carries a `DiagnosticKind` (a closed enum documented in the schema), a non-empty message, and a `span: Option<SourceSpan>` that is null exactly when its cause has no Source_Span (Requirement 20.3, 16.14). `OverApproxNotes` carries the fixed per-schema statements of Requirements 21.4, 21.5, 21.7. The Diagnostic kinds are `unsupported_feature` (Requirements 3.12, 3.14, 5.6, 6.5, 11.7), `spec_alias` (3.16), `trait_declaration_not_located` (4.4), `unmapped_element` (17.6), `discarded_span` (17.9), `precondition_check_not_possible` (14.6) and `body_independence_check_not_possible` (15.5, 15.6). A `VacuityWarning` is tagged by `kind`; an unsatisfiable_preconditions warning holds the function, the requires-clause spans and the Precondition_Check, and a body_independent_postcondition warning holds the obligation, owning function, goal span, detail (`prelude_only` or `requires_only`), the requires clauses as element and span, and the unsat Check. A `PreconditionResult` is written flat as `function`, `satisfiability`, `reason` (unknown only) and `check` (all but not_checked); absent detail is omitted rather than null, because Requirement 16.14 does not list it. The Timing_Fields are listed once, as JSON Pointers, in `report::TIMING_FIELDS`. `TrustedBaseSection` holds the function list, counts, source-line counts, the Trusted element list, and the Trusted_Item list of Requirement 13. The JSON Schema document (one per Schema_Version) states, for every field, the JSON type, a description, nullability, enum values, each array's sort key, and which fields are Timing_Fields (Requirements 16.3, 19.6).

### Schema versioning

Breaking changes (removing/renaming a field, changing a type or meaning, making an optional field required, removing an enum value) bump MAJOR and reset MINOR/PATCH to 0 (Requirement 16.5). Additive changes and the policy for which versions the Report_Parser must read are D-23; the design keeps the requirement's rule and leaves the additive-vs-minor choice to the user. Current practice: an added field bumps MINOR (2.1.0 added the Goal_Element definition spans), and so does a rule that accepts more values (2.2.0 lets `final_core` be an array when the Confirmation_Check was not unsat, for the Fallback_Pass of Requirement 8.15); every published document stays registered, and the Report_Parser reads every registered version.

## Core Algorithms

These run inside the Core_Analyzer over the `SolverSession` abstraction. They contain the soundness-critical logic and are written as pure state machines so a mock solver can drive every branch. Cumulative shrinking (D-1) is the chosen reading throughout.

### Per-obligation analysis

For each Proof_Obligation whose owning function is not excluded by the Verus_Arguments (Requirement 6.1), and that is not a function subject to Requirement 11.7 (unsupported construct):

1. **Initial_Check** (Requirement 7.1–7.3; the plain retry of 7.11 is inside the session, `z3_session.rs`: a result of sat, unknown or incomplete is tried once more without unsat cores and with the Labels defined true, and on unsat the session answers unsat with every Label as the core and poses every later Check of the obligation that way; `SolverSession::core_is_every_label` then makes the Shrinking_Pass group as in 8.16). Open the session, enable all Labels, request the unsat core, run under the obligation's normal resource limit (equal to the Normal_Verus_Run limit for that query; unlimited if none). If the result is not `Unsat`, record an Instrumentation_Divergence (Requirement 7.6), mark every labeled/unlabelable element of this obligation `Assumed_Necessary(instrumentation_divergence)`, and skip the Confirmation_Check and Shrinking_Pass (Requirement 7.9). On `Unsat`, record the returned core as the Initial_Core (possibly empty) and the consumption as the Baseline_Cost.
2. **Confirmation_Check** (Requirement 7.4). Enable only the Initial_Core Labels, under `ceil(cost_multiplier × baseline_cost)`. If the result is not `Unsat` and shrinking is disabled, mark every labeled/unlabelable element `Assumed_Necessary(core_not_confirmed)` and leave the Final_Core undefined (Requirement 7.5, 7.8). If shrinking is enabled, defer the obligation to the Fallback_Pass.
3. **Shrinking_Pass** (Requirements 8, 9), only if enabled and the Confirmation_Check returned `Unsat`.
4. **Fallback_Pass** (Requirement 8.15), in a second round after every other obligation has ended: the same Shrinking_Pass with `working_core := every Label of the query`, on a reopened session of the query. The Initial_Check is the unsat Check with all those Labels enabled, so it backs the joint-removal invariant when no Shrink_Check drops a Label. No element gets Unused. The pass runs last because its cores are the largest, so it spends what is left of the Time_Budget. *Changed 2026-12-05: Fallback_Pass, Requirement 8.15.* The Labels outside Z3's unconfirmed core go first and are removed in groups (Requirement 8.16): the group starts at one Label, doubles after an unsat Shrink_Check and halves after any other; an unsat group Check is the Shrink_Check of each of its Labels, a failed group of two or more settles nothing, and the group that would leave exactly the unconfirmed core is skipped (the Confirmation_Check was that Check). The Labels of the core follow one at a time. `ShrinkInput::unconfirmed_core` carries the core; it is `None` in a regular Shrinking_Pass, which is unchanged: on the recorded runs of two crates, groups in the regular pass cost 5 to 12 % more Checks, and in the Fallback_Passes 70 to 78 % fewer. *Added 2026-12-05.*
5. **External_Pass** (Requirement 27), in a third round after every Fallback_Pass, only when the sidecar lists External_Elements (`VERUS_COV_TRACK`). For each obligation with a Final_Core whose query holds External_Element Labels, on a session of `QueryRef::ExternalUse` (the Obligation_Query with those Labels as Labels; in every other query they are asserted): enable the Final_Core, disable every External_Element Label; unsat makes all of them Unused for the obligation. Otherwise a Check of the whole query for Z3's core and a Check of the Final_Core with the core's External_Elements: if that one is unsat, the External_Elements outside the core are Unused too (the query holds the clauses of functions the proof never calls; without this step each came out Redundant, as the fixture showed). Then one Check per External_Element left, in identifier order, cumulative as in the Shrinking_Pass: unsat is Redundant, sat or incomplete Necessary, anything else Assumed. The Checks count against the Time_Budget and the Check_Limit as Shrink_Checks; their Check_Records (`check:external:<obligation>:<n>`) and the statuses go to the External_Uses file (`verus_cov_model::external::ExternalUses`, written beside the Coverage_Report by the pipeline), never to the Coverage_Report, whose schema is unchanged. `verus-cov-core/src/external.rs` holds the pass, `verus-cov-cli/src/workspace.rs` the join of the files of a workspace into a Workspace_Summary. *Added 2026-12-05.*

Initial_Checks and Confirmation_Checks always run and are excluded from the Time_Budget (Requirement 7.10). One Check_Record is stored per Check regardless of result (Requirement 7.7, 8.9).

### Shrinking_Pass (cumulative, bounded)

```
working_core := initial_core                      # Req 8 glossary Working_Core
sort labels of initial_core by (span order, then element id)   # Req 8.2, D-17
for L in sorted labels:
    if time_budget.exhausted():                   # Req 9.2, 9.7
        break                                     # remaining labels -> budget_exhausted (Req 9.3)
    enabled := working_core \ {L}                 # disable exactly L, keep the rest (Req 8.3)
    outcome := session.check_with_labels(enabled, ceil(cost_multiplier*baseline), seed)  # Req 8.4
    record Check_Record(outcome)                  # Req 8.9
    match outcome.result:
        Unsat:                                    # whatever core Z3 returns
            working_core.remove(L)                # remove only L (Req 8.5)
            status[L] := Redundant                # unless Req 10.5 replaces it
            # a returned core that omits other enabled Labels removes none of
            # them and assigns them no status (Req 8.6, 8.10)
        Sat | Incomplete:
            status[L] := Necessary                # Req 8.7; keep L
        Unknown | ResourceLimitExceeded | SolverError:
            status[L] := Assumed_Necessary(result)# Req 8.8; keep L
        Stopped:                                   # budget cut mid-check (Req 9.2)
            status[L] := Assumed_Necessary(budget_exhausted)  # Req 9.3, 21.3
final_core := working_core                        # Req 8.10 shrinking invariant
```

Properties this guarantees:

- At most one Shrink_Check per Initial_Core Label, no reruns, none for Labels outside the Initial_Core; an empty Initial_Core runs no Shrink_Check (Requirement 8.13).
- Final_Core = Initial_Core minus the Labels whose Shrink_Check returned `Unsat` (the shrinking invariant, Requirement 8.10), and there is always a stored unsat Check_Record whose enabled Labels equal the Final_Core — the Confirmation_Check if no Shrink_Check dropped a Label, else the last dropping Shrink_Check (the joint-removal invariant, Requirement 8.11).
- `Stopped` is never evidence for Redundant/Unused (Requirement 21.3); it yields `budget_exhausted`.

The Time_Budget is the busy time of the Shrinking_Pass across the run: the wall-clock time during which at least one Shrink_Check is in progress, which with one Job is the sum of Shrink_Check durations (Requirement 9.2, D-2; changed 2026-12-05 for Requirement 25). When exhausted, in-flight checks are interrupted within 1 second and recorded `Stopped`; no further Shrink_Check starts (Requirement 9.7); statuses already assigned from completed Shrink_Checks are kept (Requirement 9.8). If shrinking is disabled, no Shrink_Check runs and every Initial_Core element is `Assumed_Necessary(shrinking_disabled)` (Requirement 9.1, 9.6).

### Obligation_Status assignment (Requirement 10.2 precedence)

For each (obligation, element) pair where the element has a Label or is unlabelable in that obligation's query, apply the first matching condition, then the Unattributed_Hypothesis override. The order is soundness-critical (D-14): conditions (a)–(d) must precede any rule that can yield Redundant or Unused.

```
fn obligation_status(ob, e):
    if ob.function subject to Req 11.7:  return Assumed(unsupported_feature)     # (a)
    if e unlabelable in ob:              return Assumed(unlabelable)             # (b) Req 10.4
    if ob.initial_check != Unsat:        return Assumed(instrumentation_divergence) # (c) Req 7.6
    if ob.confirmation_check != Unsat and shrinking_disabled:
                                         return Assumed(core_not_confirmed)      # (d) Req 7.5
    if ob.confirmation_check == Unsat and label(e) not in ob.initial_core:
                                         return Unused                          # (e) Req 10.3
    # a Fallback_Pass (Req 8.15) processed every Label: fall through to (g)/(h)
    if shrinking_disabled:               return Assumed(shrinking_disabled)     # (f) Req 9.1
    if shrink_check(e) completed:                                               # (g)
        return match result: Unsat->Redundant, Sat|Incomplete->Necessary,
                             Unknown|ResourceLimit|SolverError->Assumed(result)
    return Assumed(budget_exhausted)                                            # (h) Req 9.3
    # then, if ob has >= 1 Unattributed_Hypothesis (Req 10.5):
    #   replace Redundant/Unused with Assumed(unattributed_hypothesis);
    #   leave Necessary and Assumed unchanged
```

Supporting Check_Record ids are recorded per Requirement 10.7–10.9 and 21.1: Redundant points at the dropping Shrink_Check, Unused at the Confirmation_Check, Necessary and solver-reason Assumed at the disabling Shrink_Check, instrumentation_divergence at the Initial_Check, core_not_confirmed at the Confirmation_Check, unattributed_hypothesis at the pre-replacement Check, and none for unsupported_feature/unlabelable/shrinking_disabled/budget_exhausted. Elements with Trust_Class Trusted or Not_Verified get Obligation_Statuses by the same rules (Requirement 10.10).

### Element_Status aggregation (Requirement 11)

For each Source_Element and each of the three Obligation_Categories:

1. If Trust_Class is Trusted → `Trusted` (Requirement 11.5); if Not_Verified → `NotVerified` with `excluded_by_arguments` when the Trust_Mapper set it, else no reason (Requirement 11.6).
2. Otherwise (Checked), if the element has at least one Obligation_Status for that category, take the first in the order Necessary, Assumed_Necessary, Redundant, Unused (Requirement 11.2). When the result is Assumed_Necessary, its Status_Reason is the first in the precedence `unsupported_feature, instrumentation_divergence, unattributed_hypothesis, unlabelable, core_not_confirmed, solver_error, unknown, resource_limit_exceeded, budget_exhausted, shrinking_disabled` found among the element's Assumed_Necessary Obligation_Statuses (Requirement 11.8).
3. If the element has no Necessary or Assumed_Necessary Obligation_Status for the category (whether it has Redundant/Unused statuses or none at all), apply the first override that holds:
   - Requirement 11.4: an obligation of the category has an Unattributed_Hypothesis, counting the obligations that Requirement 11.9 treats as having one → `Assumed(unattributed_hypothesis)`.
   - Requirement 11.11: an obligation of the category is subject to Requirement 11.7 → `Assumed(unsupported_feature)`.
4. Otherwise, if the element has no Obligation_Status for the category → `Unused(no_hypothesis_occurrence)` (Requirement 11.3). The conditions of Requirement 11.3 hold here because neither override in step 3 applied: every obligation of the category has zero Unattributed_Hypotheses and is not subject to Requirement 11.7.

A non-`Unsat` Initial_Check promotes nothing beyond its own query. Requirement 7.6 already gives every element labelled there `Assumed(instrumentation_divergence)` for that obligation, and an element with no Hypothesis in the query is not among the facts its proof can use. Until 2026-12-04 such an Initial_Check promoted every element of its category; on a 4,000-element generator crate one `incomplete` Initial_Check masked 697 elements that way (DECISIONS.md). An obligation whose query cannot be obtained has no known Hypotheses at all, so Requirement 11.9 counts it as having an Unattributed_Hypothesis, and step 3 keeps its whole category from Redundant and Unused.

The element-soundness invariant (Requirement 11.10) falls out: an Element_Status of Redundant or Unused is assigned only when every Obligation_Status of that element for the category is Redundant/Unused and every obligation of the category is not subject to Requirement 11.7 and has zero Unattributed_Hypotheses (11.9 included).

### Rollups

Rollups are a pure fold over Source_Elements and their Element_Statuses (Requirement 12). One Rollup per function, per module (functions defined directly in it, excluding submodules), and one for the crate. The crate Rollup equals the sum over module Rollups plus the correction term for unmapped elements whose enclosing function is unknown (the aggregation invariant, Requirement 12.7, 17.10). Unmapped elements with a known enclosing function are counted in that function's, its module's, and the crate's Rollups (Requirement 17.7). Coverage_Ratio is null when the Covered+Not_Covered denominator is zero (Requirement 12.4).

### Span selection (Requirement 17)

For each Source_Element and Goal_Element, choose the Source_Span and Span_Mark: an element from a macro_rules expansion → the outermost macro_rules invocation site as `macro_invocation_site`, with the span in the definition kept as `definition_span` (Requirement 17.4); otherwise a span in a Source_File → `direct`; else the innermost macro invocation site in a Source_File → `macro_invocation_site`; else `null` and `unmapped` with a Diagnostic (Requirement 17.4–17.6). A span naming an unreadable file or out-of-range line/column is discarded with a Diagnostic and treated as absent (Requirement 17.9). Paths are made relative to the Target_Crate_Root with `/` separators and no `.`/`..` (Requirement 17.2); the column unit is recorded (Requirement 17.3, D-5).

## Correctness Properties

*A property is a characteristic or behavior that should hold true across all valid executions of a system — essentially, a formal statement about what the system should do. Properties serve as the bridge between human-readable specifications and machine-verifiable correctness guarantees.*

The core algorithms are pure over a **mock solver oracle**: a `SolverProvider` that returns scripted `CheckResult`, unsat core, and resource values for each enabled Label set. This lets every property below run with no Verus and no Z3. Generators referenced:

- **G-argv**: random argument vectors of `OsString` tokens, including spaces, quotes, shell metacharacters, option names, and the separator/escape.
- **G-source**: synthetic source models — functions with random attributes, bodies containing `assume`/`admit` at varied nesting, trait linkage, requires/ensures/invariant clauses, and spans (including null and macro-origin).
- **G-obligation**: obligations with a kind, owning function, category, an Initial_Core as a Label subset, and an attributed/unlabelable/unattributed classification per element.
- **G-oracle**: a scripted mock solver mapping each enabled Label set to a `CheckResult` (+ core + resources + duration), including `Sat`, `Unsat`, `Unknown`, `Incomplete`, `ResourceLimitExceeded`, `SolverError`, and `Stopped`.
- **G-propquery**: random propositional queries where hypotheses are boolean formulas, so "disable a Label" can be compared to "remove the hypotheses" with a real SAT check.
- **G-report**: arbitrary valid coverage data models for both Result_Status values.

### Property 1: CLI argument pass-through is an order-preserving, byte-exact partition

*For all* argument vectors, `split_arguments` routes each token to exactly one of Verus_Cov_Options or Verus_Arguments; the resulting Verus_Arguments are a byte-identical, order-preserving subsequence of the input with each Verus-routed token appearing exactly once, and no Verus_Cov_Option token appears among them; and after the documented separator/escape, any token (including a Verus_Cov_Option name) can be forced into the Verus_Arguments.

**Validates: Requirements 1.1, 1.2**

### Property 2: Verus_Cov_Option value validation accepts exactly the documented sets

*For all* option values, the validator accepts a value if and only if it is within the documented set for that option (Shrinking_Pass enabled/disabled, finite Cost_Multiplier > 0, positive Time_Budget duration, Solver_Seed integer in [0, 2147483647], non-empty report path).

**Validates: Requirements 1.11, 8.12, 9.5, 19.7**

### Property 3: Exit_Status to exit-code mapping is injective and in range

*For all* Exit_Status values, Success maps to code 0 and every other status maps to a distinct code in 1..=125; the mapping is injective.

**Validates: Requirements 1.7**

### Property 4: A verified, written run yields Success regardless of report contents

*For all* completed analyses of a verifying crate whose report was written, the CLI returns the Success Exit_Status no matter how many Diagnostics, Vacuity_Warnings, Instrumentation_Divergences, or Assumed_Necessary statuses occur, the Coverage_Ratio values, or whether the Time_Budget was exhausted.

**Validates: Requirements 1.6**

### Property 5: Report write is atomic

*For all* interruption points of the write procedure, the file at the report output path is either exactly its pre-run bytes (or absent if none existed) or the complete new Coverage_Report, never a partial document.

**Validates: Requirements 1.13, 2.8**

### Property 6: Failed_Obligation ordering is the specified total order with nulls last

*For all* sets of Failed_Obligations, the Report_Writer orders them by file path, then start line, start column, end line, end column, placing null-span obligations last in their original Verus order, and the output is a stable permutation of the input listing each obligation exactly once with its message preserved.

**Validates: Requirements 2.3, 2.6**

### Property 7: Every function gets exactly one Function_Class, independent of options and checks

*For all* synthetic source models and all Verus_Cov_Option values, the Trust_Mapper assigns each function exactly one Function_Class determined only by syntax and attributes, identical across option values and never dependent on any Check result.

**Validates: Requirements 3.1, 3.2**

### Property 8: Function_Class matches the syntactic rule

*For all* functions, the assigned Function_Class is External when marked external, else External_Body when marked external_body, else Contains_Assume when an `assume`/`admit` occurs at the counted nesting depths, else Verified.

**Validates: Requirements 3.3, 3.4, 3.5, 3.6**

### Property 9: Every Source_Element gets exactly one Trust_Class

*For all* source models, each Source_Element has exactly one Trust_Class, equal to Not_Verified for External functions, External_Body bodies and decreases clauses, and excluded functions (with excluded_by_arguments where applicable), Trusted for assume/admit in Contains_Assume functions and External_Body spec clauses, and Checked otherwise.

**Validates: Requirements 3.8, 3.9, 3.10, 3.11, 3.13**

### Property 10: Missing_Ensures_Flag follows the ensures/trait rule

*For all* functions, the Missing_Ensures_Flag is set exactly on non-External exec functions with a body and no own or locatable-trait ensures clause (reason no_ensures, or trait_spec_unknown when the trait declaration is outside or unlocatable), and never on spec, proof, External, bodiless-trait, or ensures-bearing functions.

**Validates: Requirements 4.1, 4.2, 4.5**

### Property 11: Labels are assigned one-per-eligible-element and are distinct within a query

*For all* Obligation_Queries, the Labeler assigns exactly one Label to each Source_Element that has an attributed hypothesis and is not unlabelable, using distinct Labels within the query, and guards exactly those elements' hypotheses — leaving the Prelude, negated goal, and unattributed hypotheses unguarded.

**Validates: Requirements 5.2, 5.4**

### Property 12: Labeling preserves meaning and disabling a Label removes that element's hypotheses

*For all* propositional queries and all Label subsets, the labeled query with every Label enabled is logically equivalent to the unlabeled query, and the labeled query with a subset disabled is equisatisfiable with the query that has those elements' hypotheses removed.

**Validates: Requirements 5.3, 5.5**

### Property 13: Obligation identification is a bijection onto non-excluded goals, each with one kind and the category of that kind

*For all* checked-goal sets with exclusions, the Core_Analyzer creates exactly one Proof_Obligation per goal of a non-excluded function and none otherwise, assigns exactly one Obligation_Kind to each, and sets the Obligation_Category to Spec/Safety/Unclassified as the fixed function of the kind.

**Validates: Requirements 6.1, 6.2, 6.3, 6.4**

### Property 14: Category partition invariant

*For all* Rollup scopes, the counts of Proof_Obligations in the Spec, Safety, and Unclassified groups sum to the number of Proof_Obligations whose owning function is in that scope.

**Validates: Requirements 6.6, 6.9**

### Property 15: Exactly one Initial_Check per eligible obligation, and limits are never-exceeded multiples of baseline

*For all* obligation sets, the Core_Analyzer runs exactly one Initial_Check per obligation except those subject to Requirement 11.7, and every Confirmation_Check and Shrink_Check records a Resource_Limit equal to min(Maximum_Resource_Limit, max(Minimum_Resource_Limit, ceil(Cost_Multiplier × Baseline_Cost))), and every Initial_Check records min(Maximum_Resource_Limit, max(2L, L + 100,000)) for a Normal_Verus_Run limit L, or null when L is absent; Initial_Checks and Confirmation_Checks run even when the Time_Budget is zero and their durations are excluded from the budget.

**Validates: Requirements 7.1, 7.4, 7.10, 8.4**

### Property 16: Non-unsat Initial or Confirmation checks suppress shrinking with the right reason

*For all* obligations, if the Initial_Check is not Unsat the Core_Analyzer records an Instrumentation_Divergence and marks every labeled/unlabelable element Assumed_Necessary(instrumentation_divergence) and runs no Confirmation_Check or Shrink_Check; if the Confirmation_Check is not Unsat and shrinking is disabled it marks them Assumed_Necessary(core_not_confirmed), runs no Shrink_Check, and leaves the Final_Core undefined; if shrinking is enabled it runs one Fallback_Pass over every Label of the query, which gives each Label the status of its Shrink_Check (or budget_exhausted) and assigns no Unused. *Changed 2026-12-05: Fallback_Pass, Requirement 8.15.*

**Validates: Requirements 7.5, 7.6, 7.8, 7.9, 8.15**

### Property 17: Shrink_Check transitions follow the oracle result

*For all* scripted oracles, each Shrink_Check that returns Unsat removes only the processed Label from the Working_Core and marks it Redundant, whatever core it returns, and when that core omits other enabled Labels those Labels stay in the Working_Core and receive no status from that core; Sat and Incomplete keep the Label and mark it Necessary; Unknown/ResourceLimitExceeded/SolverError keep the Label and mark it Assumed_Necessary with that result as the reason.

**Validates: Requirements 8.5, 8.6, 8.7, 8.8**

### Property 18: Labels are processed in span order, at most once each, only within the Initial_Core

*For all* Initial_Cores, the Shrinking_Pass processes Labels in ascending Source_Span order (nulls last by element id), runs at most one Shrink_Check per Initial_Core Label and none for Labels outside it, so an empty Initial_Core runs no Shrink_Check, and while the Time_Budget is not exhausted it continues until every Initial_Core Label has a completed Shrink_Check.

**Validates: Requirements 8.2, 8.13, 8.14**

### Property 19: Shrinking invariant

*For all* obligations with a defined Final_Core, the Final_Core equals the Initial_Core minus exactly the Labels whose Shrink_Check returned Unsat.

**Validates: Requirements 8.10**

### Property 20: Joint-removal invariant

*For all* obligations with a defined Final_Core, there exists a stored Check_Record with result Unsat whose enabled Labels equal the Final_Core (the Confirmation_Check when no Shrink_Check dropped a Label, else the last dropping Shrink_Check).

**Validates: Requirements 8.11**

### Property 21: Time-budget accounting and the stopped result

*For all* scripted Shrink_Check durations, the Shrinking_Pass stops once the charged Shrink_Check time (the sum of the durations, with one Job) reaches the Time_Budget, records Stopped for an interrupted check, starts no further Shrink_Check, marks each Initial_Core element that was stopped or never started Assumed_Necessary(budget_exhausted), and keeps every status already assigned from a non-stopped Shrink_Check; when shrinking is disabled it runs no Shrink_Check and marks each Initial_Core element Assumed_Necessary(shrinking_disabled).

**Validates: Requirements 9.1, 9.3, 9.6, 9.7, 9.8**

### Property 22: Obligation_Status totality and one reason per Assumed

*For all* obligations, the Core_Analyzer assigns exactly one Obligation_Status to each (obligation, element) pair where the element has a Label or is unlabelable, and none to any other pair; every Assumed_Necessary status carries exactly one Status_Reason and no other status carries one.

**Validates: Requirements 10.1, 10.6**

### Property 23: Obligation_Status precedence selects the first matching condition

*For all* (obligation, element) pairs, when several of the conditions (a)–(h) hold, the assigned Obligation_Status is the one for the earliest condition in the documented order, after which an Unattributed_Hypothesis in the obligation replaces a Redundant or Unused status with Assumed_Necessary(unattributed_hypothesis) and leaves Necessary and Assumed_Necessary unchanged.

**Validates: Requirements 10.2, 10.5, 10.10**

### Property 24: Unsat-backing invariant for Not_Covered Obligation_Statuses

*For all* Redundant and Unused Obligation_Statuses, the recorded supporting Check_Record belongs to the same Proof_Obligation, has result Unsat, and has enabled Labels that exclude the Label of that Source_Element.

**Validates: Requirements 10.7, 21.1**

### Property 25: Complete-disabling invariant

*For all* Redundant and Unused Obligation_Statuses, the Proof_Obligation has zero Unattributed_Hypotheses and the Source_Element is not unlabelable in that obligation's query; and the result Stopped is never the basis for a Redundant or Unused status.

**Validates: Requirements 21.3, 21.6**

### Property 26: Each element gets exactly three Element_Statuses aggregated by the status precedence

*For all* source models, the Core_Analyzer assigns each Source_Element exactly three Element_Statuses (one per category); for a Checked element with obligation statuses in a category the Element_Status is the first of Necessary, Assumed_Necessary, Redundant, Unused present, with the Assumed_Necessary Status_Reason chosen by the documented reason precedence, subject to the unattributed and unsupported promotions.

**Validates: Requirements 11.1, 11.2, 11.4, 11.8, 11.11**

### Property 27: no_hypothesis_occurrence and the per-category no-occurrence invariant

*For all* Checked Source_Elements with no Obligation_Status for a category, the Element_Status is Unused(no_hypothesis_occurrence) exactly when every obligation of that category had an Unsat Initial_Check, has zero Unattributed_Hypotheses, and none is subject to Requirement 11.7.

**Validates: Requirements 11.3, 21.2**

### Property 28: Element-soundness invariant

*For all* Checked Source_Elements and categories, an Element_Status of Redundant or Unused is assigned only when every Obligation_Status of that element for the category is Redundant or Unused and every obligation of the category is not subject to Requirement 11.7 and has zero Unattributed_Hypotheses.

**Validates: Requirements 11.10**

### Property 29: Trusted and Not_Verified element statuses

*For all* Source_Elements, Trust_Class Trusted yields Element_Status Trusted for all three categories (retaining obligation statuses), and Trust_Class Not_Verified yields Not_Verified for all three (with excluded_by_arguments exactly when the Trust_Mapper set it).

**Validates: Requirements 11.5, 11.6**

### Property 30: Rollup count invariant

*For all* Rollups and categories, the six Element_Status counts sum to the number of Source_Elements in the Rollup's scope.

**Validates: Requirements 12.6**

### Property 31: Rollup aggregation invariant

*For all* categories and Element_Statuses, the Target_Crate Rollup count equals the sum of the corresponding module Rollup counts plus the number of Source_Elements with an unknown enclosing function, mapped or unmapped, that have that status, and unmapped elements with a known enclosing function are counted in that function's, its module's, and the crate's Rollups.

**Validates: Requirements 12.7, 17.7, 17.10**

### Property 32: Coverage_Ratio is Covered over Covered-plus-Not_Covered, null when the denominator is zero

*For all* Rollups and categories, the Coverage_Ratio equals the Necessary-plus-Assumed_Necessary count divided by the Necessary, Assumed_Necessary, Redundant, and Unused count, and is null exactly when that denominator is zero.

**Validates: Requirements 12.3, 12.4**

### Property 33: Trusted_Base source-line counting and aggregation

*For all* function bodies, the counted source lines equal the inclusive span from the opening-brace line to the closing-brace line (blank and comment lines included), each line counted at most once per scope, with zero for a body with no Target_Crate span or no body; and for every Trusted_Base count the Target_Crate value equals the sum over modules.

**Validates: Requirements 13.5, 13.7**

### Property 34: Precondition vacuity emits a warning exactly on unsat and changes no status

*For all* precondition results, a Vacuity_Warning of kind unsatisfiable_preconditions is emitted exactly when the Precondition_Check returned Unsat, carrying the function, its requires-clause spans in span order, and the Check_Record id, and no Obligation_Status or Element_Status changes for any precondition result.

**Validates: Requirements 14.3, 14.4, 14.5**

### Property 35: Body-independence warning matches its predicate

*For all* postcondition obligations with a defined Final_Core whose owning function is not checked in bit-vector mode, a body_independent_postcondition warning is emitted exactly when the Final_Core contains no Label other than owner requires-clause Labels and the query has no Unattributed_Hypothesis and no unlabelable element other than an owner requires clause; the detail is prelude_only when the Final_Core is empty and no owner requires clause is unlabelable, and requires_only otherwise. A postcondition owned by a bit-vector function gets neither a warning nor a Diagnostic.

**Validates: Requirements 15.1, 15.2, 15.3, 15.8**

### Property 36: Report round-trip

*For all* valid coverage data models of either Result_Status, parsing the Report_Writer's output produces a value equal to the original.

**Validates: Requirements 16.11, 16.12**

### Property 37: Report field presence and null discipline per Result_Status

*For all* data models, a verified report contains the obligation, check-record, status, rollup, vacuity, and precondition sections and omits the failed-obligation list; a verification_failed report contains the failed-obligation list and omits those verified-only sections; and a field is null exactly in the cases Requirement 16.14 enumerates.

**Validates: Requirements 16.2, 16.6, 16.7, 16.8, 16.13, 16.14**

### Property 38: Reports validate against their schema with unique ids and resolvable references

*For all* data models, the serialized Coverage_Report validates against the JSON Schema document of its Schema_Version, every function/element/obligation/check-record identifier is unique within the report, and every reference resolves to an object present in the report.

**Validates: Requirements 16.4, 16.9**

### Property 39: Arrays are sorted by their documented sort key

*For all* Coverage_Reports, each array is ordered by the sort key the schema states for it, and two items share a sort key only if they are identical.

**Validates: Requirements 16.10**

### Property 40: Parser rejects malformed input naming one failing condition

*For all* inputs that are not UTF-8 JSON, lack a known Schema_Version, fail schema validation, or violate identifier integrity, the Report_Parser returns an error naming one holding condition and produces no data model value.

**Validates: Requirements 16.15**

### Property 41: Span well-formedness and path normalization

*For all* emitted Source_Spans, lines and columns are 1-based with the start not after the end in line-then-column order, and the file path is relative to the Target_Crate_Root for files inside it and absolute otherwise, using `/` separators with no `.` or `..` components.

**Validates: Requirements 17.1, 17.2**

### Property 42: Span mark selection follows the direct / invocation-site / unmapped precedence

*For all* Source_Elements and Goal_Elements, the chosen Source_Span and Span_Mark are the outermost macro_rules invocation site marked macro_invocation_site, with the definition span kept, when the element comes from a macro_rules expansion; otherwise the direct span when one lies in a Source_File, else the innermost macro invocation site in a Source_File marked macro_invocation_site, else null marked unmapped with a Diagnostic.

**Validates: Requirements 17.4, 17.5, 17.6**

### Property 43: Terminal_Summary values equal report values within tolerance and fit the line budget

*For all* verified reports, every number, flag, and path in the Terminal_Summary equals the corresponding Coverage_Report value, each shown Coverage_Ratio is within 0.05 percentage points of the report's ratio (or shown undefined when the denominator is zero), and the summary is at most 20 lines.

**Validates: Requirements 18.1, 18.2, 18.4**

### Property 44: One seed to every Check, and deterministic reports modulo timing

*For all* synthetic runs with a fixed seed and a deterministic oracle, every Check receives the configured Solver_Seed, and running the pipeline twice over the same input produces Coverage_Reports that are equal as JSON after all Timing_Fields are removed; the schema marks every Timing_Field and marks no resource-limit or resources-consumed field.

**Validates: Requirements 19.1, 19.5, 19.6**

### Property 45: Diagnostic kind counts and timing sums are faithful aggregates

*For all* runs, the per-kind Diagnostic counts in the Target_Crate Rollup sum to the number of Diagnostics in the report, and each recorded timing sum (Initial, Confirmation, Shrink, Precondition) equals the sum of the corresponding Check_Record durations, reported as 0 when no Check of that group ran.

**Validates: Requirements 20.4, 22.2, 22.3, 22.4**

### Property 46: Unsupported-argument deny-list membership

*For all* Verus_Arguments, the preflight rejects the run with Unsupported_Configuration exactly when at least one argument is on the documented unsupported list.

**Validates: Requirements 20.2**

## Error Handling

Every run ends in exactly one Exit_Status. The CLI owns the mapping; components return typed errors that the CLI translates. Distinct exit codes in 1..=125 are assigned in the user documentation (Requirement 1.7); the codes below are the design's proposal.

| Exit_Status | Code | When | Report written? | Terminal_Summary? |
|---|---|---|---|---|
| Success | 0 | Verus verifies and the complete Coverage_Report was written and summarized (Req 1.6) | Yes (verified) | Yes (Req 18.1, 18.2) |
| Verification_Failure | 1 | Verus reports Failed_Obligations and no other error (Req 2.1); also when the report cannot be written in this case (Req 2.8, 1.9, D-10) | Yes when writable (verification_failed) | Yes (Req 2.5, 18.5) |
| Usage_Error | 2 | Unknown/duplicated/invalid Verus_Cov_Option or out-of-range value (Req 1.4, 8.12, 9.5, 19.7) | No | No (Req 18.6) |
| Verus_Error | 3 | Verus rejects its arguments or errors other than a verification failure, or cannot be started (Req 1.5, 1.12) | No | No |
| Unsupported_Configuration | 4 | Unsupported or undeterminable Verus/Z3 version, or unsupported Verus_Argument (Req 20.1, 20.2, 20.5, 20.6) | No (Req 20.7) | No |
| Report_Write_Failure | 5 | Output path names a source file, or the report cannot be written — except under a verification failure, which uses Verification_Failure (Req 1.9) | No complete report | No |
| Internal_Error | 6 | An error no other status covers, e.g. a violated shrinking or joint-removal invariant, excluding Check results of unknown/resource_limit_exceeded/solver_error/stopped (Req 1.10) | No | No |

Principles:

- **Checks never crash the run.** `Unknown`, `ResourceLimitExceeded`, `SolverError`, and `Stopped` are ordinary Check results that drive status assignment, not errors (Requirement 1.10). They never yield Internal_Error.
- **Fail before side effects.** Usage and preflight errors exit before Verus starts and before any Check (Requirements 1.4, 20.*). No Coverage_Report is written for Usage_Error, Verus_Error, Unsupported_Configuration, or Internal_Error (D-10).
- **Source files are read-only.** Verus_Cov never writes a Target_Crate source file; the output-path-is-a-source-file guard enforces this for the report too (Requirements 1.8, 1.9).
- **Invariant guards are assertions.** The shrinking invariant (8.10), joint-removal invariant (8.11), unsat-backing invariant (21.1), and complete-disabling invariant (21.6) are checked at runtime; a violation is an Internal_Error with a description, never a silently wrong report (Requirement 1.10).
- **Verus failure dominates a write failure.** If Verus reported a verification failure and the report cannot be written, the run still exits Verification_Failure and prints the Terminal_Summary (Requirements 2.8, 1.9, D-10).
- **stderr is faithful.** Verus error output is forwarded without truncation (Requirement 1.5); option errors name each offending option and its accepted values (Requirement 1.4); OS errors are included where present (Requirements 1.9, 1.12).

## Testing Strategy

Two complementary layers. Property-based tests cover the universal properties above over generated inputs; example-based unit tests cover specific scenarios, edge cases, and wiring; integration tests cover the real Verus/Z3 boundary, which PBT deliberately does not touch.

### Property-based tests (proptest)

- Each property in [Correctness Properties](#correctness-properties) is implemented by a **single** proptest, configured for **at least 100 cases** (`ProptestConfig { cases: 100, .. }` or higher).
- Each test carries a comment tag of the form **`Feature: verus-cov, Property <n>: <property text>`** referencing the design property.
- The core algorithms (Core_Analyzer, Element_Status aggregation, Rollups, span selection, Report_Writer/Report_Parser) are tested against the **mock solver oracle (G-oracle)** and the synthetic generators (G-source, G-obligation, G-report, G-propquery, G-argv). No Verus or Z3 runs in these tests, which keeps them fast and deterministic and lets a generator reach every branch (including `Unknown`, `Stopped`, unlabelable, and unattributed cases).
- The report round-trip (Property 36) and schema validation (Property 38) are the highest-value tests: a parser/serializer pair always gets a round-trip property, and the serialized output is validated against the published JSON Schema inside the test.
- Semantic properties about labeling (Property 12) use G-propquery so "disable a Label" versus "remove the hypotheses" is decided by an actual boolean satisfiability check over the synthetic query, not by inspecting structure alone.

### Unit tests (example-based)

Focused examples and edge cases that are not universal: default-value fill-in (1.3), the malformed-option table (1.4), unknown-attribute and uninspectable-construct handling (3.12, 3.14), unclassified-kind diagnostics (6.5), the `Unsat`-core-omits-labels edge case (8.6), not_checked/undefined-Final_Core vacuity diagnostics (14.6, 15.5, 15.6), out-of-range/unreadable span discarding (17.9), the fixed over-approximation statements (21.4, 21.5, 21.7), and the "no summary for error statuses" rule (18.6). Unit tests are kept to specific demonstrations and integration points; broad input coverage is left to the property tests.

### Integration tests (real Verus + Z3)

These validate the integration layer that PBT cannot, using a small fixture crate set with 1–3 representative cases each — not property tests, because the behavior is external-service wiring, not input-varying logic:

- A verifying fixture crate: Verus_Cov produces a schema-valid verified report; spot-check that a known-needed proof statement is Necessary/Assumed_Necessary and a known-dead one is Redundant/Unused.
- A failing fixture crate: `verification_failed` report and Exit_Status, no Check started (Requirement 2.2).
- Determinism: two real runs differing only in output path produce reports equal modulo Timing_Fields (Requirement 19.5) — this is also the check for the OQ-8 rlimit-count determinism assumption.
- Preflight: unsupported Verus/Z3 versions and unsupported arguments exit before any Check (Requirement 20).
- Source-file immutability: fixture source checksums are unchanged after every outcome (Requirement 1.8).

### Benchmark (overhead)

The Overhead_Ratio target (< 10 at Default_Settings, Requirement 22.1) is measured, not unit-tested: the documented Benchmark_Set procedure (5 measured runs per side, medians, one warm-up, alternating, idle machine; D-4) on a pinned reference machine. This is a CI performance gate, reported separately from pass/fail tests.

## Editor Extension

Added on the user's word on 2026-12-04. A VS Code extension highlights, in the editor, the Source_Elements that no proof needed, using the Coverage_Report of an earlier run. It only reads reports. It runs no analysis of its own, and it changes nothing in the CLI or in the report format. It implements Requirement 23; the requirements' scope statement excludes IDE integration other than this extension.

### Location and stack

- `editors/vscode/` in this repository, written in TypeScript and compiled with `tsc`. It has no runtime dependencies: the report is JSON and Node parses it.
- Development dependencies: `typescript`, `@types/vscode`, `@types/node`, `mocha` (version 11, which loads as CommonJS inside the extension host), `ajv` (fixture reports are checked against the published schema), `@vscode/test-electron` (extension tests) and `@vscode/vsce` (packaging).
- `engines.vscode` is `^1.131.0`, so the extension installs in Kiro 1.4.62 (built on VS Code 1.131.0) as well as in current VS Code (Requirement 23.20). Only APIs available in 1.131.0 are used. `@types/vscode` is pinned to 1.125.0, the newest release of those types not later than 1.131.0, so the compiler rejects any later API.
- It is not a Cargo workspace member. `cargo test` does not build it; `npm test` in `editors/vscode/` does.
- The modules are split so that the logic can be tested without VS Code. The first six import nothing from `vscode`:

| Module | Contents |
|---|---|
| `report.ts` | Reading a report, the version check, path resolution, the index from file to elements |
| `columns.ts` | Converting report columns to VS Code's UTF-16 columns |
| `classify.ts` | The colour of each element, the innermost-element segments, the per-line marks |
| `stale.ts` | The out-of-date rule |
| `plan.ts` | One file's segments, line marks and counts; moving between segments |
| `hover.ts` | Hover text |
| `decorations.ts` | Decoration types and applying them to editors |
| `extension.ts` | Activation, file watchers, commands, the status bar |

### Reading the report

- **Finding reports.** The setting `verusCov.reportFiles` is a list of glob patterns, by default `["**/verus-cov-report.json"]`; `**/target/**` and `**/node_modules/**` are excluded. A file system watcher reloads a report when it is created, changed or deleted.
- **Version.** A report whose `schema_version` has major version 2 is read, and unknown fields are ignored. Any other version gets one warning naming the version, and nothing from that report is shown.
- **Failed runs.** A `verification_failed` report has no `element_statuses`. The status bar says that verification failed, and nothing is highlighted.
- **Paths.** A span's `file` is relative to `target_crate_root` unless it is absolute (Requirement 17.2). The extension joins it to `target_crate_root`, resolves symbolic links, and compares the result with the editor document's path the same way.
- **Several reports.** When two reports cover one file, the report file with the later modification time is used for that file.
- **Unmapped elements.** Elements whose span is `null` are not highlighted. The status bar tooltip counts them (Requirements 23.12, 23.13).
- **The join.** Each `element_statuses` entry of the selected Obligation_Category is joined with its `source_elements` entry by element id.

### Colours

The Element_Status in the selected Obligation_Category and the element kind decide the colour.

| Colour | Elements | Theme colour |
|---|---|---|
| Red | `exec_statement` with status `unused` or `redundant`; any element with status `not_verified` | `verusCov.uncoveredBackground` |
| Orange | status `trusted` | `verusCov.trustedBackground` |
| Grey | any other kind (`proof_statement`, `requires_clause`, `ensures_clause`, `loop_invariant_clause`, `decreases_clause`) with status `unused` or `redundant` | `verusCov.unusedProofBackground` |
| None | status `necessary` or `assumed_necessary` | |

- **Severity order:** red, then orange, then grey. Where several elements meet in one place, the most severe colour is shown.
- **Why red is limited to exec statements.** An unused exec statement is code that no `ensures` clause constrains, which is what "not covered" means here. Unused proof text is a deletion candidate, not uncovered code, so it is grey. `not_verified` code is never checked by Verus at all, so it is red too.
- **Category.** The category is `spec` by default. A status bar item switches between `spec` and `safety`, and the setting `verusCov.category` holds the choice. `unclassified` is not offered.
- **Grey switch.** The setting `verusCov.showUnusedProof` (default `true`) turns the grey highlights off.
- **Theme colours.** The colours are contributed as theme colours with defaults for dark, light and high-contrast themes, so a theme can override them: a background and a dimmed background per colour, and a ruler colour per colour (`verusCov.uncoveredRuler`, `verusCov.trustedRuler`, `verusCov.unusedProofRuler`). The background colours are translucent, so the selection and syntax colours stay readable. The gutter marks are small SVG icons in `media/`, in fixed colours, because VS Code draws gutter icons from images, not theme colours.

### From span to editor range

- **Own span.** Each element highlights its own span, not whole lines (decided by the user; Requirement 23.2).
- **Columns.** `column_unit` says how the report counts columns. `columns.ts` converts them to UTF-16 code units using the text of the document's line:
  - `unicode_scalar_values`: count code points;
  - `utf8_bytes`: count UTF-8 bytes;
  - `utf16_code_units`: no conversion.

  A tab is one unit in every case (Requirement 17.3).
- **Range ends.** The end of a span is exclusive (the position after the last character).
- **Bad positions.**
  - A column past the end of its line is clamped to the end of the line.
  - A line past the end of the document drops the element, and the status bar tooltip counts it as out of range. This also shows that the report is out of date.
- **Nested elements.** One element's span can contain others, for example a statement that holds an assert-by proof. Each character takes the colour of the innermost element whose span contains it: an outer element's range minus the ranges of the elements inside it. So a covered element inside an uncovered one stays unhighlighted, and an uncovered element inside a covered one is still highlighted.
- **Equal spans.** Several elements can have the same span, for example elements from one macro call reported at its invocation site (`span_mark: "macro_invocation_site"`). They form one segment in the most severe colour, and the hover lists every one of them.
- **Margin and scrollbar.** Every line with a highlight also gets a gutter mark and an overview ruler (scrollbar) mark in the most severe colour on that line.

### Out of date

The user chose to dim the highlights of a file that may have changed since the report was written, instead of adding source hashes to the report. A file's highlights are drawn with dimmed decoration types (the same colours at a lower opacity) when either of these is true:

- **Unsaved changes:** the document has unsaved changes (`TextDocument.isDirty`).
- **Saved after the run started:** the file's modification time is later than the start of the run. The report records no start time, so the start is estimated as the report file's modification time minus `run_metadata.total_run_ms`. Verus reads the sources at the start of the run, so a file saved while the run was going counts as changed.

When either is true, the hover starts with a line saying the report may be older than the file. Undoing back to the saved text clears the first condition. Running verus-cov again clears both.

The extension places highlights at the report's positions each time it draws a file: when a report is loaded, the file is shown or saved, a setting changes, or the file gains or loses unsaved changes. It does not try to map positions through edits; between draws the editor moves the decorations along with edited text. The dimming is what tells the reader the positions may be off.

The limitation: a tool that writes a file but keeps its old modification time would go unnoticed. A hash of each source file in the report would be exact, but it needs a schema change (2.2.0), and the user chose the dimming instead.

### Hover

Hovering a highlighted segment shows, for each element in it:

- the element kind and its owning function;
- its status in the selected category and the `reason` if there is one;
- a one-line meaning taken from the README's status table. For example:
  - an unused exec statement: "No ensures clause depends on this statement";
  - unused proof text: "No proof needed this; it may be deletable";
  - trusted: "Assumed without proof";
- for an element with `span_mark: "macro_invocation_site"`, the macro definition's `file:line` from `definition_span` when there is one;
- the number of goals in the category for which the element is necessary and for which it is unused, from `obligation_statuses`.

### Commands, settings and status bar

**Commands:**

| Command | What it does |
|---|---|
| `verusCov.toggle` | Show or hide all highlights. |
| `verusCov.switchCategory` | Switch between `spec` and `safety`. |
| `verusCov.nextUncovered`, `verusCov.previousUncovered` | Move the cursor to the next or previous red segment in the file, wrapping around. |
| `verusCov.reload` | Read the reports again. |
| `verusCov.run` | Open an integrated terminal and run `verusCov.command` (default `verus-cov`) with `verusCov.arguments` (a list) in `verusCov.workingDirectory` (default: the workspace folder). The file watcher picks up the new report; the extension does not read the terminal output. |

**Settings:** `verusCov.reportFiles`, `verusCov.category`, `verusCov.showUnusedProof`, `verusCov.command`, `verusCov.arguments`, `verusCov.workingDirectory`.

**Status bar:** for example `Verus_Cov spec: 12 uncovered`, with "(may be out of date)" added when the active file's highlights are dimmed. The tooltip gives:

- the report path;
- the counts per colour in the active file;
- the unmapped and out-of-range counts.

### Testing

- **Unit tests** (mocha under plain Node) for `report.ts`, `columns.ts`, `classify.ts` and `stale.ts`:
  - every element kind and status against the colour table;
  - nested spans and equal spans;
  - each `column_unit`, with `é`, a character outside the Basic Multilingual Plane (two UTF-16 code units) and a tab;
  - clamping and out-of-range lines;
  - the edges of the out-of-date rule;
  - path resolution, both relative and absolute;
  - rejected schema versions.
- **Fixture reports:**
  - **Source:** reports from real runs on `examples/tutorial` and `tests/fixtures/macro_spans`, committed under `editors/vscode/test/fixtures/` with copies of their source files.
  - **No absolute path in the repository:** the absolute `target_crate_root` is replaced with a placeholder, which the tests fill in when they load the report.
  - **Schema check:** a test validates every fixture against `crates/verus-cov-report/schema/coverage-report-2.1.0.schema.json` with ajv, so the fixtures cannot drift from the format.
- **Extension tests** with `@vscode/test-electron`. When the environment variable `VERUS_COV_CODE` names a local VS Code executable (on this machine, the one inside `/Applications/Visual Studio Code.app`), the tests run in it; otherwise they download a VS Code build. VS Code cannot run extension tests from the command line while another instance of the same build is open, so that VS Code must be closed during the run (Kiro may stay open). The fixtures are copied to a temporary directory whose reports name its real path, and VS Code opens it through a symbolic link, so matching a document to its report needs the link resolved:
  - open a fixture source and check the ranges and colours the extension applied. VS Code has no API that reads decorations back, so the extension exposes the ranges it computed through a command that only the tests call;
  - check dimming after an edit and its removal after undo;
  - check the category switch.
- **Packaging:** `npx vsce package` builds a `.vsix` file, installed with "Extensions: Install from VSIX…". The extension is not published to the Marketplace.

## Design Decisions and Rationale

The requirements leave a set of choices to the user (Decisions Needed). The design keeps every default and does not silently resolve any of them; where it must choose to be buildable, or recommends a value, it is called out here.

- **Resolved after the spikes (2026-12-03, on the user's word).** The user adopted every spike recommendation, so these are now in the requirements: D-5 Unicode scalar values; D-6 index preconditions are bounds; D-13 Minimum_Resource_Limit 10,000; D-15 the Prelude rule of Requirement 5.10; D-17 macro_rules elements at the invocation site; D-22 the deny-list in `pinned.rs`; and D-25 an Initial_Check limit of max(2L, L + 100,000). `spikes/DECISIONS.md` lists them with their evidence.
- **Kept defaults.** D-1 (cumulative shrinking) is assumed throughout the Shrinking_Pass and status logic. Its claim that all Not_Covered elements of one Proof_Obligation can be removed together holds per query, and holds across functions only modulo context pruning (Spike 5). It is a claim about disabling Labels, not deleting source: a disabled element's terms stay in the query as possible trigger terms (deletion testing, 2026-12-04). D-7 goal-only denominator, D-8 body-independence scope, D-11 excluded-function trust, D-12 goal elements, D-14 status precedence, the rest of D-17 (exclusive ends, nulls last, Target_Crate_Root placeholder), D-18 nested functions/closures, and D-19 line counting are kept as written in the requirements.
- **Recommended D-2 default Time_Budget.** The worst-case shrink cost is about Cost_Multiplier × Baseline_Cost per Initial_Core Label, so at the default 3× multiplier an obligation with a core of size *k* can cost roughly 1 (Initial) + 3 (Confirmation) + 3*k* (shrink) baseline units. To stay under the 10x overhead target the design **recommends a default Time_Budget expressed as a multiple of the measured Normal_Verus_Run time — specifically 6× the measured Verus wall time, capped at an absolute 15 minutes** — so that the fixed Initial+Confirmation overhead (bounded, excluded from the budget) plus a budget-limited shrink phase keeps the total near or below 10x on typical crates, while a crate whose shrinking is cheap still finishes shrinking. *Changed 2026-12-05 to 10× and 30 minutes: on eight real crates the Shrinking_Passes needed 4 to 9 times the Verus time (with the Fallback_Pass of Requirement 8.15), so the 6× budget ran out on most of them; with the forking solver of Requirement 26 the total stays between 3 and 11 times the Verus time.* This is a recommendation for the user to confirm in D-2, not a silent resolution; the budget accounting (sum of Shrink_Check durations) and the 1-second stop latency follow the requirement's proposal. Because the derived value differs between runs, the report records the rule as the Time_Budget setting (`TimeBudgetSetting::DerivedFromVerusTime`, not a Timing_Field) and the derived seconds as the Time_Budget in effect (a Timing_Field), so two default runs still compare equal under Requirement 19.5 (Requirements 19.3, 19.6, 19.8).
- **D-9 argument separation (design choice to be buildable).** The CLI needs one concrete rule. The design uses a **`--` separator plus a reserved `--verus-cov-<name>` prefix for Verus_Cov_Options**: tokens matching the reserved prefix before `--` are options, everything after `--` is a Verus_Argument verbatim, and a Verus_Argument that looks like a reserved option can always be forced after `--`. This satisfies Requirement 1.2 (rule independent of the installed Verus, any text reachable by Verus) and is the basis of Property 1. The exact spelling remains the user's call under D-9; the property holds for whatever spelling is chosen. The implementation (task 23.1, `crates/verus-cov-cli/src/args.rs`) uses `--verus-cov-shrinking=enabled|disabled`, `--verus-cov-cost-multiplier=<n>`, `--verus-cov-time-budget=<n><s|m|h>`, `--verus-cov-seed=<n>` and `--verus-cov-output=<path>`. The first `--` is consumed and is not passed to Verus.
- **D-10 error reporting for abnormal runs.** The design keeps the requirement's choices: verification failure dominates a report-write failure; a repeated option is a Usage_Error; an undeterminable Z3 version is Unsupported_Configuration; and Verus_Error/Unsupported_Configuration/Internal_Error write no report.
- **D-23 schema evolution.** The design keeps Requirement 16.5 (major bump for breaking changes) and leaves the additive-change-and-reader-compatibility policy to the user; the Report_Parser is written to read at least the current Schema_Version.
- **`cargo verus-cov` (Requirement 24, 2026-12-04).** A second binary of the CLI crate, `crates/verus-cov-cli/src/bin/cargo-verus-cov.rs`, with the planning in `verus_cov_cli::cargo` (unit-tested on hand-written metadata). It drives the existing CLI rather than adding a Cargo mode to it, so the CLI's argument rules (Property 1) and its Verus run are unchanged. The ordinary dependencies come from the `compiler-artifact` messages of `cargo verus check --message-format=json`, which compiles them with the patched toolchain; the Verus dependencies are exported by the wrapper itself, with the root that criterion 24.2 chooses, because the `.vir` and rlib must come from the same vstd as the target's run. The same build's `build-script-executed` messages give each crate's build-script cfgs, environment and `OUT_DIR`, which the export or the run of that crate gets (Requirement 24.10, 2026-12-05); a binary target is run as a `bin` crate with its package's library as an `--extern` (24.11).
- **Editor extension (decided by the user on 2026-12-04).** Red, orange and grey as in [Colours](#colours); each element highlights its own span, not whole lines; a file that may have changed since the run has its highlights dimmed, instead of a source hash being added to the report (no schema change).

## Performance Budget Against the 10x Target

Let *B* be an obligation's Baseline_Cost and *m* the Cost_Multiplier (default 3). Per obligation, Verus_Cov adds, beyond the one check the Normal_Verus_Run already does:

- the Initial_Check: ~1 × *B* (plus unsat-core production overhead, which Z3 adds when `:produce-unsat-cores` is on — measured in the spike);
- the Confirmation_Check: ≤ *m* × *B*;
- up to *k* Shrink_Checks for an Initial_Core of size *k*: ≤ *k* × *m* × *B*.

So the uncapped worst case is about (1 + m + k·m) × B per obligation, dominated by shrinking on obligations with large cores. Two levers keep this within 10x:

1. **The Time_Budget caps the shrink phase** (Requirement 9) — the recommended D-2 default ties it to measured Verus time, so total time is roughly fixed Initial+Confirmation overhead plus a bounded shrink budget. Obligations unreached when the budget runs out are Assumed_Necessary(budget_exhausted): sound, less precise.
2. **Shrinking can be disabled** (Requirement 9.6) for the tightest CI budgets, giving coverage at Initial+Confirmation cost only, with Initial_Core elements marked Assumed_Necessary(shrinking_disabled).

Resource limits are in Z3 rlimit units (F3), so a slow machine does not change which checks are run or their verdicts — only wall-clock, which the Time_Budget bounds. The Overhead_Ratio is validated on the Benchmark_Set (Requirement 22.1), not assumed.

## Risks and Investigation Spikes

The integration risk dominates; each spike below states what to try and what result decides the approach.

- **Spike 1 — per-element hypothesis labeling (OQ-1, OQ-2, OQ-4).** In a pinned Verus build, add a coverage observer and an AIR-level hook that guards each Source_Element's hypotheses with a fresh Boolean const (mirroring `label_asserts`, F4) and records spans via the `SpanResolver` (F8). *Decides:* if hypotheses can be attributed to Source_Elements with spans and guarded without changing the verification verdict (all Labels enabled ≡ unlabeled, Property 12), adopt the primary SST/AIR approach. *Fallback:* if attribution is unreliable, use SMT-text capture (F1) and accept more Unattributed_Hypotheses.
- **Spike 2 — per-check resource accounting and limits (OQ-7).** Read `rlimit-count` around each Check (F3) and set each Resource_Limit to ceil(m × baseline). Also measure, per query, the consumption of the labeled query with unsat-core production on against the unlabeled query, and count the queries whose labeled consumption exceeds the Normal_Verus_Run limit, each of which would be a spurious Instrumentation_Divergence under Requirement 7.2. *Decides:* whether Baseline_Cost on the labeled Initial_Check is stable enough to drive Confirmation/Shrink limits; if a near-zero baseline causes spurious `ResourceLimitExceeded`, introduce the D-13 minimum limit; and a recommended Initial_Check headroom for D-25, which changes Requirement 7.2 only if the user adopts it.
- **Spike 3 — determinism of rlimit-count and check-sat-assuming (OQ-8, OQ-13; F11 caveat).** Run the determinism integration test (Property 44) across two machines and with repeated `check-sat-assuming`. *Decides:* whether `rlimit-count` is machine-stable (sets the scope of Requirement 19.5) and whether per-check `push`/`pop` scoping is enough to avoid the reported `check-sat-assuming` nondeterminism ([Z3 #7525](https://github.com/Z3Prover/z3/issues/7525)); if not, fall back to a fresh solver context per Check.
- **Spike 4 — goal identification and kind classification (OQ-10, OQ-11).** Use `AssertIdKind` and SST ids to enumerate per-goal obligations (F5, F6). *Decides:* how to split arithmetic_overflow vs. bounds, which `AssertIdKind` does not distinguish — from the error message or originating VIR; until resolved these may fall to Unclassified (Requirement 6.5).
- **Spike 5 — query management interaction (OQ-12).** Run with pinned single-thread, known spinoff/pruning/multiple-errors settings (F9). *Decides:* whether context pruning can drop a hypothesis a Source_Element contributed (which would under-report coverage) and whether any mechanism must be disabled; record the chosen pinned configuration in the Coverage_Report metadata.
- **Spike 6 — Prelude boundary (OQ-3).** Classify user spec-function definitions and user-declared axioms as Prelude, Source_Elements, or a new kind. *Decides:* the D-15 conservative-Prelude trade-off; the default (uncertain → Hypothesis) is sound but can inflate Unattributed_Hypothesis counts.
