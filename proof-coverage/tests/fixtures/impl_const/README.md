# impl_const fixture

An associated const, `Flags::MASK`, whose value Verus checks for arithmetic
overflow as the body of a function. The SourceModel must have a function
for it, under the impl's path, that owns those goals; its value is its
definition, Prelude like a free const's (Requirement 5.10). Otherwise the
goals have no owning function and their value Labels are unmapped
(Requirements 3, 5.2, 11.4).

Used by `crates/verus-cov-verus/tests/primary_driver.rs`
(`an_associated_const_value_is_prelude`). `src/lib.rs` verifies with
the pinned Verus. It is not a Cargo package and not a workspace member.
