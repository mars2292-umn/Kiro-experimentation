# verus-cov: static architecture

This document describes how `verus-cov` is put together: the processes it
talks to, the repository layout, the crates and their dependencies, the
traits that separate the components, the patched Verus and the sidecar it
writes, and the main data model types. It is for engineers who will maintain
or extend the tool. What happens when the tool runs (the pipeline, the
per-obligation Checks, the shrinking pass, status precedence, and how a
hypothesis gets its label inside Verus) is in the companion document,
[dynamic-behavior.md](dynamic-behavior.md). For what the tool does from a
user's point of view, read [`README.md`](../README.md) first.

All paths are relative to `proof-coverage/`. Names in `code` are the names
used in the code. Where the code uses a requirements term (Proof_Obligation,
Initial_Check, Trust_Mapper, ...) this document uses it too; the definitions
are in the glossary of `.kiro/specs/verus-cov/requirements.md`.

## 1. The system at a glance

`verus-cov` is one Rust binary. It links no Verus code: Verus and Z3 run as
child processes, and everything passes between them through files and pipes.

```mermaid
flowchart LR
    U(["user or CI job"]) -->|"verus-cov args"| CLI["verus-cov binary<br/>(verus-cov-cli)"]
    SRC[("crate source files")] -->|"parsed by source_model"| CLI
    CLI -->|"child process,<br/>VERUS_COV_DIR set"| PV["patched verus<br/>(.tools/verus-cov-patched)"]
    PV -->|"its own proof run"| Z3A["z3"]
    PV -->|"writes"| SC[("sidecar:<br/>elements.json,<br/>queries-*.json")]
    PV -->|"writes"| DI[("dep-info file")]
    SC -->|"read after the run"| CLI
    DI -->|"read after the run"| CLI
    CLI -->|"one process per query,<br/>z3 -smt2 -in"| Z3B["z3, same executable"]
    CLI -->|"atomic write"| REP[("verus-cov-report.json")]
    CLI -->|"stdout"| SUM(["Terminal_Summary"])
```

What to notice:

- Verus runs once. Its own Z3 run decides whether the crate verifies. The
  sidecar and the dep-info file go to a private temporary directory
  (`runner::CaptureDir`) that is removed when the run ends.
- `verus-cov` then starts its own Z3 processes, one per query, with the Z3
  executable the preflight found and also passed to Verus as
  `VERUS_Z3_PATH`. The report records that executable's SHA-256.
- The source files are read twice, independently: by Verus, and by the
  tool's own parser (`verus-cov-verus/src/source_model`), which builds the
  SourceModel that the trust classes, element identifiers and spans come
  from.
- With `VERUS_COV_DIR` unset, the patched Verus behaves like the release and
  sends byte-identical SMT to Z3
  (`crates/verus-cov-verus/primary-patch/README.md`).

## 2. Repository layout

```text
proof-coverage/
├── Cargo.toml                 workspace: the eight crates below
├── rust-toolchain.toml        pinned toolchain
├── README.md                  user documentation and tutorial
├── crates/
│   ├── verus-cov-cli/         the verus-cov binary: args, pipeline, tools, exit codes
│   ├── verus-cov-verus/       Verus_Driver: preflight, runner, primary and fallback
│   │   │                      drivers, obligation enumeration, SourceModel
│   │   └── primary-patch/     verus.patch, build.sh, README.md (not a Cargo package)
│   ├── verus-cov-core/        Core_Analyzer, Labeler, Checks, shrinking, statuses,
│   │                          Vacuity_Checker, the driver and solver traits
│   ├── verus-cov-solver/      Solver_Driver: the Z3 session and its interrupt control
│   ├── verus-cov-trust/       Trust_Mapper: trust classes from source syntax
│   ├── verus-cov-report/      Report_Writer, Report_Parser, rollups, summary
│   │   └── schema/            JSON Schemas 1.0.0, 2.0.0, 2.1.0, 2.2.0
│   ├── verus-cov-model/       shared data types, defaults, sidecar format
│   └── verus-cov-testkit/     mocks and proptest generators
├── examples/tutorial/         the Verus crate the README walks through
├── tests/fixtures/            Verus crates for the integration tests
├── bench/overhead/            overhead harness (own Cargo package)
├── editors/vscode/            the VS Code extension (TypeScript, own npm package)
├── spikes/                    integration spikes and DECISIONS.md
├── .kiro/specs/verus-cov/     requirements.md, design.md, tasks.md
└── .tools/                    git-ignored: patched Verus build, Verus release, env.sh
```

The workspace `Cargo.toml` excludes `spikes`, `tests/fixtures`, `bench` and
`.tools`: the fixtures are built by Verus, the bench harness is its own
package with its own lock file, and the patched Verus checkout in
`.tools/verus-src` must not see this workspace.

## 3. Crate dependency graph

```mermaid
flowchart TD
    cli["verus-cov-cli"]
    verus["verus-cov-verus"]
    trust["verus-cov-trust"]
    report["verus-cov-report"]
    solver["verus-cov-solver"]
    core["verus-cov-core"]
    model["verus-cov-model"]
    testkit["verus-cov-testkit"]
    bench["bench/overhead<br/>(verus-cov-overhead)"]
    pverus["patched Verus<br/>(built from primary-patch)"]

    cli --> verus
    cli --> trust
    cli --> report
    cli --> solver
    cli --> core
    cli --> model
    verus --> solver
    verus --> core
    verus --> model
    report --> core
    report --> model
    solver --> core
    solver --> model
    core --> model
    trust --> model
    testkit --> core
    testkit --> model

    core -.->|dev| testkit
    trust -.->|dev| testkit
    trust -.->|dev| verus
    report -.->|dev| testkit
    verus -.->|dev| testkit
    cli -.->|dev| testkit

    pverus ==>|"path dependency,<br/>sidecar types"| model
    bench ==>|"runs as processes"| cli
```

Solid arrows are `[dependencies]`, dotted arrows `[dev-dependencies]`, thick
arrows are links outside the workspace. What to notice:

- `verus-cov-model` is the base. It depends only on `serde` and
  `serde_json`, so that the patched Verus, built with the pinned Verus
  commit's own toolchain, can depend on it by path for the sidecar types
  (`crates/verus-cov-model/src/lib.rs`).
- `verus-cov-core` holds the analysis and the traits the other crates
  implement (`driver_api.rs`, `solver_api.rs`). It does not depend on Verus,
  Z3 or the report crate, so the whole analysis runs against the test kit's
  mocks.
- `verus-cov-solver` and `verus-cov-report` depend on core only for its
  types: the solver for `solver_api` and `driver_api::QueryAccess`, the
  report for `driver_api::RawFailedObligation`.
- `verus-cov-trust` depends on the model only. Its dev-dependency on
  `verus-cov-verus` lets its tests build SourceModels with the real parser.
- `verus-cov-verus` lists `verus-cov-solver` as a normal dependency, but only
  its integration tests (`tests/primary_driver.rs`,
  `tests/fallback_driver.rs`, `tests/labeling_preservation.rs`) use it.
- `verus-cov-cli` is the only crate that sees everything; it wires the
  concrete implementations together (`src/tools.rs`).
- `bench/overhead` links no workspace crate; it starts the built `verus-cov`
  binary and Verus as processes.

## 4. Components and their interfaces

The requirements and design name the components; this table maps each one to
the code.

| Component | Code | Entry point |
|---|---|---|
| CLI | `crates/verus-cov-cli/src/` | `pipeline::run`; `args::split_arguments`; `exit::ExitStatus` |
| Preflight | `crates/verus-cov-verus/src/preflight.rs`, `pinned.rs`, `unsupported_args.rs` | `preflight::preflight`; `unsupported_args::find_denied_arguments` |
| Verus_Driver | `crates/verus-cov-verus/src/primary/`, `src/fallback/`, `src/runner.rs` | `PrimaryDriver`, `FallbackDriver` (trait `VerusDriver`) |
| SourceModel extraction | `crates/verus-cov-verus/src/source_model/` | `source_model::extract` |
| Obligation enumeration | `crates/verus-cov-verus/src/obligations/` | `obligations::enumerate` |
| Trust_Mapper | `crates/verus-cov-trust/src/` | `mapper::SyntaxTrustMapper` (trait `TrustMapper`) |
| Labeler | `crates/verus-cov-core/src/labeler.rs` | `labeler::label_query`, `labeler::label_for` |
| Core_Analyzer | `crates/verus-cov-core/src/analyzer.rs` and the modules it calls | `CoreAnalyzer::analyze` |
| Vacuity_Checker | `crates/verus-cov-core/src/vacuity/` | `check_body_independence`, `run_precondition_checks` |
| Solver_Driver | `crates/verus-cov-solver/src/` | `z3_session::Z3Provider`, `Z3Session` |
| Report_Writer | `crates/verus-cov-report/src/writer.rs`, `atomic.rs` | `writer::build_report`, `atomic::write_report` |
| Report_Parser | `crates/verus-cov-report/src/parser.rs`, `schema.rs` | `parser::parse_report` |
| Terminal_Summary | `crates/verus-cov-report/src/summary.rs` | `summary::terminal_summary` |

### 4.1 The seams: Verus side

The CLI never names a concrete driver except in `tools.rs`. Everything else
goes through these traits.

```mermaid
classDiagram
    class Tools {
        <<trait>>
        +prepare(verus_args) Prepared or PreflightFailure
        +solver(versions, queries) Box~dyn SolverProvider~
    }
    class SystemTools {
        +env ToolEnv
    }
    class VerusDriver {
        <<trait>>
        +detect_versions() SolverVersions or PreflightError
        +added_arguments(verus_args) Vec~RecordedArgument~
        +run(verus_args, cfg) VerusResult
    }
    class PrimaryDriver
    class FallbackDriver
    class MockVerusDriver
    class VerusResult {
        <<enum>>
        Verified
        VerificationFailed
        VerusError
        CannotStartVerus
    }
    class VerifiedRun {
        +source_model SourceModel
        +obligations Vec~RawObligation~
        +function_rlimits
        +outside_trait_requires
        +unsupported_constructs
        +query_access Box~dyn QueryAccess~
    }
    class QueryAccess {
        <<trait>>
        +hypotheses(obligation) HypothesisMap or QueryError
        +query(query_ref) SmtQuery or QueryError
    }
    class PrimaryQueries
    class FallbackQueries
    class MockQueryAccess

    Tools <|.. SystemTools
    VerusDriver <|.. PrimaryDriver
    VerusDriver <|.. FallbackDriver
    VerusDriver <|.. MockVerusDriver
    SystemTools ..> VerusDriver : builds one in prepare
    VerusDriver ..> VerusResult : returns
    VerusResult --> VerifiedRun : Verified holds
    VerifiedRun o-- QueryAccess
    QueryAccess <|.. PrimaryQueries
    QueryAccess <|.. FallbackQueries
    QueryAccess <|.. MockQueryAccess
```

What to notice:

- `Tools` (in `crates/verus-cov-cli/src/pipeline.rs`) is the CLI's view of
  the outside world. `SystemTools` runs the real preflight and picks the
  driver; tests pass their own `Tools` with the test kit's mocks.
- `VerusDriver`, `QueryAccess`, `VerusResult`, `VerifiedRun`,
  `RawObligation` and `HypothesisMap` are in
  `crates/verus-cov-core/src/driver_api.rs`. A driver runs Verus once and
  returns a `VerusResult`. For a crate that verifies, the `VerifiedRun`
  carries the SourceModel, one `RawObligation` per goal Verus sent to Z3, and
  a `QueryAccess` that serves each Proof_Obligation's labeled query.
- `QueryAccess::hypotheses` says which Label belongs to which Source_Element
  in one Obligation_Query, which elements are unlabelable, and how many
  Unattributed_Hypotheses it has. `QueryAccess::query` returns the SMT text,
  for a `QueryRef::Obligation` or a `QueryRef::Precondition`.
- `PrimaryDriver` (`src/primary/`) reads the patched Verus's sidecar.
  `FallbackDriver` (`src/fallback/`) runs the unpatched Verus with
  `--log smt` and rebuilds queries from the log text. `pinned::SUPPORTED_VERUS`
  gives the one supported Verus version the approach
  `IntegrationApproach::PatchedVerus`, so `SystemTools::prepare` builds the
  `PrimaryDriver`. The fallback is kept, documented and tested, but not
  selected at the pinned version; it attributes only requires and ensures
  axioms, so most of its obligations stay Assumed_Necessary.
- `VerifiedRun::unsupported_constructs` is the place for Requirement 11.7
  constructs. Both drivers leave it empty (see `spikes/DECISIONS.md`,
  "the remaining open items").

### 4.2 The seams: solver, clock and trust

```mermaid
classDiagram
    class SolverProvider {
        <<trait>>
        +open(query_ref) Box~dyn SolverSession~ or QueryError
    }
    class SolverSession {
        <<trait>>
        +initial_check(rlimit, seed) CheckOutcome
        +check_with_labels(enabled, rlimit, seed) CheckOutcome
        +interrupt_handle() InterruptHandle
    }
    class Z3Provider {
        -z3_path PathBuf
        -queries dyn QueryAccess
    }
    class Z3Session
    class MockSolver
    class CheckOutcome {
        +result CheckResult
        +core Option~LabelSet~
        +resources_consumed u64
        +duration Duration
    }
    class InterruptHandle {
        +interrupt()
        +is_interrupted() bool
    }
    class Clock {
        <<trait>>
    }
    class SystemClock
    class SimulatedClock
    class TimeBudget {
        +begin_shrink_check(handle) Option~ShrinkPermit~
        +end_shrink_check(permit, duration)
        +is_exhausted() bool
    }
    class TrustMapper {
        <<trait>>
        +classify(source, exclusions) TrustMap
    }
    class SyntaxTrustMapper

    SolverProvider <|.. Z3Provider
    SolverProvider <|.. MockSolver
    SolverSession <|.. Z3Session
    Z3Provider ..> Z3Session : opens
    SolverSession ..> CheckOutcome : returns
    SolverSession ..> InterruptHandle : hands out
    Clock <|.. SystemClock
    Clock <|.. SimulatedClock
    TimeBudget --> Clock
    TimeBudget ..> InterruptHandle : interrupts on deadline
    TrustMapper <|.. SyntaxTrustMapper
```

What to notice:

- `SolverProvider` and `SolverSession` are in
  `crates/verus-cov-core/src/solver_api.rs`. A session is one query; every
  Check in it runs in a fresh solver context. `initial_check` enables every
  Label and asks for an unsat core; `check_with_labels` enables exactly the
  given Labels and asks for no core. The Confirmation_Check, each
  Shrink_Check and each Precondition_Check (with an empty set) use
  `check_with_labels`.
- `Z3Provider::open` asks the driver's `QueryAccess` for the query text and
  starts a `Z3Session` (`crates/verus-cov-solver/src/z3_session.rs`). The
  test kit's `MockSolver` answers from scripts, so the analysis is tested
  without Z3.
- `InterruptHandle` is how the Time_Budget stops a Shrink_Check in flight.
  In the real session, the handle's action goes to
  `interrupt::StopControl`, which sends SIGINT to Z3 or kills it, depending
  on what Z3 is doing.
- `Clock` (in `crates/verus-cov-core/src/budget.rs`) schedules the budget's
  deadline timer. `SystemClock` uses a thread; `SimulatedClock` fires timers
  when a test advances it, so budget tests need neither threads nor real
  time.
- `TrustMapper` (in `crates/verus-cov-trust/src/mapper.rs`) has one
  implementation, `SyntaxTrustMapper`. It reads the SourceModel only, never a
  Check result, so trust classes do not depend on the options or the solver.

### 4.3 Inside verus-cov-core

```mermaid
flowchart TD
    AN["analyzer.rs<br/>CoreAnalyzer::analyze"]
    OB["obligations.rs<br/>identify_obligations"]
    CK["checks.rs<br/>run_initial_and_confirmation"]
    SH["shrink.rs<br/>run_shrinking_pass"]
    BU["budget.rs<br/>TimeBudget, Clock"]
    OS["obligation_status.rs<br/>assign_obligation_statuses"]
    ES["element_status.rs<br/>assign_element_statuses"]
    BI["vacuity/body_independence.rs<br/>check_body_independence"]
    PC["vacuity/precondition.rs<br/>run_precondition_checks"]
    CI["check_ids.rs"]
    LB["labeler.rs<br/>label_query, label_for"]
    DA["driver_api.rs"]
    SA["solver_api.rs"]

    AN --> OB
    AN --> CK
    AN --> SH
    AN --> OS
    AN --> ES
    AN --> BI
    AN --> PC
    SH --> BU
    CK --> CI
    SH --> CI
    PC --> CI
    AN --> DA
    AN --> SA
    LB --> DA
```

What to notice:

- `analyzer.rs` is the only orchestrator. Every other module is a function
  over plain data, which is why each has its own property tests in
  `crates/verus-cov-core/tests/`.
- `external.rs` is the External_Pass (Requirement 27): the uses of other
  crates' ensures clauses, written to a file of their own
  (`verus-cov-model/src/external.rs`), joined over a workspace by
  `verus-cov-cli/src/workspace.rs`.
- `replace.rs` is the Replacement_Pass (Requirement 28): each Necessary
  element retested with every other Label enabled, written to a file of
  its own (`verus-cov-model/src/replace.rs`).
- `checks.rs` and `shrink.rs` run Checks and record `CheckRecord`s but assign
  no status. `obligation_status.rs` turns their results into
  Obligation_Statuses, and checks its own invariants (unsat backing, complete
  disabling, stopped evidence); a violation is an `AnalyzerError`, which the
  CLI reports as an internal error.
- `labeler.rs` is not called by the analyzer. The drivers call
  `label_query` to attribute and guard their queries, and `label_for` gives
  each Source_Element its Label name (`cov%` followed by the escaped element
  id). It is generic over `HypothesisRepr`; the primary driver's
  representation is `primary::access::Guard`, the fallback's is
  `fallback::SmtTerm`.
- `check_ids.rs` builds the deterministic Check identifiers, for example
  `check:initial:<obligation id>`.
- `vacuity/body_independence.rs` runs no Check: it warns when a
  postcondition's Final_Core holds only requires clauses of the owning
  function. Functions checked in bit-vector mode (`by (bit_vector)`) are
  exempt from this warning.

### 4.4 Inside verus-cov-verus

```mermaid
flowchart TD
    subgraph pre ["before Verus runs"]
        PF["preflight.rs"]
        PN["pinned.rs<br/>SUPPORTED_VERUS, GOAL_NOTE_RULES,<br/>classify_goal, DENY_LIST"]
        UA["unsupported_args.rs"]
    end
    subgraph run ["running Verus"]
        RU["runner.rs<br/>VerusInvocation, classify,<br/>CaptureDir, exclusion_set"]
    end
    subgraph prim ["primary driver"]
        PM["primary/mod.rs<br/>PrimaryDriver, read_sidecar"]
        PE["primary/elements.rs<br/>map_elements"]
        PA["primary/access.rs<br/>PrimaryQueries"]
        PS["primary/smt.rs"]
    end
    subgraph fb ["fallback driver"]
        FM["fallback/mod.rs<br/>FallbackDriver, CrateArgs"]
        FQ["fallback/query.rs,<br/>attribution.rs, log.rs, sexp.rs"]
    end
    OBL["obligations/mod.rs<br/>enumerate, PathResolver"]
    SLG["obligations/smt_log.rs"]
    SM["source_model/<br/>extract, parse_dep_info"]

    PF --> PN
    PF --> UA
    UA --> PN
    PM --> RU
    FM --> RU
    PM --> SM
    FM --> SM
    PM --> PA
    PA --> PE
    PA --> PS
    PA --> OBL
    FM --> FQ
    FQ --> SLG
    FQ --> OBL
    OBL --> PN
```

What to notice:

- `pinned.rs` holds everything tied to the one supported Verus commit: the
  version and Z3 version, the patch hash `VERUS_PATCH_SHA256`, the added
  arguments, the deny-list, and the goal-note table. Adding a Verus version
  starts there (its module comment lists the steps).
- `runner.rs` is shared by both drivers: it builds the command line (the
  user's Verus_Arguments in order, plus `--output-json`,
  `--error-format=json` and `--emit=dep-info=<path>` before any bare `--`),
  classifies the result from the exit code and JSON output, and computes the
  ExclusionSet from `--verify-*` style filters.
- Both drivers describe what Verus checked as `obligations::QueryRecord`s and
  call `obligations::enumerate`, so obligation identifiers and kinds are
  computed one way. Goal classification is by Verus's goal note
  (`pinned::classify_goal`, with index callees as bounds), except that a
  bit-vector goal whose owning function is checked in bit-vector mode
  (`by (bit_vector)`, `SourceFunction::bit_vector`) is a postcondition.
- `source_model/` parses each source file with `verus_syn` (the syn fork at
  the pinned Verus commit) and produces the SourceModel: functions,
  Source_Elements with identifiers `<function id>@<index>.<kind>`,
  assume and admit sites, trusted items, and span candidates with macro
  invocation chains. The files to read come from the dep-info file Verus
  wrote.
- `primary/elements.rs` maps the patched Verus's VIR elements to SourceModel
  elements by span: the outermost macro_rules call site, else the element's
  own span, else (for code of another crate's macro, such as `calc!`) its
  call site in the crate. The patch's Labels (`cov%v<span id>`) are then
  renamed to the core Labeler's names; a VIR element with no SourceModel
  counterpart is unmapped and its Hypotheses become unattributed.

### 4.5 Trust_Mapper, report and solver crates in brief

- **verus-cov-trust.** `function_class.rs` decides each function's
  `FunctionClass` (verified, external_body, external, contains_assume) from
  attributes, including those of enclosing modules, impls and traits.
  `known_attributes.rs` is the table of Verus attributes and their trust
  effect. `trust_class.rs` gives each Source_Element its `TrustClass`
  (checked, trusted, not_verified), the only part that uses the
  ExclusionSet. `missing_ensures.rs` sets the Missing_Ensures_Flag.
  `mapper.rs` puts them together into a `TrustMap`.
- **verus-cov-report.** `writer.rs` (`build_report`) assembles the
  `CoverageReport`: it selects spans through `spans::SpanSelector`, builds
  the Trusted_Base_Section (`trusted_base.rs`) and the Rollups (`rollup.rs`),
  sorts every array by its schema sort key, and runs the parser's
  `check_integrity` before returning. `atomic.rs` writes the file through a
  temporary file and a rename, and refuses a path that names a source file.
  `schema.rs` embeds the JSON Schema of each Schema_Version (current
  `2.2.0`); `parser.rs` reads a report back and validates it against its
  version's schema. `failed.rs` orders the Failed_Obligations of a
  `verification_failed` report. `summary.rs` renders the Terminal_Summary
  from the finished report only.
- **verus-cov-solver.** `z3_session.rs` drives one `z3 -smt2 -in` process
  per query. `smt.rs` holds the SMT-LIB commands and the parsers of Z3's
  answers, including the classification of `unknown` reasons into
  `unknown`, `incomplete` and `resource_limit_exceeded`. `interrupt.rs`
  holds `StopControl`, which stops a Check for the Time_Budget.

### 4.6 The editor extension

`editors/vscode/` is a VS Code extension (Requirement 23) that reads
Coverage_Reports and highlights their Source_Elements. It is not part of the
Cargo workspace and shares no code with the crates: its only interface with
them is the report JSON, read at schema major version 2. It never writes a
report or a source file.

| Module | Uses `vscode` | Role |
|---|---|---|
| `src/report.ts` | no | `parseReport` (refusals, goal counts per element), `resolveFile`, `indexByFile` (canonical path to the newest report's elements) |
| `src/columns.ts` | no | `spanToRange`: report columns to UTF-16, clamping, out-of-range lines |
| `src/classify.ts` | no | `colourOf` (the colour table), `segments` (innermost element per character), `lineMarks` |
| `src/stale.ts` | no | `isOutOfDate`: unsaved changes, or saved after the estimated run start |
| `src/plan.ts` | no | `planFile`: one file's segments, line marks and counts; cursor moves between segments |
| `src/hover.ts` | no | The hover Markdown |
| `src/decorations.ts` | yes | Decoration types (backgrounds from theme colours, gutter icons in `media/`, ruler marks), normal and dimmed |
| `src/extension.ts` | yes | The controller: finding and watching reports, drawing visible editors, hover provider, commands, status bar |

The modules that do not use `vscode` are unit-tested under plain Node
(`npm test`); the controller is tested inside VS Code on copies of the
fixture reports in `test/fixtures/` (`npm run test:extension`). A unit test
validates those fixtures against `coverage-report-2.1.0.schema.json`, so a
schema change that breaks them shows up there.

## 5. The patched Verus

The primary driver needs to know, for every assumption in every SMT query,
which source element it came from. Verus does not record that, so
`crates/verus-cov-verus/primary-patch/verus.patch` adds it. `build.sh`
fetches the pinned commit into `.tools/verus-src`, applies the patch, builds
with the commit's own toolchain, installs into `.tools/verus-cov-patched/`,
and writes a `PATCH_SHA256` file beside the executable. The preflight refuses
a `.dirty` Verus whose `PATCH_SHA256` does not match `pinned::VERUS_PATCH_SHA256`.

```mermaid
flowchart TD
    ENV["VERUS_COV_DIR set<br/>(vir::cov::enabled)"]
    subgraph vir ["vir crate"]
        VC["cov.rs (new)<br/>function_elements, owner_map,<br/>label_of = cov%v + span id"]
        ST["sst_to_air.rs<br/>wrap statements in StmtX::CovLabel,<br/>user assume false to not L"]
        STF["sst_to_air_func.rs<br/>label consts, requires guards"]
        BV["bitvector_to_air.rs<br/>bit-vector requires as (=> L r)"]
    end
    subgraph air ["air crate"]
        AST["ast.rs<br/>new StmtX::CovLabel"]
        V2C["var_to_const.rs<br/>cov_guard: (=> L h) or<br/>(=> (and L1 .. Ln) h)"]
        ACOV["cov.rs (new)<br/>classify axioms and assumptions"]
        EMI["emitter.rs, context.rs<br/>capture SMT text per scope"]
        SMV["smt_verify.rs<br/>record query at first check-sat:<br/>goals, rlimit, hypotheses"]
    end
    subgraph rv ["rust_verify crate"]
        VER["verifier.rs<br/>cov_write_elements,<br/>cov_write_queries"]
    end
    EL[("elements.json")]
    QF[("queries-*.json")]
    MOD["verus-cov-model::sidecar<br/>(types, guard_set)"]

    ENV --> VC
    VC --> ST
    VC --> STF
    VC --> BV
    ST --> AST
    AST --> V2C
    V2C --> ACOV
    ACOV --> EMI
    EMI --> SMV
    SMV --> VER
    VER --> EL
    VER --> QF
    MOD -.-> VER
    MOD -.-> V2C
```

What to notice:

- **vir** finds the Source_Elements of each function in VIR (requires,
  ensures and decreases clauses, every statement and tail expression, loop
  invariant and decreases clauses, and the requires and ensures clauses of
  closures and of assert-by proofs with their own query). An element is
  identified by the span id of its VIR node, and its Label is
  `cov%v<span id>`. While lowering SST to AIR, each statement owned by an
  element is wrapped in a `CovLabel` of its owners.
- **air** turns each assumption inside a `CovLabel` into a guarded one in
  `var_to_const.rs`, records how every assertion is classified (Prelude,
  control flow, Hypothesis with its Labels, or Uncertain), captures the text
  sent to Z3, and in `smt_verify.rs` records each query as it stood at its
  first `check-sat`, with its goals (label, note, callee, span) and `rlimit`.
  The guard uses the Labels in `sidecar::guard_set` order, which is the same
  rule as the core Labeler; `crates/verus-cov-verus/tests/primary_guard_rule.rs`
  compares the two.
- **rust_verify** turns the recording on per AIR context and writes the
  sidecar files: `elements.json` once, and one `queries-<bucket>.json` per
  AIR context (spun-off queries get their own file).
- The step-by-step path of one hypothesis through these stages is in
  [dynamic-behavior.md, section 9](dynamic-behavior.md#9-how-a-hypothesis-gets-its-label).

### 5.1 The sidecar format

The sidecar types are in `crates/verus-cov-model/src/sidecar.rs`
(`SIDECAR_VERSION` is 7). The primary driver reads them with
`primary::read_sidecar` and checks them with their `validate` methods.

```mermaid
classDiagram
    class ElementsFile {
        +version u32
        +crate_name String
        +working_dir String
        +functions Vec~FunctionElements~
    }
    class FunctionElements {
        +function String
        +span Option~String~
        +elements Vec~VirElement~
        +outside_trait_requires Option~u32~
    }
    class VirElement {
        +vir_id u64
        +label String
        +kind VirElementKind
        +depth u32
        +span Option~String~
        +source_callsite Option~String~
        +from_expansion bool
        +expansion_chain Vec~Expansion~
    }
    class QueryFile {
        +version u32
        +source String
        +bucket String
        +spinoff bool
        +chunks Vec~ContextChunk~
        +queries Vec~SidecarQuery~
    }
    class ContextChunk {
        +text String
        +hypotheses Vec~Hypothesis~
    }
    class SidecarQuery {
        +ordinal u32
        +description String
        +function String
        +rlimit Option~u64~
        +context Vec~ChunkPrefix~
        +body String
        +goal_offset usize
        +hypotheses Vec~Hypothesis~
        +goals Vec~SidecarGoal~
        +unlabelable Vec~Unlabelable~
    }
    class ChunkPrefix {
        +chunk usize
        +text_len usize
        +hypotheses usize
    }
    class Hypothesis {
        +class HypothesisClass
        +labels Vec~String~
        +origin String
    }
    class HypothesisClass {
        <<enum>>
        Prelude
        ControlFlow
        Hypothesis
        Uncertain
    }
    class SidecarGoal {
        +label u32
        +note String
        +callee Option~String~
        +span Option~String~
        +pointer_width Option~u8~
    }
    class Unlabelable {
        +label String
        +construct String
    }

    ElementsFile *-- FunctionElements
    FunctionElements *-- VirElement
    QueryFile *-- ContextChunk
    QueryFile *-- SidecarQuery
    SidecarQuery *-- ChunkPrefix
    ChunkPrefix ..> ContextChunk : prefix of
    SidecarQuery *-- SidecarGoal
    SidecarQuery *-- Hypothesis
    SidecarQuery *-- Unlabelable
    ContextChunk *-- Hypothesis
    Hypothesis --> HypothesisClass
```

What to notice:

- A query's text is the text of its `ChunkPrefix`es (a prefix of each shared
  context chunk) followed by its `body`. The negated goal is the last
  assertion of the body, starting at `goal_offset`. The body before it is
  the function's local axioms and requires clauses, which is exactly what
  the Precondition_Check needs (`PrimaryQueries` cuts it there).
- `check-sat`, `push`, `pop` and `rlimit` settings are left out of the text,
  so a query can be replayed in a fresh Z3 context. The `rlimit` Verus used
  is kept apart, as the Normal_Verus_Run limit.
- `SidecarGoal::label` is the number of Verus's `%%location_label%%N`; one
  query can hold several goals, and each becomes its own Proof_Obligation.
  `note` is Verus's error note, the classifier's input.
- `Hypothesis::labels` are the guard's Labels. A Prelude or control-flow
  assertion has none and always stays on.

## 6. Data model

All shared types are in `crates/verus-cov-model/src/`. They split into
three layers: what the driver and parser produce (SourceModel, TrustMap),
what the analysis produces (obligations, Checks, statuses), and the
`CoverageReport` that is serialized.

### 6.1 Identifiers and spans

`ids.rs` defines four string identifiers, `FunctionId`, `ElementId`,
`ObligationId` and `CheckId`. Each wraps a non-empty string derived only from
the input (paths, spans, Verus's labels), never from time or hash order, so
two runs over the same input produce the same identifiers. They order by
byte value, which is the tie-break wherever the requirements sort.

`span.rs` defines `SourceSpan` (file, start and end line and column; columns
in Unicode scalar values from 1, exclusive end), `SpanMark` (`direct`,
`macro_invocation_site`, `unmapped`) and `SpanKey`, the "span, then
identifier, nulls last" sort key. `source.rs` defines `SpanCandidates`: an
element's own span plus its macro invocation chain, from which
`report::spans::SpanSelector` picks the reported span.

### 6.2 Source and trust

```mermaid
classDiagram
    class SourceModel {
        +source_files BTreeSet~String~
        +modules Vec~SourceModule~
        +functions Vec~SourceFunction~
        +elements Vec~SourceModelElement~
        +trusted_items Vec~SourceTrustedItem~
    }
    class SourceFunction {
        +id FunctionId
        +rust_path String
        +module_path String
        +mode FunctionMode
        +attributes Vec~SourceAttribute~
        +has_body bool
        +span SpanCandidates
        +parent_function Option~FunctionId~
        +implements Option~TraitLink~
        +bit_vector bool
        +elements Vec~ElementId~
        +assume_sites Vec~AssumeSite~
        +uninspected Vec~UninspectedConstruct~
    }
    class SourceModelElement {
        +id ElementId
        +kind ElementKind
        +function Option~FunctionId~
        +span SpanCandidates
        +in_body bool
    }
    class SpanCandidates {
        +span Option~SourceSpan~
        +invocation_chain Vec~MacroInvocation~
    }
    class ElementKind {
        <<enum>>
        ExecStatement
        ProofStatement
        RequiresClause
        EnsuresClause
        LoopInvariantClause
        DecreasesClause
    }
    class TrustMap {
        +functions map of FunctionId to FunctionTrust
        +elements map of ElementId to ElementTrust
        +trusted_items Vec~SourceTrustedItem~
        +notes Vec~TrustNote~
    }
    class FunctionTrust {
        +class FunctionClass
        +missing_ensures Option~FlagReason~
        +trusted_base_reasons Vec~TrustedBaseReason~
        +assuming_attributes Vec~AssumingAttribute~
    }
    class ElementTrust {
        +class TrustClass
        +excluded_by_arguments bool
    }
    class FunctionClass {
        <<enum>>
        Verified
        ExternalBody
        External
        ContainsAssume
    }
    class TrustClass {
        <<enum>>
        Checked
        Trusted
        NotVerified
    }
    class ExclusionSet

    SourceModel *-- SourceFunction
    SourceModel *-- SourceModelElement
    SourceFunction --> SourceModelElement : elements by id
    SourceFunction *-- SpanCandidates
    SourceModelElement *-- SpanCandidates
    SourceModelElement --> ElementKind
    TrustMap *-- FunctionTrust
    TrustMap *-- ElementTrust
    FunctionTrust --> FunctionClass
    ElementTrust --> TrustClass
    TrustMap ..> SourceModel : built from
    TrustMap ..> ExclusionSet : element trust uses
```

What to notice:

- The SourceModel is syntax only. It is built by the driver before any Check
  and is also built for a crate that fails to verify, because a
  `verification_failed` report still lists functions and elements.
- `SourceFunction::elements` lists element ids in source order; each
  `SourceModelElement` points back with `function`. `in_body` marks body
  elements (statements, loop clauses, and requires and ensures clauses of
  closures and assert-by proofs).
- `SourceFunction::bit_vector` marks functions Verus checks in bit-vector
  mode. Goal classification uses it (section 4.4), and so does the
  body-independence exemption (section 4.3).
- The `TrustMap` is the Trust_Mapper's output, keyed by the same ids. The
  report-facing records `FunctionInfo` and `SourceElement` (also in
  `source.rs`) are built from the SourceModel and TrustMap by the
  Report_Writer, with spans already selected.

### 6.3 Obligations, Checks and statuses

```mermaid
classDiagram
    class ProofObligation {
        +id ObligationId
        +kind ObligationKind
        +category ObligationCategory
        +owning_function Option~FunctionId~
        +goal_span Option~SourceSpan~
        +goal_span_mark SpanMark
        +pointer_width Option~u8~
        +initial_check Option~CheckResult~
        +baseline_cost Option~u64~
        +initial_core optional Vec~ElementId~
        +confirmation_check Option~CheckResult~
        +final_core optional Vec~ElementId~
        +unattributed_hypotheses usize
    }
    class ObligationKind {
        <<enum>>
        Postcondition
        Assertion
        LoopInvariant
        CalleePrecondition
        ArithmeticOverflow
        DivisionByZero
        Bounds
        Termination
        Unclassified
    }
    class ObligationCategory {
        <<enum>>
        Spec
        Safety
        Unclassified
    }
    class CheckRecord {
        +id CheckId
        +kind CheckKind
        +obligation Option~ObligationId~
        +function Option~FunctionId~
        +enabled_labels Vec~ElementId~
        +result CheckResult
        +resource_limit Option~u64~
        +resources_consumed u64
        +duration_ms u64
    }
    class CheckResult {
        <<enum>>
        Unsat
        Sat
        Unknown
        Incomplete
        ResourceLimitExceeded
        SolverError
        Stopped
    }
    class ObligationStatusEntry {
        +element ElementId
        +obligation ObligationId
        +status ObligationStatus
        +supporting_check Option~CheckId~
    }
    class ObligationStatus {
        <<enum>>
        Necessary
        Redundant
        Assumed
        Unused
    }
    class ElementStatusEntry {
        +element ElementId
        +category ObligationCategory
        +status ElementStatus
    }
    class ElementStatus {
        <<enum>>
        Necessary
        Redundant
        Assumed
        Unused
        Trusted
        NotVerified
    }
    class AnalysisResult {
        +obligations Vec~ProofObligation~
        +check_records Vec~CheckRecord~
        +obligation_statuses Vec~ObligationStatusEntry~
        +element_statuses Vec~ElementStatusEntry~
        +divergences Vec~InstrumentationDivergence~
        +diagnostics Vec~Diagnostic~
        +time_budget_exhausted bool
    }

    ProofObligation --> ObligationKind
    ProofObligation --> ObligationCategory
    ProofObligation --> CheckResult
    CheckRecord --> CheckResult
    ObligationStatusEntry --> ObligationStatus
    ObligationStatusEntry ..> CheckRecord : supporting_check
    ElementStatusEntry --> ElementStatus
    ElementStatusEntry --> ObligationCategory
    AnalysisResult *-- ProofObligation
    AnalysisResult *-- CheckRecord
    AnalysisResult *-- ObligationStatusEntry
    AnalysisResult *-- ElementStatusEntry
```

What to notice:

- `category` is a fixed function of `kind` (`obligation::category_of`):
  postcondition, assertion, loop invariant and callee precondition are Spec;
  overflow, division by zero, bounds and termination are Safety.
- A `ProofObligation` carries its own Check summary (`initial_check`,
  `initial_core`, `final_core`, ...); the full Checks are `CheckRecord`s.
  Exactly one of `CheckRecord::obligation` and `CheckRecord::function` is
  set: a function for a Precondition_Check, an obligation for the others.
  `CheckKind` is `initial`, `confirmation`, `shrink` or `precondition`.
- `ObligationStatus::Assumed` and `ElementStatus::Assumed` carry a
  `StatusReason` (`status.rs`); `ElementStatus::Unused` and `NotVerified`
  may carry one. The `supporting_check` of an `ObligationStatusEntry` is the
  `CheckRecord` that justifies the status; every Redundant or Unused status
  points at an unsat Check that had the element's Label disabled.
- `CheckResult::Incomplete` (Z3 answered unknown with an incomplete reason
  within its limit) counts like `sat` for necessity; `Stopped` is never a
  Z3 verdict and never evidence for Redundant or Unused.
- `AnalysisResult` (`analysis.rs`) is what the Core_Analyzer hands the
  Report_Writer, together with the vacuity warnings and precondition results
  (`analyzer::Analysis`).

### 6.4 The Coverage_Report

```mermaid
classDiagram
    class CoverageReport {
        +schema_version String
        +result_status ResultStatus
        +column_unit ColumnUnit
        +target_crate_root String
        +over_approximation_notes OverApproxNotes
    }
    class RunMetadata
    class Diagnostic
    class TrustedBaseSection
    class FunctionInfo
    class SourceElement
    class ProofObligation
    class InstrumentationDivergence
    class CheckRecord
    class ElementStatusEntry
    class ObligationStatusEntry
    class Rollups {
        +functions Vec~FunctionRollup~
        +modules Vec~ModuleRollup~
        +target_crate CrateRollup
    }
    class VacuityWarning {
        <<enum>>
        UnsatisfiablePreconditions
        BodyIndependentPostcondition
    }
    class PreconditionResult
    class FailedObligation

    CoverageReport *-- RunMetadata : run_metadata
    CoverageReport *-- Diagnostic : diagnostics
    CoverageReport *-- TrustedBaseSection : trusted_base
    CoverageReport *-- FunctionInfo : functions
    CoverageReport *-- SourceElement : source_elements
    CoverageReport *-- ProofObligation : obligations, verified only
    CoverageReport *-- InstrumentationDivergence : verified only
    CoverageReport *-- CheckRecord : check_records, verified only
    CoverageReport *-- ElementStatusEntry : verified only
    CoverageReport *-- ObligationStatusEntry : verified only
    CoverageReport *-- Rollups : rollups, verified only
    CoverageReport *-- VacuityWarning : verified only
    CoverageReport *-- PreconditionResult : verified only
    CoverageReport *-- FailedObligation : failed only
```

What to notice:

- The sections marked "verified only" are `Option`s that are present exactly
  when `result_status` is `verified`; `failed_obligations` is present exactly
  when it is `verification_failed`. The functions, source elements,
  diagnostics and trusted base are present in both.
- `RunMetadata` records what went into the run: Verus and Z3 versions, the Z3
  SHA-256, the platform, the user's and the added Verus arguments, seed,
  cost multiplier, shrinking setting, the Time_Budget setting and value in
  effect, whether it was exhausted, and the timing fields.
- The JSON Schema of each version is in `crates/verus-cov-report/schema/`.
  It marks the timing fields (`x-timing-field`) and gives each array its
  sort key (`x-sort-key`). A format change gets a new Schema_Version and a
  new schema document; published documents never change.

## 7. Where common changes go

- **A new Verus version.** `crates/verus-cov-verus/src/pinned.rs` (its module
  comment lists what to re-check), a new `verus.patch` and its hash in
  `VERUS_PATCH_SHA256`, and the spike reproducers in `spikes/`.
- **A new kind of goal note.** `pinned::GOAL_NOTE_RULES` or
  `pinned::UNCLASSIFIED_GOAL_NOTES`; an unlisted note gives `unclassified`
  and a Diagnostic.
- **A new report field.** The model type in `crates/verus-cov-model/src/`,
  the writer, a new schema document in `crates/verus-cov-report/schema/`
  registered in `schema::SCHEMA_DOCUMENTS`, and `schema::SCHEMA_VERSION`.
- **A new integration approach.** A `VerusDriver` and a `QueryAccess`
  implementation in `verus-cov-verus`, a new `IntegrationApproach` variant,
  and the choice in `SystemTools::prepare`. The analysis needs no change.
