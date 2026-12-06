# replaceable fixture

The crate of the integration test for the Replacement_Pass (Requirement
28, `--verus-cov-replaceable=enabled`). `src/lib.rs` verifies with the
pinned Verus and has:

| Construct | Function | Marker |
|---|---|---|
| two requires clauses, each of which alone proves the ensures clause | `two_ways` | `// EITHER` |
| one requires clause the ensures clause needs | `one_way` | `// ONLY` |

The Shrinking_Pass keeps one of the two `EITHER` clauses and reports it
Necessary; with every other Label enabled the goal is proven without it, so
the Replacement_Pass reports it replaceable. The `ONLY` clause is needed.

The test finds each element by the marker comment at the end of its line.

Used by `crates/verus-cov-cli/tests/integration/replaceable.rs`.
