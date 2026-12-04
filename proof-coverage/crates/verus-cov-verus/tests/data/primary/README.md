# Primary driver test data

`labeling.rs` is a copy of `spikes/01-hypothesis-labeling/crate/src/lib.rs`,
the crate that exercises the constructs the labeling hook handles (macros
inside and outside `verus!`, loops, early returns, `assume(false)`, a lemma
call, `&&` and comma-separated requires).

`tests/primary_driver.rs` runs the patched Verus on it and on
`../obligations/lib.rs` (a copy of the Spike 4 crate) when
`VERUS_COV_PATCHED_VERUS` names the executable that
`crates/verus-cov-verus/primary-patch/build.sh` installs.

`goals.rs` holds an assert, whose expression Verus evaluates into a
temporary (the temporary's definition is part of the goal, Requirement
5.10), and an assert produced by a `macro_rules!` macro (its goal carries
the macro's expansion chain, Requirement 17.4).
