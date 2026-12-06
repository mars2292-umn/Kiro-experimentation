# Implementation Plan: Verus_Cov

## Overview

Verus_Cov is built as a Rust Cargo workspace. The plan runs two tracks in parallel:

- **Integration track.** Investigation spikes against Verus and Z3 come first. Each spike leaves a short written finding and a minimal reproducer in `spikes/`, and settles one decision. The spikes feed the real Solver_Driver and Verus_Driver.
- **Pure core track.** The data model, Labeler contract, Core_Analyzer (checks, Shrinking_Pass, statuses), Vacuity_Checker, Trust_Mapper, Rollups, Trusted_Base_Section, Report_Writer, Report_Parser, and Terminal_Summary are built against a mock `SolverSession` and synthetic source models. None of this work depends on spike outcomes.

The tracks join when the CLI pipeline is wired end to end. Integration tests on small Verus fixture crates and the overhead benchmark harness come last.

Workspace layout used throughout (created in task 1.1):

- `crates/verus-cov-model`: data model, identifiers, spans, statuses, report types, `defaults.rs`
- `crates/verus-cov-core`: solver and driver traits, Labeler, Core_Analyzer, Vacuity_Checker
- `crates/verus-cov-trust`: Trust_Mapper
- `crates/verus-cov-report`: span selection, Rollups, Trusted_Base_Section, Report_Writer, Report_Parser, Terminal_Summary, JSON Schema registry
- `crates/verus-cov-solver`: Solver_Driver (Z3 process session)
- `crates/verus-cov-verus`: Verus_Driver (primary and fallback), preflight, pinned configuration
- `crates/verus-cov-cli`: the `verus-cov` binary
- `crates/verus-cov-testkit`: mock solver, mock Verus driver, proptest generators
- `schema/`: one JSON Schema document per Schema_Version
- `spikes/`: spike findings and reproducers (excluded from the workspace build)
- `tests/fixtures/`: Verus fixture crates (excluded from the workspace build)
- `bench/overhead/`: overhead benchmark harness
- `editors/vscode/`: the VS Code extension (TypeScript, not a Cargo workspace member; added in task 28)

Each property-based test lives in its own file, `crates/<crate>/tests/prop_<NN>_<name>.rs`, so that test tasks never edit the same file.

## Tasks

- [x] 1. Set up the Rust workspace and the single configuration module
  - [x] 1.1 Create the Cargo workspace skeleton
    - Create the root `Cargo.toml` workspace with the eight crates listed in the Overview, and `exclude` entries for `spikes/` and `tests/fixtures/`
    - Declare all dependencies up front: `serde`, `serde_json` with the `float_roundtrip` feature, so `f64` fields survive the report round trip (runtime); `jsonschema` (runtime in `verus-cov-report` for the Report_Parser, dev elsewhere); `proptest` (dev)
    - Keep `verus-cov-model`'s runtime dependencies to `serde` and `serde_json`, so the patched Verus build in task 22.6 can depend on it by path under the pinned Verus toolchain
    - Do not depend on any Verus crate from any workspace crate: the patched Verus runs as a separate process (design, Implementation language and stack)
    - Create each crate's `lib.rs` with the module declarations used in this plan and empty module files, so later tasks only edit their own modules
    - Create `crates/verus-cov-cli/src/main.rs` with a stub `main`
    - _Requirements: 16.3, 16.4_

  - [x] 1.2 Implement `crates/verus-cov-model/src/defaults.rs` as the one place for Default_Settings and open-decision defaults
    - Default_Settings: Shrinking_Pass enabled, Cost_Multiplier 3, fixed default Solver_Seed (0, a constant not derived from time, process, or machine), accepted Solver_Seed range 0 to 2,147,483,647 (Spike 3), default report output path `verus-cov-report.json`
    - D-2 default Time_Budget, per the design recommendation: 6 times the measured wall-clock time of the Verus invocation, capped at 15 minutes (10 times and 30 minutes since 2026-12-05), expressed as a `TimeBudgetSetting` enum defined here (`Seconds` or `DerivedFromVerusTime { multiple, cap_seconds }`, reused by `RunMetadata` in task 4.5) so an absolute default can replace it; duration syntax `<number><s|m|h>`; Time_Budget stop latency 1 second
    - D-25 Initial_Check resource limit (adopted 2026-12-03): max(2 × L, L + 100,000) for a Normal_Verus_Run limit L, and no limit when L is absent (Requirement 7.2), as a function with overflow-safe arithmetic
    - D-9 argument rule: reserved option prefix `--verus-cov-`, `=value` form, `--` separator; Verus executable located as `verus` on the search path
    - D-3 obligation processing order: sequential, ascending Proof_Obligation identifier
    - D-5 column unit (adopted 2026-12-03): Unicode scalar values. D-17 Target_Crate_Root placeholder: the directory of the crate root file; D-17 macro rule (adopted): macro_rules elements map to the outermost invocation site
    - D-13 Minimum_Resource_Limit (adopted 2026-12-03): 10,000 rlimit units, and the Confirmation/Shrink limit function max(10,000, ceil(m × B)), never 0
    - Document on each item which Decision Needed it implements
    - _Requirements: 1.3, 1.11, 7.2, 9.2, 17.3, 19.2, 19.3_

- [x] 2. Run the integration spikes
  - [x] 2.1 Spike 1: per-element hypothesis labeling in a pinned Verus build (OQ-1, OQ-2, OQ-4, OQ-5, OQ-6)
    - Reproducer in `spikes/01-hypothesis-labeling/`: a pinned Verus checkout with a coverage observer and an AIR-level hook that wraps hypotheses derived from SST statements and clauses as `(=> L_e hyp)`, plus a small Verus crate with an assert, a lemma call, a loop invariant, a macro-generated statement, and a multi-conjunct requires clause
    - Check on the reproducer: verdicts with all Labels enabled match unmodified Verus; Labels come back in `get-unsat-core`; each hypothesis can be attributed to a Source_Element span through the `SpanResolver`; how often one hypothesis combines several Source_Elements; what span chain Verus keeps for macro-expanded code
    - Write `spikes/01-hypothesis-labeling/FINDINGS.md` ending with a Decision section: primary (patched Verus) or fallback (SMT-text capture) per Verus version, the hypothesis-to-span attribution rule, and the Source_Element granularity for compound constructs
    - _Requirements: 5.2, 5.3, 5.5, 5.6, 5.7, 17.4, 17.5_

  - [x] 2.2 Spike 2: per-check resource accounting and limits (OQ-7)
    - Reproducer in `spikes/02-rlimit/`: a script plus a captured Verus query that brackets each `check-sat-assuming` with `(get-info :all-statistics)` and reads `rlimit-count`, on the labeled and unlabeled forms of the query
    - Determine whether the Normal_Verus_Run limit applies per query or per function, how to set a per-Check limit in a session whose `rlimit-count` is cumulative, and whether near-zero Baseline_Costs cause spurious resource_limit_exceeded results
    - Measure the consumption of the labeled query with unsat-core production on against the unlabeled query, and count the queries whose labeled consumption exceeds the Normal_Verus_Run limit (each would be a spurious Instrumentation_Divergence under Requirement 7.2)
    - Write `FINDINGS.md` with a Decision section: where Baseline_Cost is measured, the per-Check limit mechanism, whether a D-13 minimum Resource_Limit is needed and its value, and a recommended Initial_Check headroom for D-25 (a recommendation for the user, since adopting it changes Requirement 7.2)
    - _Requirements: 7.2, 7.3, 7.4, 8.4, 14.2, 19.4_

  - [x] 2.3 Spike 3: determinism of `rlimit-count` and `check-sat-assuming` (OQ-8, OQ-13, OQ-18)
    - Reproducer in `spikes/03-determinism/`: a script that runs the same labeled query many times with a fixed seed, once with push/pop per Check and once with a fresh solver context per Check, recording result and `rlimit-count`; document how to repeat it on a second machine or OS
    - Determine the width and range of `smt.random_seed` and `sat.random_seed`, and whether Verus runs several Z3 processes or threads in a way that affects seeds
    - Write `FINDINGS.md` with a Decision section: push/pop per Check or fresh context per Check, the accepted Solver_Seed range, and the scope statement for the determinism criterion
    - _Requirements: 1.11, 19.1, 19.5, 19.7, 21.3_

  - [x] 2.4 Spike 4: goal identification, kind classification, and result reporting (OQ-10, OQ-11, OQ-17)
    - Reproducer in `spikes/04-goal-kinds/`: a Verus crate with one goal of each kind (ensures, assert, loop invariant, local and vstd callee requires, arithmetic overflow, Vec index bounds, decreases), plus a failing variant and a variant with a Verus usage error
    - Inspect `AssertIdKind`, SST ids, error messages, and originating VIR for each goal; check how `--output-json` separates verification failures from other errors and whether each reported error maps to one goal
    - Write `FINDINGS.md` with a Decision section: the classifier rules (including overflow versus bounds), how a per-goal Obligation_Query is formed by disabling the other goal labels, and the result-classification rule
    - _Requirements: 1.5, 2.1, 2.3, 6.1, 6.2, 6.3, 6.4, 6.5, 6.8_

  - [x] 2.5 Spike 5: interaction with Verus query management (OQ-12)
    - Reproducer in `spikes/05-query-management/`: a crate that triggers context pruning, `spinoff_prover`, `--multiple-errors`, query splitting, and retries
    - Determine whether pruning drops hypotheses that a Source_Element contributes, and which query forms the Obligation_Query when one goal is checked more than once
    - Write `FINDINGS.md` with a Decision section: the pinned Verus configuration flags (single thread, spinoff, pruning, multiple-errors) and the rule for repeated goals
    - _Requirements: 6.1, 7.1, 7.2, 19.5_

  - [x] 2.6 Spike 6: Prelude boundary and precondition-only queries (OQ-3, OQ-14)
    - Reproducer in `spikes/06-prelude/`: a crate with user spec functions, broadcast lemmas, user axioms, and type invariants; classify each emitted assertion as Prelude, Hypothesis of a Source_Element, or uncertain
    - Build one query containing only a function's requires clauses, its parameter type constraints, and the Prelude, and check that it runs
    - Write `FINDINGS.md` with a Decision section: the Prelude classification rule (keeping the D-15 default that uncertain assertions are Hypotheses) and the Precondition_Check query construction
    - _Requirements: 5.4, 5.8, 14.1, 14.6_

  - [x] 2.7 Spike 7: source model extraction and trust constructs (OQ-5, OQ-15, OQ-16)
    - Reproducer in `spikes/07-source-model/`: a crate with modules, `include!`, nested functions, closures, trait impls (local and vstd traits), external, external_body, assume, admit, and a user macro that expands to an assume
    - Determine how to obtain the syntax-level SourceModel (for example a `verus_syn` parse of each Source_File or data from the Verus build), whether macro expansions are visible to a syntax-only Trust_Mapper, the list of Verus attributes, which constructs introduce trusted assumptions, how specifications of vstd trait methods are located, and how the Verus_Arguments exclude functions from verification
    - Determine the Verus and Z3 versions to support and whether Verus already rejects an unexpected Z3 version
    - Write `FINDINGS.md` with a Decision section: the SourceModel extraction method, the known-attribute list, the exclusion detection method, and the supported version lists
    - _Requirements: 3.1, 3.5, 3.11, 3.12, 3.14, 4.2, 5.1, 20.1, 20.5_

  - [x] 2.8 Record spike decisions in code
    - Write `spikes/DECISIONS.md` that summarizes the Decision section of each spike
    - Encode the pinned Verus version or revision, the pinned Verus configuration flags, the supported Verus and Z3 version lists, and the selected integration approach per Verus version in `crates/verus-cov-verus/src/pinned.rs`
    - Encode the goal classifier table of Spike 4 (note strings, indexing callees) and the Verus deny-list with reasons (Spikes 5 and 7) in `pinned.rs`
    - Record in `DECISIONS.md` that the user adopted every spike recommendation on 2026-12-03 (D-5, D-6, D-13, D-15, D-17, D-22, D-25 and the requirement changes), already applied to the requirements, the design, and `defaults.rs` (task 1.2)
    - _Requirements: 7.2, 19.5, 20.1, 20.5_

- [x] 3. Checkpoint - Spike decisions recorded
  - Ensure all tests pass, ask the user if questions arise. Ask the user to confirm `spikes/DECISIONS.md` before tasks 21 and 22 build on it.

- [x] 4. Implement the core data model in `verus-cov-model`
  - [x] 4.1 Implement identifiers, Source_Span, Span_Mark, and column unit (`ids.rs`, `span.rs`)
    - `FunctionId`, `ElementId`, `ObligationId`, `CheckId` as deterministic string identifiers
    - `SourceSpan` (1-based lines and columns, exclusive end), `SpanMark`, `ColumnUnit`
    - A total order on `Option<SourceSpan>` by file path bytes, start line, start column, end line, end column, with null spans last; reused by Failed_Obligation ordering and Shrinking_Pass label ordering
    - _Requirements: 2.6, 8.2, 16.9, 17.1, 17.3_

  - [x] 4.2 Implement source structure and trust types (`source.rs`)
    - `FunctionClass`, `ElementKind` (including `DecreasesClause`), `TrustClass`, `FlagReason`, `FunctionInfo`, `SourceElement` (with its definition span), `TrustedItemKind`, `TrustedItem`
    - `SourceModel`: modules, functions with attributes, bodies, assume and admit sites (from syntax and from the Verus front end), trait linkage, requires, ensures, loop invariant, and decreases clauses (each requires, ensures and decreases clause marked as the function's own or as belonging to a loop, closure or assert-by proof in the body), span candidates with macro invocation chains, Trusted_Items, and the set of Source_Files
    - `TrustMap` as plain data (Function_Classes, Trust_Classes, Missing_Ensures_Flags, Trusted_Base reasons, Diagnostics), so the trust and report crates depend only on the model
    - `ExclusionSet`: the functions that the Verus_Arguments exclude from verification
    - _Requirements: 3.1, 3.10, 4.3, 5.1, 5.9, 13.1_

  - [x] 4.3 Implement obligation and check types (`obligation.rs`, `check.rs`)
    - `ObligationKind` (including `DivisionByZero`), `ObligationCategory`, and `category_of(kind)` as a fixed mapping
    - `CheckResult` including `Stopped`; `CheckRecord` with an optional obligation reference and an optional function reference for Precondition_Checks, Resource_Limit and resources consumed in rlimit units, and duration as a Timing_Field
    - `ProofObligation` (with the nullable target pointer width of Requirement 6.1), `InstrumentationDivergence`, `FailedObligation`
    - _Requirements: 6.2, 6.3, 6.4, 7.7, 14.7, 16.7, 19.4_

  - [x] 4.4 Implement status types (`status.rs`)
    - `StatusReason`, `ObligationStatus`, `ElementStatus`, `ObligationStatusEntry` with a supporting Check_Record identifier, `ElementStatusEntry`
    - Covered and Not_Covered helpers
    - _Requirements: 10.6, 11.1, 11.2_

  - [x] 4.5 Implement report, diagnostic, and analysis result types (`report.rs`, `diagnostic.rs`, `analysis.rs`)
    - `CoverageReport`, `ResultStatus`, `RunMetadata` (including Verus_Cov-added Verus arguments recorded separately from the Verus_Arguments, `TimeBudgetSetting` apart from the Time_Budget in effect, the Z3 executable's SHA-256, and the platform OS and architecture), `Rollups`, `FunctionRollup`, `ModuleRollup`, `CrateRollup` (with the unmapped correction term and the Diagnostic kind counts), `RollupCounts`, `CategoryCounts`, `StatusCounts`, `TrustedBaseSection`, `VacuityWarning`, `PreconditionResult`, `OverApproxNotes`
    - `Diagnostic` with a closed `DiagnosticKind` enum and a nullable Source_Span
    - `AnalysisResult` as plain data (obligations, Check_Records, Obligation_Statuses, Element_Statuses, cores, divergences), so the Report_Writer does not depend on the Core_Analyzer
    - serde derives with lower-snake-case enums; ordered collections only (`BTreeMap` or sorted `Vec`) so serialization is deterministic; map keys are unit-variant enums or strings, never tuples
    - Nullable fields are exactly those of Requirement 16.14; sections that exist for one Result_Status only are omitted (`skip_serializing_if`), not null
    - _Requirements: 12.5, 12.7, 16.2, 16.6, 16.7, 16.8, 16.13, 16.14, 17.10, 19.3, 19.5, 19.8, 20.3, 20.4_

  - [x] 4.6 Write unit tests for the data model
    - Span total order with nulls last, `category_of` for every kind, enum serialization names
    - _Requirements: 2.6, 6.3, 6.4, 8.2_

- [x] 5. Implement the solver and driver abstractions and the test kit
  - [x] 5.1 Define the solver and driver traits in `verus-cov-core` (`solver_api.rs`, `driver_api.rs`)
    - `Label`, `LabelSet`, `CheckOutcome`, `SolverSession` (`initial_check`, `check_with_labels`, `interrupt_handle`), `SolverProvider`, `InterruptHandle`, `QueryAccess`, `HypothesisMap`
    - `VerusDriver`, `VerusResult`, `VerifiedRun`, `RawObligation` (goal, kind hints, owning function, Goal_Element span candidates, Normal_Verus_Run resource limit)
    - `VerusResult::VerificationFailed` also carries the `SourceModel`, because verification_failed reports include syntax-only data (the design enum omits this)
    - _Requirements: 2.3, 5.3, 5.4, 7.2, 16.6, 19.1_

  - [x] 5.2 Implement the mock solver and mock Verus driver in `verus-cov-testkit` (`mock_solver.rs`, `mock_driver.rs`)
    - `MockSolver`: a scripted map from enabled Label set to `CheckOutcome` (result, core, resources, duration), recording every call with its seed, Resource_Limit, and enabled Labels; simulated durations and interrupts so the Time_Budget can be tested without wall-clock time
    - `MockVerusDriver`: scripted `VerusResult` values and version strings
    - _Requirements: 7.1, 8.3, 9.2, 19.1_

  - [x] 5.3 Implement the obligation and oracle generators (`gen_obligation.rs`, `gen_oracle.rs`)
    - G-obligation: obligations with kind, category, owning function, Label sets, unlabelable and unattributed classifications
    - G-oracle: scripted `MockSolver` instances covering `Sat`, `Unsat` with cores, `Unknown`, `ResourceLimitExceeded`, `SolverError`, and `Stopped`
    - These generators are required because the required soundness tests in tasks 8, 9, and 10 use them
    - _Requirements: 7.5, 7.6, 8.5, 8.7, 8.8, 21.3_

  - [x] 5.4 Implement the source model and report generators (`gen_source.rs`, `gen_report.rs`)
    - G-source: functions with random attributes, assume and admit at varied nesting depths, trait linkage, clauses, and spans including null and macro-origin spans
    - G-report: valid coverage data models for both Result_Status values with unique identifiers and resolvable references
    - Used by the property tests in tasks 14 to 19
    - _Requirements: 3.1, 16.9, 16.12_

- [x] 6. Implement the Labeler contract
  - [x] 6.1 Implement the pure Labeler in `crates/verus-cov-core/src/labeler.rs`
    - Generic over the hypothesis representation (a `HypothesisRepr` trait with a `guard(label, hyp)` operation), so the same logic serves AIR expressions, SMT text, and propositional formulas in tests
    - One distinct Label per Source_Element that has an attributed Hypothesis and is not unlabelable; guard every Hypothesis attributed to a labeled element; leave the Prelude, the negated goal, and Hypotheses attributed to no labeled element unguarded
    - Mark elements unlabelable with one Unsupported_Feature Diagnostic per element and obligation; record Unattributed_Hypotheses; treat assertions of uncertain Prelude membership as Hypotheses
    - _Requirements: 5.2, 5.3, 5.4, 5.5, 5.6, 5.7, 5.8, 5.10_

  - [x] 6.2 Write property test for Label assignment
    - **Property 11: Labels are assigned one-per-eligible-element and are distinct within a query**
    - **Validates: Requirements 5.2, 5.4**

  - [x] 6.3 Write property test for labeling preservation
    - **Property 12: Labeling preserves meaning and disabling a Label removes that element's hypotheses**
    - **Validates: Requirements 5.3, 5.5**
    - Includes the G-propquery generator and a brute-force truth-table satisfiability check for small variable counts (`gen_propquery.rs`, `sat.rs` in the test kit)

- [x] 7. Implement obligation identification and the Initial_Check and Confirmation_Check
  - [x] 7.1 Implement obligation identification and classification in `crates/verus-cov-core/src/obligations.rs`
    - One Proof_Obligation per `RawObligation` of a function not in the `ExclusionSet`, counting goals separately when one Z3 query checks several
    - Exactly one Obligation_Kind; unclassified with an Unsupported_Feature Diagnostic when the kind hints match no kind or several; category from `category_of`
    - Owning function is the calling function for callee_precondition; Goal_Element per kind
    - _Requirements: 6.1, 6.2, 6.3, 6.4, 6.5, 6.7, 6.8, 6.10_

  - [x] 7.2 Write property test for obligation identification
    - **Property 13: Obligation identification is a bijection onto non-excluded goals, each with one kind and the category of that kind**
    - **Validates: Requirements 6.1, 6.2, 6.3, 6.4**

  - [x] 7.3 Implement the Initial_Check and Confirmation_Check in `crates/verus-cov-core/src/checks.rs`
    - Initial_Check with all Labels enabled and core requested, under the Normal_Verus_Run limit of that query (no limit when Verus had none); record the Initial_Core (possibly empty) and the Baseline_Cost
    - Confirmation_Check with only Initial_Core Labels under `ceil(Cost_Multiplier × Baseline_Cost)`, including empty and full cores
    - Non-unsat Initial_Check: record an Instrumentation_Divergence and skip the Confirmation_Check and Shrinking_Pass. Non-unsat Confirmation_Check: skip shrinking and leave the Final_Core undefined
    - One Check_Record per Check; both Checks run whether or not the Time_Budget is exhausted and are excluded from it
    - _Requirements: 7.1, 7.2, 7.3, 7.4, 7.5, 7.6, 7.7, 7.8, 7.9, 7.10_

  - [x] 7.4 Write property test for check counts and resource limits
    - **Property 15: Exactly one Initial_Check per eligible obligation, and limits are never-exceeded multiples of baseline**
    - **Validates: Requirements 7.1, 7.4, 7.10, 8.4**

  - [x] 7.5 Write property test for non-unsat Initial and Confirmation results
    - **Property 16: Non-unsat Initial or Confirmation checks suppress shrinking with the right reason**
    - **Validates: Requirements 7.5, 7.6, 7.8, 7.9**

- [x] 8. Implement the Shrinking_Pass and the Time_Budget
  - [x] 8.1 Implement Time_Budget accounting in `crates/verus-cov-core/src/budget.rs`
    - Sum of Shrink_Check durations across the run, counting the elapsed time of the Shrink_Check in progress; Initial_Check, Confirmation_Check, and Precondition_Check time excluded
    - On exhaustion, trigger the `InterruptHandle` of the in-flight Shrink_Check so it returns `Stopped` within the stop latency from `defaults.rs`; refuse to start further Shrink_Checks
    - Use an injectable clock so tests run on simulated time
    - _Requirements: 9.2, 9.7, 7.10_

  - [x] 8.2 Implement the cumulative Shrinking_Pass in `crates/verus-cov-core/src/shrink.rs`
    - Process Initial_Core Labels in ascending span order, then element identifier, null spans last; one Shrink_Check per Label with the Working_Core minus that Label enabled and every Label outside the Working_Core disabled, under `ceil(Cost_Multiplier × Baseline_Cost)`
    - On unsat, remove only the processed Label and record Redundant, whatever core Z3 returns; never drop other Labels on the basis of the returned core
    - Sat: Necessary. Unknown, resource_limit_exceeded, solver_error: Assumed_Necessary with that reason. Stopped or not started: budget_exhausted. Continue regardless of earlier results while the budget lasts
    - Shrinking disabled: no Shrink_Check, Initial_Core elements get shrinking_disabled
    - Runtime guards for the shrinking invariant and the joint-removal invariant that return an internal error on violation
    - _Requirements: 8.1, 8.2, 8.3, 8.4, 8.5, 8.6, 8.7, 8.8, 8.9, 8.10, 8.11, 8.13, 8.14, 9.1, 9.3, 9.6, 9.8, 1.10_

  - [x] 8.3 Write property test for the shrinking invariant
    - **Property 19: Shrinking invariant**
    - **Validates: Requirements 8.10**
    - Required: soundness of Not_Covered claims (Requirement 21)

  - [x] 8.4 Write property test for the joint-removal invariant
    - **Property 20: Joint-removal invariant**
    - **Validates: Requirements 8.11**
    - Required: soundness of Not_Covered claims (Requirement 21)

  - [x] 8.5 Write property test for Shrink_Check transitions
    - **Property 17: Shrink_Check transitions follow the oracle result**
    - **Validates: Requirements 8.5, 8.6, 8.7, 8.8**

  - [x] 8.6 Write property test for label processing order and bounds
    - **Property 18: Labels are processed in span order, at most once each, only within the Initial_Core**
    - **Validates: Requirements 8.2, 8.13, 8.14**

  - [x] 8.7 Write property test for Time_Budget accounting
    - **Property 21: Time-budget accounting and the stopped result**
    - **Validates: Requirements 9.1, 9.3, 9.6, 9.7, 9.8**

- [x] 9. Implement Obligation_Status assignment
  - [x] 9.1 Implement Obligation_Status assignment in `crates/verus-cov-core/src/obligation_status.rs`
    - Exactly one status per pair of a Proof_Obligation and a Source_Element that has a Label or is unlabelable in its query, by the first matching condition (a) to (h) of Requirement 10.2, then the Unattributed_Hypothesis replacement
    - Supporting Check_Record identifiers per Requirement 10.7 to 10.9; one Status_Reason per Assumed_Necessary status and none otherwise; same rules for Trusted and Not_Verified elements
    - Runtime guards for the unsat-backing and complete-disabling invariants that return an internal error on violation; `Stopped` never supports Redundant or Unused
    - _Requirements: 10.1, 10.2, 10.3, 10.4, 10.5, 10.6, 10.7, 10.8, 10.9, 10.10, 21.1, 21.3, 21.6, 1.10_

  - [x] 9.2 Write property test for the unsat-backing invariant
    - **Property 24: Unsat-backing invariant for Not_Covered Obligation_Statuses**
    - **Validates: Requirements 10.7, 21.1**
    - Required: soundness of Not_Covered claims (Requirement 21)

  - [x] 9.3 Write property test for the complete-disabling invariant
    - **Property 25: Complete-disabling invariant**
    - **Validates: Requirements 21.3, 21.6**
    - Required: soundness of Not_Covered claims (Requirement 21)

  - [x] 9.4 Write property test for Obligation_Status totality
    - **Property 22: Obligation_Status totality and one reason per Assumed**
    - **Validates: Requirements 10.1, 10.6**

  - [x] 9.5 Write property test for Obligation_Status precedence
    - **Property 23: Obligation_Status precedence selects the first matching condition**
    - **Validates: Requirements 10.2, 10.5, 10.10**

- [x] 10. Implement Element_Status aggregation
  - [x] 10.1 Implement Element_Status aggregation in `crates/verus-cov-core/src/element_status.rs`
    - Exactly three Element_Statuses per Source_Element; Trusted and Not_Verified (with excluded_by_arguments when set) for all three categories
    - Checked elements: first of Necessary, Assumed_Necessary, Redundant, Unused; Assumed_Necessary reason by the Requirement 11.8 precedence
    - Overrides: Requirement 11.4 (unattributed_hypothesis) applies first; Requirement 11.11 (unsupported_feature, else instrumentation_divergence) applies only when 11.4 does not, with or without Obligation_Statuses
    - Unused with no_hypothesis_occurrence under Requirement 11.3; obligations of unsupported-construct functions count as having an Unattributed_Hypothesis when their Hypotheses cannot be determined
    - _Requirements: 11.1, 11.2, 11.3, 11.4, 11.5, 11.6, 11.8, 11.9, 11.10, 11.11, 21.2_

  - [x] 10.2 Write property test for the element-soundness invariant
    - **Property 28: Element-soundness invariant**
    - **Validates: Requirements 11.10**
    - Required: soundness of Not_Covered claims (Requirement 21)

  - [x] 10.3 Write property test for the per-category no-occurrence invariant
    - **Property 27: no_hypothesis_occurrence and the per-category no-occurrence invariant**
    - **Validates: Requirements 11.3, 21.2**
    - Required: Requirement 21.2 is a soundness criterion for Not_Covered claims

  - [x] 10.4 Write property test for Element_Status aggregation
    - **Property 26: Each element gets exactly three Element_Statuses aggregated by the status precedence**
    - **Validates: Requirements 11.1, 11.2, 11.4, 11.8, 11.11**

  - [x] 10.5 Write property test for Trusted and Not_Verified element statuses
    - **Property 29: Trusted and Not_Verified element statuses**
    - **Validates: Requirements 11.5, 11.6**

- [x] 11. Implement the Vacuity_Checker
  - [x] 11.1 Implement the body-independence check in `crates/verus-cov-core/src/vacuity/body_independence.rs`
    - For postcondition obligations with a defined Final_Core: warn when the Final_Core holds only owner requires-clause Labels and the query has no Unattributed_Hypothesis and no unlabelable element other than an owner requires clause; detail prelude_only or requires_only
    - Warning contents per Requirement 15.4; Diagnostics when the check is not possible (unattributed, unlabelable, or undefined Final_Core); owner requires clauses include trait-inherited ones
    - _Requirements: 15.1, 15.2, 15.3, 15.4, 15.5, 15.6, 15.7_

  - [x] 11.2 Write property test for the body-independence predicate
    - **Property 35: Body-independence warning matches its predicate**
    - **Validates: Requirements 15.1, 15.2, 15.3**

  - [x] 11.3 Implement Precondition_Checks in `crates/verus-cov-core/src/vacuity/precondition.rs`
    - Select Verified and Contains_Assume functions that Verus verifies in the run and that have at least one written or trait-inherited requires clause; one Precondition_Check each through `QueryAccess` and `SolverProvider`
    - Resource limit is the largest Normal_Verus_Run limit of any query of that function; runs regardless of the Time_Budget
    - Map unsat, sat, unknown-type results, and query-construction failure to Precondition_Satisfiability, warnings, and Diagnostics; one Check_Record naming the function; no status changes
    - _Requirements: 14.1, 14.2, 14.3, 14.4, 14.5, 14.6, 14.7_

  - [x] 11.4 Write property test for precondition vacuity
    - **Property 34: Precondition vacuity emits a warning exactly on unsat and changes no status**
    - **Validates: Requirements 14.3, 14.4, 14.5**

- [x] 12. Wire the Core_Analyzer
  - [x] 12.1 Implement `CoreAnalyzer::analyze` in `crates/verus-cov-core/src/analyzer.rs`
    - Process obligations in the D-3 order from `defaults.rs`: open one session per obligation, run the Initial_Check, Confirmation_Check, and Shrinking_Pass, then assign Obligation_Statuses and Element_Statuses, then run the Vacuity_Checker
    - Functions with constructs the Core_Analyzer cannot check per obligation: Assumed_Necessary with unsupported_feature, one Diagnostic per construct, continue with other functions
    - Pass the same Solver_Seed to every Check; return `AnalysisResult` or an internal error from a violated invariant
    - _Requirements: 7.1, 8.1, 11.1, 11.7, 11.9, 19.1, 19.5_

  - [x] 12.2 Write unit tests for Core_Analyzer edge cases
    - Empty Initial_Core, unsat with a smaller returned core, zero Time_Budget, shrinking disabled, unsupported-construct function, all checks unknown
    - _Requirements: 8.6, 8.13, 9.6, 11.7, 11.9_

- [x] 13. Checkpoint - Core algorithms pass against the mock solver
  - Ensure all tests pass, ask the user if questions arise.

- [x] 14. Implement the Trust_Mapper in `verus-cov-trust`
  - [x] 14.1 Implement Function_Class classification (`function_class.rs`, `known_attributes.rs`, `mapper.rs`)
    - Classify every spec, proof, and exec function, including associated functions, trait method declarations, and nested function items, from syntax and attributes only, with external and external_body inherited from enclosing modules, impl blocks, and traits
    - Search bodies for assume and admit at the nesting depths of Requirement 3.5, excluding nested function items; record each site with its enclosing function and span
    - Unknown Verus attributes (list in `known_attributes.rs`, from task 2.7) and uninspectable constructs: one Unsupported_Feature Diagnostic, add to the Trusted_Base, keep the class from inspectable statements
    - _Requirements: 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 3.7, 3.12, 3.14, 3.15, 3.16, 3.17_

  - [x] 14.2 Write property test for Function_Class independence
    - **Property 7: Every function gets exactly one Function_Class, independent of options and checks**
    - **Validates: Requirements 3.1, 3.2**

  - [x] 14.3 Write property test for the Function_Class rule
    - **Property 8: Function_Class matches the syntactic rule**
    - **Validates: Requirements 3.3, 3.4, 3.5, 3.6**

  - [x] 14.4 Implement Trust_Class assignment (`trust_class.rs`, `mapper.rs`)
    - Trusted for assume and admit in non-excluded Contains_Assume functions and for requires and ensures of External_Body functions; Not_Verified for External_Body bodies and decreases clauses, External functions, and functions in the `ExclusionSet` (with excluded_by_arguments); Checked otherwise
    - _Requirements: 3.8, 3.9, 3.10, 3.11, 3.13_

  - [x] 14.5 Write property test for Trust_Class assignment
    - **Property 9: Every Source_Element gets exactly one Trust_Class**
    - **Validates: Requirements 3.8, 3.9, 3.10, 3.11, 3.13**

  - [x] 14.6 Implement the Missing_Ensures_Flag (`missing_ensures.rs`, `mapper.rs`)
    - no_ensures and trait_spec_unknown per Requirement 4; a Diagnostic with the trait path when a trait declaration cannot be located and is not known to be outside the Target_Crate
    - _Requirements: 4.1, 4.2, 4.4, 4.5, 4.6_

  - [x] 14.7 Write property test for the Missing_Ensures_Flag
    - **Property 10: Missing_Ensures_Flag follows the ensures/trait rule**
    - **Validates: Requirements 4.1, 4.2, 4.5**

  - [x] 14.8 Write unit tests for Trust_Mapper Diagnostics
    - Unknown attribute on function, module, impl, and statement; uninspectable macro invocation; unlocatable trait declaration
    - _Requirements: 3.12, 3.14, 4.4_

- [x] 15. Implement span selection and path normalization
  - [x] 15.1 Implement span selection in `crates/verus-cov-report/src/spans.rs`
    - for an element from a macro_rules expansion, the outermost macro_rules invocation site in a Source_File, marked macro_invocation_site, with the span inside the definition kept as the definition span; otherwise direct when a candidate span lies in a Source_File; otherwise the innermost macro invocation site in a Source_File, from the first character of the macro path through its closing delimiter, marked macro_invocation_site; otherwise null, unmapped, and a Diagnostic with the element identifier
    - Discard spans that name unreadable files or out-of-range lines or columns, with a Diagnostic
    - Paths relative to the Target_Crate_Root (rule from `defaults.rs`) or absolute, `/` separators, no `.` or `..`; columns converted to the column unit from `defaults.rs`; tab counts as one unit
    - _Requirements: 17.1, 17.2, 17.3, 17.4, 17.5, 17.6, 17.8, 17.9_

  - [x] 15.2 Write property test for span well-formedness
    - **Property 41: Span well-formedness and path normalization**
    - **Validates: Requirements 17.1, 17.2**

  - [x] 15.3 Write property test for Span_Mark selection
    - **Property 42: Span mark selection follows the direct / invocation-site / unmapped precedence**
    - **Validates: Requirements 17.4, 17.5, 17.6**

  - [x] 15.4 Write unit tests for discarded spans
    - Unreadable file, line past end of file, column past end of line
    - _Requirements: 17.9_

- [x] 16. Implement Rollups and the Trusted_Base_Section
  - [x] 16.1 Implement Rollups in `crates/verus-cov-report/src/rollup.rs`
    - One Rollup per function, per module (functions defined directly in it, including those in impl blocks and trait declarations), and one for the Target_Crate
    - Per category: six Element_Status counts, Coverage_Ratio (null when the denominator is 0), Assumed_Necessary reason counts; Obligation_Kind counts for all nine kinds; Vacuity_Warning counts; Missing_Ensures_Flag count; unmapped count excluding macro_invocation_site
    - Unmapped elements with a known function counted in that function, its module, and the crate; elements with an unknown function, mapped or unmapped, only in the crate, reported as the aggregation correction term; per-kind Diagnostic counts in the crate Rollup
    - Function Rollups identified by function identifier with Rust path and span; module Rollups by module path; crate Rollup by crate name
    - _Requirements: 6.6, 6.9, 12.1, 12.2, 12.3, 12.4, 12.5, 12.6, 12.7, 12.8, 12.9, 12.10, 17.7, 17.10, 20.4_

  - [x] 16.2 Write property test for the category partition
    - **Property 14: Category partition invariant**
    - **Validates: Requirements 6.6, 6.9**

  - [x] 16.3 Write property test for the Rollup count invariant
    - **Property 30: Rollup count invariant**
    - **Validates: Requirements 12.6**

  - [x] 16.4 Write property test for the Rollup aggregation invariant
    - **Property 31: Rollup aggregation invariant**
    - **Validates: Requirements 12.7, 17.7, 17.10**

  - [x] 16.5 Write property test for the Coverage_Ratio
    - **Property 32: Coverage_Ratio is Covered over Covered-plus-Not_Covered, null when the denominator is zero**
    - **Validates: Requirements 12.3, 12.4**

  - [x] 16.6 Implement the Trusted_Base_Section in `crates/verus-cov-report/src/trusted_base.rs`
    - Function list with Function_Class, span, and every reason (with attribute text or construct span for Trust_Mapper Diagnostics)
    - Counts per module (direct functions only, including all-zero modules) and for the crate; body line counts from opening-brace line to closing-brace line, each line once per scope; count of bodies with no span in a Source_File
    - Trusted element list with identifier, kind, span, owning function, and, for verified runs, the Proof_Obligations where each is Necessary or Assumed_Necessary
    - _Requirements: 13.1, 13.2, 13.3, 13.4, 13.5, 13.6, 13.7, 3.17_

  - [x] 16.7 Write property test for Trusted_Base line counting and aggregation
    - **Property 33: Trusted_Base source-line counting and aggregation**
    - **Validates: Requirements 13.5, 13.7**

- [x] 17. Implement the JSON Schema, report assembly, and report writing
  - [x] 17.1 Write the JSON Schema document and schema registry
    - `schema/coverage-report-1.0.0.schema.json`: JSON type, non-empty description, nullability (exactly the fields of Requirement 16.14), and enum values for every field; a sort key (`x-sort-key`) for every array; `x-timing-field: true` on every Timing_Field, including the Time_Budget in effect, and on no other field, so the Time_Budget setting stays unmarked; the Diagnostic kinds; the fixed over-approximation statement texts
    - `crates/verus-cov-report/src/schema.rs`: `SCHEMA_VERSION` constant and a registry from Schema_Version to embedded schema document
    - _Requirements: 16.3, 16.5, 16.14, 19.6, 19.8, 20.3, 21.4, 21.5, 21.7, 22.2, 22.3_

  - [x] 17.2 Implement Failed_Obligation listing in `crates/verus-cov-report/src/failed.rs`
    - One entry per Failed_Obligation with the Goal_Element span (null and unmapped when none) and the Verus message unchanged, ordered by the span order with null spans last in Verus order
    - _Requirements: 2.3, 2.4, 2.6_

  - [x] 17.3 Write property test for Failed_Obligation ordering
    - **Property 6: Failed_Obligation ordering is the specified total order with nulls last**
    - **Validates: Requirements 2.3, 2.6**

  - [x] 17.4 Implement `ReportWriter::build` in `crates/verus-cov-report/src/writer.rs`
    - Top-level Schema_Version, Result_Status, column unit, Target_Crate_Root, fixed statements, run metadata (versions, Verus_Arguments in order, Verus_Cov-added arguments, effective option values, the Time_Budget setting and the Time_Budget in effect, Time_Budget exhaustion and budget_exhausted count, timing fields and per-group Check duration sums with 0 for groups that did not run)
    - Sections for both Result_Status values (Diagnostics, Trusted_Base_Section, functions with Missing_Ensures_Flag, Source_Elements); verified-only sections; verification_failed-only Failed_Obligations; nulls exactly where Requirement 16.14 lists
    - Cores and enabled Labels written as Source_Element identifier lists; deterministic unique identifiers; every array sorted by its schema sort key
    - _Requirements: 2.4, 4.3, 9.4, 16.2, 16.6, 16.7, 16.8, 16.9, 16.10, 16.13, 16.14, 19.3, 19.4, 19.8, 21.4, 21.5, 21.7, 22.2, 22.3, 22.4_

  - [x] 17.5 Write property test for field presence and null discipline
    - **Property 37: Report field presence and null discipline per Result_Status**
    - **Validates: Requirements 16.2, 16.6, 16.7, 16.8, 16.13, 16.14**

  - [x] 17.6 Write property test for schema validity and identifier integrity
    - **Property 38: Reports validate against their schema with unique ids and resolvable references**
    - **Validates: Requirements 16.4, 16.9**

  - [x] 17.7 Write property test for array ordering
    - **Property 39: Arrays are sorted by their documented sort key**
    - **Validates: Requirements 16.10**

  - [x] 17.8 Write property test for Diagnostic counts and timing sums
    - **Property 45: Diagnostic kind counts and timing sums are faithful aggregates**
    - **Validates: Requirements 20.4, 22.2, 22.3, 22.4**

  - [x] 17.9 Implement atomic report writing in `crates/verus-cov-report/src/atomic.rs`
    - Refuse an output path that names a Source_File; serialize as UTF-8 without a byte order mark to a temporary file in the destination directory, then rename over the target; return the path and operating-system error on failure
    - _Requirements: 1.8, 1.9, 1.13, 2.8, 16.1_

  - [x] 17.10 Write property test for atomic writes
    - **Property 5: Report write is atomic**
    - **Validates: Requirements 1.13, 2.8**

  - [x] 17.11 Write unit tests for fixed statements and schema versioning
    - Fixed statement texts equal the schema-documented texts; a snapshot test fails when the published schema for an existing Schema_Version changes
    - _Requirements: 16.5, 21.4, 21.5, 21.7_

- [x] 18. Implement the Report_Parser
  - [x] 18.1 Implement `ReportParser::parse` in `crates/verus-cov-report/src/parser.rs`
    - Check in order: UTF-8 JSON, Schema_Version present, Schema_Version in the registry, validation against that schema with `jsonschema` at runtime, identifier uniqueness and reference resolution; return an error naming the first failing condition and no value
    - Deserialize into the same data model that the Report_Writer serializes
    - _Requirements: 16.11, 16.15_

  - [x] 18.2 Write property test for the report round trip
    - **Property 36: Report round-trip**
    - **Validates: Requirements 16.11, 16.12**

  - [x] 18.3 Write property test for parser rejection
    - **Property 40: Parser rejects malformed input naming one failing condition**
    - **Validates: Requirements 16.15**

- [x] 19. Implement the Terminal_Summary
  - [x] 19.1 Implement the Terminal_Summary in `crates/verus-cov-report/src/summary.rs`
    - Verified runs: Result_Status, Spec and Safety Coverage_Ratios as percentages within 0.05 points (undefined when the denominator is 0), six Element_Status counts for Spec and Safety, External_Body, External, and Contains_Assume function counts, Vacuity_Warning and Diagnostic totals, Time_Budget exhaustion, report path, and the over-approximation statement
    - verification_failed runs: only the Requirement 2.5 and 2.7 content, first 10 Failed_Obligation spans with unmapped shown for nulls and a count of the rest
    - At most 20 lines; every value read from the Coverage_Report written in the same run
    - _Requirements: 2.5, 2.7, 18.1, 18.2, 18.3, 18.4, 18.5_

  - [x] 19.2 Write property test for summary fidelity
    - **Property 43: Terminal_Summary values equal report values within tolerance and fit the line budget**
    - **Validates: Requirements 18.1, 18.2, 18.4**

  - [x] 19.3 Write unit tests for the Terminal_Summary
    - More than 10 Failed_Obligations, null spans, the not-computed statement, the over-approximation statement
    - _Requirements: 2.5, 2.7, 18.3, 18.5_

- [x] 20. Checkpoint - Trust_Mapper and report layer pass
  - Ensure all tests pass, ask the user if questions arise.

- [x] 21. Implement the Solver_Driver in `verus-cov-solver`
  - [x] 21.1 Implement the Z3 session in `crates/verus-cov-solver/src/z3_session.rs`
    - Drive a Z3 process over SMT-LIB2: `:produce-unsat-cores`, `smt.random_seed` and `sat.random_seed` set to the Solver_Seed, each Check in its own push/pop scope or fresh context (per task 2.8), `check-sat-assuming` over the enabled Labels, `get-unsat-core`
    - Per-Check Resource_Limit and resources consumed from the `rlimit-count` statistic using the mechanism from Spike 2, both in rlimit units; minimum limit from `defaults.rs` when set
    - Map `reason-unknown` to unknown or resource_limit_exceeded as Verus does; process and protocol failures to solver_error; implement `SolverSession` and `SolverProvider`
    - _Requirements: 7.2, 7.3, 7.4, 8.4, 19.1, 19.4_

  - [x] 21.2 Implement Check interruption (`interrupt.rs`, `z3_session.rs`)
    - `InterruptHandle` that stops an in-flight Check within the stop latency (Z3 interrupt, or kill and restart the process), returns `Stopped`, and leaves the session usable for later Initial_Checks and Confirmation_Checks
    - _Requirements: 9.2, 21.3_

  - [x] 21.3 Write integration tests against a real Z3
    - Small handwritten SMT queries: unsat with core, sat, resource limit exceeded, interrupt within 1 second, identical results for repeated Checks with the same seed; skipped when Z3 is not installed
    - _Requirements: 7.3, 8.8, 9.2, 19.1_

- [x] 22. Implement the Verus_Driver in `verus-cov-verus`
  - [x] 22.1 Implement the Verus process runner in `crates/verus-cov-verus/src/runner.rs`
    - Locate Verus per `defaults.rs`; pass every Verus_Argument once, byte-identical, in order, as a separate `OsString` with no shell; append the pinned flags from `pinned.rs` and record them separately
    - Classify the outcome from `--output-json`: Verified, VerificationFailed (with Failed_Obligations, messages unchanged, span candidates, and the SourceModel), VerusError (stderr untruncated), CannotStartVerus (operating-system error); compute the `ExclusionSet` per Spike 7; measure the Verus wall time
    - _Requirements: 1.1, 1.5, 1.12, 2.1, 2.3, 3.11, 22.2_

  - [x] 22.2 Implement preflight checks in `crates/verus-cov-verus/src/preflight.rs` and `unsupported_args.rs`
    - Detect the Verus and Z3 versions; reject unsupported or undeterminable versions against the lists in `pinned.rs`; reject every argument on the unsupported-argument deny-list with its documented reason
    - _Requirements: 20.1, 20.2, 20.5, 20.6_

  - [x] 22.3 Write property test for the unsupported-argument deny-list
    - **Property 46: Unsupported-argument deny-list membership**
    - **Validates: Requirements 20.2**

  - [x] 22.4 Implement SourceModel extraction in `crates/verus-cov-verus/src/source_model.rs`
    - By the method chosen in Spike 7: every function and every Source_Element (exec and proof statements, requires, ensures, loop invariant clauses) in all functions, including External, External_Body, trait declarations, and unverified functions
    - Attributes, assume and admit sites, trait linkage, element kinds, owning functions, span candidates with macro invocation chains, the Source_File set, and deterministic identifiers
    - _Requirements: 3.1, 5.1, 5.9, 17.4, 17.5, 19.5_

  - [x] 22.5 Implement obligation enumeration and kind hints in `crates/verus-cov-verus/src/obligations.rs`
    - Enumerate per-goal obligations from goal labels and `AssertIdKind` and SST ids; derive kind hints, including overflow versus bounds, by the rules from Spike 4; owning function, Goal_Element span candidates, and the Normal_Verus_Run limit per query; apply the repeated-goal rule from Spike 5
    - _Requirements: 6.1, 6.2, 6.3, 6.5, 6.7, 6.8, 6.10, 7.2_

  - [x] 22.6 Implement the primary driver in `crates/verus-cov-verus/src/primary/`
    - Define the sidecar format as serde types in `crates/verus-cov-model/src/sidecar.rs`; the patched Verus depends on `verus-cov-model` by path and is built with the pinned Verus revision's own toolchain as a separate executable, never linked into the workspace
    - Patch and build script for the pinned Verus revision: coverage observer and AIR-level hook that guard each Source_Element's Hypotheses through the `Labeler` from task 6.1, record unlabelable elements and Unattributed_Hypotheses, apply the Prelude rule from Spike 6, and emit per-function labeled SMT-LIB, the Label-to-element map, and the goal-label map as a sidecar
    - Run the patched Verus as a child process and read its sidecar; `QueryAccess` that opens a Solver_Driver session per obligation with the other goal labels disabled, and builds Precondition_Check queries from requires clauses, parameter type constraints, and the Prelude
    - _Requirements: 5.2, 5.3, 5.4, 5.5, 5.6, 5.7, 5.8, 5.10, 6.1, 14.1, 14.6_

  - [x] 22.7 Implement the fallback driver in `crates/verus-cov-verus/src/fallback/`
    - Run Verus with `--log smt`, parse the emitted SMT-LIB per query, attribute assertions to Source_Elements from query comments and the AIR log, insert guards by text rewriting through the same `Labeler`, and count every unattributable Hypothesis as an Unattributed_Hypothesis
    - Same `VerusDriver` and `QueryAccess` traits as the primary driver; the CLI selects the driver from `pinned.rs`
    - _Requirements: 5.2, 5.3, 5.4, 5.6, 5.7, 5.8, 5.10, 6.1_

  - [x] 22.8 Write integration tests for labeling preservation
    - On a small fixture crate, with both drivers where available: every Initial_Check returns unsat (no Instrumentation_Divergence), and Labels returned in cores map to Source_Elements; skipped when Verus is not installed
    - _Requirements: 5.5, 7.6_

- [x] 23. Implement the CLI and wire the pipeline
  - [x] 23.1 Implement argument separation and option validation in `crates/verus-cov-cli/src/args.rs`
    - `split_arguments` by the D-9 rule from `defaults.rs`: tokens before `--` with the reserved prefix are Verus_Cov_Options, every other token and every token after `--` is a Verus_Argument, byte-identical and in order
    - Report every unrecognized option, missing value, duplicate, and out-of-range value with the accepted values; fill absent options from the Default_Settings; parse the duration format
    - _Requirements: 1.2, 1.3, 1.4, 1.11, 8.12, 9.5, 19.2, 19.7_

  - [x] 23.2 Write property test for argument separation
    - **Property 1: CLI argument pass-through is an order-preserving, byte-exact partition**
    - **Validates: Requirements 1.1, 1.2**
    - Includes the G-argv generator (spaces, quotes, shell metacharacters, option names, separators)

  - [x] 23.3 Write property test for option validation
    - **Property 2: Verus_Cov_Option value validation accepts exactly the documented sets**
    - **Validates: Requirements 1.11, 8.12, 9.5, 19.7**

  - [x] 23.4 Implement the Exit_Status mapping in `crates/verus-cov-cli/src/exit.rs`
    - Success 0, Verification_Failure 1, Usage_Error 2, Verus_Error 3, Unsupported_Configuration 4, Report_Write_Failure 5, Internal_Error 6, defined in this one place
    - _Requirements: 1.7_

  - [x] 23.5 Write property test for the exit-code mapping
    - **Property 3: Exit_Status to exit-code mapping is injective and in range**
    - **Validates: Requirements 1.7**

  - [x] 23.6 Implement the pipeline in `crates/verus-cov-cli/src/pipeline.rs` and `main.rs`
    - Order: parse options, preflight, run Verus, then either the verification_failed path (Trust_Mapper, report, summary, no Check) or the verified path (Trust_Mapper, Labeler through the driver, Core_Analyzer, Vacuity_Checker, report, atomic write, summary)
    - Compute the default Time_Budget from the measured Verus time when the option is absent; measure total run time
    - Map every outcome to its Exit_Status per the design table: no report and no summary for Usage_Error, Verus_Error, Unsupported_Configuration, and Internal_Error; Verification_Failure takes precedence over a report write failure and still prints the summary; never write a Source_File
    - Inject `VerusDriver` and `SolverProvider` so tests run with the mocks from task 5.2
    - _Requirements: 1.5, 1.6, 1.8, 1.9, 1.10, 1.12, 1.13, 2.1, 2.2, 2.8, 18.1, 18.6, 19.3, 20.7, 22.2_

  - [x] 23.7 Write property test for the Success exit status
    - **Property 4: A verified, written run yields Success regardless of report contents**
    - **Validates: Requirements 1.6**

  - [x] 23.8 Write property test for seeds and determinism
    - **Property 44: One seed to every Check, and deterministic reports modulo timing**
    - **Validates: Requirements 19.1, 19.5, 19.6**

  - [x] 23.9 Write unit tests for CLI outcomes
    - Default fill-in, the malformed-option table, untruncated Verus stderr, no Check after a verification failure, no summary for error statuses, unchanged report file on Unsupported_Configuration
    - _Requirements: 1.3, 1.4, 1.5, 2.2, 18.6, 20.7_

- [x] 24. Checkpoint - End-to-end pipeline wired
  - Ensure all tests pass, ask the user if questions arise.

- [x] 25. Write integration tests on Verus fixture crates
  - [x] 25.1 Implement the integration harness and a smoke test
    - Harness in `crates/verus-cov-cli/tests/integration/` that builds the `verus-cov` binary, runs it on a fixture crate in `tests/fixtures/`, and runs only when `VERUS_COV_INTEGRATION=1` and Verus is installed
    - Fixture `tests/fixtures/verified_basic/` and a smoke test: exit code 0, schema-valid verified report, Report_Parser reads it
    - _Requirements: 1.6, 16.4, 16.11_

  - [x] 25.2 Write an integration test for Necessary and Not_Covered statuses
    - Fixture `dead_assert/`: a needed proof statement is Necessary or Assumed_Necessary; an unneeded assert is Redundant or Unused with an unsat supporting Check_Record
    - _Requirements: 8.5, 8.7, 10.2, 21.1_

  - [x] 25.3 Write an integration test for verification failure
    - Fixture `failing/`: Verification_Failure exit code, verification_failed report with Failed_Obligations, no Check_Record, summary content
    - _Requirements: 2.1, 2.2, 2.3, 2.5, 2.7_

  - [x] 25.4 Write an integration test for unsupported configurations
    - An argument on the deny-list and a shim `verus` executable that reports an unsupported version: Unsupported_Configuration exit code, no report, existing report file unchanged
    - _Requirements: 20.1, 20.2, 20.5, 20.6, 20.7_

  - [x] 25.5 Write an integration test for macro spans
    - Fixture `macro_spans/`: a macro_rules element mapped direct, a user macro element mapped to its invocation site, and an unmapped element with a Diagnostic
    - _Requirements: 17.4, 17.5, 17.6_

  - [x] 25.6 Write an integration test for assume and admit
    - Fixture `assume_admit/`: Contains_Assume class, Trusted elements, Trusted_Base counts, and the covering-obligation list of each Trusted element
    - _Requirements: 3.5, 3.7, 3.8, 13.1, 13.2, 13.4_

  - [x] 25.7 Write an integration test for external_body
    - Fixture `external_body/`: External_Body class, Trusted requires and ensures, Not_Verified body elements, body line counts
    - _Requirements: 3.4, 3.9, 3.13, 13.5_

  - [x] 25.8 Write an integration test for unsatisfiable preconditions
    - Fixture `unsat_preconditions/`: one unsatisfiable_preconditions warning with all requires-clause spans and the Check_Record identifier, statuses unchanged
    - _Requirements: 14.1, 14.3_

  - [x] 25.9 Write an integration test for body-independent postconditions
    - Fixture `body_independent/`: one prelude_only and one requires_only body_independent_postcondition warning
    - _Requirements: 15.1, 15.2, 15.3, 15.4_

  - [x] 25.10 Write an integration test for determinism
    - Two runs on `verified_basic/` that differ only in the report output path produce reports equal as JSON after Timing_Fields are removed; one pair with an explicit Time_Budget and one pair with the default Time_Budget, which the report records as a setting apart from the Time_Budget in effect
    - _Requirements: 19.3, 19.5, 19.8_

  - [x] 25.11 Write an integration test for source-file immutability
    - Fixture source checksums are unchanged after Success, Verification_Failure, Usage_Error, and Report_Write_Failure runs, including an output path that names a source file
    - _Requirements: 1.8, 1.9, 1.13_

- [x] 26. Implement the overhead benchmark harness
  - [x] 26.1 Implement the Overhead_Ratio harness in `bench/overhead/`
    - Read the Benchmark_Set from a config file (D-4 placeholder: the fixture crates, replaceable by user-chosen crates) with Verus_Arguments per crate
    - Per crate: one unmeasured warm-up run of each side, then 5 measured CLI runs with the Default_Settings and 5 measured Verus runs, alternating, timed from process start to exit; report the ratio of medians, undefined when any CLI run does not exit with Success; record Verus and Z3 versions; exit non-zero when a defined ratio is 10 or more
    - _Requirements: 22.1_

  - [x] 26.2 Write unit tests for the harness
    - Median computation, run alternation order, the undefined-ratio rule, threshold check
    - _Requirements: 22.1_

- [x] 27. Final checkpoint - Ensure all tests pass
  - Ensure all tests pass, ask the user if questions arise.

- [x] 28. Build the VS Code editor extension in `editors/vscode/`
  - [x] 28.1 Set up the extension project
    - `package.json` (`engines.vscode`, activation on a workspace containing a report file, the commands, settings and theme colours of the design), `tsconfig.json`, npm scripts `build`, `test` and `package`, `.vscodeignore`, and a `.gitignore` for `node_modules/` and `out/`
    - The pure modules `report.ts`, `columns.ts`, `classify.ts` and `stale.ts` import nothing from `vscode`; mocha runs their tests under plain Node
    - `engines.vscode` `^1.131.0`, using only APIs available in 1.131.0, so the extension installs in Kiro 1.4.62 as well as VS Code
    - _Requirements: 23.20_ (design: [Editor Extension](design.md#editor-extension), Location and stack)

  - [x] 28.2 Implement report reading in `report.ts`
    - Read a report, accept schema major version 2 and ignore unknown fields, refuse other versions with a message naming the version
    - `verification_failed` reports yield no elements and a failed state for the status bar
    - Resolve span files against `target_crate_root` (absolute paths kept), resolve symbolic links, and index elements by file; when two reports cover a file the newer report file wins
    - Join `element_statuses` of one category with `source_elements`; count unmapped elements
    - Unit tests: relative and absolute paths, two reports for one file, refused versions, a failed report, unmapped counts
    - _Requirements: 23.1, 23.12, 23.15, 23.16_

  - [x] 28.3 Implement column conversion in `columns.ts`
    - `unicode_scalar_values`, `utf8_bytes` and `utf16_code_units` to UTF-16 code units from the line's text; a tab is one unit; exclusive ends
    - A column past the line end is clamped; a line past the document end drops the element and counts it as out of range
    - Unit tests: each unit with `é`, a character outside the Basic Multilingual Plane, and a tab; clamping; out-of-range lines
    - _Requirements: 23.9, 23.10, 23.11_

  - [x] 28.4 Implement classification in `classify.ts`
    - The colour table: red for `exec_statement` unused or redundant and for any `not_verified`; orange for `trusted`; grey for the other kinds unused or redundant; nothing for `necessary` and `assumed_necessary`; grey suppressed when `showUnusedProof` is off
    - Segments: each character gets the colour of the innermost element containing it (outer ranges minus inner ones); equal spans form one segment in the most severe colour and keep every element for the hover
    - Per-line gutter and scrollbar colour: the most severe on the line
    - Unit tests: every kind and status, nested spans both ways (covered inside uncovered, uncovered inside covered), equal spans, the line marks
    - _Requirements: 23.2, 23.3, 23.5, 23.6, 23.7, 23.8_

  - [x] 28.5 Implement the out-of-date rule in `stale.ts`
    - Dimmed when the document has unsaved changes, or when the file's modification time is later than the report file's modification time minus `run_metadata.total_run_ms`
    - Unit tests: just before, at and just after the estimated run start; unsaved changes alone
    - _Requirements: 23.14_

  - [x] 28.6 Implement the decorations and the hover
    - `decorations.ts`: normal and dimmed decoration types for red, orange and grey, from the contributed theme colours (defaults for dark, light and high-contrast themes), with gutter and overview ruler marks; applied to every visible editor, updated on editor, document, save and report changes
    - `hover.ts`: per element, kind, owning function, status and reason, the one-line meaning, the macro definition's location for invocation-site elements, the counts of goals for which it is necessary and unused; a first line when the file is out of date
    - _Requirements: 23.8, 23.14, 23.17, 23.18_

  - [x] 28.7 Implement the commands, settings and status bar in `extension.ts`
    - Commands `verusCov.toggle`, `verusCov.switchCategory`, `verusCov.nextUncovered`, `verusCov.previousUncovered`, `verusCov.reload`, `verusCov.run` (an integrated terminal running `verusCov.command` with `verusCov.arguments` in `verusCov.workingDirectory`)
    - File system watchers on `verusCov.reportFiles`
    - The status bar item (category, red count, out-of-date note) and its tooltip (report path, counts per colour, unmapped and out-of-range counts); clicking it switches the category
    - A command only the tests call, returning the ranges and colours applied to an editor
    - _Requirements: 23.4, 23.5, 23.13, 23.18, 23.19_

  - [x] 28.8 Add fixture reports and the extension tests
    - Run verus-cov on `examples/tutorial` and `tests/fixtures/macro_spans`; commit the reports and copies of their sources under `editors/vscode/test/fixtures/`, with `target_crate_root` replaced by a placeholder the tests fill in (no absolute path in the repository)
    - A unit test validates each fixture against `crates/verus-cov-report/schema/coverage-report-2.1.0.schema.json` with ajv
    - Extension tests with `@vscode/test-electron`, run in the local VS Code named by `VERUS_COV_CODE` when set, otherwise in a downloaded one: the ranges and colours on a fixture source, dimming after an edit and its removal after undo, the category switch, `nextUncovered`
    - _Requirements: 23.1 to 23.19_

  - [x] 28.9 Document and package the extension
    - A README section: installing from the `.vsix`, the colours and what to do about each, the out-of-date dimming, the settings and commands
    - `docs/static-architecture.md`: the extension as a reader of the report
    - `npm run package` builds the `.vsix`; check it installs in Kiro and in VS Code and highlights the tutorial
    - _Requirements: 23.20_

- [x] 29. Checkpoint - Editor extension
  - Ensure `npm test` in `editors/vscode/` passes and the `cargo` tests are unchanged, ask the user if questions arise.

- [x] 30. Implement `cargo verus-cov` (Requirement 24, added on the user's word on 2026-12-04)
  - [x] 30.1 Plan a package's run in `crates/verus-cov-cli/src/cargo.rs`
    - Read `cargo metadata`; resolve features as resolver 2 does over normal dependencies (`dep:`, `dep/feature`, `dep?/feature`, declaration features and `default-features`); choose the vstd root from vstd's `std` and `alloc`; list the Verus crates in dependency order; refuse a missing package, a non-Verus package, a package without a library, an unknown feature, an unresolved dependency and a cycle
    - Unit tests on hand-written metadata (`src/cargo/tests.rs`)
    - _Requirements: 24.1, 24.2, 24.5, 24.7_
  - [x] 30.2 The `cargo-verus-cov` binary
    - `cargo verus check --message-format=json` into `<target-dir>/verus-cov/check` for the ordinary dependencies, exports with the chosen root into `<target-dir>/verus-cov/export-<root>`, `verus-cov` in the package directory with `--cfg`, `-L`, `--extern`, `--import` and the `CARGO_PKG_*` variables; exit codes 2, 3 and 4 as `verus-cov`'s
    - Integration tests on `tests/fixtures/cargo_workspace` (`tests/integration/cargo_wrapper.rs`)
    - README "Crates with dependencies"
    - _Requirements: 24.1 to 24.9_

- [x] 31. Attribute the Hypotheses a real Cargo workspace showed unattributed (on the user's word, 2026-12-04)
  - Patch: a trait method implementation's inherited requires carry the crate's declaration's Labels; a lifted closure's axiom and an associated type binding (`proj%`) of a bound are Prelude, and so is `charInv`
  - SourceModel: a `broadcast use` in a body is a proof statement; a `const` item with a value inside `verus!` is a function (`DeclarationForm::ConstItem`)
  - Mapping: a block's tail spanned as the whole block maps to the tail expression
  - Fallback: the closure axiom and associated type bindings are Prelude
  - Fixtures `local_trait_requires`, `body_broadcast_use`, `prelude_axioms`, `const_item` with `primary_driver` tests; unit tests
  - _Requirements: 3.1, 5.2, 5.10, 11.4_

- [x] 32. Check several Proof_Obligations at once (Requirement 25, added on the user's word on 2026-12-05)
  - [x] 32.1 Share the Time_Budget between workers
    - `TimeBudget` takes `&self` and charges the busy time: the wall-clock time during which at least one Shrink_Check runs; the deadline interrupts every Shrink_Check in progress
    - Unit tests: overlapping checks charged once, every check interrupted, threads sharing one budget
    - _Requirements: 9.2, 9.7, 25.4_
  - [x] 32.2 Run obligations on workers
    - `SolverProvider::fork`; the Core_Analyzer runs each obligation on the next free worker and merges what each adds in the D-3 order; `--verus-cov-jobs=<n>` (1 to 1024, default the available parallelism)
    - Property 44 runs its two pipelines with 1, 2 or 4 Jobs and compares the reports
    - _Requirements: 1.11, 25.1 to 25.3_

- [x] 33. Attribute the last Hypotheses of the real workspace (on the user's word, 2026-12-05)
  - Patch: the body of a `via` function is labelled with that function's elements in the termination query that inlines it
  - SourceModel: an associated const is a function like a free one; a const's value is its definition, Prelude by 5.10, so its only elements are its ensures clauses, and it is exempt from the body-independence check; the `when` condition of a decreases clause is a requires clause
  - Fixtures `via_decreases`, `impl_const`, `const_item` (an `exec const` with an ensures clause) with `primary_driver` tests; unit tests
  - _Requirements: 3.1, 5.2, 5.10, 11.4, 15.8_

- [x] 34. Make the fake Z3's interrupt test independent of load
  - The fake logs `SOLVING` once its signal handling is in place and answers a SIGINT from `wait`, not a polling loop; the test interrupts only after `SOLVING`

- [x] 35. Shrink a core Z3 could not confirm from every Label (on the user's word, 2026-12-05)
  - `Checked::Fallback` defers the obligation; `each_obligation` runs the Fallback_Passes in a second round on reopened sessions, from every Label of the query, backed by the Initial_Check; `Stage::Fallback` in `obligation_status.rs`
  - Report schema 2.2.0: `final_core` may be an array when the Confirmation_Check was not unsat
  - Unit tests in `analyzer.rs` and `obligation_status.rs`; `analyzer_edge_cases.rs` and Property 16 updated; schema snapshot tests
  - _Requirements: 7.5, 7.8, 8.15, 9.3, 10.2, 25.1_

- [x] 36. Build scripts and binary targets in `cargo verus-cov` (on the user's word, 2026-12-05)
  - The build's `build-script-executed` messages give each crate's cfgs, environment and `OUT_DIR`; `--bin <name>` and a package with only binaries; `CrateType` in the plan
  - Fixture packages `generated` (a build script that writes a `verus!` file, a cfg and a variable; a binary) and `tool` (binary only); unit tests in `src/cargo/tests.rs`; `cargo_wrapper.rs` integration tests
  - _Requirements: 24.6, 24.7, 24.10, 24.11_

- [x] 37. Test spec function bodies under Labels
  - Fixture `spec_fn_bodies`: a revealed opaque spec function and a recursive one revealed with fuel are spec Necessary, a spare reveal is not, and a recursive spec function's termination obligation has no Unattributed_Hypothesis (`tests/integration/spec_fn_bodies.rs`)
  - _Requirements: 3.1, 5.2, 11.4_

- [x] 39. The forking Check solver (Requirement 26, added on the user's word on 2026-12-05)
  - `crates/verus-cov-solver/fork-helper/` (`z3fork.c`, `build.sh`, README with the measured agreement and speed); fork mode of `Z3Session` (`Z3Provider::forking`, `Z3Session::start_forking`); `VERUS_COV_Z3_FORK` in `verus_cov_cli::tools`
  - `tests/real_z3_fork.rs` runs the session tests of `real_z3.rs` on the helper (shared body `tests/real_z3/body.rs`) and compares helper and executable result for result; integration test `the_fork_solver_runs_the_checks`
  - _Requirements: 26.1 to 26.6_

- [x] 40. Close two open items of the decision log
  - A user's `--emit` does not stop the run (integration test `a_users_emit_argument_does_not_stop_the_run`)
  - The unlisted goal notes were audited against the pinned Verus source; four notes added to `UNCLASSIFIED_GOAL_NOTES`

- [x] 41. A second supported Verus version
  - `primary-patch/verus-0.2026.12.05.6b7d896.patch` (the patch ported to Verus commit `6b7d8968`); `SupportedVerus::patch_sha256` per version; the renamed bit-vector goal note accepted; the version-bound tests choose by the build's version (`cargo_wrapper.rs` skips on another version's build)
  - The default Time_Budget is 10× the Verus time, capped at 30 minutes (`defaults.rs`)

- [x] 42. Groups in the Fallback_Pass (Requirement 8.16)
  - `shrink.rs`: `ShrinkInput::unconfirmed_core`, the Labels outside it first and in doubling groups, the known-failing group skipped; unit tests of the group sequence, of a failed group, of a pass with nothing to remove and of a stopped group
  - Measured on the kernel crate whose one Fallback_Pass took most of the run (`spikes/DECISIONS.md`)

- [x] 43. Uses of a crate's ensures clauses in other crates (Requirement 27)
  - Patch: `VERUS_COV_TRACK`, a Label per ensures clause of a Tracked_Crate's imported function, `external` and `tracked_crates` in `elements.json` (`SIDECAR_VERSION` 6); both supported versions
  - `QueryRef::ExternalUse`, `QueryAccess::external_elements` and `externals`; `verus-cov-core/src/external.rs` (the External_Pass, unit tests); `verus-cov-model/src/external.rs` (the External_Uses file)
  - `cargo verus-cov --track` and `--workspace`; `verus-cov-cli/src/workspace.rs` (the Workspace_Summary, unit tests); the integration test on the `cargo_workspace` fixture

- [x] 44. Plain Checks, and the workspace run's follow-ups (Requirements 7.11, 27)
  - `smt.rs` (`plain_header`, `plain_script`, `leading_options`), `z3_session.rs` (the retry, the shared set of plain obligations, fork mode), `SolverSession::core_is_every_label`
  - `--workspace-report-dir`; a failed package named in the Workspace_Summary; the External_Uses file without its Unused pairs
  - Measured on a workspace of nine Verus packages (`spikes/DECISIONS.md`)

- [x] 45. Spec function bodies, broadcast lemmas and macro-written clauses from other crates (Requirement 27.11, 27.12)
  - Patch: `guard_axioms`, `extern_body_id`, `extern_broadcast_id`; `kind` in the sidecar's external elements (`SIDECAR_VERSION` 7); both supported versions
  - `ExternalKind`; External_Uses file 1.1.0; `workspace.rs`: the join by function and place, bodies to statements, broadcast lemmas to clauses, statuses of the unmatched
  - Fixture package `broadcasts`, the macro `above!`; the workspace integration test

- [x] 46. The Replacement_Pass (Requirement 28)
  - `--verus-cov-replaceable`; `verus-cov-core/src/replace.rs`, `verus-cov-model/src/replace.rs` (the Replacement file 1.0.0); the analyzer's third round; the summary lines
  - Fixture `replaceable` and its integration test; measured on a 20,000-line crate (`spikes/DECISIONS.md`)

- [x] 38. A script to move `verus.patch` to another Verus commit
  - `primary-patch/port.sh` (three-way apply, drift and conflict report, optional build with `build.sh` overrides) and `PORTING.md` (what to change, the drift measured on 2026-12-05, what upstream's `AirObserver` would cover)

## Notes

- No task is optional. The soundness property tests, Properties 19 and 20 (tasks 8.3, 8.4), 24 and 25 (tasks 9.2, 9.3), and 27 and 28 (tasks 10.2, 10.3), must never be dropped, whatever else is cut.
- Each property test uses proptest with at least 100 cases and carries a comment tag `Feature: verus-cov, Property <n>: <property text>`.
- Pure core tasks (4 to 19) use only the mock solver and synthetic generators and do not wait for the spikes. Tasks 21 and 22 build on `spikes/DECISIONS.md`.
- Open Decisions Needed are implemented with the design's defaults in `crates/verus-cov-model/src/defaults.rs` (Default_Settings, D-2, D-3, D-5, D-9, D-13, D-17, D-25), `crates/verus-cov-cli/src/exit.rs` (exit codes), and `crates/verus-cov-verus/src/pinned.rs` (supported versions, pinned flags, deny-list source).
- The D-2 default Time_Budget derives from measured Verus time, so it differs between runs. The report records the rule as the Time_Budget setting, which is not a Timing_Field, and the derived seconds as the Time_Budget in effect, which is (Requirements 19.3, 19.6, 19.8), so default runs still meet Requirement 19.5.
- Integration tests run only with `VERUS_COV_INTEGRATION=1`; Z3 tests skip when Z3 is absent. Run tests with `cargo test` (no watch mode).
- Tasks 28 and 29 (the editor extension, Requirement 23, added on the user's word on 2026-12-04) follow the design's [Editor Extension](design.md#editor-extension) section. Their tests run with `npm test` in `editors/vscode/`, not with `cargo test`.

## Task Dependency Graph

```json
{
  "waves": [
    { "id": 0, "tasks": ["1.1"] },
    { "id": 1, "tasks": ["2.1", "2.2", "2.3", "2.4", "2.5", "2.6", "2.7", "4.1", "23.4"] },
    { "id": 2, "tasks": ["1.2", "4.2", "4.3", "23.5"] },
    { "id": 3, "tasks": ["2.8", "4.4", "23.1"] },
    { "id": 4, "tasks": ["4.5", "23.2", "23.3"] },
    { "id": 5, "tasks": ["4.6", "5.1", "5.4", "14.1", "15.1", "16.1", "16.6", "17.1", "17.2", "17.9", "19.1"] },
    { "id": 6, "tasks": ["5.2", "6.1", "7.1", "7.3", "8.1", "11.3", "14.2", "14.3", "14.4", "15.2", "15.3", "15.4", "16.2", "16.3", "16.4", "16.5", "16.7", "17.3", "17.4", "17.10", "18.1", "19.2", "19.3", "21.1", "22.1", "22.2", "22.4"] },
    { "id": 7, "tasks": ["5.3", "6.3", "8.2", "14.5", "14.6", "17.5", "17.6", "17.7", "17.8", "17.11", "18.2", "18.3", "21.2", "22.3", "22.5"] },
    { "id": 8, "tasks": ["6.2", "11.4", "7.2", "7.4", "7.5", "8.3", "8.4", "8.5", "8.6", "8.7", "9.1", "11.1", "14.7", "14.8", "21.3", "22.6", "22.7"] },
    { "id": 9, "tasks": ["9.2", "9.3", "9.4", "9.5", "10.1", "11.2", "22.8"] },
    { "id": 10, "tasks": ["10.2", "10.3", "10.4", "10.5", "12.1"] },
    { "id": 11, "tasks": ["12.2", "23.6"] },
    { "id": 12, "tasks": ["23.7", "23.8", "23.9", "25.1"] },
    { "id": 13, "tasks": ["25.2", "25.3", "25.4", "25.5", "25.6", "25.7", "25.8", "25.9", "25.10", "25.11", "26.1"] },
    { "id": 14, "tasks": ["26.2"] },
    { "id": 15, "tasks": ["28.1"] },
    { "id": 16, "tasks": ["28.2", "28.3", "28.4", "28.5"] },
    { "id": 17, "tasks": ["28.6"] },
    { "id": 18, "tasks": ["28.7"] },
    { "id": 19, "tasks": ["28.8", "28.9"] },
    { "id": 20, "tasks": ["30.1"] },
    { "id": 21, "tasks": ["30.2"] },
    { "id": 22, "tasks": ["31"] },
    { "id": 23, "tasks": ["32.1", "33", "34"] },
    { "id": 24, "tasks": ["32.2"] },
    { "id": 25, "tasks": ["35", "36", "37", "38"] },
    { "id": 26, "tasks": ["39", "40", "41"] }
  ]
}
```
