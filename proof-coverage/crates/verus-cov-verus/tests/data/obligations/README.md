# Obligation enumeration test data

`lib.rs` is a copy of `spikes/04-goal-kinds/pass/lib.rs`, the crate that
exercises every obligation kind and verifies.

`log/` is the SMT log the pinned Verus (0.2026.10.04.426d8b0, Z3 4.16.0, from
`.tools/env.sh`) wrote for it:

    verus lib.rs --crate-type=lib --output-json --error-format=json \
        --log smt --log-dir log

trimmed to keep the files small: from each file only the query blocks
(`(push)` to `(pop)` at column 0) are kept, verbatim, each with the `;; `
comment lines just before it (the query's description and source location).
The prelude (sorts, datatypes, axioms) between queries is dropped; the parser
reads nothing from it. `rootlib!local_lemma._01.smt2` is the nonlinear query
Verus spins off into its own file.

The source locations in the log are relative (`lib.rs:…`); the files hold no
machine paths.

`tests/obligations_smt_log.rs` enumerates this capture (34 queries, 55
obligations, as Spike 4 counted) and, when `VERUS` is set, re-runs Verus on a
copy of `lib.rs` and checks the fresh log enumerates the same.
