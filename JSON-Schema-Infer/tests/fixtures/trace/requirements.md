# Requirements Document (fixture for tests/unit/test_trace_command.py)

## Introduction

1. A numbered line outside every requirement is not a criterion.

## Requirements

### A. Core

### Requirement 1: Sample behaviour

**User Story:** As a tester, I want a small requirements file, so that the trace command can be tried on it.

#### Acceptance Criteria

1. WHEN a file is supplied, THE tool SHALL parse it.
2. FOR ALL inputs, THE tool SHALL give the same output on every run.
3. THE tool SHALL emit only schemas that accept every document, and FOR ALL relaxations the accepted set SHALL grow.
4. THE emitted schema SHALL have the canonical form.
5. THE tool SHALL finish within the time limit.
6. THE check command SHALL fail when a criterion phrased "FOR ALL" has the method Example.
7. THE output SHALL not depend on the order of the input,
   whatever the number of workers.

### Requirement 37: Proven properties

**User Story:** As a tester, I want two theorems, so that secondary Proof rows can become required.

#### Acceptance Criteria

Each criterion below SHALL hold as a lemma or postcondition in the Kernel's Dafny source.

1. **K1, the check is sound.** The check accepts only what is valid.
2. **K2, the canonical form is faithful.** The canonical form accepts the same values.

**Table 2: Verification_Method of the universal properties**

| Criteria | Property | Method | Evidence |
|---|---|---|---|
| 1.3 | Relaxation monotonicity | Checked; Proof | The check in every run; K1 for the changes the check accepts |
| 1.4 | Canonical output | Property; Proof for the canonical form | Round-trip property tests; K2 |
| 1.5 | Runtime limit | Measured | Reference benchmark |
| 1.7 | Order-insensitivity | Property; Static | Property tests; the source lint |

## Proposed Delivery Priority

1. Requirement 1 comes first; this numbered line is not a criterion either.
