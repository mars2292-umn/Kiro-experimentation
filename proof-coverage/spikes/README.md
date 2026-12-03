# Integration spikes

Tasks 2.1 to 2.7 of `.kiro/specs/verus-cov/tasks.md`. Each spike settles one
open question about Verus and Z3 and lives in its own directory:

| Spike | Directory | Open questions |
|---|---|---|
| 1 | `01-hypothesis-labeling/` | OQ-1, OQ-2, OQ-4, OQ-5, OQ-6 |
| 2 | `02-rlimit/` | OQ-7, D-13, D-25 |
| 3 | `03-determinism/` | OQ-8, OQ-13, OQ-18 |
| 4 | `04-goal-kinds/` | OQ-10, OQ-11, OQ-17 |
| 5 | `05-query-management/` | OQ-12 |
| 6 | `06-prelude/` | OQ-3, OQ-14 |
| 7 | `07-source-model/` | OQ-5, OQ-15, OQ-16 |

Each directory holds a `FINDINGS.md` that ends with a Decision section, and a
reproducer: the Verus crates or SMT queries the findings come from and a
`run.sh` that regenerates the evidence. Task 2.8 collects the Decision sections
in `DECISIONS.md`.

Every reproducer starts with `. "$(dirname "$0")/../env.sh"`, which sets
`VERUS`, `VERUS_Z3`, and `VERUS_SRC` (see that file). The findings are about the
Verus release pinned there:

- Verus 0.2026.10.04.426d8b0 (commit `426d8b01e7ffb910a36c15e1f870ff985bb61eef`), macOS arm64
- Z3 4.16.0, as shipped with that release

This directory is excluded from the Cargo workspace. Build output and Verus
logs (`target/`, `.verus-log/`, `logs/`) are not committed.
