# jsinfer

`jsinfer` infers a JSON Schema (draft 2020-12) from a collection of JSON
documents. Its guarantees rest on a small Kernel, written in Dafny,
machine-checked, and compiled to Python. The specification is in
`.kiro/specs/json-schema-inference/` (requirements, design, tasks).

## Layout

| Path | Contents |
|---|---|
| `src/jsinfer/` | The Python package. `src/jsinfer/kernel/_generated/` is compiled from `kernel/` and never edited by hand |
| `kernel/` | The Dafny source of the Kernel |
| `verification/` | The toolchain pin, the Trusted_Assumption register, the traceability matrix |
| `scripts/verify.py` | The proof workflow |
| `tests/` | Unit, property, integration, and benchmark smoke tests |

## Install and test

Needs Python 3.11 or later and [uv](https://docs.astral.sh/uv/).

```sh
uv sync
uv run pytest
```

Every dependency is pinned with `==` in `pyproject.toml` and locked in
`uv.lock`. Property tests run under the Hypothesis profile `ci` (100
examples, derandomized); set `HYPOTHESIS_PROFILE=nightly` for 500.

## The proof toolchain

Dafny and Z3 are needed only to change the Kernel. Installing, running, and
testing jsinfer needs neither, because the compiled Kernel is committed.

`verification/toolchain.toml` pins exactly one Dafny release and the Z3
binary bundled with it, each with a SHA-256 digest. Dafny's release archives
are self-contained (no separate .NET install). To install the pinned release:

1. Download the archive named for your platform in `verification/toolchain.toml`
   from the release page given there.
2. Check its SHA-256 against the file, for example `shasum -a 256 <archive>`.
3. Unpack it so that the launcher is at `.toolchain/dafny/dafny` (the
   directory is ignored by git), or unpack it elsewhere and set
   `JSINFER_DAFNY_HOME` to the directory that holds the launcher.
4. Run `python scripts/verify.py toolchain`. It compares the installed
   versions and digests with the pin and names any difference.
