# Overhead_Ratio harness

Measures the Overhead_Ratio of each crate of a Benchmark_Set (task 26.1,
Requirement 22.1): `verus-cov` with the Default_Settings against a
Normal_Verus_Run on the same crate.

It is its own Cargo package, not a member of the proof-coverage workspace
(the workspace excludes `bench`), and links no workspace crate: it starts the
built `verus-cov` binary and Verus as processes. Its `Cargo.lock` is
committed, as a binary's is.

## Running it

From `proof-coverage/`, with the tools of this folder and the patched Verus
first on the search path (the Verus `verus-cov` accepts for the pinned
version):

```sh
. .tools/env.sh
export PATH="$(dirname "$VERUS_COV_PATCHED_VERUS"):$PATH"
cargo build --release -p verus-cov-cli
cargo build --release --manifest-path bench/overhead/Cargo.toml
bench/overhead/target/release/overhead --verus-cov target/release/verus-cov --out results.json
```

Options:

- `--config FILE`: the Benchmark_Set (default: `benchmark_set.json` beside
  this README).
- `--verus-cov PATH`: the `verus-cov` binary (default: `verus-cov` on the
  search path).
- `--out FILE`: also write every run, the ratios, the versions and the host
  as JSON.

Exit codes: 0 when every ratio is defined and below 10; 1 when a defined ratio
is 10 or more; 2 when a ratio is undefined and none is over the threshold
(Requirement 22.1 asks for a defined ratio below 10); 3 when the harness
cannot run (bad config or arguments, no `verus`, no `verus-cov`).

## The Benchmark_Set

`benchmark_set.json` is the D-4 placeholder: the fixture crates of
`tests/fixtures/` that verify. Replace or extend it with user-chosen crates:

```json
{
  "comment": "free text, ignored",
  "crates": [
    { "name": "verified_basic", "dir": "../../tests/fixtures/verified_basic",
      "verus_args": ["src/lib.rs", "--crate-type=lib"] }
  ]
}
```

`dir` is relative to the config file. `verus_args` are the Verus_Arguments,
given unchanged to both sides. Fixtures meant to fail verification do not
belong in the set: their ratio is undefined by definition.

## The procedure

Per crate, in a fresh working copy of the crate (so neither side writes into
the Benchmark_Set; `target/` and `.verus-log/` are not copied):

1. one unmeasured warm-up run of `verus-cov`, then one of Verus;
2. 5 measured runs per side, alternating, `verus-cov` first;
3. each run timed from process start to process exit, standard input empty,
   standard output and error captured;
4. the Overhead_Ratio is the median of the 5 `verus-cov` times over the median
   of the 5 Verus times. It is undefined when any measured `verus-cov` run
   does not exit with Success (0), including one killed by a signal or that
   could not start. Warm-up runs do not count.

The `verus-cov` side gets no Verus_Cov_Options, so the Default_Settings are in
effect, including the default Time_Budget derived from the measured Verus
time (D-2). The results record the Verus version and commit, whether the
Verus is the patched build, the Z3 version, the OS, the architecture and the
number of logical CPUs. The idle machine and the reference machine of D-4 are
the operator's responsibility.

## Which Verus is the baseline

A Normal_Verus_Run is "a run of Verus on the Target_Crate with the
Verus_Arguments and without Verus_Cov", and the Overhead_Ratio requires all 10
measured runs to use the same Verus version. For the pinned version
`verus-cov` runs the patched Verus of the primary Verus_Driver (the preflight
refuses the release build), so the baseline is that same executable: the
harness runs the `verus` found first on the search path, which is the one
`verus-cov`'s preflight finds, with the same environment. With the sidecar
directory unset the patched build emits SMT byte-identical to the release
(task 22.6), so it verifies as the release does. With the release Verus first
on the search path every `verus-cov` run exits with Unsupported_Configuration
and every ratio is undefined (exit 2).

## Measurements

On 2026-12-04, Verus 0.2026.10.04.426d8b0 (patched build), Z3 4.16.0, macOS
on aarch64 with 14 logical CPUs, three runs of the harness:

| Crate | `verus-cov` median | Verus median | Overhead_Ratio |
|---|---|---|---|
| verified_basic | 1,187–1,269 ms | 277–283 ms | 4.28–4.48 |
| labeling | 1,152–1,169 ms | 311–320 ms | 3.60–3.71 |

## Code

`src/lib.rs` holds the pure parts behind an injectable `Runner`: the config
parser (`BenchmarkSet::parse`), the run order (`schedule`), the median
(`median`), the ratio and its undefined rule (`overhead_ratio`), and the
threshold check (`verdict`). `ProcessRunner` is the real runner and
`src/main.rs` the command line.
