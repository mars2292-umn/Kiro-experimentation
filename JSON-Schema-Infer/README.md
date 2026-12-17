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

## Use

```sh
jsinfer infer data.jsonl more/ --out out     # schema.json, explanation.json, report.json, effective-config.toml, certificate.json
jsinfer certify out/certificate.json --input data.jsonl more/ --out out     # checks the documents again with the Kernel alone
jsinfer explain out/schema.json out/explanation.json /properties/id/type
jsinfer list-techniques
jsinfer train -c train.toml --out bundles    # a Model_Bundle: models and thresholds fitted to the schemas of a corpus
```

Settings come from a TOML file (`-c FILE`) and from flags (`--set seed=7`,
`--technique values.bounds=off`), which win over the file. Without `--out`
the files go to the current directory and replace files of the same names.
`tests/fixtures/tiny-train.toml` is a small training configuration; the
docstring of `src/jsinfer/learn/trainer.py` describes every table of one. A run
uses a trained bundle with `--set model_bundle=bundles/bundle-...`. A bundle
holds pickled models, and loading one can run code: use only bundles you trust.

```python
import jsinfer

result = jsinfer.infer([{"id": 1}, {"id": 2}])    # or jsinfer.infer_files(["data.jsonl"])
result.document, result.report, result.files()
```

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
