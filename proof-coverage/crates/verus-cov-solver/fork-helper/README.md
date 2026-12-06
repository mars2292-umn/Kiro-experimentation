# z3fork: read a query once, fork per Check

`verus-cov` runs every Check in a fresh Z3 context, so that a Check's result
depends only on its query, Labels, limit and seed (Spike 3). With the `z3`
executable that means `(reset)` and the whole query again for every Check,
and on crates Verus checks quickly, reading the query is about half of each
Check.

`z3fork` is a small C program linked against Z3's library. It reads the
options and the query once. For each Check the session sends
`(verus-cov-fork)`, and the process forks: the child runs the Check from the
state just after the query was read and exits, and the parent waits. Every
Check still starts from the same state, and the query is parsed once per
goal instead of once per Check.

## Use

```sh
crates/verus-cov-solver/fork-helper/build.sh
export VERUS_COV_Z3_FORK=$PWD/.tools/verus-cov-z3fork/z3fork
```

With the variable set, `verus-cov` and `cargo verus-cov` run the Checks on
the helper. Verus itself still runs its own Z3. The helper must report the
same Z3 version as that Z3, and the report's `z3_sha256` is the helper's
hash. Unset the variable to go back to the executable. Unix only (it needs
`fork`).

`build.sh` takes Z3's static library from the Z3 4.16.0 release archive
(pinned by SHA-256 for macOS on arm64; for another platform, extract that
platform's release and set `Z3_RELEASE_DIR`), and checks that the release's
`z3` is byte-identical to the Z3 that Verus runs, so that the library is the
same build of Z3.

## Same results as the executable

Z3's library copies some global parameters when its context is created,
while the executable reads Verus's `(set-option …)` lines as global
parameters before it builds anything. Run naively, the library searches
differently from the executable (on one query, 1,271,701 resource units
against 418,046). `z3fork` therefore creates its context only when the
first command other than `set-option` arrives, after setting every
`(set-option :module.name value)` and `(set-option :auto_config value)`
seen so far as a global parameter too. It also turns off Z3's warnings,
which the executable writes to standard error and the library would write
into its answers.

Measured against the executable, on the same queries (2026-12-05):

| Crate | Checks | Verdicts that differ | Resource counts that differ | Goal statuses that differ |
|---|---|---|---|---|
| timing analyzer | 10,908 | 0 | 35 (by at most 305 units) | 0 |
| protocol checker | 30,873 | 0 | 110 | 0 |
| kernel logic | 23,868 | 0 | 44 | 0 |

The few differing counts are a few units in a few hundred thousand, the
same in every run; their cause was not found. A Check whose cost is within
those few units of its Resource_Limit could come out differently, which is
why the report records which solver ran the Checks. The kernel crate's two
runs both exhausted their Time_Budget, at different Checks, so they are not
comparable Check for Check.

`tests/real_z3_fork.rs` runs the session's tests on the helper, and compares
it with the executable result for result on small queries with Verus's
options.

## Speed

A 14-core laptop, `--verus-cov-time-budget=15m`, total run time:

| Crate | Verus alone | With `z3` | With `z3fork` | `z3fork` over Verus |
|---|---|---|---|---|
| Partition API | 1.0 s | 7.0 s | 4.5 s | 4.7x |
| link checker | 2.7 s | 11 s | 7.5 s | 2.8x |
| generator | 3.2 s | 87 s | 30 s | 9.4x |
| configuration checker | 3.4 s | 46 s | 20 s | 5.9x |
| timing analyzer | 5.0 s | 96 s | 43 s | 8.5x |
| protocol checker | 12 s | 283 s | 130 s | 10.7x |
| kernel logic | 37 s | not measured alone | 299 s | 8.1x |
| kernel | 137 s | 1,126 s | 1,152 s | 8.4x |

The gain is largest where Verus is fast, because there the queries are
cheap to solve and reading them dominated. The kernel crate gains nothing:
its Checks are dominated by solving.

## Protocol

Blocks of SMT-LIB2 commands on standard input, each ended by the session's
sentinel `(echo "verus-cov-done-3f9c")` and answered up to it. Two commands
are not SMT-LIB, each a block of its own:

- `(verus-cov-fork)`: fork. The child answers the blocks that follow; the
  parent waits for it.
- `(verus-cov-exit)`: in a child, answer and exit. The parent reads again.

A SIGINT to the process is passed to the child. While the child solves, Z3
answers it as the executable does (`unknown`); otherwise the child exits.
If a child ends without `(verus-cov-exit)`, the parent prints an error and
the sentinel, and the session restarts the process. A child exits when its
parent is gone.
