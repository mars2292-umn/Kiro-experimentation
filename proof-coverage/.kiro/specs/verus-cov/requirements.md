# Requirements Document

## Introduction

Verus_Cov (project name verus-cov) is a command-line proof coverage tool for crates verified with Verus, the SMT-based verifier for Rust. For a crate that verifies, Verus_Cov reports which Source_Elements each Proof_Obligation depends on and which Source_Elements are verified without constraining any proof, so that a developer can see where a proof is thin. The output is a versioned JSON report, intended for a later UI that renders the data like test coverage, plus a short terminal summary.

A Source_Element is covered for a Proof_Obligation if replacing the Source_Element arbitrarily could make that Proof_Obligation fail. Verus_Cov approximates this definition with unsat cores. Each Source_Element's encoding in the SMT query that Verus sends to Z3 is guarded by a Boolean Label, Z3 returns an Initial_Core per Proof_Obligation, and one bounded Shrinking_Pass tries dropping each Label of the core in turn. The Verus Prelude and background axioms stay unlabeled.

Coverage is an over-approximation. A Source_Element reported as covered (Necessary or Assumed_Necessary) may not be needed. A Redundant or Unused Obligation_Status is backed by an unsat Check_Record with the Label of that Source_Element disabled. An Element_Status Unused with Status_Reason no_hypothesis_occurrence means that no Obligation_Query of that Obligation_Category contained a Hypothesis attributed to the Source_Element and that the Initial_Check of every Obligation_Query of that Obligation_Category returned unsat. Verus_Cov does not compute exact minimal or minimum cores.

Target users:

- Verification engineers looking for under-specified code.
- Auditors reviewing the trusted base.
- CI maintainers tracking coverage over time.
- Future UI developers consuming the JSON report.

Out of scope: the UI itself, mutation testing, exact minimal unsatisfiable subset enumeration, and IDE integration other than the Editor_Extension (Requirement 23, added on the user's word on 2026-12-04). For crates that fail verification, Verus_Cov reports the failure and exits non-zero instead of computing coverage.

Where a requirement depends on how Verus exposes its SMT queries, source mapping, or resource accounting, the requirement states the behavior Verus_Cov must have, and the unknown mechanism is listed under Open Questions. Choices that need a decision from the user are listed under Decisions Needed.

## Glossary

### Systems and components

- **Verus**: The SMT-based verifier for Rust that Verus_Cov runs and whose solver queries Verus_Cov analyzes.
- **Z3**: The SMT solver to which Verus sends queries.
- **Verus_Cov**: The proof coverage tool specified in this document. Verus_Cov consists of the CLI, Trust_Mapper, Labeler, Core_Analyzer, Vacuity_Checker, Report_Writer, and Report_Parser.
- **CLI**: The command-line entry point of Verus_Cov.
- **Trust_Mapper**: The Verus_Cov component that classifies functions and Source_Elements by trust using source syntax and attributes only.
- **Labeler**: The Verus_Cov component that attaches Labels to the hypotheses of Obligation_Queries.
- **Core_Analyzer**: The Verus_Cov component that identifies and classifies Proof_Obligations, runs Initial_Checks, Confirmation_Checks, and the Shrinking_Pass, and assigns Obligation_Statuses and Element_Statuses.
- **Vacuity_Checker**: The Verus_Cov component that detects vacuous proofs and emits Vacuity_Warnings.
- **Report_Writer**: The Verus_Cov component that writes the Coverage_Report and prints the Terminal_Summary.
- **Report_Parser**: The Verus_Cov component that reads a Coverage_Report into the same data model that the Report_Writer serializes.
- **Editor_Extension**: A Visual Studio Code extension that reads Coverage_Reports and highlights their Source_Elements in the editor (Requirement 23). It is not part of the Verus_Cov command-line tool, and it runs no analysis of its own.
- **Cargo_Wrapper**: The `cargo verus-cov` command, which runs the CLI on one package of a Cargo workspace with the command line that package needs (Requirement 24). It runs no analysis of its own.

### Inputs and settings

- **Target_Crate**: The Verus crate selected by the Verus_Arguments.
- **Verus_Arguments**: The command-line arguments that the user would pass to Verus for a Normal_Verus_Run.
- **Normal_Verus_Run**: A run of Verus on the Target_Crate with the Verus_Arguments and without Verus_Cov.
- **Labelled_Run**: The run of Verus that Verus_Cov starts first, with the Verus_Arguments, from which the Proof_Obligations, Hypotheses, and Obligation_Queries are taken. With a Verus_Driver that places the coverage Labels inside Verus, the Labels change the SMT text that Verus sends to Z3.
- **Verdict_Run**: The Labelled_Run when it reports no Failed_Obligation. Otherwise the second run of Verus that Verus_Cov starts, with the same Verus and Verus_Arguments and without the coverage Labels (Requirement 2.9); it decides whether the Target_Crate verifies.
- **Verus_Cov_Options**: The Verus_Cov-specific options: Shrinking_Pass enabled or disabled, Cost_Multiplier, Time_Budget, Solver_Seed, Jobs, and report output path.
- **Default_Settings**: Shrinking_Pass enabled, Cost_Multiplier of 3, the default Time_Budget (see Decisions Needed D-2), the documented default Solver_Seed, the documented default report output path, and as many Jobs as the machine's available parallelism.
- **Cost_Multiplier**: A positive number that sets each Resource_Limit as a multiple of the Baseline_Cost. The default value is 3.
- **Time_Budget**: A wall-clock limit on the time during which Shrink_Checks run in one run of Verus_Cov: the time during which at least one Shrink_Check is in progress (Requirement 9.2).
- **Solver_Seed**: The random seed that Verus_Cov passes to Z3 for every check.
- **Jobs**: The number of Proof_Obligations whose Checks the Core_Analyzer runs at the same time, set with `--verus-cov-jobs` (Requirement 25). It is not recorded in the Coverage_Report: the report does not depend on it unless the Time_Budget is exhausted.
- **Exit_Status**: The outcome category of a CLI run: Success, Verification_Failure, Usage_Error, Verus_Error, Unsupported_Configuration, Report_Write_Failure, or Internal_Error.

### Source structure and trust

- **Source_File**: A file from which Verus reads source code of the Target_Crate in the Normal_Verus_Run, including module files and files pulled in by include macros. Files of other crates, including vstd (the Verus standard library) and the Rust standard library, are not Source_Files. The phrase "source file of the Target_Crate" in the criteria means a Source_File.
- **Target_Crate_Root**: The root directory of the Target_Crate, against which Source_Span file paths are made relative. The phrase "Target_Crate root directory" in the criteria means the Target_Crate_Root. The exact definition is pending (see Decisions Needed D-17).
- **Source_Element**: An exec statement, a proof statement, or a requires, ensures, loop invariant, or decreases clause in the source of the Target_Crate. The tail expression of a block counts as a statement, and a `broadcast use` statement in a function body is a proof statement. An if, match, or loop is one statement, which owns its condition; the statements and tail expressions inside it are Source_Elements of their own. A block, a proof block, and a macro invocation that only wraps statements are not Source_Elements. Each clause of a comma-separated requires, ensures, loop invariant, or decreases list is one Source_Element, and a clause whose conjuncts are joined by && is one Source_Element.
- **Body_Element**: A Source_Element located inside a function body, including loop invariant clauses, loop decreases clauses, and the requires and ensures clauses of closures and of assert-by proofs in the body. The requires, ensures, and decreases clauses of the function declaration are not Body_Elements of that function.
- **Enclosing_Function**: The innermost function of the Target_Crate whose signature, specification, or body contains the element, or unknown when Verus_Cov cannot attribute the element to a function. The phrases "enclosing function" and, for a Source_Element, "owning function" in the criteria mean the Enclosing_Function.
- **Source_Span**: The source location of a Source_Element or Goal_Element: file path, start line, start column, end line, and end column.
- **Span_Mark**: The mark that states how the Source_Span of a Source_Element or Goal_Element was obtained under Requirement 17. Exactly one of direct, macro_invocation_site, or unmapped. Every Source_Element and Goal_Element carries one Span_Mark.
- **Function_Class**: The syntax-based trust class of a function. A `const` item with a value inside `verus!`, free or associated, counts as a function: Verus checks its value, and its ensures clauses, as a function body, so it owns those Proof_Obligations. Its Source_Elements are its ensures clauses only: its value is its definition, which is Prelude (Requirement 5.10). Exactly one of Verified, External_Body, External, or Contains_Assume.
- **Verified**: Function_Class of a function that Verus verifies when the Verus_Arguments do not exclude it and whose body contains no assume or admit statement.
- **External_Body**: Function_Class of a function marked external_body, or declared by a form that Verus treats as external_body (Requirement 3.4), whose specification Verus uses and whose body Verus does not verify.
- **External**: Function_Class of a function marked external, or external by the default rule of Requirement 3.3, which Verus does not process.
- **Contains_Assume**: Function_Class of a function that Verus verifies when the Verus_Arguments do not exclude it and whose body contains at least one assume or admit statement.
- **Trust_Class**: The trust class of a Source_Element. Exactly one of Checked, Trusted, or Not_Verified.
- **Checked**: Trust_Class of a Source_Element whose content Verus checks or uses in checked proofs without assuming the content to be true.
- **Trusted_Base**: The set of functions with Function_Class External_Body, External, or Contains_Assume, plus functions for which the Trust_Mapper recorded an Unsupported_Feature Diagnostic, plus every Source_Element with Trust_Class Trusted, plus every Trusted_Item. Unsupported_Feature Diagnostics recorded by the Labeler or the Core_Analyzer do not add a function to the Trusted_Base.
- **Trusted_Item**: An item of the Target_Crate other than a function whose content Verus assumes without checking: a constant marked external_body, a datatype marked external_body, or a type specification marked external_type_specification.
- **Missing_Ensures_Flag**: A flag on an exec function that has no ensures clause, written or inherited from a trait method declaration. Requirement 4.6 states which other clauses count as ensures clauses. A set Missing_Ensures_Flag carries a Flag_Reason.
- **Flag_Reason**: The code recorded with a set Missing_Ensures_Flag. Exactly one of no_ensures or trait_spec_unknown.

### Obligations and queries

- **Proof_Obligation**: One goal that Verus checks with Z3, such as a postcondition, an assertion, or an overflow check, together with the hypotheses available for proving that goal.
- **Failed_Obligation**: A Proof_Obligation that Verus reports as not verified in the Verdict_Run. Every reason Verus gives counts, including an exceeded resource limit.
- **Goal_Element**: The source construct whose correctness a Proof_Obligation checks.
- **Obligation_Query**: The SMT query for one Proof_Obligation, consisting of the Prelude, the hypotheses, and the negated goal.
- **Prelude**: The SMT declarations and axioms that Verus includes in queries independently of any Source_Element, including the Verus prelude and Verus-generated background axioms. The boundary is the Prelude classification rule of Requirement 5, criterion 10.
- **Hypothesis**: An assertion in an Obligation_Query other than the negated goal and other than the Prelude.
- **Unattributed_Hypothesis**: A Hypothesis that the Labeler attributes to no Source_Element.
- **Obligation_Kind**: The origin of a Proof_Obligation's goal. Exactly one of postcondition, assertion, loop_invariant, callee_precondition, arithmetic_overflow, division_by_zero, bounds, termination, or unclassified.
- **Obligation_Category**: Exactly one of Spec, Safety, or Unclassified.
- **Spec_Obligation**: A Proof_Obligation whose goal comes from a user-written specification: an ensures clause (postcondition), an assert statement (assertion), a loop invariant clause (loop_invariant), or a requires clause of a called function (callee_precondition). Obligation_Category Spec.
- **Safety_Obligation**: A Proof_Obligation whose goal is an arithmetic overflow or underflow check (arithmetic_overflow), a division-by-zero check (division_by_zero), a bounds check (bounds), or a termination check (termination). Obligation_Category Safety.
- **Unclassified_Obligation**: A Proof_Obligation whose Obligation_Kind the Core_Analyzer cannot determine. Obligation_Category Unclassified.
- **Instrumentation_Divergence**: A Proof_Obligation that Verus reports as verified in the Verdict_Run but whose Initial_Check returns a result other than unsat. A goal that Verus failed only in the Labelled_Run is one when its Initial_Check does not return unsat.

### Labels, checks, and cores

- **Label**: A fresh Boolean constant that guards all Hypotheses attributed to one Source_Element in one Obligation_Query. An enabled Label is passed to Z3 as a true assumption. A disabled Label is not passed, so the guarded Hypotheses place no constraint on the check.
- **Check**: One Z3 satisfiability check of an Obligation_Query with a stated set of enabled Labels, or one Precondition_Check. A Check result is one of unsat, sat, unknown, incomplete, resource_limit_exceeded, solver_error, or stopped. The result incomplete means that Z3 answered unknown with an incomplete reason, one that holds (incomplete …) such as (incomplete quantifiers), without using up the Resource_Limit: Z3 gave up without refuting the query, which Verus reports as a failure of the goal, as it does for sat. The result stopped means that the Check was interrupted before Z3 returned a result, for example because the Time_Budget was exhausted.
- **Check_Record**: The stored record of one Check: identifier, the Proof_Obligation or, for a Precondition_Check, the checked function, enabled Labels, result, Resource_Limit, resources consumed, and wall-clock duration.
- **Unsat_Core**: A subset of the enabled Labels that Z3 reports as sufficient for an unsat result.
- **Initial_Check**: The Check of an Obligation_Query with every Label enabled and unsat-core reporting requested.
- **Initial_Core**: The Unsat_Core returned by the Initial_Check.
- **Baseline_Cost**: The Z3 resource consumption of the Initial_Check of a Proof_Obligation.
- **Resource_Limit**: The maximum Z3 resource consumption allowed for one Check. For Confirmation_Checks and Shrink_Checks, the Resource_Limit equals the larger of the Minimum_Resource_Limit and the Cost_Multiplier times the Baseline_Cost rounded up to the next integer, but at most the Maximum_Resource_Limit.
- **Minimum_Resource_Limit**: The documented smallest Resource_Limit of a Confirmation_Check or Shrink_Check: 10,000 Z3 resource units (D-13).
- **Maximum_Resource_Limit**: The largest Resource_Limit Z3 accepts: 4,294,967,295 Z3 resource units (2^32 - 1). Z3 takes a larger value modulo 2^32 rather than refusing it, so every Resource_Limit is capped at this value.
- **Confirmation_Check**: The Check of an Obligation_Query with only the Labels of the Initial_Core enabled.
- **Shrinking_Pass**: One pass over the Labels of the Initial_Core of a Proof_Obligation that runs one Shrink_Check per Label. In a Fallback_Pass the pass is over every Label of the Obligation_Query instead.
- **Fallback_Pass**: The Shrinking_Pass of a Proof_Obligation whose Initial_Check returned unsat and whose Confirmation_Check did not (Requirement 8, criterion 15). It starts from every Label of the Obligation_Query, and the Initial_Check takes the place of the Confirmation_Check as the unsat Check with all the starting Labels enabled.
- **Working_Core**: During the Shrinking_Pass, the Initial_Core (in a Fallback_Pass, every Label of the Obligation_Query) minus the Labels whose Shrink_Check in the same Shrinking_Pass returned unsat.
- **Shrink_Check**: The Check of an Obligation_Query with the Working_Core minus exactly one Label enabled and all other Labels disabled.
- **Final_Core**: The Working_Core after the Shrinking_Pass ends, which is the Initial_Core minus the Labels whose Shrink_Check returned unsat, or the Initial_Core when the Shrinking_Pass is disabled. In a Fallback_Pass, every Label of the Obligation_Query takes the place of the Initial_Core. The Final_Core is defined only when the Confirmation_Check returned unsat or a Fallback_Pass ran.
- **Precondition_Check**: The Check that the Vacuity_Checker runs for one function under Requirement 14. The query of a Precondition_Check contains only the requires clauses of that function, including requires clauses inherited from a trait method declaration, the type constraints of the parameters of that function, and the Prelude. The Check_Record of a Precondition_Check names the function, not a Proof_Obligation.
- **Precondition_Satisfiability**: The per-function result of the Precondition_Check: satisfiable, unsatisfiable, unknown (with the Check result), or not_checked.

### Statuses

- **Obligation_Status**: The status of one Source_Element with respect to one Proof_Obligation. Exactly one of Necessary, Redundant, Assumed_Necessary, or Unused.
- **Element_Status**: The status of one Source_Element for one Obligation_Category, aggregated over Proof_Obligations. Exactly one of Necessary, Redundant, Assumed_Necessary, Unused, Trusted, or Not_Verified.
- **Necessary**: The Label is in the Initial_Core, and the Shrink_Check that disabled that Label returned sat or incomplete. Necessary is relative to the Working_Core at the time of that Shrink_Check, not to the full Obligation_Query.
- **Redundant**: The Label is in the Initial_Core, and the Shrink_Check that removed only that Label from the Working_Core returned unsat.
- **Assumed_Necessary**: The Source_Element is treated as covered without proof of necessity, for example because a Check returned unknown or exceeded the Resource_Limit, the Time_Budget ran out, or the Shrinking_Pass was disabled. Every Assumed_Necessary status carries a Status_Reason.
- **Unused**: As an Obligation_Status, the Label is not in the Initial_Core and the Confirmation_Check, which ran with that Label disabled, returned unsat. As an Element_Status, Unused results either from Unused Obligation_Statuses under Requirement 11, criterion 2, or, with Status_Reason no_hypothesis_occurrence, applies to a Source_Element that has no Hypothesis in any Obligation_Query of that Obligation_Category. In both cases, the Initial_Check of every Proof_Obligation of that Obligation_Category returned unsat, no Proof_Obligation of that Obligation_Category is subject to Requirement 11, criterion 7, and no Proof_Obligation of that Obligation_Category has an Unattributed_Hypothesis.
- **Trusted**: Trust_Class and Element_Status of a Source_Element whose content Verus assumes without proof.
- **Not_Verified**: Trust_Class and Element_Status of a Source_Element that Verus does not verify in the run.
- **Covered**: An Element_Status or Obligation_Status of Necessary or Assumed_Necessary.
- **Not_Covered**: An Element_Status or Obligation_Status of Redundant or Unused.
- **Status_Reason**: A code that explains an Assumed_Necessary, Unused, or Not_Verified status. Exactly one of unknown, resource_limit_exceeded, solver_error, budget_exhausted, shrinking_disabled, core_not_confirmed, instrumentation_divergence, unlabelable, unattributed_hypothesis, unsupported_feature, no_hypothesis_occurrence, or excluded_by_arguments.

### Outputs

- **Coverage_Report**: The versioned JSON document that the Report_Writer writes for one run.
- **Result_Status**: The top-level Coverage_Report field. Exactly one of verified, when the Target_Crate verifies and the run ends with the Success Exit_Status, or verification_failed, when the run ends with the Verification_Failure Exit_Status.
- **Schema_Version**: The semantic version of the Coverage_Report format.
- **Timing_Field**: A Coverage_Report field that holds a wall-clock duration or timestamp.
- **Terminal_Summary**: The text summary that the Report_Writer prints at the end of a run.
- **Rollup**: Aggregated counts for one scope: one function, one module, or the Target_Crate.
- **Coverage_Ratio**: For one Rollup and one Obligation_Category, the number of Source_Elements with a Covered Element_Status divided by the number of Source_Elements with a Covered or Not_Covered Element_Status. Trusted and Not_Verified Source_Elements are excluded from both counts.
- **Trusted_Base_Section**: The top-level Coverage_Report section that holds the Trusted_Base function list, the Trusted_Base counts, the Trusted_Base source line counts, and the list of Source_Elements with Trust_Class Trusted.
- **Vacuity_Warning**: A warning that a proof may hold for a reason unrelated to the code, of kind unsatisfiable_preconditions or body_independent_postcondition.
- **Diagnostic**: A non-fatal message in the Coverage_Report with a kind, a message, and a Source_Span when available.
- **Unsupported_Feature**: A Diagnostic kind for a construct that Verus_Cov cannot classify, label, or analyze.
- **Benchmark_Set**: The set of Verus crates used to measure Verus_Cov overhead (see Decisions Needed D-4).
- **Overhead_Ratio**: For one crate in the Benchmark_Set, the median wall-clock time of 5 measured CLI runs with the Default_Settings divided by the median wall-clock time of 5 measured Normal_Verus_Runs. All 10 measured runs use the same Verus_Arguments, Verus version, Z3 version, and machine, with no other user-started workload. Each wall-clock time runs from process start to process exit. One unmeasured warm-up run of each comes first. Measured runs alternate between the CLI and Verus. The Overhead_Ratio is undefined if any measured CLI run ends with an Exit_Status other than Success.

## Requirements

### Requirement 1: Run coverage analysis from the command line

**User Story:** As a CI maintainer, I want to run Verus_Cov with the same arguments I pass to Verus, so that I can add coverage to an existing verification job without restating the build configuration.

#### Acceptance Criteria

1. WHEN the CLI invokes Verus to verify the Target_Crate, THE CLI SHALL pass every Verus_Argument to Verus exactly once, with identical bytes, as a separate argument, and in the same relative order as on the CLI command line, including Verus_Arguments that contain spaces, quotes, or shell metacharacters.
2. THE CLI SHALL assign each command-line argument to exactly one of the Verus_Cov_Options or the Verus_Arguments, pass no Verus_Cov_Option to Verus, and use a documented assignment rule that does not depend on which options the installed Verus accepts and that allows any argument text, including the name of a Verus_Cov_Option, to be passed to Verus as a Verus_Argument.
3. WHEN the CLI is invoked and a Verus_Cov_Option is absent from the command line, THE CLI SHALL use the Default_Settings value for that option.
4. IF the Verus_Cov_Options contain an unrecognized option name, an option that requires a value but has none, an option supplied more than once, or a value outside the accepted values in criterion 11, THEN THE CLI SHALL print to standard error the name of each such option and the accepted values of each recognized one, and exit with the Usage_Error Exit_Status without invoking Verus and without writing a Coverage_Report.
5. IF Verus rejects the Verus_Arguments or ends with an error other than a verification failure, THEN THE CLI SHALL print the error output of Verus to standard error without truncation, start no Check, and exit with the Verus_Error Exit_Status.
6. WHEN Verus reports that the Target_Crate verifies and the Report_Writer has written the complete Coverage_Report and printed the Terminal_Summary, THE CLI SHALL exit with the Success Exit_Status, regardless of the number of Diagnostics of any kind, Vacuity_Warnings, Instrumentation_Divergences, and Assumed_Necessary statuses in the run, of the Coverage_Ratio values, and of whether the Time_Budget was exhausted.
7. THE CLI SHALL use exit code 0 for the Success Exit_Status and a distinct exit code from 1 to 125 for each other Exit_Status, as listed in the Verus_Cov user documentation.
8. THE CLI SHALL leave the content, name, and presence of every source file of the Target_Crate unchanged at every point during and after a run, regardless of the Exit_Status of the run.
9. IF the report output path names a source file of the Target_Crate, or the Report_Writer cannot write the complete Coverage_Report to the report output path, THEN THE CLI SHALL print the report output path and the reason, including the operating-system error when there is one, to standard error and exit with the Report_Write_Failure Exit_Status, unless Verus reported a verification failure in the run, in which case THE CLI SHALL exit with the Verification_Failure Exit_Status.
10. IF Verus_Cov encounters an error that no other Exit_Status covers and that is not a Check result of unknown, incomplete, resource_limit_exceeded, solver_error, or stopped, such as a violation of the shrinking invariant or the joint-removal invariant of Requirement 8, THEN THE CLI SHALL print a description of the error to standard error, write no Coverage_Report, and exit with the Internal_Error Exit_Status.
11. THE CLI SHALL accept exactly these values for the Verus_Cov_Options: enabled or disabled for the Shrinking_Pass option, a finite number greater than 0 for the Cost_Multiplier, a positive duration for the Time_Budget, an integer from 0 to 2,147,483,647 for the Solver_Seed, an integer from 1 to 1,024 for the number of Jobs, and a non-empty path for the report output path.
12. IF the CLI cannot start Verus, THEN THE CLI SHALL print the reason, including the operating-system error, to standard error, start no Check, and exit with the Verus_Error Exit_Status.
13. IF a run ends before the Report_Writer has written the complete Coverage_Report, THEN THE CLI SHALL leave the file at the report output path byte-for-byte as it was before the run, or absent if no file existed there before the run.

### Requirement 2: Report verification failures

**User Story:** As a verification engineer, I want Verus_Cov to report clearly when my crate does not verify, so that I do not read coverage numbers for an unproved crate.

#### Acceptance Criteria

1. IF Verus reports one or more Failed_Obligations for the Target_Crate and no error other than Failed_Obligations, and the Report_Writer has written the Coverage_Report, THEN THE CLI SHALL exit with the Verification_Failure Exit_Status after the Report_Writer has printed the Terminal_Summary.
2. IF Verus reports one or more Failed_Obligations for the Target_Crate, THEN THE Verus_Cov SHALL end the run without starting any Check, including Initial_Checks, Confirmation_Checks, Shrink_Checks, and Vacuity_Checker precondition Checks.
3. IF Verus reports one or more Failed_Obligations for the Target_Crate and no error other than Failed_Obligations, THEN THE Report_Writer SHALL write a Coverage_Report with Result_Status verification_failed that lists each Failed_Obligation once. Each entry SHALL include the Source_Span, Span_Mark, and definition span of its Goal_Element, determined by the rules of Requirement 17, and the error message text that Verus reported for that Failed_Obligation, unchanged. Where Requirement 17 yields no span, the Source_Span SHALL be null and marked unmapped. For a Failed_Obligation that Verus reports for a whole query rather than for one goal, such as an exceeded resource limit, the Goal_Element is the function whose query failed.
4. IF Verus reports one or more Failed_Obligations for the Target_Crate and no error other than Failed_Obligations, THEN THE Report_Writer SHALL omit from the Coverage_Report every Obligation_Status, Element_Status, Rollup, Coverage_Ratio, Vacuity_Warning, Check_Record, Initial_Core, Final_Core, and Baseline_Cost.
5. IF Verus reports one or more Failed_Obligations for the Target_Crate and no error other than Failed_Obligations, THEN THE Report_Writer SHALL print a Terminal_Summary that states:
   - the Result_Status verification_failed;
   - the number of Failed_Obligations listed in the Coverage_Report;
   - the Source_Spans of the first 10 Failed_Obligations in the order of criterion 6, one Source_Span per line, with each null Source_Span shown as unmapped;
   - the number of Failed_Obligations not listed, when there are more than 10;
   - the Coverage_Report path.
6. THE Report_Writer SHALL order Failed_Obligations in the Coverage_Report and in the Terminal_Summary by Source_Span file path, then start line, then start column, then end line, then end column. Failed_Obligations with a null Source_Span SHALL come last, in the order in which Verus reported them.
7. IF Verus reports one or more Failed_Obligations for the Target_Crate and no error other than Failed_Obligations, THEN THE Report_Writer SHALL include in the Terminal_Summary a statement that coverage was not computed because the Target_Crate does not verify, and SHALL include no Coverage_Ratio and no Element_Status count.
8. IF Verus reports one or more Failed_Obligations for the Target_Crate and no error other than Failed_Obligations, and the Report_Writer cannot write the Coverage_Report to the output path, THEN THE CLI SHALL print the Terminal_Summary, the output path, and the operating-system error, and exit with the Verification_Failure Exit_Status.
9. IF the Labelled_Run reports one or more goals as not verified and no error other than those, THEN THE Verus_Cov SHALL start one more run of the same Verus with the Verus_Arguments and without the coverage Labels, and take from that run, the Verdict_Run, whether the Target_Crate verifies, which Failed_Obligations it has, and every other outcome of Requirement 1. WHEN that run reports that the Target_Crate verifies, THE Verus_Cov SHALL continue with the Proof_Obligations and Obligation_Queries of the Labelled_Run, print to standard error the number of goals that the Labelled_Run alone reported as not verified, and analyze each of those goals as a Proof_Obligation like the others, so that Requirement 7.6 applies to it.

### Requirement 3: Classify functions by trust from syntax

**User Story:** As an auditor, I want every function classified by how much of the function Verus checks, using syntax only, so that I can find the trusted base without running the solver.

#### Acceptance Criteria

1. THE Trust_Mapper SHALL assign exactly one Function_Class to each function in the Target_Crate, counting as a function each spec, proof, and exec function item, including associated functions in impl blocks, trait method declarations with or without a default body, and function items nested inside another function body.
2. THE Trust_Mapper SHALL determine each Function_Class from the source syntax and attributes of the Target_Crate and from the output of the Verus front end that precedes every solver query (the assume and admit sites after macro expansion and Verus's own external and external_body decisions), before any Check runs, so that the Function_Class of a function is the same for every value of the Verus_Cov_Options and does not depend on any Check result or Verus verification result.
3. THE Trust_Mapper SHALL assign the Function_Class External to each function that is marked external, either on the function itself or on an enclosing module, impl block, or trait whose marking Verus applies to the function; to each function outside the Verus syntax macro that carries none of the attributes by which Verus opts a function into verification, as listed in the Verus_Cov documentation; and to each function item nested inside the body of an External_Body function.
4. THE Trust_Mapper SHALL assign the Function_Class External_Body to each function that criterion 3 does not make External and that is marked external_body, in attribute form or in the attribute syntax of the Verus macros, or that is declared by a form Verus treats as external_body: an axiom function, an assume_specification declaration, a function marked external_fn_specification, or a method of a trait marked external_trait_specification. Each assume_specification declaration counts as a function for criterion 1.
5. THE Trust_Mapper SHALL assign the Function_Class Contains_Assume to each function that is marked neither external nor external_body and whose body contains at least one assume or admit statement at any nesting depth, including inside proof blocks, assert-by blocks, loop bodies, closure bodies, and code produced by macro expansion, and excluding the bodies of nested function items.
6. THE Trust_Mapper SHALL assign the Function_Class Verified to each function that is marked neither external nor external_body and whose body, searched at the nesting depths that criterion 5 lists, contains no assume or admit statement, including each function that has no body.
7. THE Trust_Mapper SHALL record, for each assume statement and each admit statement in the Target_Crate, including those in the bodies of External_Body and External functions, the enclosing function and the Source_Span reported by the rules of Requirement 17.
8. THE Trust_Mapper SHALL assign the Trust_Class Trusted to each assume statement and each admit statement in each Contains_Assume function that the Verus_Arguments do not exclude from verification in the run.
9. THE Trust_Mapper SHALL assign the Trust_Class Not_Verified to each Body_Element and each decreases clause of each External_Body function, because Verus checks neither, and to each Source_Element of each External function, including the assume and admit statements in those functions.
10. THE Trust_Mapper SHALL assign the Trust_Class Checked to each Source_Element that the other criteria of this requirement assign neither Trusted nor Not_Verified, so that each Source_Element has exactly one Trust_Class.
11. WHERE the Verus_Arguments exclude a Verified or Contains_Assume function from verification in the run, THE Trust_Mapper SHALL assign the Trust_Class Not_Verified with Status_Reason excluded_by_arguments to each Source_Element of that function, including its assume and admit statements, and keep the Function_Class determined from syntax.
12. IF a function, an enclosing module, impl block, or trait of the function, or a statement in the function body carries a Verus attribute that is absent from the documented list of Verus attributes known to the Trust_Mapper, THEN THE Trust_Mapper SHALL record one Unsupported_Feature Diagnostic per affected function that names the function and contains the attribute text and the Source_Span of the attribute, add the function to the Trusted_Base, and leave the Function_Class and Trust_Classes that the other criteria of this requirement assign unchanged.
13. THE Trust_Mapper SHALL assign the Trust_Class Trusted to each requires clause and each ensures clause in the declaration of each External_Body function.
14. IF the Trust_Mapper cannot determine whether a construct in the body of a function marked neither external nor external_body contains an assume or admit statement, including a macro invocation whose expansion the Trust_Mapper cannot inspect, THEN THE Trust_Mapper SHALL record an Unsupported_Feature Diagnostic that names the function and contains the Source_Span of that construct, add the function to the Trusted_Base, and assign the Function_Class by criteria 5 and 6 using only the statements that the Trust_Mapper could inspect. A construct that the Verus front-end output of criterion 2 covers counts as inspected.
15. THE Trust_Mapper SHALL assign the Function_Class Contains_Assume to each function, marked neither external nor external_body, that carries the attribute by which Verus assumes the function terminates or the attribute by which Verus allows calls to external functions without a Verus declaration, and SHALL record the attribute text and its Source_Span in that function's Trusted_Base entry.
16. THE Trust_Mapper SHALL record one Diagnostic of kind spec_alias for each function that carries the attribute by which Verus uses a spec function in place of that function in specifications, naming both functions, because Verus does not check that the two agree.
17. THE Trust_Mapper SHALL record each Trusted_Item with its qualified name, its item kind (constant, datatype, or type specification), and its Source_Span.

### Requirement 4: Flag exec functions without postconditions

**User Story:** As a verification engineer, I want exec functions with no ensures clause flagged, so that I can find code whose behavior no specification constrains.

#### Acceptance Criteria

1. WHEN the Trust_Mapper classifies an exec function that has a body, has a Function_Class other than External, and has no ensures clause in the function declaration, and that function implements either no trait method or a trait method whose declaration in the Target_Crate source has no ensures clause, THE Trust_Mapper SHALL set the Missing_Ensures_Flag on that function with the Flag_Reason no_ensures.
2. IF an exec function with a Function_Class other than External and no ensures clause in the function declaration implements a trait method whose declaration is outside the Target_Crate source or cannot be located by the Trust_Mapper in the Target_Crate source, THEN THE Trust_Mapper SHALL set the Missing_Ensures_Flag on that function with the Flag_Reason trait_spec_unknown.
3. THE Report_Writer SHALL record in the Coverage_Report entry of each function whether the Missing_Ensures_Flag is set, and for each function with the Missing_Ensures_Flag set, the Flag_Reason and the Source_Span of that function.
4. IF the Trust_Mapper cannot locate the declaration of the trait method that an exec function without an ensures clause implements, and cannot determine from the source syntax that the trait is declared outside the Target_Crate, THEN THE Trust_Mapper SHALL record a Diagnostic stating that the trait declaration could not be located, with the trait path as written in the implementation and the Source_Span of that function.
5. THE Trust_Mapper SHALL leave the Missing_Ensures_Flag unset on each spec function, each proof function, each function with the Function_Class External, each trait method declaration without a body, and each exec function that has at least one ensures clause in the function declaration or implements a trait method whose declaration in the Target_Crate source has at least one ensures clause.
6. FOR the purposes of this requirement, a returns clause counts as an ensures clause; a default_ensures clause of a trait method declaration counts as an ensures clause only for the default body of that declaration, not for an implementation that overrides it; and the declaration of a trait method in the Target_Crate source includes the method of a trait in the Target_Crate marked external_trait_specification for the trait that it names.

### Requirement 5: Identify Source_Elements and label their hypotheses

**User Story:** As a verification engineer, I want each statement and specification clause tracked separately in the solver queries, so that coverage is reported at the granularity at which I write code.

#### Acceptance Criteria

1. THE Verus_Cov SHALL identify as a Source_Element, from the source of the Target_Crate, each exec statement, each proof statement, and each requires, ensures, loop invariant, and decreases clause in every function of the Target_Crate, including External functions, External_Body functions, trait method declarations, and functions that Verus does not verify in the run, whether or not the Source_Element occurs in any Obligation_Query.
2. THE Labeler SHALL assign exactly one Label to each Source_Element of any Trust_Class in each Obligation_Query that contains at least one Hypothesis attributed to that Source_Element and in which that Source_Element is not unlabelable, using a different Label for each Source_Element in the same Obligation_Query.
3. THE Labeler SHALL guard each Hypothesis attributed to one or more labeled Source_Elements so that every Check in which the Label of at least one of those Source_Elements is disabled is equisatisfiable with the same Check with that Hypothesis removed from the Obligation_Query.
4. THE Labeler SHALL leave the Prelude, the negated goal, and each Hypothesis attributed to no labeled Source_Element unguarded, so that these assertions constrain every Check of the Obligation_Query.
5. FOR ALL Obligation_Queries, THE Labeler SHALL produce a labeled query that differs from the unlabeled Obligation_Query only by the Label declarations and the Label guards on Hypotheses, and that is logically equivalent to the unlabeled Obligation_Query when every Label is enabled (labeling-preservation invariant).
6. IF the Labeler cannot guard a Hypothesis attributed to a Source_Element in an Obligation_Query, THEN THE Labeler SHALL assign no Label to that Source_Element in that Obligation_Query, mark that Source_Element as unlabelable in that Obligation_Query, and record one Unsupported_Feature Diagnostic with the Source_Span of that Source_Element, the construct kind, and the Proof_Obligation.
7. IF an Obligation_Query contains a Hypothesis that the Labeler cannot attribute to any Source_Element, THEN THE Labeler SHALL record that Hypothesis as an Unattributed_Hypothesis of that Proof_Obligation.
8. IF the Labeler cannot determine whether an assertion of an Obligation_Query other than the negated goal belongs to the Prelude, THEN THE Labeler SHALL treat that assertion as a Hypothesis.
9. THE Verus_Cov SHALL record for each Source_Element the owning function, the Source_Span as specified in Requirement 17, and exactly one element kind out of exec statement, proof statement, requires clause, ensures clause, loop invariant clause, or decreases clause.
10. THE Labeler SHALL treat as Prelude, and leave unguarded, each assertion that comes from: the Verus prelude; the background declarations and axioms that Verus emits for a module or bucket (fuel, trait, associated type, datatype, trait bound, and opaque type declarations, and trait-impl axioms); an item of another crate; a function that Verus synthesizes; the definition of a spec function of the Target_Crate or a reveal of one; the value of a `const` item of the Target_Crate, which is that const's definition, including the assumptions its statements produce in the const's own Obligation_Queries; a fuel setting; or a type-parameter bound or parameter type constraint, including the type-invariant, size-bound, and closure and array background axioms that Verus generates. THE Labeler SHALL treat the definitions of precondition predicates, and the definitions of the temporaries that Verus introduces to evaluate an expression (such as the temporary that holds the asserted expression of an assert statement), as part of the goals that use them and not as Hypotheses. THE Labeler SHALL attribute to Source_Elements the requires clauses of the owning function, the ensures clauses of called functions and of broadcast lemmas, and the assumptions that statements produce, and criterion 8 applies to every other assertion.

### Requirement 6: Identify and classify Proof_Obligations

**User Story:** As a verification engineer, I want obligations from my specifications kept apart from overflow, bounds, and termination checks, so that code needed only for safety checks does not look like support for my specification.

#### Acceptance Criteria

1. THE Core_Analyzer SHALL create exactly one Proof_Obligation record, with the owning function and the Source_Span of the Goal_Element, for each goal that Verus checks with Z3 in the run, counting each goal separately when Verus checks several goals in one Z3 query, and no Proof_Obligation record owned by a function that the Verus_Arguments exclude from verification. A goal that Verus checks again after a failure counts once, a goal of a query that Verus issues only to check recommends clauses or to expand an error is not a Proof_Obligation, a goal of code that Verus generates for a `#[derive]` of the Rust standard library, such as the `clone` of a derived Clone, is not a Proof_Obligation, and a goal that Verus checks once for each target pointer width counts once per width.
2. THE Core_Analyzer SHALL assign exactly one Obligation_Kind to each Proof_Obligation.
3. THE Core_Analyzer SHALL assign the Obligation_Category Spec to each Proof_Obligation of kind postcondition, assertion, loop_invariant, or callee_precondition, including callee_precondition Proof_Obligations whose called function is defined outside the Target_Crate.
4. THE Core_Analyzer SHALL assign the Obligation_Category Safety to each Proof_Obligation of kind arithmetic_overflow, division_by_zero, bounds, or termination.
5. IF the Core_Analyzer matches the goal of a Proof_Obligation to none, or to more than one, of the Obligation_Kinds postcondition, assertion, loop_invariant, callee_precondition, arithmetic_overflow, division_by_zero, bounds, and termination under the classifier rules of criterion 10, THEN THE Core_Analyzer SHALL assign the Obligation_Kind unclassified and the Obligation_Category Unclassified to that Proof_Obligation and record an Unsupported_Feature Diagnostic with a message naming the owning function and with the Source_Span of the Goal_Element when that Source_Span is available.
6. THE Report_Writer SHALL report in every Rollup one group for each of the Obligation_Categories Spec, Safety, and Unclassified, including groups with zero Proof_Obligations, where each group contains the number of Proof_Obligations of that Obligation_Category per Obligation_Kind and the Element_Status counts and Coverage_Ratio for that Obligation_Category.
7. THE Core_Analyzer SHALL record as the owning function of each Proof_Obligation the function during whose verification Verus checks the goal, which for kind callee_precondition is the calling function and not the called function.
8. THE Core_Analyzer SHALL record as the Goal_Element of each Proof_Obligation: the ensures clause for kind postcondition, the assert statement for kind assertion, the loop invariant clause for kind loop_invariant, the call expression in the owning function for kind callee_precondition, the arithmetic expression for kind arithmetic_overflow, the division or remainder expression for kind division_by_zero, the indexing expression for kind bounds, the recursive call or loop at which the decreases clause is checked for kind termination, and the construct that Verus associates with the goal for kind unclassified.
9. FOR ALL Rollups, THE Report_Writer SHALL report Proof_Obligation counts whose sum over the Spec, Safety, and Unclassified groups equals the number of Proof_Obligations whose owning function is in the scope of that Rollup (category partition invariant).
10. THE Core_Analyzer SHALL classify goals by the documented classifier rules for the supported Verus version, applied in their documented order with the first matching rule deciding, and SHALL assign the Obligation_Kind bounds, not callee_precondition, to each goal that checks a precondition of an indexing function listed in the Verus_Cov documentation. The classifier rules MAY depend, besides the goal, on whether the owning function is one that Verus checks in bit-vector mode; THE Core_Analyzer SHALL assign the Obligation_Kind postcondition to each goal of such a function, whose goals are its ensures clauses.

### Requirement 7: Compute and confirm the initial unsat core

**User Story:** As a verification engineer, I want the solver to tell me which labeled elements each proof used, so that I have a confirmed starting set of dependencies per obligation.

#### Acceptance Criteria

1. WHEN Verus reports that the Target_Crate verifies, THE Core_Analyzer SHALL run exactly one Initial_Check for each Proof_Obligation, except each Proof_Obligation that receives Status_Reason unsupported_feature under Requirement 11, criterion 7.
2. THE Core_Analyzer SHALL run each Initial_Check under a Resource_Limit equal to the larger of 2 times L and L plus 100,000, but at most the Maximum_Resource_Limit, where L is the resource limit that the Normal_Verus_Run applies to the Verus query that checks the goal of that Proof_Obligation, treating the absence of a limit in the Normal_Verus_Run as the absence of a Resource_Limit.
3. WHEN an Initial_Check returns unsat, THE Core_Analyzer SHALL record the returned Unsat_Core as the Initial_Core, including an Unsat_Core that contains no Labels, and the resource consumption of the Initial_Check as the Baseline_Cost.
4. WHEN an Initial_Check returns unsat, THE Core_Analyzer SHALL run exactly one Confirmation_Check for that Proof_Obligation under the Resource_Limit that the glossary defines for Confirmation_Checks, including when the Initial_Core is empty or contains every Label of the Obligation_Query.
5. WHERE the Shrinking_Pass is disabled, IF a Confirmation_Check returns sat, unknown, incomplete, resource_limit_exceeded, or solver_error, THEN THE Core_Analyzer SHALL assign, for that Proof_Obligation, the Obligation_Status Assumed_Necessary with Status_Reason core_not_confirmed to every Source_Element that has a Label in that Obligation_Query and is not unlabelable in that Obligation_Query, whether or not that Label is in the Initial_Core. Where the Shrinking_Pass is enabled, Requirement 8, criterion 15 applies instead. *Changed 2026-12-05 on the user's word: a core Z3 could not confirm is shrunk from every Label (Requirement 8, criterion 15) instead of leaving every Label assumed.*
6. IF the Verdict_Run reports that the Target_Crate verifies and the Initial_Check for a Proof_Obligation returns sat, unknown, incomplete, resource_limit_exceeded, or solver_error, THEN THE Core_Analyzer SHALL record an Instrumentation_Divergence with the Proof_Obligation identifier, the Initial_Check result, and the Check_Record identifier of the Initial_Check, and assign, for that Proof_Obligation, the Obligation_Status Assumed_Necessary with Status_Reason instrumentation_divergence to every Source_Element that has a Label in that Obligation_Query and is not unlabelable in that Obligation_Query.
7. THE Core_Analyzer SHALL store exactly one Check_Record for each Initial_Check and each Confirmation_Check, whatever the Check result.
8. WHERE the Shrinking_Pass is disabled, IF a Confirmation_Check returns sat, unknown, incomplete, resource_limit_exceeded, or solver_error, THEN THE Core_Analyzer SHALL leave the Final_Core of that Proof_Obligation undefined. Where the Shrinking_Pass is enabled, the Fallback_Pass of Requirement 8, criterion 15 runs instead. *Changed 2026-12-05 on the user's word: a core Z3 could not confirm is shrunk from every Label (Requirement 8, criterion 15) instead of leaving every Label assumed.*
9. IF the Initial_Check of a Proof_Obligation returns sat, unknown, incomplete, resource_limit_exceeded, or solver_error, THEN THE Core_Analyzer SHALL run no Confirmation_Check and no Shrink_Check for that Proof_Obligation and continue the analysis of the remaining Proof_Obligations.
10. THE Core_Analyzer SHALL run every Initial_Check and every Confirmation_Check whether or not the Time_Budget is exhausted, and SHALL exclude the wall-clock time of Initial_Checks and Confirmation_Checks from the Time_Budget.

### Requirement 8: Shrink each core with one bounded pass

**User Story:** As a verification engineer, I want each core reduced toward a minimal set at bounded cost, so that elements the proof does not need are not reported as covered.

#### Acceptance Criteria

1. WHERE the Shrinking_Pass is enabled, WHEN the Confirmation_Check of a Proof_Obligation returns unsat, THE Core_Analyzer SHALL run exactly one Shrinking_Pass for that Proof_Obligation.
2. THE Core_Analyzer SHALL process the Labels of each Initial_Core in ascending order of the Source_Spans of their Source_Elements, comparing the file path as recorded in the Coverage_Report by byte value, then start line, then start column, then end line, then end column, then the Source_Element identifier by byte value, with Labels whose Source_Element has a null Source_Span processed after all other Labels in ascending order of Source_Element identifier.
3. WHEN the Shrinking_Pass processes a Label, THE Core_Analyzer SHALL run one Shrink_Check that disables that Label, enables every other Label of the Working_Core as updated by all earlier Shrink_Checks of the same Shrinking_Pass, and disables every Label outside the Working_Core.
4. THE Core_Analyzer SHALL run each Shrink_Check under the Resource_Limit that the glossary defines for Shrink_Checks, computed from the Baseline_Cost of that Proof_Obligation.
5. WHEN a Shrink_Check returns unsat, THE Core_Analyzer SHALL remove only the processed Label from the Working_Core and assign to the Source_Element of the processed Label the Obligation_Status that Requirement 10 determines, which is Redundant unless Requirement 10, criterion 5 replaces it.
6. WHEN a Shrink_Check returns unsat and Z3 reports an Unsat_Core that omits some enabled Labels of that Shrink_Check, THE Core_Analyzer SHALL keep every enabled Label of that Shrink_Check in the Working_Core and assign no Obligation_Status on the basis of that Unsat_Core.
7. WHEN a Shrink_Check returns sat or incomplete, THE Core_Analyzer SHALL assign the Obligation_Status Necessary to the Source_Element of the processed Label and keep the processed Label in the Working_Core.
8. IF a Shrink_Check returns unknown, resource_limit_exceeded, or solver_error, THEN THE Core_Analyzer SHALL assign the Obligation_Status Assumed_Necessary to the Source_Element of the processed Label with the Check result as the Status_Reason and keep the processed Label in the Working_Core. This criterion does not apply to a Shrink_Check with the result stopped, which Requirement 9, criterion 3 covers.
9. THE Core_Analyzer SHALL store one Check_Record for each Shrink_Check, including each Shrink_Check that returns unknown, incomplete, resource_limit_exceeded, solver_error, or stopped.
10. FOR ALL Proof_Obligations with a defined Final_Core, including Proof_Obligations whose Shrinking_Pass ended because the Time_Budget was exhausted, THE Core_Analyzer SHALL produce a Final_Core equal to the Initial_Core minus the Labels whose Shrink_Check returned unsat (shrinking invariant).
11. FOR ALL Proof_Obligations with a defined Final_Core, THE Core_Analyzer SHALL hold a Check_Record with result unsat whose enabled Labels equal the Final_Core, which is the Confirmation_Check when no Shrink_Check of that Proof_Obligation returned unsat and otherwise the last Shrink_Check of that Proof_Obligation that returned unsat (joint-removal invariant).
12. IF the supplied Cost_Multiplier value is not a number, is not finite, or is less than or equal to 0, THEN THE CLI SHALL print the option name and the accepted values and exit with the Usage_Error Exit_Status before invoking Verus.
13. THE Core_Analyzer SHALL run at most one Shrink_Check per Label of the Initial_Core in the Shrinking_Pass of a Proof_Obligation, with no rerun after any Check result, and no Shrink_Check for a Label outside the Initial_Core, so that the Shrinking_Pass of an empty Initial_Core runs no Shrink_Check. In a Fallback_Pass, every Label of the Obligation_Query takes the place of the Initial_Core.
14. WHILE the Time_Budget is not exhausted, THE Core_Analyzer SHALL continue the Shrinking_Pass of a Proof_Obligation, regardless of the results of earlier Shrink_Checks, until every Label of the Initial_Core has a completed Shrink_Check.
15. WHERE the Shrinking_Pass is enabled, WHEN the Initial_Check of a Proof_Obligation returns unsat and its Confirmation_Check returns sat, unknown, incomplete, resource_limit_exceeded, or solver_error, THE Core_Analyzer SHALL run exactly one Fallback_Pass for that Proof_Obligation. Criteria 2 to 11, 13 and 14 apply to it with every Label of the Obligation_Query in place of the Initial_Core and the Initial_Check in place of the Confirmation_Check, so that the joint-removal invariant of criterion 11 is backed by the Initial_Check when no Shrink_Check returned unsat. The Core_Analyzer SHALL start the Fallback_Passes of a run only after the Initial_Check, Confirmation_Check and Shrinking_Pass of every Proof_Obligation without one have ended, so that the Fallback_Passes, whose cores are the largest, do not use the Time_Budget before them. A Fallback_Pass assigns no Unused status, since no Label is outside its starting set. *Changed 2026-12-05 on the user's word: a core Z3 could not confirm is shrunk from every Label (Requirement 8, criterion 15) instead of leaving every Label assumed.*

### Requirement 9: Configure and bound the Shrinking_Pass

**User Story:** As a CI maintainer, I want to turn the Shrinking_Pass off or cap the Shrinking_Pass time per crate, so that coverage runs fit within my CI time limits.

#### Acceptance Criteria

1. WHERE the Shrinking_Pass is disabled, THE Core_Analyzer SHALL assign, for each Proof_Obligation whose Confirmation_Check returned unsat, the Obligation_Status Assumed_Necessary with Status_Reason shrinking_disabled to each Source_Element whose Label is in the Initial_Core of that Proof_Obligation.
2. WHEN the elapsed wall-clock time during which at least one Shrink_Check of the run is in progress, counting the period in progress, reaches the Time_Budget (the Time_Budget is exhausted), THE Core_Analyzer SHALL stop each Shrink_Check in progress within 1 second and record the result stopped in the Check_Record of each stopped Shrink_Check. With one Job this time is the sum of the Shrink_Check durations; Shrink_Checks that run at the same time on several Jobs are counted once. *Changed 2026-12-05 from the sum of the Shrink_Check durations, so that more Jobs shrink more within the same Time_Budget.*
3. WHEN the Time_Budget is exhausted, THE Core_Analyzer SHALL assign, for each Proof_Obligation whose Confirmation_Check returned unsat or that has a Fallback_Pass, the Obligation_Status Assumed_Necessary with Status_Reason budget_exhausted to each Source_Element whose Label is in the Initial_Core of that Proof_Obligation (in a Fallback_Pass, in its Obligation_Query) and whose Shrink_Check either was stopped under criterion 2 or was never started.
4. THE Report_Writer SHALL record in each Coverage_Report whether the Time_Budget was exhausted and the number of Obligation_Statuses with Status_Reason budget_exhausted.
5. IF the Time_Budget value is not a finite duration greater than 0 seconds in the documented duration format, THEN THE CLI SHALL exit with the Usage_Error Exit_Status before invoking Verus.
6. WHERE the Shrinking_Pass is disabled, THE Core_Analyzer SHALL run no Shrink_Check.
7. WHEN the Time_Budget is exhausted, THE Core_Analyzer SHALL start no further Shrink_Check in that run.
8. WHEN the Time_Budget is exhausted, THE Core_Analyzer SHALL keep each Obligation_Status that Requirement 8 assigned from a Shrink_Check that returned a result other than stopped.

### Requirement 10: Assign per-obligation statuses

**User Story:** As a future UI developer, I want every pairing of an element and an obligation to carry one defined status and reason, so that the UI can render coverage without re-deriving solver results.

#### Acceptance Criteria

1. THE Core_Analyzer SHALL assign exactly one Obligation_Status to each pair of a Proof_Obligation and a Source_Element that has a Label or is unlabelable in the Obligation_Query of that Proof_Obligation, and no Obligation_Status to any other pair of a Proof_Obligation and a Source_Element.
2. THE Core_Analyzer SHALL determine the Obligation_Status of each pair in criterion 1 by the first of the following conditions that holds for that pair, in the listed order, and then apply criterion 5:
   - (a) The Proof_Obligation is owned by a function to which Requirement 11, criterion 7 applies: Assumed_Necessary with Status_Reason unsupported_feature.
   - (b) The Source_Element is unlabelable in the Obligation_Query: Assumed_Necessary with Status_Reason unlabelable.
   - (c) The Initial_Check of the Proof_Obligation returned a result other than unsat: Assumed_Necessary with Status_Reason instrumentation_divergence (Requirement 7, criterion 6).
   - (d) The Confirmation_Check of the Proof_Obligation returned a result other than unsat and the Shrinking_Pass is disabled: Assumed_Necessary with Status_Reason core_not_confirmed (Requirement 7, criterion 5).
   - (e) The Confirmation_Check returned unsat and the Label of the Source_Element is outside the Initial_Core: Unused. (When it did not, the Fallback_Pass processes every Label, and (g) or (h) applies.)
   - (f) The Shrinking_Pass is disabled: Assumed_Necessary with Status_Reason shrinking_disabled (Requirement 9, criterion 1).
   - (g) The Shrink_Check that disabled the Label of the Source_Element completed. The status is Redundant if that Shrink_Check returned unsat, Necessary if it returned sat or incomplete, and Assumed_Necessary if it returned unknown, resource_limit_exceeded, or solver_error, with that Check result as the Status_Reason (Requirement 8, criteria 5, 7, and 8).
   - (h) Otherwise, when the Label is in the Initial_Core and has no completed Shrink_Check: Assumed_Necessary with Status_Reason budget_exhausted (Requirement 9, criterion 3). A Shrink_Check stopped under Requirement 9, criterion 2 counts as not completed.
3. WHEN the Confirmation_Check of a Proof_Obligation returns unsat, THE Core_Analyzer SHALL assign the Obligation_Status Unused to each Source_Element whose Label is in that Obligation_Query and outside the Initial_Core, subject to criteria 2(b) and 5.
4. IF a Source_Element is unlabelable in an Obligation_Query and criterion 2(a) does not apply, THEN THE Core_Analyzer SHALL assign that Source_Element the Obligation_Status Assumed_Necessary with Status_Reason unlabelable for that Proof_Obligation. This applies whether or not the Source_Element also has a Label in that Obligation_Query, and regardless of the result of any Check that disabled that Label.
5. IF an Obligation_Query contains at least one Unattributed_Hypothesis, THEN THE Core_Analyzer SHALL replace each Redundant or Unused Obligation_Status that criterion 2 determines for that Proof_Obligation with Assumed_Necessary and Status_Reason unattributed_hypothesis, and leave the Necessary and Assumed_Necessary Obligation_Statuses of that Proof_Obligation unchanged.
6. THE Core_Analyzer SHALL record exactly one Status_Reason for each Assumed_Necessary Obligation_Status and no Status_Reason for each Necessary, Redundant, or Unused Obligation_Status. The Status_Reason is one of unsupported_feature, unlabelable, instrumentation_divergence, core_not_confirmed, shrinking_disabled, unknown, resource_limit_exceeded, solver_error, budget_exhausted, or unattributed_hypothesis.
7. THE Core_Analyzer SHALL record, for each Redundant or Unused Obligation_Status, the identifier of a Check_Record of the same Proof_Obligation whose result is unsat and whose enabled Labels exclude the Label of that Source_Element. For Redundant, this is the Shrink_Check that disabled that Label. For Unused, this is the Confirmation_Check.
8. THE Core_Analyzer SHALL record, as the supporting Check_Record identifier of each Necessary Obligation_Status and of each Assumed_Necessary Obligation_Status with Status_Reason unknown, resource_limit_exceeded, or solver_error, the identifier of the Shrink_Check that disabled the Label of that Source_Element.
9. THE Core_Analyzer SHALL record the following supporting Check_Record identifier for each Assumed_Necessary Obligation_Status: the Initial_Check for Status_Reason instrumentation_divergence; the Confirmation_Check for core_not_confirmed; the Check_Record that criterion 7 would have recorded before the replacement in criterion 5 for unattributed_hypothesis; and no Check_Record identifier for unsupported_feature, unlabelable, shrinking_disabled, or budget_exhausted.
10. THE Core_Analyzer SHALL compute the Obligation_Statuses of Source_Elements with Trust_Class Trusted or Not_Verified by the same rules as for Source_Elements with Trust_Class Checked.

### Requirement 11: Assign element statuses per obligation category

**User Story:** As a verification engineer, I want one status per element for each obligation category, so that I can see which code my specifications constrain separately from code that only safety checks constrain.

#### Acceptance Criteria

1. WHEN the Core_Analyzer has assigned every Obligation_Status of the run, THE Core_Analyzer SHALL assign to each Source_Element exactly three Element_Statuses, one for each of the Obligation_Categories Spec, Safety, and Unclassified.
2. IF a Source_Element with Trust_Class Checked has at least one Obligation_Status for Proof_Obligations of an Obligation_Category, THEN THE Core_Analyzer SHALL assign as the Element_Status for that Obligation_Category the first status in the order Necessary, Assumed_Necessary, Redundant, Unused that occurs among those Obligation_Statuses, with no Status_Reason when that Element_Status is Necessary, Redundant, or Unused, except where criterion 4 or criterion 11 applies.
3. IF a Source_Element with Trust_Class Checked has no Obligation_Status for any Proof_Obligation of an Obligation_Category, no Proof_Obligation of that Obligation_Category has an Unattributed_Hypothesis, and no Proof_Obligation of that Obligation_Category is subject to criterion 7, THEN THE Core_Analyzer SHALL assign the Element_Status Unused with Status_Reason no_hypothesis_occurrence for that Obligation_Category.
4. IF a Source_Element with Trust_Class Checked has no Necessary or Assumed_Necessary Obligation_Status for Proof_Obligations of an Obligation_Category and at least one Proof_Obligation of that Obligation_Category has an Unattributed_Hypothesis, THEN THE Core_Analyzer SHALL assign the Element_Status Assumed_Necessary with Status_Reason unattributed_hypothesis for that Obligation_Category, in place of any Redundant or Unused Element_Status from criterion 2.
5. IF a Source_Element has Trust_Class Trusted, THEN THE Core_Analyzer SHALL assign the Element_Status Trusted with no Status_Reason for each of the Obligation_Categories Spec, Safety, and Unclassified, and retain the Obligation_Statuses of that Source_Element in the Coverage_Report.
6. IF a Source_Element has Trust_Class Not_Verified, THEN THE Core_Analyzer SHALL assign the Element_Status Not_Verified for each of the Obligation_Categories Spec, Safety, and Unclassified, with Status_Reason excluded_by_arguments when the Trust_Mapper assigned that Status_Reason to the Source_Element and with no Status_Reason otherwise.
7. IF a function contains a Verus construct for which the Core_Analyzer cannot produce per-obligation Checks, THEN THE Core_Analyzer SHALL assign, for every Proof_Obligation owned by that function, the Obligation_Status Assumed_Necessary with Status_Reason unsupported_feature to each Source_Element to which the Labeler attributes a Hypothesis available for proving the goal of that Proof_Obligation, record one Unsupported_Feature Diagnostic for each such construct with the Source_Span and kind of the construct, and continue with the remaining functions.
8. IF the Element_Status of a Source_Element for an Obligation_Category is Assumed_Necessary under criterion 2, THEN THE Core_Analyzer SHALL assign as the Status_Reason of that Element_Status the first Status_Reason in the order unsupported_feature, instrumentation_divergence, unattributed_hypothesis, unlabelable, core_not_confirmed, solver_error, unknown, resource_limit_exceeded, budget_exhausted, shrinking_disabled that occurs among the Assumed_Necessary Obligation_Statuses of that Source_Element for Proof_Obligations of that Obligation_Category.
9. IF the Core_Analyzer cannot determine the Hypotheses available for proving the goal of a Proof_Obligation, either because criterion 7 applies to its owning function or because its Obligation_Query cannot be obtained, THEN THE Core_Analyzer SHALL treat that Proof_Obligation as having an Unattributed_Hypothesis when applying criteria 3, 4, and 10.
10. FOR ALL Source_Elements with Trust_Class Checked and all Obligation_Categories, THE Core_Analyzer SHALL assign the Element_Status Redundant or Unused only when every Obligation_Status of that Source_Element for Proof_Obligations of that Obligation_Category is Redundant or Unused and every Proof_Obligation of that Obligation_Category is not subject to criterion 7 and has zero Unattributed_Hypotheses (element-soundness invariant). An Initial_Check result other than unsat is not among these conditions: Requirement 7.6 makes every Source_Element with a Label in that Obligation_Query Assumed_Necessary for it, and a Source_Element with no Hypothesis in that Obligation_Query is not among the facts its proof can use.
11. IF a Source_Element with Trust_Class Checked has no Necessary or Assumed_Necessary Obligation_Status for Proof_Obligations of an Obligation_Category, criterion 4 does not apply, and at least one Proof_Obligation of that Obligation_Category is subject to criterion 7, THEN THE Core_Analyzer SHALL assign the Element_Status Assumed_Necessary with Status_Reason unsupported_feature for that Obligation_Category, in place of any Redundant or Unused Element_Status from criterion 2. This criterion applies whether or not the Source_Element has an Obligation_Status for a Proof_Obligation of that Obligation_Category.

### Requirement 12: Roll up coverage per function, module, and crate

**User Story:** As a CI maintainer, I want coverage totals per function, module, and crate, so that I can track coverage over time and spot regressions.

#### Acceptance Criteria

1. WHEN analysis of a Target_Crate that verifies completes, THE Report_Writer SHALL include in the Coverage_Report exactly one Rollup for each function of the Target_Crate, including spec, proof, and exec functions of every Function_Class; exactly one Rollup for each module of the Target_Crate, including the crate root module and modules that define no functions; and exactly one Rollup for the Target_Crate.
2. THE Report_Writer SHALL include in each module Rollup the Source_Elements of the functions defined directly in that module, including functions defined in impl blocks and trait declarations located in that module, and excluding functions defined in submodules of that module.
3. THE Report_Writer SHALL include in each Rollup the number of Source_Elements in the scope of the Rollup and, for each of the Obligation_Categories Spec, Safety, and Unclassified, the number of Source_Elements in the scope with each of the six Element_Statuses, with 0 reported for an Element_Status that no Source_Element in the scope has, and the Coverage_Ratio computed from the Necessary, Assumed_Necessary, Redundant, and Unused counts of that Rollup and Obligation_Category.
4. IF the number of Source_Elements with a Covered or Not_Covered Element_Status for an Obligation_Category in a Rollup is zero, THEN THE Report_Writer SHALL report the Coverage_Ratio of that Rollup and Obligation_Category as null instead of 0.
5. THE Report_Writer SHALL include in each Rollup: for each Obligation_Category, the number of Assumed_Necessary Element_Statuses for each Status_Reason that occurs on at least one such Element_Status in the scope; the number of Proof_Obligations owned by functions in the scope for each of the eight Obligation_Kinds, with 0 reported for a kind that has no Proof_Obligation; the number of Vacuity_Warnings of each kind that concern functions in the scope or Proof_Obligations owned by those functions; the number of functions in the scope with the Missing_Ensures_Flag; and the number of Source_Elements in the scope marked unmapped, not counting Source_Elements whose Source_Span is marked macro_invocation_site.
6. FOR ALL Rollups and Obligation_Categories, THE Report_Writer SHALL report counts for the six Element_Statuses whose sum equals the number of Source_Elements in the scope of the Rollup (count invariant).
7. FOR ALL Obligation_Categories and Element_Statuses, THE Report_Writer SHALL report a Target_Crate Rollup count equal to the sum of the corresponding counts over all module Rollups plus the number of Source_Elements with an unknown enclosing function, mapped or unmapped, that have that Element_Status for that Obligation_Category (aggregation invariant).
8. THE Report_Writer SHALL include in each function Rollup the Body_Elements and the requires, ensures, and decreases clauses of that function, including those marked unmapped whose enclosing function is that function.
9. THE Report_Writer SHALL include in the Target_Crate Rollup every function and every Source_Element of the Target_Crate, including each Source_Element whose enclosing function is unknown, mapped or unmapped, which no function Rollup or module Rollup includes.
10. THE Report_Writer SHALL identify each function Rollup by the function identifier from Requirement 16, criterion 9, and include the Rust path and the Source_Span of the function for display; identify each module Rollup by the Rust module path; and identify the Target_Crate Rollup by the Target_Crate name.

### Requirement 13: Report the trusted base

**User Story:** As an auditor, I want the trusted base sized and listed separately from coverage, so that I can judge how much unverified code and how many assumptions the proofs rest on.

#### Acceptance Criteria

1. THE Report_Writer SHALL list each function in the Trusted_Base exactly once, with the Function_Class, the Source_Span, and every reason for inclusion that applies to that function. The possible reasons are the Function_Class External_Body, the Function_Class External, the Function_Class Contains_Assume, and an Unsupported_Feature Diagnostic recorded by the Trust_Mapper. THE Report_Writer SHALL report an Unsupported_Feature Diagnostic recorded under Requirement 3, criterion 12 together with the attribute text of that Diagnostic, and an Unsupported_Feature Diagnostic recorded under Requirement 3, criterion 14 together with the Source_Span of the construct that the Trust_Mapper could not inspect. For a function that Requirement 3, criterion 15 makes Contains_Assume, THE Report_Writer SHALL report the attribute text and Source_Span recorded there.
2. THE Report_Writer SHALL report the following Trusted_Base counts for the Target_Crate and for each module, including modules whose counts are all 0, where each module's counts cover only the functions defined directly in that module and exclude submodules:
   - the number of functions with Function_Class External_Body;
   - the number of functions with Function_Class External;
   - the number of functions with Function_Class Contains_Assume;
   - the number of functions in the Trusted_Base because of an Unsupported_Feature Diagnostic recorded by the Trust_Mapper;
   - the number of distinct functions in the Trusted_Base;
   - the number of assume statements in the bodies of Contains_Assume functions;
   - the number of admit statements in the bodies of Contains_Assume functions;
   - the number of Source_Elements with Trust_Class Trusted;
   - the number of Trusted_Items.
3. THE Report_Writer SHALL write the Trusted_Base function list, the Trusted_Item list, the Trusted_Base counts, the Trusted_Base source line counts, and the list of Source_Elements with Trust_Class Trusted in one top-level section of the Coverage_Report, the Trusted_Base_Section, which is not nested inside any Rollup.
4. WHEN Verus reports that the Target_Crate verifies, THE Report_Writer SHALL list, for each Source_Element with Trust_Class Trusted, every Proof_Obligation for which that Source_Element has the Obligation_Status Necessary or Assumed_Necessary, giving the Proof_Obligation identifier, the Obligation_Status, and for Assumed_Necessary the Status_Reason, with an empty list for each Source_Element with Trust_Class Trusted that has no such Obligation_Status.
5. THE Report_Writer SHALL report the following for the Target_Crate and for each module:
   - the number of source lines in the bodies of External_Body functions;
   - the number of source lines in the bodies of External functions;
   - the number of External_Body and External functions that have a body with no span in a source file of the Target_Crate.

   For these counts, the lines of a body are every line from the line of the body's opening brace to the line of its closing brace, inclusive, including blank lines and comment lines. Each line is counted at most once per scope. A body with no span in a source file of the Target_Crate contributes 0 lines, and so does a function without a body.
6. THE Report_Writer SHALL list in the Trusted_Base_Section each Source_Element with Trust_Class Trusted, with the Source_Element identifier, the element kind, the Source_Span, and the owning function, and each Trusted_Item with its qualified name, item kind, and Source_Span.
7. FOR ALL Trusted_Base counts listed in criterion 2, THE Report_Writer SHALL report a Target_Crate value equal to the sum of the corresponding values over all modules (trusted-base aggregation invariant).

### Requirement 14: Warn about unsatisfiable preconditions

**User Story:** As a verification engineer, I want a warning when a function's preconditions contradict each other, so that I do not mistake a vacuously proved function for a verified one.

#### Acceptance Criteria

1. WHEN Verus reports that the Target_Crate verifies, THE Vacuity_Checker SHALL run exactly one Precondition_Check for each function that has Function_Class Verified or Contains_Assume, that Verus verifies in the run, and that has at least one requires clause, counting both the requires clauses written in the function declaration and the requires clauses inherited from the trait method declaration that the function implements. Each Precondition_Check SHALL contain exactly the assertions of the main body Obligation_Query of that function other than the negated goal: the Prelude and the module background that Verus asserts for that query, including the definitions of spec functions and the broadcast axioms enabled for the module; the fuel settings; the type-parameter bounds and parameter type constraints; and every such requires clause of that function.
2. THE Vacuity_Checker SHALL run each Precondition_Check under the largest resource limit that the Normal_Verus_Run applies to any query of that function, whether or not the Time_Budget is exhausted.
3. WHEN a Precondition_Check returns unsat, THE Vacuity_Checker SHALL record the Precondition_Satisfiability of that function as unsatisfiable and emit exactly one Vacuity_Warning of kind unsatisfiable_preconditions. The warning SHALL contain the function, the Source_Span of every requires clause of that function (ordered by file path, then start line, then start column), and the identifier of the Check_Record of that Precondition_Check. THE Vacuity_Checker SHALL change no Obligation_Status and no Element_Status.
4. IF a Precondition_Check returns unknown, incomplete, resource_limit_exceeded, or solver_error, THEN THE Vacuity_Checker SHALL record the Precondition_Satisfiability of that function as unknown with the Check result as the reason, emit no Vacuity_Warning of kind unsatisfiable_preconditions for that function, and continue with the remaining functions.
5. WHEN a Precondition_Check returns sat, THE Vacuity_Checker SHALL record the Precondition_Satisfiability of that function as satisfiable and emit no Vacuity_Warning of kind unsatisfiable_preconditions for that function.
6. IF the Vacuity_Checker cannot build the query of the Precondition_Check for a function that criterion 1 selects, THEN THE Vacuity_Checker SHALL record the Precondition_Satisfiability of that function as not_checked, record a Diagnostic with the Source_Span of that function stating that the precondition check was not possible, emit no Vacuity_Warning of kind unsatisfiable_preconditions for that function, and continue with the remaining functions.
7. THE Vacuity_Checker SHALL store a Check_Record for each Precondition_Check that names the checked function instead of a Proof_Obligation.

### Requirement 15: Warn about postconditions proved without the function body

**User Story:** As a verification engineer, I want a warning when a postcondition is proved without any part of the function body, so that I can find ensures clauses that say nothing about what the code does.

#### Acceptance Criteria

1. WHEN the Core_Analyzer determines the Final_Core of a Proof_Obligation of kind postcondition (with the Shrinking_Pass enabled, disabled, or stopped by the Time_Budget), and that Final_Core contains no Label other than Labels of the requires clauses of the owning function, and the Obligation_Query contains no Unattributed_Hypothesis and no Source_Element marked unlabelable other than a requires clause of the owning function, THE Vacuity_Checker SHALL emit exactly one Vacuity_Warning of kind body_independent_postcondition for that Proof_Obligation.
2. WHEN the Vacuity_Checker emits a body_independent_postcondition warning for a Final_Core that contains no Labels and an Obligation_Query in which no requires clause of the owning function is marked unlabelable, THE Vacuity_Checker SHALL set the warning detail to prelude_only.
3. WHEN the Vacuity_Checker emits a body_independent_postcondition warning for a Final_Core that contains at least one Label, or for an Obligation_Query in which at least one requires clause of the owning function is marked unlabelable, THE Vacuity_Checker SHALL set the warning detail to requires_only.
4. THE Vacuity_Checker SHALL include in each body_independent_postcondition warning the Proof_Obligation identifier, the owning function, the Source_Span of the Goal_Element, the identifier and Source_Span of each requires clause whose Label is in the Final_Core or that is marked unlabelable in the Obligation_Query, and the identifier of the Confirmation_Check or Shrink_Check Check_Record that returned unsat with exactly the Final_Core enabled.
5. IF a Proof_Obligation of kind postcondition has a defined Final_Core and its Obligation_Query contains an Unattributed_Hypothesis or a Source_Element marked unlabelable other than a requires clause of the owning function, THEN THE Vacuity_Checker SHALL emit no body_independent_postcondition warning for that Proof_Obligation and record one Diagnostic with the Source_Span of the Goal_Element and a message stating that the body-independence check was not possible, naming whether an Unattributed_Hypothesis or an unlabelable Source_Element prevented the check and giving the identifier of each such unlabelable Source_Element.
6. IF a Proof_Obligation of kind postcondition has no defined Final_Core, THEN THE Vacuity_Checker SHALL emit no body_independent_postcondition warning for that Proof_Obligation and record one Diagnostic with the Source_Span of the Goal_Element and a message stating that the body-independence check was not possible because the Final_Core is undefined.
7. THE Vacuity_Checker SHALL treat as the requires clauses of the owning function both the requires clauses written in the function declaration and the requires clauses inherited from the trait method declaration that the function implements.
8. THE Vacuity_Checker SHALL emit no body_independent_postcondition warning, and record no Diagnostic under criteria 5 and 6, for a Proof_Obligation owned by a function that Verus checks in bit-vector mode, because Verus proves the ensures clauses of such a function from its requires clauses alone and does not use its body.

### Requirement 16: Write a versioned JSON report

**User Story:** As a future UI developer, I want a versioned, documented JSON report, so that I can build a coverage view without depending on Verus_Cov internals.

#### Acceptance Criteria

1. THE Report_Writer SHALL write each Coverage_Report to the report output path of the Verus_Cov_Options as a single JSON document encoded in UTF-8 without a byte order mark.
2. THE Report_Writer SHALL include at the top level of each Coverage_Report, for both Result_Status values: a Schema_Version of the form MAJOR.MINOR.PATCH in which each part is a non-negative decimal integer without leading zeros; a Result_Status of either verified or verification_failed; and the statements required by Requirements 21.4, 21.5, and 21.7.
3. THE Verus_Cov SHALL include a JSON Schema document for each Schema_Version that the Report_Writer can write. For every field, that document SHALL state the JSON type, a non-empty description of the field's meaning, whether the field can be null, and the allowed values of the field if it is enumerated. For every array, that document SHALL state the sort key of the array's items.
4. THE Report_Writer SHALL write each Coverage_Report, for both Result_Status values, so that the Coverage_Report validates against the JSON Schema document of its Schema_Version.
5. WHEN the Coverage_Report format changes by removing or renaming a field, changing the JSON type or meaning of a field, making an optional field required, or removing an allowed value of an enumerated field, THE Verus_Cov SHALL increment the major number of the Schema_Version and set the minor and patch numbers to 0.
6. THE Report_Writer SHALL include in each Coverage_Report, for both Result_Status values: every Diagnostic; the Trusted_Base_Section with the contents required by Requirements 13.1, 13.2, 13.3, 13.5, and 13.6; the list of functions, each with identifier, qualified name, Function_Class, Missing_Ensures_Flag, Flag_Reason, and Source_Span; and the list of Source_Elements, each with identifier, element kind (exec statement, proof statement, requires clause, ensures clause, loop invariant clause, or decreases clause), owning function identifier, Source_Span, Span_Mark, definition span (Requirement 17.4), and Trust_Class.
7. WHEN the Report_Writer writes a Coverage_Report with Result_Status verified, THE Report_Writer SHALL include: the list of Proof_Obligations, each with identifier, Obligation_Kind, Obligation_Category, owning function identifier, Goal_Element Source_Span, Span_Mark, and definition span (Requirement 17.4), the target pointer width for a goal that Verus checks once per width (Requirement 6.1), Initial_Check result, Baseline_Cost, Initial_Core, Confirmation_Check result, Final_Core, and number of Unattributed_Hypotheses; every Instrumentation_Divergence, with the Proof_Obligation identifier and the identifier of the Check_Record of the Initial_Check of that Proof_Obligation; and every Check_Record. THE Report_Writer SHALL write each Initial_Core, each Final_Core, and the enabled Labels of each Check_Record as the list of identifiers of the Source_Elements whose Labels it contains.
8. WHEN the Report_Writer writes a Coverage_Report with Result_Status verified, THE Report_Writer SHALL include: the Element_Status and Status_Reason of each Source_Element for each of the Obligation_Categories Spec, Safety, and Unclassified; every Obligation_Status with the Source_Element identifier, the Proof_Obligation identifier, and the Status_Reason; for each Redundant or Unused Obligation_Status, the identifier of a Check_Record in the same Coverage_Report that belongs to the same Proof_Obligation, has result unsat, and has the Label of that Source_Element disabled; every Rollup; every Vacuity_Warning; the Precondition_Satisfiability of each function that Requirement 14 criterion 1 selects; and the lists required by Requirement 13.4.
9. THE Report_Writer SHALL give each function, Source_Element, Proof_Obligation, and Check_Record in a Coverage_Report an identifier that is unique within that Coverage_Report. THE Report_Writer SHALL write every reference to one of these objects as the identifier of an object present in the same Coverage_Report.
10. THE Report_Writer SHALL order the items of every array in the Coverage_Report by the sort key that the JSON Schema document of its Schema_Version states for that array. Two items of an array SHALL have equal sort keys only if the two items are identical.
11. WHEN the Report_Parser reads a Coverage_Report that meets all of the following conditions, THE Report_Parser SHALL produce a value of the data model that the Report_Writer serializes: Verus_Cov includes a JSON Schema document for its Schema_Version, it validates against that JSON Schema document, and it satisfies criterion 9.
12. FOR ALL data model values with either Result_Status that the Report_Writer serializes into a Coverage_Report satisfying criteria 4 and 9, THE Report_Parser SHALL produce a value equal to the original when reading the output of the Report_Writer for that value (round-trip property).
13. WHEN the Report_Writer writes a Coverage_Report with Result_Status verification_failed, THE Report_Writer SHALL include the Failed_Obligations required by Requirement 2.3 and omit every field listed in criteria 7 and 8.
14. THE Report_Writer SHALL write the value null for, and only for, the following fields listed in criteria 6, 7, and 8:
    - the Initial_Check result or Confirmation_Check result of a Proof_Obligation for which that Check did not run;
    - the Baseline_Cost and Initial_Core of a Proof_Obligation whose Initial_Check result is not unsat;
    - an undefined Final_Core;
    - a Status_Reason or Flag_Reason that was not assigned;
    - a Source_Span or owning function identifier that Requirement 17.6 reports as null or unknown;
    - the Source_Span of a function that has neither a span nor a macro invocation site in a Source_File, selected by the rules of Requirement 17, criteria 4 to 6, applied to the span of the function;
    - the Source_Span of a Diagnostic whose cause has no Source_Span (Requirement 20.3);
    - the Proof_Obligation reference of a Check_Record of a Precondition_Check;
    - the function reference of a Check_Record of a Check other than a Precondition_Check;
    - the Resource_Limit of a Check_Record of a Check that ran without a Resource_Limit (Requirement 7.2);
    - the supporting Check_Record identifier of an Obligation_Status for which Requirement 10.9 records no Check_Record identifier;
    - a Coverage_Ratio whose denominator is zero (Requirement 12.4);
    - the definition span of a Source_Element or Goal_Element that does not originate in a macro_rules expansion, or whose span in the macro definition lies outside the Source_Files (Requirement 17.4);
    - the target pointer width of a Proof_Obligation whose goal Verus checks once for all widths (Requirement 6.1);
    - the Source_Span of a Trusted_Item that has no span in a Source_File.
15. IF the input to the Report_Parser meets any of the following conditions, THEN THE Report_Parser SHALL return an error that names one condition that holds for the input and SHALL produce no data model value: the input is not a JSON document encoded in UTF-8; it has no Schema_Version; Verus_Cov includes no JSON Schema document for its Schema_Version; it does not validate against the JSON Schema document of its Schema_Version; or it violates criterion 9.

### Requirement 17: Map elements to source spans, including macro expansions

**User Story:** As a future UI developer, I want every element located by file, line, and column, or explicitly marked when the location is unknown, so that the UI can highlight source text or show what the UI cannot place.

#### Acceptance Criteria

1. THE Report_Writer SHALL record each Source_Span as a file path, a start line, a start column, an end line, and an end column, with lines and columns numbered from 1, a new line starting after each line feed character, the start position at the first character of the spanned text, the end position immediately after the last character of the spanned text, and the start position not after the end position in line-then-column order.
2. THE Report_Writer SHALL record each Source_Span file path relative to the Target_Crate root directory for files inside that directory and as an absolute path for files outside that directory, using / as the path separator and containing no . or .. path components.
3. THE Report_Writer SHALL count the columns of every Source_Span in a Coverage_Report in a single column unit, record that column unit in the Coverage_Report, and count each tab character as one column unit.
4. WHEN a Source_Element or Goal_Element originates in the expansion of a macro_rules macro, THE Report_Writer SHALL report as the Source_Span the span of the outermost macro_rules invocation in the chain of invocations that produced the element, which is the invocation written in a source file of the Target_Crate outside every macro_rules definition, covering the invocation from the first character of the macro path through its closing delimiter; mark the Source_Span as macro_invocation_site; and record the span of the element inside the macro definition, when it lies in a source file of the Target_Crate, as the definition span of the element. WHEN the span of any other Source_Element or Goal_Element lies in a source file of the Target_Crate, including an element that originates in the expansion of the Verus syntax macro, THE Report_Writer SHALL report that span as the Source_Span of the element and mark the Source_Span as direct.
5. WHEN a Source_Element or Goal_Element that criterion 4 does not cover has no span in a source file of the Target_Crate and originates in a macro expansion that has at least one macro invocation site in a source file of the Target_Crate, THE Report_Writer SHALL report as the Source_Span the span of the innermost such invocation site, meaning the first invocation site in a source file of the Target_Crate reached when following the chain of macro invocations outward from the element, covering the invocation from the first character of the macro path through its closing delimiter, and mark the Source_Span as macro_invocation_site.
6. IF a Source_Element or Goal_Element has neither a span nor a macro invocation site in a source file of the Target_Crate, THEN THE Report_Writer SHALL report the Source_Span of the element as null, mark the element as unmapped, report the enclosing function of the element or null when the enclosing function is unknown, and record one Diagnostic that contains the identifier of the element.
7. IF an unmapped Source_Element has a known enclosing function, THEN THE Report_Writer SHALL count that Source_Element, with the Element_Statuses that the Core_Analyzer assigned to it, in the Rollup of the enclosing function, in the Rollup of the module that defines the enclosing function, and in the Target_Crate Rollup.
8. THE Report_Writer SHALL record in each Coverage_Report the absolute path of the Target_Crate root directory, in the path format of criterion 2.
9. IF a span or macro invocation site span that the selection of criteria 4 to 6 consults for a Source_Element or Goal_Element names a file that cannot be read when the Report_Writer writes the Coverage_Report, has a line number greater than the number of lines in that file, or has a column greater than one plus the length of that line in the column unit, THEN THE Report_Writer SHALL treat that span as absent when selecting the Source_Span of the element and record a Diagnostic that contains the identifier of the element and the file path of the discarded span. A candidate span that the selection does not consult, because an earlier candidate decided the Source_Span, is not checked and gives no Diagnostic.
10. IF an unmapped Source_Element has an unknown enclosing function, THEN THE Report_Writer SHALL count that Source_Element in the Target_Crate Rollup and in no function or module Rollup, and report the number of such Source_Elements per Obligation_Category and Element_Status in the correction term of the aggregation invariant of Requirement 12, which also counts the mapped Source_Elements with an unknown enclosing function.

### Requirement 18: Print a terminal summary

**User Story:** As a CI maintainer, I want a short summary in the job log, so that I can read the result without opening the JSON report.

#### Acceptance Criteria

1. WHEN a run ends with the Success Exit_Status after the Report_Writer has written the Coverage_Report, or ends with the Verification_Failure Exit_Status whether or not the Report_Writer could write the Coverage_Report, THE Report_Writer SHALL print a Terminal_Summary of at most 20 lines to standard output, after all other output that Verus_Cov writes to standard output in that run.
2. WHEN a run ends with the Success Exit_Status, THE Report_Writer SHALL include in the Terminal_Summary the Result_Status; the Target_Crate Coverage_Ratio for Spec and for Safety, each shown as a percentage within 0.05 percentage points of the Coverage_Ratio in the Target_Crate Rollup; the Target_Crate number of Source_Elements with each Element_Status (Necessary, Redundant, Assumed_Necessary, Unused, Trusted, and Not_Verified) for Spec and for Safety; the number of Target_Crate functions with each Function_Class External_Body, External, and Contains_Assume; the total number of Vacuity_Warnings; the total number of Diagnostics; whether the Time_Budget was exhausted; and the report output path in effect for the run. Each status, count, flag, and path SHALL equal the corresponding value in the Coverage_Report written in the same run.
3. WHEN a run ends with the Success Exit_Status, THE Report_Writer SHALL include in the Terminal_Summary a statement that Covered Element_Statuses are an over-approximation of the Source_Elements the proofs depend on.
4. IF a run ends with the Success Exit_Status and the denominator of the Target_Crate Coverage_Ratio for Spec or for Safety is zero, THEN THE Report_Writer SHALL show that Coverage_Ratio in the Terminal_Summary as undefined instead of as a percentage.
5. WHEN a run ends with the Verification_Failure Exit_Status, THE Report_Writer SHALL print in the Terminal_Summary only the content that Requirement 2 specifies for that case, with no Coverage_Ratio and no Element_Status count.
6. IF a run ends with the Usage_Error, Verus_Error, Unsupported_Configuration, Report_Write_Failure, or Internal_Error Exit_Status, THEN THE Verus_Cov SHALL print no Terminal_Summary.

### Requirement 19: Make runs reproducible

**User Story:** As a CI maintainer, I want runs with the same inputs to give the same report, so that changes in coverage over time reflect code changes and not solver noise.

#### Acceptance Criteria

1. THE Verus_Cov SHALL pass the same Solver_Seed value to Z3 for every Check that Verus_Cov runs in one run, including each Initial_Check, each Confirmation_Check, each Shrink_Check, and each Precondition_Check.
2. WHEN the CLI is invoked without a Solver_Seed, THE Verus_Cov SHALL use the documented default Solver_Seed, which is a fixed integer that is identical in every run of the same Verus_Cov version and is not derived from the time, the process, or the machine.
3. THE Report_Writer SHALL record in each Coverage_Report, including a Coverage_Report with Result_Status verification_failed, the Verus version, the version of the Z3 used in the run, the SHA-256 hash of the Z3 executable used in the run, the operating system and processor architecture of the machine, the Verus_Cov version, the Verus_Arguments in their original order, and the values in effect for the run of the Solver_Seed, the Cost_Multiplier, the Time_Budget setting, and whether the Shrinking_Pass was enabled, including values taken from the Default_Settings. The Time_Budget setting is the supplied duration in seconds or, when the option is absent, the Default_Settings value as documented: either a duration in seconds or the rule that derives the Time_Budget from a measured duration.
4. THE Report_Writer SHALL record in the Check_Record of every Check, including each Initial_Check and each Precondition_Check, the Resource_Limit applied to that Check and the resources consumed by that Check, both in the same unit.
5. WHEN two runs complete on the same machine with the same Z3 executable, the same Target_Crate root directory, byte-identical Target_Crate source files, the same Verus_Arguments in the same order, the same Verus version, Z3 version, and Verus_Cov version, and the same Verus_Cov_Options except for the report output path, and neither Coverage_Report records that the Time_Budget was exhausted, THE Verus_Cov SHALL produce two Coverage_Reports that are equal as JSON values after every Timing_Field is removed from both.
6. THE Verus_Cov SHALL mark every Timing_Field as a timing field in the JSON Schema document of each Schema_Version and mark no other field as a timing field, so that the field holding the Time_Budget setting, each Resource_Limit, and each resources-consumed value stay unmarked, and the field holding the Time_Budget in effect (criterion 8) is marked.
7. IF a supplied Solver_Seed is not an integer from 0 to 2147483647, THEN THE CLI SHALL print the option name and the accepted range and exit with the Usage_Error Exit_Status before invoking Verus.
8. THE Report_Writer SHALL record in each Coverage_Report, as a Timing_Field, the Time_Budget in effect for the run in seconds, which equals the supplied duration when the option is given and otherwise the value that the Default_Settings rule yields in that run.

### Requirement 20: Handle unsupported Verus versions and configurations

**User Story:** As a verification engineer, I want Verus_Cov to tell me which parts of my setup or crate it could not analyze, so that unanalyzed code is not reported as covered or uncovered by mistake.

#### Acceptance Criteria

1. IF the Verus version that the CLI detects is not in the list of supported Verus versions in the Verus_Cov documentation, THEN THE CLI SHALL print the detected Verus version and the list of supported Verus versions and exit with the Unsupported_Configuration Exit_Status before running any Check.
2. IF the Verus_Arguments contain one or more arguments from the list of Verus arguments that the Verus_Cov documentation marks as unsupported, THEN THE CLI SHALL print every such argument found in the Verus_Arguments, together with the documented reason that argument is unsupported, and exit with the Unsupported_Configuration Exit_Status before running any Check.
3. THE Report_Writer SHALL report each Diagnostic with exactly one kind from the list of Diagnostic kinds documented in the JSON Schema document of the Schema_Version, a non-empty message, and either the Source_Span of the construct that caused the Diagnostic or a null Source_Span for a Diagnostic whose cause has no Source_Span.
4. THE Report_Writer SHALL report in the Target_Crate Rollup the number of Diagnostics of each documented Diagnostic kind, with a count of 0 for each kind that has no Diagnostic in the run, such that the per-kind counts sum to the number of Diagnostics in the Coverage_Report.
5. IF the Z3 version that the CLI detects, by querying the Z3 executable that Verus uses in the run, is not in the list of supported Z3 versions in the Verus_Cov documentation, THEN THE CLI SHALL print the detected Z3 version and the list of supported Z3 versions and exit with the Unsupported_Configuration Exit_Status before running any Check.
6. IF the CLI cannot determine the Verus version or the Z3 version, THEN THE CLI SHALL print which of the two versions could not be determined and exit with the Unsupported_Configuration Exit_Status before running any Check.
7. IF a run ends with the Unsupported_Configuration Exit_Status, THEN THE Report_Writer SHALL write no Coverage_Report and leave any existing file at the report output path unmodified.

### Requirement 21: Soundness of not-covered claims (non-functional)

**User Story:** As a verification engineer, I want every not-covered claim backed by a solver result, so that I can question or remove that code knowing the proof did not depend on it.

#### Acceptance Criteria

1. FOR ALL Redundant and Unused Obligation_Statuses in a Coverage_Report, THE Core_Analyzer SHALL record a supporting Check_Record identifier that identifies a Check_Record in the same Coverage_Report that belongs to the same Proof_Obligation, has result unsat, and has enabled Labels that exclude the Label of that Source_Element (unsat-backing invariant).
2. FOR ALL Source_Elements with the Element_Status Unused and Status_Reason no_hypothesis_occurrence for an Obligation_Category, THE Core_Analyzer SHALL assign that Element_Status only where no Proof_Obligation of that Obligation_Category has an Obligation_Status for that Source_Element, every Proof_Obligation of that Obligation_Category has zero Unattributed_Hypotheses, and every Proof_Obligation of that Obligation_Category has an Initial_Check result of unsat and is not subject to Requirement 11, criterion 7 (per-category no-occurrence invariant).
3. IF a Check is stopped before Z3 returns a result, including a Shrink_Check stopped because the Time_Budget is exhausted, THEN THE Core_Analyzer SHALL record the result stopped in the Check_Record of that Check and treat the result stopped as insufficient evidence for a Redundant or Unused Obligation_Status.
4. THE Report_Writer SHALL include in each Coverage_Report a top-level statement, whose text is documented in the JSON Schema document and is the same in every Coverage_Report of that Schema_Version, that Covered statuses are an over-approximation of the Source_Elements that the proofs depend on and that a Source_Element with a Covered status may not be needed by the Proof_Obligation.
5. THE Report_Writer SHALL include in each Coverage_Report a top-level statement, whose text is documented in the JSON Schema document and is the same in every Coverage_Report of that Schema_Version, that a Necessary status means the Shrink_Check returned sat or incomplete with that Label and every Label outside the Working_Core disabled, that incomplete means Z3 gave up without refuting the query, which Verus reports as a failure, and that the Source_Element may not be needed when Labels outside the Working_Core are enabled, nor, after an incomplete result, even when they are disabled.
6. FOR ALL Redundant and Unused Obligation_Statuses in a Coverage_Report, THE Core_Analyzer SHALL assign that status only for a Proof_Obligation with zero Unattributed_Hypotheses and only to a Source_Element that is not unlabelable in the Obligation_Query of that Proof_Obligation (complete-disabling invariant).
7. THE Report_Writer SHALL include in each Coverage_Report a top-level statement, whose text is documented in the JSON Schema document and is the same in every Coverage_Report of that Schema_Version, that says:
   - each Not_Covered Obligation_Status is backed by a Check_Record with result unsat in which the Label of that Source_Element was disabled;
   - the Element_Status Unused with Status_Reason no_hypothesis_occurrence means no Obligation_Query of that Obligation_Category contains a Hypothesis attributed to that Source_Element;
   - a Source_Element has a Not_Covered Element_Status for an Obligation_Category, including the Element_Status Unused with Status_Reason no_hypothesis_occurrence, only when the Initial_Check of every Proof_Obligation of that Obligation_Category returned unsat.

### Requirement 22: Overhead (non-functional)

**User Story:** As a CI maintainer, I want coverage runs to cost a bounded multiple of normal verification, so that I can run coverage on every change.

#### Acceptance Criteria

1. WHILE the Default_Settings are in effect, THE Verus_Cov SHALL have a defined Overhead_Ratio of less than 10 for each crate in the Benchmark_Set.
2. THE Report_Writer SHALL record in each Coverage_Report, as Timing_Fields with a resolution of 1 millisecond or finer and in a unit stated in the JSON Schema document, the total elapsed wall-clock time of the Verus invocations that the CLI makes in the run and the elapsed wall-clock time of the whole run, measured from CLI start until the Report_Writer begins writing the Coverage_Report.
3. THE Report_Writer SHALL record in each Coverage_Report, as Timing_Fields with a resolution of 1 millisecond or finer and in a unit stated in the JSON Schema document, the sum of the wall-clock durations in the Check_Records of all Initial_Checks, the same sum for all Confirmation_Checks, the same sum for all Shrink_Checks, and the same sum for all Precondition_Checks.
4. IF no Check of one of the groups listed in criterion 3 ran in a run, including a run that ends with the Verification_Failure Exit_Status and a run with the Shrinking_Pass disabled, THEN THE Report_Writer SHALL record 0 as the sum for that group.

### Requirement 23: Highlight coverage in the editor

Added on the user's word on 2026-12-04.

**User Story:** As a verification engineer, I want the code that no proof needed highlighted in my editor, so that I can see where a proof is thin while I read and edit the code, without reading the JSON report.

#### Acceptance Criteria

1. WHEN a workspace folder open in the editor contains a file that matches one of the Editor_Extension's report file patterns, THE Editor_Extension SHALL read that file as a Coverage_Report and highlight its Source_Elements in every open editor of a Source_File that the Coverage_Report covers.
2. THE Editor_Extension SHALL highlight each Source_Element over its own Source_Span, not over whole lines.
3. THE Editor_Extension SHALL choose a Source_Element's highlight from its Element_Status in the selected Obligation_Category and its element kind, exactly as follows:
   - **red**: an exec_statement element whose Element_Status is Redundant or Unused, and any element whose Element_Status is Not_Verified;
   - **orange**: an element whose Element_Status is Trusted;
   - **grey**: an element of any other kind whose Element_Status is Redundant or Unused;
   - **no highlight**: an element whose Element_Status is Necessary or Assumed_Necessary.
4. THE Editor_Extension SHALL use the Spec Obligation_Category until the user selects another, and SHALL let the user switch the selected Obligation_Category between Spec and Safety.
5. WHERE the user has turned off the grey highlights, THE Editor_Extension SHALL show no grey highlight.
6. WHEN the Source_Spans of two Source_Elements nest, THE Editor_Extension SHALL give each character the highlight of the innermost Source_Element whose Source_Span contains it.
7. WHEN several Source_Elements have the same Source_Span, THE Editor_Extension SHALL show the most severe of their highlights there. The order from most to least severe is red, orange, grey.
8. THE Editor_Extension SHALL mark every line that holds a highlight in the editor's gutter and overview ruler, in the most severe highlight on that line.
9. THE Editor_Extension SHALL convert each Source_Span column from the Coverage_Report's column unit to the editor's column unit, using the text of the line, and SHALL count a tab as one unit (Requirement 17.3).
10. IF a Source_Span column lies past the end of its line, THEN THE Editor_Extension SHALL end the highlight at the end of that line.
11. IF a Source_Span line lies past the end of the document, THEN THE Editor_Extension SHALL not highlight that Source_Element and SHALL count it as out of range.
12. IF a Source_Element's Source_Span is null, THEN THE Editor_Extension SHALL not highlight it and SHALL count it as unmapped.
13. THE Editor_Extension SHALL show the unmapped and out-of-range counts to the user.
14. IF a Source_File has unsaved changes in the editor, or was last modified after the start of the run that wrote the Coverage_Report, THEN THE Editor_Extension SHALL show that file's highlights dimmed and SHALL say in their hover text that the Coverage_Report may be older than the file.
15. WHILE a Coverage_Report's Schema_Version has a major version other than 2, THE Editor_Extension SHALL show no highlight from that Coverage_Report and SHALL show a message naming that Schema_Version.
16. WHILE a Coverage_Report's Result_Status is verification_failed, THE Editor_Extension SHALL show no highlight from that Coverage_Report and SHALL show that verification failed.
17. WHEN the user hovers over a highlight, THE Editor_Extension SHALL show, for each Source_Element there:
    - its element kind;
    - its owning function;
    - its Element_Status in the selected Obligation_Category;
    - its Status_Reason, if it has one;
    - what that Element_Status means.
18. WHEN a Coverage_Report file is created, changed, or deleted, THE Editor_Extension SHALL update the highlights from it without the user reloading the editor.
19. THE Editor_Extension SHALL not write any Coverage_Report or Source_File.
20. THE Editor_Extension SHALL support Visual Studio Code version 1.131.0 and later, the version on which Kiro 1.4.62 is built.

### Requirement 24: Run on a package of a Cargo workspace

Added on the user's word on 2026-12-04.

**User Story:** As a verification engineer whose crate is one package of a Cargo workspace, I want to run Verus_Cov by naming the package, so that I do not have to build the `verus` command line for its features and dependencies by hand.

#### Acceptance Criteria

1. WHEN the Cargo_Wrapper is run with a package name, THE Cargo_Wrapper SHALL read the workspace with `cargo metadata --locked` and resolve the package's enabled features as Cargo's feature resolver 2 does over normal dependencies: its default features unless `--no-default-features` is given, the features given with `-F`, and every feature, optional dependency and dependency feature they activate.
2. THE Cargo_Wrapper SHALL run the CLI with the patched Verus whose vstd has the same `std` and `alloc` features as the vstd the resolved package graph enables: with `std`, without `std` but with `alloc`, or with neither.
3. IF the patched Verus that criterion 2 chooses is not built, THEN THE Cargo_Wrapper SHALL exit with code 4 and name the script that builds it.
4. THE Cargo_Wrapper SHALL build the package's dependencies that are not Verus crates (a Verus crate is a package with a normal dependency on vstd) by `cargo verus check` with `--locked`, in a directory under its own working directory, and SHALL pass each to the CLI with `--extern` and that directory with `-L dependency=`.
5. THE Cargo_Wrapper SHALL export each dependency that is a Verus crate, every dependency before the crates that use it, with the patched Verus that criterion 2 chooses and without verifying it, and SHALL pass each to the crate that uses it with `--extern` and `--import`.
6. THE Cargo_Wrapper SHALL run the CLI in the package's directory with the root file of the package's target (criterion 11), crate name and edition, each enabled feature as `--cfg 'feature="<name>"'`, the variables `CARGO_PKG_NAME`, `CARGO_PKG_VERSION` and its parts, `CARGO_CRATE_NAME` and `CARGO_MANIFEST_DIR` set from the package, and every argument after `--` unchanged, and SHALL exit with the CLI's exit code.
7. IF the package is not in the workspace, is not a Verus crate, has no target that criterion 11 chooses, has no binary of the name given with `--bin`, or names an unknown feature, or a Verus crate it depends on has no library target, THEN THE Cargo_Wrapper SHALL exit with code 2 and a message naming the cause, without building anything.
8. IF `cargo metadata`, `cargo verus check` or an export fails, THEN THE Cargo_Wrapper SHALL exit with code 3 without running the CLI.
9. THE Cargo_Wrapper SHALL write only under `<target-dir>/verus-cov/`, where `<target-dir>` is the one given with `--target-dir` or else the workspace's, apart from what the CLI writes, and SHALL not change `Cargo.lock`.
10. WHEN a Verus crate that the run exports or analyzes has a build script, THE Cargo_Wrapper SHALL run the build script through the build of criterion 4 and pass its `cargo::rustc-cfg` values to Verus with `--cfg`, and its `cargo::rustc-env` variables and `OUT_DIR` as environment variables, to the export or the CLI run of that crate. *Added 2026-12-05 on the user's word.*
11. THE Cargo_Wrapper SHALL analyze the binary target named with `--bin <name>` when one is given, and otherwise the package's library target, or its only binary target when it has no library target. A binary target is run as a `bin` crate with the package's library, when there is one, passed to it with `--extern` like a dependency, and with `CARGO_BIN_NAME` set. *Added 2026-12-05 on the user's word.*

### Requirement 25: Check several Proof_Obligations at once

Added on the user's word on 2026-12-05.

**User Story:** As a CI maintainer, I want the Checks of different Proof_Obligations to run on all the machine's processors, as Verus's own queries do, so that a coverage run costs a smaller multiple of normal verification.

#### Acceptance Criteria

1. THE Core_Analyzer SHALL run the Initial_Check, Confirmation_Check and Shrinking_Pass of up to the number of Jobs in effect Proof_Obligations at the same time, each Proof_Obligation's Checks one after another in the order of Requirements 7 and 8, and start the Proof_Obligations in ascending identifier order. The Fallback_Passes (Requirement 8, criterion 15) run in a second round in the same way, after every Proof_Obligation of the first round has ended.
2. THE Core_Analyzer SHALL run each Check in a solver context of its own, so that the result, unsat core and resources consumed of each Check are the same whatever the number of Jobs and whatever other Checks run at the same time.
3. WHEN two runs differ only in the number of Jobs and neither Coverage_Report records that the Time_Budget was exhausted, THE Verus_Cov SHALL produce two Coverage_Reports that are equal as JSON values after every Timing_Field is removed from both (Requirement 19.5).
4. WHEN the Time_Budget is exhausted, THE Core_Analyzer SHALL stop the Shrink_Checks in progress on every Job (Requirement 9.2).

### Requirement 26: Run the Checks on a solver that reads each query once

Added on the user's word on 2026-12-05.

**User Story:** As a CI maintainer, I want a Check not to pay for reading its query again, so that a coverage run on a crate Verus checks quickly costs less than 10 times the Verus run.

#### Acceptance Criteria

1. WHERE the environment variable `VERUS_COV_Z3_FORK` names the `z3fork` helper, THE Solver_Driver SHALL run every Check on that helper: it SHALL send the options and the query once for each helper process and Solver_Seed, and run each Check in a fork of that process as it was after the query was read.
2. THE result, unsat core and resources consumed of a Check on the helper SHALL depend only on its query, enabled Labels, Resource_Limit and Solver_Seed, as Requirement 25, criterion 2 requires of the Z3 executable.
3. THE helper SHALL be built against the library of the same Z3 build as the Z3 executable that Verus runs, and SHALL set as Z3 global parameters, before it creates its Z3 context, the options that the executable reads as global parameters, so that a Check on the helper gives the verdict that the executable gives. The measured agreement is recorded in the helper's README.
4. IF the helper reports a Z3 version other than that of the Z3 executable the preflight found, THEN THE CLI SHALL refuse the run as it refuses an unsupported Z3 (Requirement 20.5).
5. WHERE the Checks run on the helper, THE Report_Writer SHALL record the SHA-256 of the helper as the Z3 hash of the Run_Metadata, and the Verus runs SHALL still use the Z3 executable.
6. THE requirements on stopping a Check (Requirement 9, criterion 2) and on Check_Records SHALL hold on the helper as on the Z3 executable.

## Open Questions

These are unknowns about Verus and Z3 behavior. They are stated as questions and must be answered by investigation before or during design. The requirements that depend on each question are listed.

All eighteen questions were investigated by the spikes of tasks 2.1 to 2.7 for Verus 0.2026.10.04.426d8b0 and Z3 4.16.0. The answers are in `spikes/*/FINDINGS.md`, summarized in `spikes/DECISIONS.md`, and the user adopted the spikes' recommendations on 2026-12-03; the criteria above already reflect them. Two answers are partial: cross-machine determinism of `rlimit-count` (OQ-8) was measured on one machine only, and spec function bodies and bit-vector queries under labels (OQ-3, OQ-12) were not tested. OQ-9 answered: Shrink_Checks that do not return unsat return unknown almost always and sat almost never (6 of 5,145), because Verus disables model-based quantifier instantiation, so Necessary is rare and most Covered statuses are Assumed_Necessary.

### Access to SMT queries

- **OQ-1: How does Verus expose the SMT queries that Verus sends to Z3?** Candidates to investigate: a query dump or logging facility, intercepting the communication between Verus and the Z3 process, re-issuing logged queries to a separate Z3 process, or modifying or linking against Verus. Which of these work in the Verus versions to be supported, and which keep the query identical to the Normal_Verus_Run? Affects Requirements 5, 7, 8, 14.
- **OQ-2: Can Labels be inserted so that they survive the Verus encoding?** Do named assertions or other per-assertion identifiers persist from Verus intermediate representations into the emitted SMT text? Should Labels be inserted inside Verus or into the emitted SMT text? Affects Requirement 5.
- **OQ-3: How can the Prelude and background axioms be told apart from Hypotheses derived from user source?** In particular, are user-written spec function definitions, user-declared axioms or broadcast lemmas, and type-related axioms part of the Prelude, Source_Elements, or a new element kind? Affects the Prelude definition and Requirements 5, 10, 11, 21.

### Mapping to source

- **OQ-4: How can SMT Hypotheses be mapped to Source_Spans?** Does Verus keep span information for Hypotheses, and not only for goals used in error messages? Can one Hypothesis combine content from several Source_Elements, and how should such a Hypothesis be labeled? Affects Requirements 5, 17.
- **OQ-5: What span information does Verus keep for code produced by macro expansion?** This covers code inside the Verus syntax macro and code produced by user macros used inside it. Is the innermost invocation site in user source recoverable? Can a syntax-only Trust_Mapper see code produced by macro expansion, so that assume and admit statements inside macro expansions are detected, or only the unexpanded source? Affects Requirements 3 (criteria 5 and 14) and 17.
- **OQ-6: What is the right granularity of Source_Element for compound constructs?** Examples: if, match, loops, early return, blocks, tail expressions, function calls versus the callee specification clauses the call introduces, clauses with several conjuncts, and comma-separated requires or ensures lists. Affects Requirements 5, 15.

### Solver cost and results

- **OQ-7: How can the Z3 resource consumption of one check be measured?** Does Z3 expose a resource counter per check that Verus or an interceptor can read? Is the resource limit of the Normal_Verus_Run applied per function or per query? Should Baseline_Cost be measured on the labeled Initial_Check or on the unlabeled query? Affects Requirements 7, 8, 14.
- **OQ-8: Is Z3 resource consumption the same across machines and operating systems for the same query, Z3 version, and seed?** The answer sets the scope of the determinism criterion in Requirement 19.
- **OQ-9: How often do Shrink_Checks on typical Verus queries return sat versus unknown?** With quantified Hypotheses, Z3 may return unknown instead of sat. The answer determines the expected split between Necessary and Assumed_Necessary. Affects Requirements 8, 22. *Answered 2026-12-04:* on the fixture crates every Shrink_Check that did not return unsat returned unknown with the reason (incomplete quantifiers), none sat, because Verus runs Z3 with model-based quantifier instantiation off. Such a Check now has the result incomplete and makes the element Necessary (Requirement 8.7; spikes/DECISIONS.md, 2026-12-04).

### Obligations

- **OQ-10: How does Verus divide the verification of a function into Z3 checks, and can each goal be checked on its own?** If one query checks several goals, how can a per-goal Obligation_Query be formed? Affects Requirements 6, 7.
- **OQ-11: How can each goal be classified by Obligation_Kind?** Does Verus record whether a goal came from an ensures clause, an assert statement, a loop invariant, a callee requires clause, an overflow check, a bounds check, or a termination check? Are bounds checks distinguishable from preconditions of library functions? Which other goal kinds exist, and which Obligation_Category should each receive? Affects Requirement 6.

### Interaction with Verus query management

- **OQ-12: How do Verus query splitting, spinoff of functions into separate solver processes, context pruning, and incremental solving interact with per-obligation labeled Checks and unsat cores?** Does context pruning remove Hypotheses derived from Source_Elements from a query? Must any of these mechanisms be disabled or reproduced by Verus_Cov, and at what cost? If one goal is checked in more than one Z3 query, for example because of query splitting or retries, which query forms the Obligation_Query? Affects Requirements 6, 7, 8, 19, 22.
- **OQ-13: Does Verus run several Z3 processes or threads in a way that affects per-check seeds or result determinism?** Affects Requirement 19.

### Vacuity

- **OQ-14: Can a query be built that contains only the requires clauses of a function, the type constraints of the function parameters, and the Prelude?** Which parts of the Prelude does such a query need? Affects Requirement 14.

### Trust map

- **OQ-15: Which other Verus constructs introduce trusted assumptions?** Examples to check: specifications attached to functions defined outside Verus, axioms declared as functions without verified bodies, and attributes that disable specific checks. How should each map to Function_Class and Trust_Class? Does Verus have postcondition forms other than ensures clauses that should count for the Missing_Ensures_Flag, and how does Verus attach specifications to trait methods declared outside the Target_Crate, for example in vstd? Affects Requirements 3, 4, 13.
- **OQ-16: Which Verus versions should be supported, and how stable are the query format and the relevant interfaces across Verus releases?** Does Verus already refuse to run with a Z3 version other than the version it expects? Affects Requirement 20 (criteria 1 and 5).

### Verus results

- **OQ-17: How does Verus report its result so that a verification failure can be told apart from other Verus errors, and does each reported error correspond to exactly one goal?** Affects Requirements 1 (criterion 5) and 2.

### Solver settings

- **OQ-18: What is the width and range of the Z3 random seed parameter?** The accepted Solver_Seed range in Requirements 1.11 and 19.7 must match it. Affects Requirements 1 (criterion 11) and 19 (criterion 7).

## Decisions Needed

These are choices for the user, not unknowns about Verus. Each item states the choice these requirements currently make, where they make one, and the alternative.

- **D-1: Cumulative or independent shrinking.** These requirements use cumulative deletion: each Shrink_Check drops one Label from the Working_Core, and Labels whose Shrink_Check returned unsat stay removed for the rest of the pass. "Drop only that label" is read as: remove only the tested Label, and do not use a smaller core returned by the re-check. With this reading the Final_Core is a confirmed unsat core, and the Labels of all Not_Covered elements of one Proof_Obligation can be disabled together. Disabling a Label is not deleting the Source_Element: the element's terms stay in the query and can still serve Z3 as trigger terms, so deleting a Not_Covered assert can break the proof (found by deletion testing on 2026-12-04; spikes/DECISIONS.md). The alternative is independent deletion, where every Shrink_Check uses the Initial_Core minus one Label. Independent deletion does not depend on order and can run in parallel. It can report two elements as Redundant when each one alone can be removed but removing both breaks the proof.
- **D-2: Default Time_Budget value and Time_Budget details.** The worst-case Shrinking_Pass cost is about the Cost_Multiplier times the Baseline_Cost per Initial_Core Label, so the default Time_Budget is the main control for meeting the 10x overhead target in Requirement 22. Decide whether the default is an absolute duration or a multiple of the measured Verus time, and decide the duration syntax, any maximum value, and whether an unlimited value is allowed. Either choice keeps Requirement 19.5: the Coverage_Report records the Time_Budget setting, which is the same in both runs (Requirement 19.3), apart from the Time_Budget in effect, which is a Timing_Field (Requirement 19.8). The Time_Budget is measured as the sum of Shrink_Check durations (Requirement 9.2); the alternative is elapsed wall-clock time from the first Shrink_Check, which differs when Checks run in parallel. The stop latency of 1 second in Requirement 9.2 is a proposed value.
- **D-3: Allocation of the Time_Budget across Proof_Obligations.** Processing obligations one after another leaves later obligations unshrunk when the Time_Budget runs out. Interleaving or proportional allocation spreads shrinking more evenly. *Partly resolved 2026-12-05:* obligations still start in ascending identifier order, but on several Jobs at once (Requirement 25), so when the Time_Budget runs out the unshrunk obligations are the last ones started on every Job, not the tail of one sequence.
- **D-4: Benchmark_Set and overhead measurement.** Decide the contents of the Benchmark_Set used to measure the overhead target and the specification of the reference machine. The Overhead_Ratio procedure (5 measured runs per side, median, one warm-up run each, alternating runs, idle machine) is a proposed default. Decide whether a run that exhausts the Time_Budget counts as a pass; the current Overhead_Ratio definition counts it, because such a run still ends with the Success Exit_Status.
- **D-5: Column unit for Source_Spans.** Options are UTF-8 bytes, UTF-16 code units (used by the Language Server Protocol by default), or Unicode scalar values. *Resolved 2026-12-03:* Unicode scalar values, the unit rustc and Verus use (Spike 7), so Verus spans need no conversion.
- **D-6: Obligation_Category of preconditions of functions outside the Target_Crate.** These requirements classify every callee precondition as Spec, so bounds checks expressed as library preconditions would count as Spec until OQ-11 is answered. *Resolved 2026-12-03:* preconditions of the documented indexing functions (vstd `vec_index`, `vec_index_mut`, core `Index::index`, `IndexMut::index_mut`) are bounds (Requirement 6.10); every other callee precondition stays Spec (Spike 4).
- **D-7: Coverage_Ratio treatment of goal-only elements.** An ensures clause of a function with no callers in the Target_Crate appears in no Obligation_Query as a Hypothesis, so the ensures clause receives Unused with Status_Reason no_hypothesis_occurrence when the conditions of Requirement 11, criterion 3 hold. Decide whether such elements count in the Coverage_Ratio denominator.
- **D-8: Scope of the body-independence warning.** These requirements apply the warning only to postcondition Proof_Obligations. Safety_Obligations are excluded because their goals come from body expressions, which would produce a warning for almost every such check. Decide whether assertion and loop_invariant obligations should also be checked.
- **D-9: CLI argument separation, added Verus arguments, and locating Verus.** Requirement 1.2 requires a documented rule for separating Verus_Cov_Options from Verus_Arguments but fixes no syntax; the options are a separator token, after which every argument goes to Verus, or a reserved prefix for Verus_Cov_Options. Requirement 1.1 constrains only the user's Verus_Arguments, and answering OQ-1 or OQ-12 may require Verus_Cov to add Verus arguments of its own; decide whether that is allowed and whether added arguments are recorded in the Coverage_Report separately from the Verus_Arguments. Decide also how the CLI locates the Verus executable, for example from the search path or from an option.
- **D-10: Exit statuses and reports for abnormal runs.** When Verus reports a verification failure and the Coverage_Report cannot be written, the run exits with Verification_Failure and still prints the Terminal_Summary (Requirements 1.9, 2.8, 18.1); the alternative is Report_Write_Failure. A repeated Verus_Cov_Option is a Usage_Error (alternative: the last value wins), and an undeterminable Z3 version exits with Unsupported_Configuration (Requirement 20.6); the alternative of recording a null Z3 version and continuing was removed from Requirement 19. Runs that end with Verus_Error, Unsupported_Configuration, or Internal_Error write no Coverage_Report; the alternative is a minimal Coverage_Report with its own Result_Status, which would let CI dashboards record failed runs.
- **D-11: Trust treatment of functions excluded by the Verus_Arguments.** These requirements give every Source_Element of an excluded function the Trust_Class Not_Verified with Status_Reason excluded_by_arguments (Requirement 3.11), and an excluded Verified function is not in the Trusted_Base. The alternative is to treat the requires and ensures clauses of excluded functions as Trusted and add the functions to the Trusted_Base, because verified callers rely on specifications that were not proved in the run.
- **D-12: Goal_Element of callee preconditions and termination checks.** For kind callee_precondition the Goal_Element is the call expression in the calling function (Requirement 6.8); the alternative is the requires clause of the called function. For kind termination the Goal_Element is the recursive call or loop at which the decreases clause is checked; the alternative is the decreases clause.
- **D-13: Resource_Limit edge cases.** *Resolved 2026-12-03:* Minimum_Resource_Limit of 10,000 units (Spike 2); a Cost_Multiplier below 1 stays allowed; per-Check consumption is readable, so no wall-clock fallback is needed. These requirements set no minimum Resource_Limit, so a Baseline_Cost of 0 or close to 0 gives Confirmation_Checks and Shrink_Checks almost no resources; a minimum value would avoid spurious resource_limit_exceeded results. A Cost_Multiplier below 1 is currently allowed (alternative: require at least 1). If per-Check resource consumption cannot be read (OQ-7), a fallback is needed, such as a wall-clock limit derived from the Initial_Check duration, which would weaken the determinism of Requirement 19.5.
- **D-14: Status_Reason precedence.** The order of conditions in Requirement 10.2 and the Status_Reason order in Requirement 11.8 are proposed defaults. The order in Requirement 11.8 only selects which reason is shown. The order in Requirement 10.2 also affects soundness, because conditions (a) to (d) must come before the conditions that can give Redundant or Unused.
- **D-15: Conservative Prelude boundary.** *Resolved 2026-12-03:* the conservative default stays for assertions that the Prelude classification rule of Requirement 5.10 does not cover; that rule left 0 Unattributed_Hypotheses per query in Spike 6. User spec function definitions are Prelude, not a new element kind. Requirement 5.8 treats every assertion whose Prelude membership is uncertain as a Hypothesis. If many background axioms cannot be classified, they become Unattributed_Hypotheses, and most Not_Covered results become Assumed_Necessary with Status_Reason unattributed_hypothesis. Confirm this trade-off; the alternative is to treat uncertain assertions as Prelude, which keeps more Not_Covered results but can report an element as Not_Covered when an unguarded assertion derived from that element constrained the proof.
- **D-16: Unlabelable Source_Elements.** A Source_Element with a Hypothesis that cannot be guarded gets no Label in that Obligation_Query (Requirement 5.6), which replaces the earlier choice of keeping a partial Label. Requirement 5.6 records one Diagnostic per pair of Source_Element and Proof_Obligation; the alternative is one Diagnostic per Source_Element that lists the affected Proof_Obligations, which keeps the Diagnostic count smaller.
- **D-17: Source_Span conventions.** *Resolved 2026-12-03 for macros:* elements produced by macro_rules macros map to the outermost macro_rules invocation site, with the span in the definition kept as a secondary definition span (Requirement 17.4; Spike 1), because two invocations of one macro would otherwise share a span. The Target_Crate_Root stays a placeholder (the directory of the crate root file). End positions are exclusive (Requirement 17.1; alternative: inclusive), and null Source_Spans sort last in every ordering (alternative: first). The Target_Crate_Root is not yet defined; the options are the directory of the crate root file or the Cargo package directory. Elements produced by macro_rules macros defined in the Target_Crate map directly to the macro definition (Requirement 17.4; alternative: the invocation site), and elements with no span in a Source_File can fall back to the whole invocation of the Verus syntax macro as macro_invocation_site (Requirement 17.5; alternative: mark them unmapped).
- **D-18: Nested functions and closures.** Function items nested inside another function body get their own Function_Class (Requirement 3.1) and their own function Rollup; the alternative is to fold them into the enclosing function. Closures count as part of the enclosing function; the alternative is to treat each closure as a separate function with its own Function_Class and Rollup.
- **D-19: Trusted_Base line counting.** Requirement 13.5 counts every line from the opening brace to the closing brace of a body, including blank and comment lines. The alternative is to exclude blank and comment lines, which matches common lines-of-code tools but needs a definition of comment lines for Verus syntax.
- **D-20: Terminal_Summary contents.** The Terminal_Summary currently omits the Unclassified Coverage_Ratio and counts, the number of Instrumentation_Divergences, the Shrinking_Pass setting, and the number of functions in the Trusted_Base because of a Trust_Mapper Unsupported_Feature Diagnostic. Decide which of these to add within the 20-line limit of Requirement 18.1.
- **D-21: Vacuity_Warning details.** An unsatisfiable_preconditions warning lists every requires clause of the function (Requirement 14.3); the alternative is the conflicting subset, which needs Labels on the requires clauses and an Unsat_Core from the Precondition_Check. Decide whether to suppress body_independent_postcondition warnings for functions whose Precondition_Satisfiability is unsatisfiable, since the postconditions of such a function hold for any body. Decide also whether a Final_Core that contains Labels of lemma-calling proof statements, or of spec function definitions if OQ-3 makes them Source_Elements, should still allow the body-independence warning; currently it does not.
- **D-22: Unsupported Verus arguments and versions.** *Resolved 2026-12-03:* a deny-list, kept in `pinned.rs`, from Spikes 5 and 7; supported versions are exactly Verus 0.2026.10.04.426d8b0 and Z3 4.16.0, with no override option. Requirement 20.2 uses a deny-list: every Verus argument is allowed unless the Verus_Cov documentation marks it unsupported. The alternative is an allow-list, which rejects new Verus arguments until they are reviewed. Decide also whether an override option should let users run Verus_Cov with a Verus or Z3 version outside the supported lists, with a Diagnostic recorded.
- **D-23: Coverage_Report schema evolution.** Requirement 16.5 requires a major version change for breaking changes but does not say whether additive changes, such as a new optional field or a new enumerated value, change the minor or the major number; a new enumerated value can break readers that reject unknown values. Decide which Schema_Versions the Report_Parser must read, for example only the current one or every version with the same major number. Decide whether identifiers must stay stable across unrelated source changes, which CI trend tracking and UI diffs need.
- **D-24: Contents of verification_failed reports.** A verification_failed Coverage_Report includes the syntax-only data: functions, Source_Elements without statuses, the Trusted_Base_Section, and Diagnostics (Requirement 16.6). This requires the Trust_Mapper to run when verification fails; the alternative is a report with only the Failed_Obligations and run metadata. Decide also whether the over-approximation statements of Requirements 21.4, 21.5, and 21.7 belong in verification_failed reports; Requirement 16.2 currently includes them.
- **D-25: Resource_Limit of the Initial_Check.** *Resolved 2026-12-03:* the larger of 2 × L and L + 100,000, where L is the Normal_Verus_Run limit, and no limit when L is absent (Requirement 7.2). With tight limits, a headroom of 1 turned 6 to 15 of 776 Initial_Checks into Instrumentation_Divergences in Spike 2; this formula turned none. Requirement 7.2 runs each Initial_Check under the same resource limit that the Normal_Verus_Run applied to the query. The labeled query, with unsat-core production on, can consume more than the unlabeled query, so a query close to its limit can return resource_limit_exceeded and become an Instrumentation_Divergence. That is sound, because every element of that Proof_Obligation becomes Assumed_Necessary, but it loses precision. The alternatives are a headroom factor greater than 1 on the Normal_Verus_Run limit, or no limit on the Initial_Check, since Verus has already proved the goal. Spike 2 measures the overhead and how many Initial_Checks it would turn into divergences.
