# const_item fixture

Two `const` items inside `verus!`: `MASK`, whose value Verus checks for
arithmetic overflow, and `SHIFTED`, an `exec const` whose `ensures` clause Verus proves
from its block value. Verus checks each as the body of a function and
labels the value as that function's tail and statements. The SourceModel
must have a function for each const that owns those goals; its only
elements are the ensures clauses. The value is the const's definition,
which every user of the const relies on, so its Labels are Prelude
(Requirement 5.10): its goals have no Unattributed_Hypothesis, which would
keep every element of their queries from Redundant and Unused (Requirement
11.4), and the value is never reported unused.

Used by `crates/verus-cov-verus/tests/primary_driver.rs`
(`a_const_value_is_prelude`). `src/lib.rs` verifies with the pinned Verus.
It is not a Cargo package and not a workspace member.
