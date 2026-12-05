# prelude_axioms fixture

Query-level axioms that Verus generates and that Requirement 5.10 makes
Prelude, so that the functions' goals have no Unattributed_Hypothesis:

- `count`: an exec function whose body asserts a fact about a closure. AIR
  lifts the closure to a fresh function `%%lambda%%N` and adds, inside the
  function's query, the axiom that defines it (`closure::simplify_lambda`).
  That axiom constrains nothing but the fresh function.
- `lemma_char`: a `char` parameter, whose type constraint `(charInv c!)` is
  an axiom of the query.
- `call`: a type parameter bound `F: FnOnce(u8) -> bool`, whose associated
  type binding (`Output = bool`, an equation on a `proj%` term) is an axiom
  of the query.

Used by `crates/verus-cov-verus/tests/primary_driver.rs`
(`generated_query_axioms_are_prelude`). `src/lib.rs` verifies with the
pinned Verus. It is not a Cargo package and not a workspace member.
