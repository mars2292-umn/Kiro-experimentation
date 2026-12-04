# Fallback driver test data

Captured with the pinned Verus (0.2026.10.04.426d8b0, Z3 4.16.0, from
`.tools/env.sh`), run in the crate's directory so that source locations are
relative (`lib.rs:…`); the files hold no machine paths:

    verus lib.rs --crate-type=lib --log smt --log-dir log

- `obligations-log/root.smt2`: the log of `../obligations/lib.rs` (Spike 4's
  crate, task 22.5's test crate).
- `prelude/lib.rs`: a copy of `spikes/06-prelude/crate/lib.rs`, Spike 6's
  crate (datatypes, spec functions, broadcast lemmas, external_body axioms,
  a trait impl that inherits requires, `&mut` and `nat` parameters, and
  functions with contradictory requires). `prelude/log/root.smt2` is its
  log.

Both logs are trimmed to keep them small. A segment starts at each
column-0 `;; ` comment that is not a source location; the options before the
first segment are kept, the first assertion of `;; AIR prelude` is kept,
and these segments are kept whole, verbatim and in order:

- `obligations-log/root.smt2`: `MODULE 'root module'`, `Function-Specs
  vstd::std_specs::vec::vec_index`, `Spec-Termination lib::g_decreases_spec`,
  both `Function-Def lib::g_loop` queries, `Function-Specs` and
  `Function-Def` of `lib::local_callee` and `lib::g_mixed`.
- `prelude/log/root.smt2`: `Broadcast` of `lib::axiom_g_mono`,
  `lib::lemma_sum_to_ge` and `lib::lemma_sum_to_mono`, `Function-Def
  lib::Small::measure`, `Function-Specs lib::lemma_sum_to_mono`, and
  `Function-Specs` and `Function-Def` of `lib::sat_mut` and
  `lib::contra_nat`.

Everything else (most of the prelude, the datatype and trait axioms, other
functions) is dropped, so the trimmed queries are not sent to Z3: the tests
that replay queries run Verus on `../obligations/lib.rs` and `prelude/lib.rs`
when `VERUS` is set.
