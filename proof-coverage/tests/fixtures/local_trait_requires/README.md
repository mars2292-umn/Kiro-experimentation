# local_trait_requires fixture

A trait declared in the Target_Crate (`Counter`) whose method `get` has a
requires clause, and an implementation (`C`) that inherits it. Verus lowers
an implementation's requires clauses from the trait method's declaration, so
the inherited clause carries the declaration's span. The patched Verus must
guard it with the declaration's requires-clause Label, so that the
implementation's goals have no Unattributed_Hypothesis and the clause is
attributed to the declaration (Requirements 5.2, 15.7).

Used by `crates/verus-cov-verus/tests/primary_driver.rs`
(`inherited_requires_of_a_trait_method_in_the_crate`). `src/lib.rs` verifies
with the pinned Verus. It is not a Cargo package and not a workspace member.
