# const_item fixture

A `const` item inside `verus!`. Verus checks its value (here for arithmetic
overflow) as the body of a function, and labels the value as that
function's tail. The SourceModel must have a function for the const with
the value as its statement; otherwise the Label is unmapped and the const's
goals have an Unattributed_Hypothesis, which keeps every element of their
queries from Redundant and Unused (Requirements 3.1, 5.2, 11.4).

Used by `crates/verus-cov-verus/tests/primary_driver.rs`
(`a_const_value_is_an_element`). `src/lib.rs` verifies with the pinned
Verus. It is not a Cargo package and not a workspace member.
