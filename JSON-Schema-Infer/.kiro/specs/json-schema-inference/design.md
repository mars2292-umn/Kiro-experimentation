# Design Document: json-schema-inference

## Overview

`jsinfer` is a Python package and CLI that infers a draft 2020-12 JSON Schema from a Document_Collection. It runs top-down over a columnar store of Observations, resolves every Decision_Point through one decision engine (Decision_Model, then MDL, then registry priority, then Fallback_Behavior), enforces soundness with a Validator loop, and emits canonical schemas with a Provenance_Record for every Constraint. A separate subpackage, `jsinfer.bench`, implements the Evaluation_Harness on top of the public API only.

The guarantees do not rest on that pipeline being right. A small **Kernel**, written in Dafny, machine-checked, and compiled to Python, defines what a schema accepts and checks the steps a guarantee depends on: the Naive_Merge join, every relaxation, the disjointness of `oneOf` branches, and the Certificate each run writes. The rest of the system proposes; the Kernel checks (Requirements 36–39).

The design targets one student and one semester. It favors standard algorithms with small in-house implementations over heavy frameworks. The Must tier of the Proposed Delivery Priority is the critical path. Should and Could techniques plug into the same Technique registry and are registered (disabled, marked unimplemented) until built.

### Main design decisions

1. **Columnar Observation store with views.** Documents are flattened once into numpy columns keyed by a *shape path*, where every object step is a wildcard `{*}` (with a key column) and every array step is `[*]` (with a position column). Logical Paths such as `$.user.email` are row-index *views* over those columns. Record-or-Map, Variants, Tagged_Union branches, and Tuple positions are all just different views. Map-like objects with 100k distinct keys therefore never create 100k Paths.
2. **One decision engine.** All Decision_Points call `DecisionEngine.resolve`, which applies the resolution order of Requirements 19, 22, and 28 and writes the Provenance_Record and Inference_Report entry. Techniques only generate candidates.
3. **Concrete two-part MDL code.** Model bits use Rissanen's universal integer code and literal costs. Data bits use Krichevsky–Trofimov (KT) categorical codes, which depend only on counts and are therefore order-independent. Rejected Observations pay an exception cost based on a universal value code. Candidates are scored locally, with descendants represented by their Naive_Merge subschemas, which keeps scoring linear.
4. **Exceptions as candidates.** When MDL exception encoding is enabled, candidates that reject a few Observations compete on equal terms with candidates that widen. If a rejecting candidate wins, the rejected values become Flagged_Items.
5. **Soundness by a final check, relaxation by checked widening.** After inference, the Validator checks every non-flagged document, and nothing is emitted until a pass finds no failure (3.9). Failures trigger edits from a fixed table. The Kernel's Widening check confirms each edit accepts everything the schema accepted before (proven, K3); the one edit it cannot confirm, a re-induced Pattern, is covered by the next validation pass (3.5).
6. **Determinism by construction.** Random streams are derived from `SeedSequence(seed, purpose, path)`. Chunking is fixed and independent of the worker count. Iteration orders are canonical, reductions are exact (integer counts, `math.fsum`), and emitted JSON uses one canonical encoder.
7. **Learning.** A seeded Synthetic_Generator produces labeled collections from corpus schemas. Decision_Models are scikit-learn `HistGradientBoostingClassifier`s, calibrated with sigmoid scaling on the validation split. Weak supervision uses a small in-house Dawid–Skene label model. Learned_Thresholds are fitted by deterministic grid search on validation-split objectives.
8. **Untrusted search, verified checker.** No proof can say a clustering or a learned model proposes the right Constraint, so nothing is proven about them. Instead every guarantee is reduced to a check that a small verified component performs: the Kernel (about a dozen Dafny modules, no floating point, no third-party imports). Its proofs (K1–K11) hold for every schema and value, whatever the search did. What a proof cannot reach is covered per run (the final soundness pass, the Certificate), statically (the source lint), or by tests, and a traceability matrix records which method stands behind each criterion (39.7).

### Research findings that shape the design

- **jsonschema-rs** (0.58.x) exposes `validator_for(schema, validate_formats=True)`, draft-specific classes such as `Draft202012Validator`, `iter_errors` (each error carries `instance_path`, `schema_path`, and a typed `kind`), and `meta.is_valid` / `meta.validate` for meta-schema checks. Its default regex engine (fancy-regex) supports lookaround. A linear-time engine is available via `pattern_options`. Integers of any size map to Python `int`. It also ships an experimental canonicalization API with a `covers` containment check, which the project does not use. It supports CPython 3.10–3.14. ([PyPI](https://pypi.org/project/jsonschema-rs/))
- **orjson** keeps integers up to 2^64−1 exactly, but recent versions return a lossy float for larger integers instead of raising ([discussion](https://discuss.python.org/t/should-python-json-decoders-silently-convert-oversized-integers-to-float/109278)). The Ingestor therefore treats a parse result containing an integral float with magnitude ≥ 2^63 as a rejection and re-parses with stdlib `json`, which preserves big integers. This satisfies Requirement 1.6.
- **jsonsubschema** provides `isSubschema(s1, s2)` and a CLI ([GitHub](https://github.com/IBM/jsonsubschema)). The ISSTA 2021 paper describes its keyword coverage in terms of draft-04 and excludes recursive references. It also answers wrongly for a number of schemas inside that coverage (see Open Decisions), so the Subschema_Checker does not use it. The tests ask it through a 2020-12→draft-04 shim, as a cross-check that does not depend on the Kernel.
- **datasketch** provides seeded `MinHash` and `MinHashLSH`, where band/row parameters can be set explicitly ([GitHub](https://github.com/ekzhu/datasketch)).
- **scikit-learn** ≥ 1.6 calibrates a pre-fitted model by wrapping it in `FrozenEstimator` and passing it to `CalibratedClassifierCV`, replacing `cv="prefit"` ([docs](https://scikit-learn.org/stable/modules/generated/sklearn.frozen.FrozenEstimator.html)). `HDBSCAN`, `DBSCAN`, `IsolationForest`, and `LocalOutlierFactor` are in core scikit-learn.
- **ruptures** accepts custom costs as `BaseCost` subclasses, which `Pelt(custom_cost=..., min_size=..., jump=...)` can use ([docs](https://centre-borelli.github.io/ruptures-docs/user-guide/costs/costcustom/)).
- **regress** is a Python binding to an ECMA-262 regex engine ([PyPI](https://pypi.org/project/regress/)). It serves as the ECMA oracle in the pattern dialect-agreement tests. It does not terminate in reasonable time on a bounded repetition around a group that can match the empty string (for example `(?:(?:a*){2}){1,2}`), so the agreement tests do not generate such Patterns; pattern induction never produces them.
- **JSONoid** is a JVM CLI (`jsonoid [OPTIONS] input.jsonl`) with options for equivalence relation, dynamic-object detection, definitions, and a random seed ([man page](https://github.com/dataunitylab/jsonoid-discovery/blob/main/jsonoid.1.md)).
- **Dafny** 4.11.0 verifies with the Z3 4.12.1 it bundles and compiles to Python (`dafny translate py`). Its release archives are self-contained, so no separate .NET install is needed. Compiled code depends on the `DafnyRuntimePython` package of the same version: `int` becomes a Python `int`, `real` an exact `BigRational`, `seq`, `set`, and `map` runtime classes, and `string` a sequence of Unicode scalar values under `--unicode-char:true`. Translating the same source twice gives byte-identical Python. Four facts shape how the Kernel is written and built. (1) `dafny verify --resource-limit` bounds each proof by solver resource units rather than wall-clock time, which is reproducible across machines. (2) `dafny verify` has no seed option; `dafny measure-complexity --mutations N --random-seed S` re-verifies each proof under N derived seeds. (3) The generated modules use top-level imports unless `--python-module-name <package>` is given, which makes them importable as that package without editing. (4) Only simple self-recursion is compiled to a loop: a function in a mutually recursive group recurses in Python once per step, so a checker that recursed once per object member would exceed Python's recursion limit on objects of about a thousand members. Every Kernel function that iterates over a sequence is therefore written `function ... { recursive definition } by method { loops }`: the recursive body is what the lemmas are about, the loop body is what is compiled, and Dafny proves the two equal. The compiled code then recurses only as deep as the schema and the value are nested. These were confirmed on the pinned release by the feasibility step of milestone M0.
- **ReCG** is described in PVLDB 17 ([paper](https://vldb.org/pvldb/vol17/p3538-han.pdf)). No public implementation is known, so the Baseline_Adapter supports both an official binary and a labeled reimplementation.

Content from these sources was rephrased for compliance with licensing restrictions.

### Libraries

All dependencies are pinned with `==` in `pyproject.toml` and locked in `uv.lock`. A CI test asserts that the lock file resolves each package to exactly one version (Requirement 29.5).

| Library | Use | Justification |
|---|---|---|
| orjson | Primary parser (29.2) | Required; fastest RFC 8259 parser |
| stdlib `json` | Fallback parser; canonical emitter | Preserves big integers. `parse_constant` rejects NaN and Infinity. Stable output |
| jsonschema-rs | Validator, meta-schema checks, format and pattern checks (29.3) | Required; Rust speed; supports drafts 4–2020-12 |
| joblib (loky) | Process-parallel per-chunk and per-Path work (29.4) | Required; memmaps numpy arrays to workers |
| numpy, scipy | Columnar store, sparse presence matrices, connected components | Standard; no alternative needed |
| scikit-learn ≥ 1.6 | DBSCAN, HDBSCAN, IsolationForest, LOF, HistGradientBoosting, calibration, metrics | Covers seven Techniques with one dependency |
| datasketch | MinHash/LSH for variants, nearest schema, and near-duplicate grouping | Small, seeded, deterministic hashing (SHA-1 based, not `hash()`) |
| ruptures | PELT change-point search with a custom Bernoulli cost | Mature; custom cost API |
| jsonsubschema | Cross-check in the tests | Development group only, pinned (0.0.8); run in a child process by `tests/inclusion_crosscheck.py`. `src/` never imports it |
| tomli-w | Writing TOML Run_Configurations (stdlib `tomllib` reads) | Tiny; needed for the config round trip |
| psutil | Peak RSS of process trees (29.7, 35.7) | Standard |
| DafnyRuntimePython | Runtime of the compiled Kernel (36.1) | The only package the Kernel imports; pure Python; pinned to the Dafny release that compiled the Kernel |
| Dev: pytest, hypothesis, regress | Tests and property tests; ECMA oracle | Standard |
| Dev: Dafny and Z3 (outside the lock file) | Verifying and compiling the Kernel (39.1) | Pinned by version and SHA-256 in `verification/toolchain.toml`, like the JSONoid jar. Needed only to change the Kernel: the compiled Python is committed, so installing and running jsinfer needs neither |

Rejected options: **snorkel** (pulls in torch; a Dawid–Skene EM is about 100 lines), **mlxtend** (pulls in pandas and matplotlib for FP-growth, which is about 150 lines in-house), **networkx** (only maximal cliques on tiny graphs are needed), **hypothesis-jsonschema** for production generation (Hypothesis draws are not designed for byte-identical seeded generation; it is still fine inside tests). JSONoid (Java 17 jar, pinned by release and SHA-256) lives outside the Python lock file, and its version is recorded with every result (34.11).

## Architecture

### Inference pipeline

```mermaid
flowchart TD
    CFG["Resolve and validate Run_Configuration<br/>(registry, prerequisites, Model_Bundle)"] --> ING["Ingestor<br/>orjson, then stdlib fallback"]
    ING --> DOCS[("DocumentStore<br/>canonical bytes + offsets")]
    DOCS --> FLAT["Flatten to ObservationStore<br/>(fixed-size chunks, joblib)"]
    FLAT --> OD1["Outlier_Detector<br/>IF / LOF document scores"]
    OD1 --> VD["Version_Detector<br/>ordering + change points"]
    VD -->|"for each segment"| SA["Structure_Analyzer<br/>top-down over views"]
    SA <--> VI["Value_Inferrer"]
    SA <--> DMN["Dependency_Miner"]
    CA["Corpus_Advisor<br/>suggestions"] --> VI
    SA --> DE{{"DecisionEngine<br/>Decision_Model, MDL_Scorer,<br/>priority, Fallback"}}
    VI --> DE
    DMN --> DE
    MB[("Model_Bundle")] --> DE
    MB --> CA
    MB --> OD1
    SA --> SD["Shared_Definition and recursion pass"]
    SD --> KR["Keys, references, FDs<br/>(global pass)"]
    KR --> SND["Soundness check and relaxation<br/>(Validator)"]
    SND --> EM["Schema_Emitter<br/>canonical JSON + pointers"]
    EM --> OUT[("schema / versions / combined / diffs<br/>explanation.json, report.json, effective-config.toml")]
    CA --> NN["Nearest_Known_Schema lookup"] --> OUT
```

| Stage | Component | Input → Output | Parallel unit | Tier |
|---|---|---|---|---|
| 0 | `config` | CLI flags, TOML, defaults → effective `RunConfiguration` | none | Must |
| 1 | Ingestor | files or iterable → `DocumentStore`, parse errors | file chunk | Must |
| 2 | Flatten | `DocumentStore` → `ObservationStore` | doc chunk | Must |
| 3 | Outlier_Detector (IF/LOF) | features → document flags | none (single fit) | Should |
| 4 | Version_Detector | non-flagged docs → segments | none | Could |
| 5 | Structure_Analyzer + Value_Inferrer + Dependency_Miner | view tree → `SchemaModel` | top-level Paths | Must/Should |
| 6 | Shared definitions | `SchemaModel` → `SchemaModel` with `$defs` | none | Should |
| 7 | Keys, references, FDs | views → annotations | Path | Could |
| 8 | Soundness | `SchemaModel` + docs → relaxed `SchemaModel` | doc chunk | Must |
| 9 | Emitter + nearest schema | model → files, report | none | Must/Should |

The Kernel is not a stage; it is called from three of them. Stage 5 asks its disjointness check before any `oneOf` is laid out (5.5). Stage 8 passes every relaxation and removal through its Widening check (3.5) and takes the loop bound from its keyword count (3.8). Stage 9 writes the Certificate (38.1) and, when `output.certify` is on, runs the Kernel's checker over every non-flagged document before the outputs are renamed into place (38.5). The fast path stays with jsonschema-rs: the Kernel's checker runs only for certification and conformance tests (29.3).

Every stage records its wall-clock time under the component name (27.8). A stage that raises an error not covered by a skip, fallback, or record-and-continue rule aborts the run (27.10).

### Training and evaluation flows

```mermaid
flowchart LR
    subgraph Trainer
        SPL[("Schema_Split")] --> SG["Synthetic_Generator<br/>train + val schemas"]
        SG --> FZ["Featurize Judgment_Calls<br/>(oracle upstream)"]
        UNL[("Unlabeled collections<br/>manifest")] --> WS["Labeling_Functions<br/>+ Dawid–Skene"]
        FZ --> FITLF["Fit LF thresholds (val)"] --> WS
        FZ --> DMT["Train Decision_Models (train)"]
        WS --> DMT
        DMT --> CAL["Calibrate (val)"]
        SG --> STC["Semantic_Type_Classifier"] --> CAL
        CAL --> THR["Fit Learned_Thresholds (val)"]
        SPL --> CIX["Build Corpus_Index (train)"]
        THR --> BND[("Model_Bundle<br/>atomic write")]
        CIX --> BND
    end
    subgraph Evaluation_Harness
        CORP[("SchemaStore + JSONSchemaBench")] --> SPLIT["Near-duplicate grouping + split"] --> SPL
        BND --> LEAK["Leakage check"]
        LEAK --> SYN["Synthetic round trip<br/>+ mutation negatives"]
        LEAK --> REAL["Real datasets<br/>k-fold CV"]
        SYN --> RUN["Run Inferrer + Baselines<br/>(sequential, timed)"]
        REAL --> RUN
        RUN --> MET["Metrics, bootstrap,<br/>studies, reports"]
    end
```

### Package layout

```
pyproject.toml, uv.lock
kernel/                  # Dafny source of the Kernel (Requirement 36); see Components, Kernel
  Json.dfy  Schema.dfy  Valid.dfy  Check.dfy  Naive.dfy  Widen.dfy  Disjoint.dfy
  Canon.dfy  Build.dfy  Regex.dfy  Api.dfy
verification/            # toolchain.toml, trusted.toml, mutations.toml, traceability.csv
scripts/verify.py        # verify | audit | trace (Requirement 39)
src/jsinfer/
  __init__.py            # public API: infer, infer_files, load_schema, emit_schema, certify
  cli.py                 # infer | explain | certify | list-techniques | list-thresholds | train | split | bench
  kernel/                # _generated/ (compiled from kernel/, committed, never edited),
                         # adapter.py (JSON and Schema_Model <-> Kernel values), certify.py, stamp.py,
                         # verified.json (written by scripts/verify.py; package data)
  config/                # run_config.py, registry.py, thresholds.py, resources.py
  core/                  # paths.py, jsonvalue.py, observations.py, views.py, stats.py,
                         # schema_model.py, provenance.py, report.py, determinism.py, sampling.py, workers.py, stdin.py
  io/                    # ingest.py, emit.py, load.py, validator.py, subschema.py, counterexample.py
  mdl/                   # codes.py (primitive codes), scorer.py (MDL_Scorer)
  decide/                # engine.py (DecisionEngine), relax.py (widening table)
  structure/             # analyzer.py, record_map.py, variants.py, field_groups.py,
                         # arrays.py, shared_defs.py
  deps/                  # presence.py, cooccurrence.py, tagged_unions.py, exclusions.py, keys.py
  values/                # inferrer.py, types.py, latent.py, formats.py, semantic.py,
                         # patterns.py (safe regex AST), induction.py (pattern induction), enums.py, bounds.py
  robust/                # outliers.py, versions.py
  corpus/                # normalize.py, index.py, advisor.py
  learn/                 # features.py (shared featurizers), decision_models.py, semantic_model.py, labeling_functions.py,
                         # label_model.py, synth.py, synth_values.py, mutations.py, labels.py, trainer.py, bundle.py
  pipeline/              # infer.py (orchestration), soundness.py, naive_merge.py, versions_out.py
  bench/                 # corpus_loader.py, splits.py, leakage.py, synthetic.py, real.py,
                         # baselines/{base,inferrer,naive,jsonoid,recg}.py, measure.py, metrics.py, bootstrap.py,
                         # studies.py, reporting.py, resume.py, runner.py
tests/
  unit/  property/  integration/  bench_smoke/  fixtures/  strategies.py
```

`learn/mutations.py` is shared by the Trainer (outlier and change-point threshold objectives) and the harness (Requirement 32). `learn/features.py` is the single feature implementation used by both the Trainer and the Inferrer (22.10).

### Per-segment inference walk

`Structure_Analyzer.analyze(view)` dispatches on the JSON types present in a view:

1. **Scalars** (rows of type null, boolean, integer, number, string) go to `Value_Inferrer.infer_scalar`.
2. **Objects:**
   1. Resolve Record-or-Map, and the hybrid partition if enabled.
   2. For a Record, resolve Closed-or-Open-Record.
   3. Generate candidate Variant groupings, select one, and resolve Merge-or-Split (all candidate Variants merge, or all stay separate; see Open Decisions).
   4. Detect a Discriminator. If one is selected, its value groups replace the Variant branches.
   5. For each final branch, recurse into the child views, then mine required/optional fields, Field_Groups, Co_Occurrence_Rules, and Exclusion_Rules.
3. **Arrays:** resolve Tuple-or-List, recurse into element views (filtered by position for Tuples), run the array grammar if enabled, and decide the item-count bounds.
4. **Mixed types:** if a view has a single object branch, all type-specific keywords coexist in one schema object, as in Naive_Merge. If a view has two or more object branches, the node becomes an `anyOf` with one branch per object branch plus one branch for the remaining types. A Closed_Enum among the scalars, beside arrays or objects, becomes an `anyOf` branch of its own, after any object branches and before the remaining types (see Open Decisions). A mixed node is always `anyOf`.

Flags raised by MDL exception encoding affect only the subtree of the flagged item, so one top-down pass is consistent. The one exception is the Discriminator search in step 2.4, which uses sibling values before the children's value-level flags are known. This approximation is documented.

## Components and Interfaces

Signatures are Python 3.11 with type hints. `JSON = None | bool | int | float | str | list["JSON"] | dict[str, "JSON"]`. `Ctx` is the per-run `InferenceContext`, which holds the config, registry, bundle, engine, RNG factory, report builder, and Validator.

### Public API and CLI (Requirement 27)

```python
def infer(documents: Iterable[JSON], config: RunConfiguration | None = None) -> InferenceResult: ...
def infer_files(paths: Sequence[os.PathLike], config: RunConfiguration | None = None) -> InferenceResult: ...
def load_schema(source: bytes | str | dict | bool) -> SchemaModel: ...            # Schema_Loader
def emit_schema(model: SchemaModel, *, inline_provenance: bool = False) -> bytes: ...

@dataclass(frozen=True)
class InferenceResult:
    schema: SchemaModel | None             # single schema (no change point accepted)
    provenance: ExplanationFile
    report: InferenceReport
    config: RunConfiguration               # effective
    document: dict | bool                  # emitted schema document (x-provenance iff output.inline_provenance)
    pointers: Mapping[ConstraintId, str]
    schema_bytes: bytes                    # canonical bytes of document
    explanation_bytes: bytes               # bytes of explanation.json
    versions: tuple[SchemaVersion, ...]    # Schema_Versions, when change points are accepted
    combined: SchemaModel | None           # anyOf over the versions (18.8)
    diffs: tuple[VersionDiff, ...]
    certificate: bytes                     # canonical certificate.json (38.1)
    def files(self) -> dict[str, bytes]: ...  # schema.json, explanation.json, report.json, effective-config.toml, certificate.json

def certify(certificate: os.PathLike | bytes, inputs: Sequence[os.PathLike], out_dir: os.PathLike, *,
            cross_check: bool = False, workers: int | None = None, max_rejections: int | None = None) -> CertifyResult: ...   # 38.2-38.4; raises CertifyError

class InferenceError(Exception):           # 27.13: carries the stage name and partial report
    stage: str; partial_report: InferenceReport
class NoDocumentsError(InferenceError): ...   # 1.8
class ConfigError(Exception): ...             # 27.11, 28.8, 28.9, 29.11 (raised before ingestion)
```

`infer()` writes the documents as JSONL lines, which the Ingestor parses and re-encodes canonically into the `DocumentStore` as for a `.jsonl` file (Open Decisions, In-memory documents), so the CLI and the API share every later stage. That makes 27.9 hold by construction. The pipeline's Schema_Emitter stage produces every output (`document`, `schema_bytes`, `provenance`), and `InferenceResult.files()` gives each output file's bytes, so the CLI writes them without recomputing anything. CLI commands (stdlib `argparse`):

| Command | Behavior | Requirements |
|---|---|---|
| `jsinfer infer INPUT... [-c FILE] [--set KEY=VALUE]... [--technique ID=on\|off]... [--out DIR]` | Full run. Writes outputs atomically: a temp directory under `--out`, renamed per file on success, deleted on failure | 27.1–27.3, 27.7, 27.10 |
| `jsinfer explain SCHEMA EXPLANATION POINTER` | Prints one Provenance_Record as plain text | 26.9, 26.12 |
| `jsinfer certify CERTIFICATE --input PATH... --out DIR [--cross-check] [--set workers=N]` | Re-checks a run's Certificate with the Ingestor, the adapter, and the Kernel only. Prints the counts and exits 0, or reports the cause and exits 4 | 38.2–38.4, 38.8 |
| `jsinfer list-techniques` | Prints registry entries; reads no data | 28.10 |
| `jsinfer list-thresholds [--bundle ID]` | Prints Learned_Thresholds and their values | 20.2 |
| `jsinfer train -c train.toml --out DIR` | Runs the Trainer. Prints a line with the seconds of each stage as it ends, the counts that drive cost, each omitted artifact and Learned_Threshold with its reason, and in the last line the Model_Bundle identifier. A schema that may not be trained on is a failed run, status 1 | 21 |
| `jsinfer split -c bench.toml` / `jsinfer bench {synthetic,real,ablation,robustness,versioning,calibration} -c bench.toml` | Evaluation_Harness | 30–35 |

Exit codes: 0 for success, 1 for an unrecoverable stage error or outputs that cannot be written, 2 for a configuration or usage error (including rejected input paths, 1.10, an unloadable Model_Bundle, an unusable `--out`, and every `explain` failure, 26.12), 3 for no valid documents (1.8), and 4 for a Certificate that does not check (38.3, 38.4). What a failed run leaves in `--out`, how `--set` and `--technique` values are read, and standard-input handling are in Open Decisions (CLI failed runs, CLI settings flags, Standard input). `python -m jsinfer` runs the same CLI (`jsinfer/__main__.py`).

### Ingestor (Requirement 1)

```python
@dataclass(frozen=True)
class DocOrigin:
    source: str              # path relative to the supplied directory, or the supplied file path
    line: int | None         # 1-based line for .jsonl/.ndjson
    element: int | None      # position under array unwrapping

class Ingestor:
    def __init__(self, opts: InputOptions, workers: int, chunk_size: int): ...
    def ingest(self, inputs: Sequence[Path]) -> IngestResult: ...
        # IngestResult(store: DocumentStore, origins: list[DocOrigin], errors: list[ParseError], skipped: int)

def parse_document(data: bytes) -> tuple[JSON, Literal["orjson", "stdlib"]]:
    """Strip one UTF-8 BOM. Try orjson. Fall back to stdlib json when orjson raises,
    or when the result contains an integral float with |x| >= 2**63 (lossy big int).
    The stdlib path decodes strict UTF-8 and uses parse_constant to reject NaN/±Infinity."""
```

- **Enumeration.** Input arguments are processed in order. A directory is walked with `os.walk(followlinks=False)`, and symlinked files are skipped. Relative paths are sorted by code point and extensions are compared after `casefold()`. Rejected supplied paths raise `ConfigError` before any document is ingested (1.10).
- **Line splitting.** `.jsonl`/`.ndjson` files are split on `\n`, with a trailing `\r` stripped. Blank lines (empty, or only spaces and tabs) are skipped without consuming an index.
- **Refused although well-formed (1.11).** Four kinds of document that RFC 8259 permits are parse failures, because no later component carries them exactly: a number literal that overflows a double (it would become an infinity, which has no JSON type for the Validator and no `Num` in the Kernel), a string with an unpaired surrogate (it cannot be written as UTF-8, and jsonschema-rs raises on one at the top level), an integer literal longer than the interpreter's integer conversion limit, and nesting deeper than 120 levels (the schema of nested objects takes two levels of JSON for each level of the documents, and jsonschema-rs compiles no schema nested deeper than 255). Decided 2026-12-11; the depth was 200 until 2026-12-15.
- **Repeated keys (1.4).** A key named more than once in one object keeps its last value, which is what orjson and the standard parser both return. Decided 2026-12-11.
- **Trailing commas.** The standard parser words and places a trailing comma differently before and after Python 3.13; the Ingestor reports it as `Illegal trailing comma before end of array` (or `object`) at the comma on every interpreter, so a recorded parse error does not depend on the interpreter version.
- **Error locations.** The error line comes from stdlib `JSONDecodeError.lineno` (offset by the record's starting line), or from the newline count before the offending byte for invalid UTF-8.
- **DocumentStore.** One `bytes` buffer of canonical re-serializations plus a numpy offsets array. It is memmapped to workers for flattening and validation, which keeps memory near the raw input size.

### Flattening and the ObservationStore

```python
def flatten_chunk(docs: Sequence[JSON], first_index: int) -> PartialStore: ...
def merge_partials(parts: Sequence[PartialStore]) -> ObservationStore: ...  # merged in chunk order
```

Chunks have a fixed size (Resource_Parameter `ingest.chunk_size`), independent of the worker count. Merging re-interns keys and scalar values with ids assigned in canonical sort order, so ids do not depend on chunking or document order.

### Structure_Analyzer (Requirements 4–8)

```python
class StructureAnalyzer:
    def analyze(self, view: View, ctx: Ctx) -> SchemaNode: ...
    def record_or_map(self, view: View, ctx: Ctx) -> RecordMapOutcome: ...           # 4.1, 4.5, 4.10, 4.11
    def closed_or_open(self, view: View, outcome: RecordMapOutcome, ctx: Ctx) -> bool: ...   # 4.7–4.9
    def variant_groupings(self, view: View, ctx: Ctx) -> list[Grouping]: ...         # 5.1, 5.7–5.9
    def merge_or_split(self, view: View, grouping: Grouping, ctx: Ctx) -> list[View]: ...    # 5.2, 5.3, 5.11
    def field_groups(self, variant: View, base: frozenset[str], ctx: Ctx) -> list[FieldGroup]: ...  # 6
    def tuple_or_list(self, view: View, ctx: Ctx) -> ArrayOutcome: ...               # 7.1–7.4, 7.9, 7.10
    def array_pattern(self, view: View, ctx: Ctx) -> ArrayPattern | None: ...        # 7.5–7.8

class SharedDefinitionPass:                                                          # 8
    def run(self, model: SchemaModel, views: ViewIndex, ctx: Ctx) -> SchemaModel: ...
```

Variant grouping techniques (`structure/variants.py`) all operate on the distinct Object_Signatures of a view, weighted by counts:

| Technique | Algorithm | Cut-offs |
|---|---|---|
| `variants.minhash_lsh` | MinHash of each key set, LSH with `params=(bands, perm // bands)`. Candidate pairs whose estimated Jaccard ≥ τ become graph edges, and connected components form the initial groups (`scipy.sparse.csgraph`). Groups are then merged greedily while total DL decreases. The merge candidates are the links of the maximum spanning forest of the LSH-retrieved pairs, weighted by estimated Jaccard (ties by signature pair). Each pass walks the links strongest first and merges the two groups a link joins when that lowers the exact DL of the grouping; passes repeat until one merges nothing. Groups that LSH never links stay separate: trying every pair of groups costs one scoring per pair per merge and is too slow when a strict τ leaves many components. With one band, the candidate pairs are those with equal sketches (datasketch's `MinHashLSH` needs two or more bands) | τ = `lsh.keyset_jaccard` (Learned_Threshold); perm and bands are Resource_Parameters |
| `variants.dbscan` | `DBSCAN(metric="precomputed")` on the Jaccard distance matrix of signatures (sets of `(key, type)` entries), with `sample_weight` = signature counts, so `dbscan.min_samples` counts objects | `dbscan.eps` (recorded as the cut-off), `dbscan.min_samples` (recorded in the grouping's details, since a cut-off holds one Learned_Threshold) |
| `variants.hdbscan` | `HDBSCAN(metric="precomputed")` on the same matrix, unweighted: scikit-learn's `HDBSCAN.fit` takes no `sample_weight`, so each distinct signature is one point and `hdbscan.min_cluster_size` counts signatures. Repeating signatures by count would make the matrix objects × objects | `hdbscan.min_cluster_size` (in signatures) |
| `variants.bernoulli_mixture` | In-house weighted EM for a Bernoulli mixture over key-presence bits, with k = 1…min(#signatures, `variants.max_components`) and BIC selection | BIC (5.2) |

Noise points from DBSCAN/HDBSCAN are grouped by signature, and each signature group joins the existing or new group with the lowest DL (5.9). DBSCAN and HDBSCAN are super-linear in the distinct signatures they cluster. When a Path has more signatures than `sample.dbscan` or `sample.hdbscan`, the Technique clusters a uniform sample of that many signatures drawn with `rng(technique, path)`; every unsampled signature takes the label of its nearest sampled signature (smallest Jaccard distance, ties to the first), so every object still lands in exactly one candidate Variant. The sample is recorded as sampled and total signatures (29.8, 26.4). Signatures are sorted canonically before clustering, so labels do not depend on document order. When `decide.mdl` is enabled, the MDL_Scorer picks among the groupings. Otherwise the registry priority order picks (5.11).

The **hybrid Record/Map partition** (4.5) sorts keys by descending object frequency (ties by name). It evaluates partitions where the top-j keys are Record fields, for j = 1…K−1, plus the partition "keys matching the induced Map-key Pattern versus the rest". The best partition replaces the Record-or-Map outcome only if it beats both pure encodings. Implementation notes: the top-j partitions (j = 1 … min(K−1, 64), the limit being the Resource_Parameter `hybrid.max_fields`; `cap_reached` in the entry's details when the limit cuts the series) are scored as their Naive_Merge encodings (fields under `properties` with `required`, the entries' values under `additionalProperties`); the Pattern partition takes the Pattern the Value_Inferrer induces over the Map entries of the best top-j partition (a side engine, no report entries; candidates scored as the partition's encoding with and without the Pattern), partitions every key by whether it matches, and is encoded under `patternProperties`; where the Pattern also matches keys that were fields, the sets change and the induction is made once more over the new entries, and there is no Pattern partition when either set is empty or no Pattern matches every entry key and no field. A Pattern partition with the field set of the best top-j partition takes that partition's place among the candidates. A Path with fewer than two observed keys has no partition and no `record_map_partition` entry. The MDL_Scorer codes an extra key matched by a `patternProperties` Pattern under that Pattern's string code (as under `propertyNames`), which is what makes the Pattern form cheaper than listing sparse keys. No partition is the Technique's own candidate at `record_map_partition`, scored as the better pure encoding, and a partition is offered only when strictly below it, so the selected candidate's description length is below both pure encodings whenever a partition is selected. The partitioned node (`record_map.partition_node`) lists the fields under `properties` (children inferred by the walk), `required` over the fields, the entries' values at the Map wildcard step (one child inferred from the union of the entries' views), and the Map part under `patternProperties` for the Pattern partition (the run's Value_Inferrer repeats and records the induction; 4.6) or `additionalProperties` for a top-j partition, whose entries admit no such Pattern (the Pattern partition would coincide with it and encode cheaper): the form is decided after the selection, by the induction recorded over the selected partition's entry keys, so with `values.pattern` disabled every partition takes the `additionalProperties` form. Closed-or-Open-Record runs on the partitioned Record in the `patternProperties` form only (4.7); its closed candidate charges, and its Document_Support counts, the keys under `properties` alone. The cost is up to `hybrid.max_fields` further scorings at each object Path. Since the Technique is enabled by default and requires `decide.mdl`, a Run_Configuration that disables `decide.mdl` disables it as well or is refused (28.8); `registry.requiring` names the Techniques that require another, and the fitting of `cooccur.min_confidence`, which runs without description length, switches them off with it. A partitioned Path has one object schema: Variants, Discriminators, Field_Groups, Co_Occurrence_Rules, and Exclusion_Rules do not run on it. Its `properties` and Map-part Constraints carry the partition decision (details `judgment: hybrid`, the partition label, fields, and Pattern); the Record-or-Map decision stays in the report as the replaced judgment, which Property 41 treats as producing no Constraint at a partitioned Path.

**Field groups** (6): `groups.fpgrowth_slim` runs an in-house FP-growth over the distinct non-base key sets (with counts). Krimp-style code-table selection accepts an itemset when total DL drops. As built: the itemsets come in the canonical order (descending support, descending size, code-point order), and the search keeps the supports of the best `fpgrowth.max_itemsets` found and does not look below the last of them, which leaves the result unchanged. A set of fields that always occur together has as many frequent subsets as it has subsets, so the search stops once more than 32,000 itemsets (or 16 times `fpgrowth.max_itemsets`, if that is more) are at or above that support, and returns the best of those found; the code table stops after 200,000 transaction covers. Both limits depend on the transactions only, and the decision entry says when one was reached. The code table covers a transaction with its larger itemsets first, then those of higher support, then in code-point order, and takes no accepted itemset out again. When the all-or-none filter excludes an accepted itemset, the code table is built a second time from the itemsets that no object breaks, because the excluded itemset kept its subsets out of the first table (a group x, y beside a field that every object with x and y holds would otherwise go unseen). The excluded itemsets of the first table are the ones reported. The Decision_Point arises where a Variant has two or more non-base fields: with no Field_Group Technique in effect its entry records the Fallback_Behavior, and with one in effect that retains nothing there is one alternative and no entry. With `decide.mdl` disabled the retained set is selected by priority (26.7). `groups.bmf` runs greedy MDL Boolean matrix factorization (tiling from distinct transactions, with k chosen by DL). Both outputs go through the all-or-none filter (6.7) and the disjointness filter (6.8), applied greedily by DL gain. Selection then compares ∅, the FP set, and the BMF set (6.2). As built (task 59): the matrix is the one of the distinct non-base key sets with their counts (`factorize` in `structure/field_groups.py`). A tile is a key set together with every object that holds all of its keys, so a factor covers no cell that is empty. The candidate tiles are the distinct key sets and what two of them have in common; of more than 64 distinct key sets, the 64 that most objects hold are read. The description length is `MDLScorer.factor_bits`: a factor costs `SUB(its keys, the keys of the matrix)` and `CAT(objects with it, objects without it)`, and each key costs `CAT(objects that hold it under no factor, objects that do not hold it)`; with no factor this is what the keys cost as optional properties. Each step adds the tile that lowers the length the most, and the search ends when none lowers it or after 200,000 looks at a tile. The key sets of the factors with two or more keys are the candidates, with the drop of their step as their gain. A candidate passes the all-or-none filter exactly when the same objects hold all of its fields. When the filter excludes a factor, the matrix is factored a second time with the parts of the candidate tiles that no object breaks, because the excluded tile covered the group inside it (the same case as for FP-growth); the excluded factors of the first run are the ones reported. A group of this Technique has no size limit and needs no minimum support. At the Decision_Point each Technique in effect offers the set it retains; a set both retain is offered once, by `groups.fpgrowth_slim`, which is first in the priority order, and the details of the entry hold under the id of each Technique what it found and the set it retained. With `decide.mdl` disabled the set of the first Technique that retains one is selected.

**Array grammar** (7.5) builds candidate grammars over element-kind sequences: `K*`, a fixed prefix plus `K*`, `(K1|K2)*`, a repeated group `(K1 K2…)*` found by a period check, and the exact tuple. The candidate with the lowest DL that matches every array wins. A prefix plus a single repeated kind maps to `prefixItems`, `items`, and `contains`. Anything else is recorded in `x-array-pattern`. As built (task 55): the step runs when the walk closes an array Path, after its element views are analyzed. A kind is the JSON type of an element, and at a List Path an object's Variant. A prefix plus a repeated kind is offered as a candidate against the schema of 7.2 to 7.4 at the `array_pattern` Decision_Point, which always compares description lengths and keeps the latter on a tie; `contains` names the JSON type of the repeated kind and is written when every array holds it. No candidate is offered when integer and number are both among the kinds, when a prefix position holds the type `contains` would name, when an array of the Path holds a flagged element, inside a recursive definition, or when the pattern is already the schema of the Path (one kind at a List, the exact tuple at a Tuple). A pattern that is not expressible is written as `x-array-pattern` (`pattern`, `form`, `kinds`, `prefix`, `repeat`) beside the schema of the Path, with a Provenance_Record of its own.

**Shared definitions** (8): subschemas get a canonical hash that ignores provenance. Equal hashes at two or more Paths are compared inlined versus extracted by model bits (data bits are identical). Object subschemas at different Paths that share a property name go through Merge-or-Split, with features computed from the union view. Prefix-related Path pairs produce a self-referencing definition. The merged subschema is inferred from the union of all recursion levels, and at the recursive relative step `analyze` emits a `$ref` instead of recursing. Definition names follow 8.5, with a default name of `def`. Implementation notes: a recursion candidate is a step `S` of one property, or one property's array elements, whose objects share a property name with the Path's; the levels' union is grouped by level (each Object_Signature to the level holding most of its objects) as the only candidate of a `variant_grouping` Decision_Point, and `merge_or_split` judges it. While the definition body is inferred from the union, the recursive step and the Path itself are `{}` placeholders that become `$ref` nodes once the walk ends, so scoring and validation during the walk see an accept-all subschema. The cross-Path merge of 8.3 considers object sites whose property-name sets overlap, taken in descending order of Jaccard overlap and then Path order, with no overlap cut-off (8.3, 20.1), up to the Resource_Parameter `shared_defs.max_merges` (default 16), runs before equivalence extraction (8.1), and definitions whose every `$ref` was replaced by a later merge are pruned. Extraction compares model bits on copies of the root that carry the definitions extracted so far, and considers subschemas of two or more keywords (bounded by the Resource_Parameters `shared_defs.max_sites`, default 64 per candidate, and `shared_defs.max_rounds`, default 32). A recursive definition whose top level is the schema root is moved under `$defs` like any other: the root becomes a `$ref` to that entry, and the recursive step refers to the same entry, so every reference has the form `#/$defs/<name>` (8.9) and no schema emits `{"$ref": "#"}`. Definition names are JSON-Pointer tokens (`~0`, `~1`) percent-encoded in the `$ref` fragment, and an empty property name is a trailing empty token. The cross-Path grouping Decision is built directly (a priority Decision with the one grouping, `technique` naming the origin `structure.recursion` or `structure.shared_defs`), since no grouping Technique chose it. The Trainer's oracle runs (22.10) keep `structure.shared_defs` and `structure.recursion` off: their Judgment_Calls cross Paths and carry no planted label, and a merge would move the per-Path calls off the source schema's Paths (`learn.trainer.CROSS_PATH_TECHNIQUES`). Property tests that read the emitted structure Path by Path (10, 12, 14, 18, 19, 20) run with those two Techniques off; Properties 3, 16, and 41 cover the `$defs` layout, and Property 41 gives a `$defs` body the logical Path of the first site referring to it. The Discriminator's remaining-types branch (Property 10) re-supports the Discriminator decision's record rather than taking its record from the Merge-or-Split outcome, which may be a merge when the Discriminator replaces one Variant. An empty fallback branch records its `properties` and `required` entries, and the `enum` inside a fallback's `not` carries the Discriminator's record. Provenance of a definition (26, Property 41): an extracted definition (8.1) is inferred once more from the union of its sites' views (every analyzed node keeps its view), so its records and their totals count every referencing site, and each `$ref` carries the extraction decision with the site's instances as Support; the sites' own records go with their subschemas, and so do the report entries their analysis recorded: every analyzed node keeps the range of decisions and rejected candidates its analysis produced (recording order, `ReportBuilder.mark`), and a replaced node's range is forgotten exactly (`ReportBuilder.forget_between`), never by Path, so entries of definitions inferred earlier or later under the same Path stay and the report describes the schema as emitted. The `shared_definition` entry names its sites (`sites` as pointers, `site_paths` rendered), and the cross-Path Merge-or-Split entries carry `origin` and `sites`; `DecisionEngine.resolve` takes such `details` from the caller. As built (46.1 to 46.5, 2026-12-20): `shared_definition` is resolved by description length whatever the state of `decide.mdl`, and equal lengths leave the subschema inline (tie rule `inline`). A round of extraction indexes the model again and replaces at most `shared_defs.max_sites` sites of a candidate; a definition that one `$ref` names in the end, because its other sites stood in copies of a larger subschema extracted afterwards, is put back inline and recorded as rejected. Where every Object_Signature of a union goes to one site or level, the candidate Variants Merge-or-Split judges are the sites themselves. Cross-Path merges are made pair by pair, and a definition made by an earlier merge is a site of later ones. The steps of a recursion are judged one after the other, each with the steps merged before it, so a tree through two properties is one definition; a body in which no reference came to stand is dropped with its report entries. Where the united levels of a recursion are a Map (Record-or-Map on them, and no Record/Map partition), no step is a position of the body, and the recursion is given up before the body is inferred: inferred and then dropped, the body's walk and the Path's own walk after it met the same question one level down, which doubled the work with every level of a map of maps. Beside values of other types a reference is one branch of an `anyOf`. Definitions carry provisional names (`def-1`, …) until `name_definitions`; a suffixed name that is another definition's own name is passed over. The list of analyzed nodes is kept only while one of the two Techniques is enabled. As built (46.6 to 46.10, 2026-12-20): `SharedDefinitionPass.run` ends the Structure_Analyzer stage of each segment (merges, extraction, names, the definitions inferred once more, the `shared_definition` entries), and both Techniques are on by default. The subschema inferred from the union of the sites' views becomes the body of an extracted definition, with its records and entries; the references the body held to other definitions are put back where they stood. The body stays as the first site inferred it where the union is itself a recursion or a reference of the body has no place in the fresh subschema. A body that is a dedicated branch or the fallback branch of a Tagged_Union holds the Discriminator's `const`, `enum` or `not`, which the Structure_Analyzer wrote and the walk over the union does not write again; it is put back on the fresh subschema with its record, as the values of the Discriminator in the objects of the union (so a definition two branches share names the values of both), and the body stays as it was where the fresh subschema has no such required property. The same holds of a definition made by a cross-Path merge. An extraction entry carries `definition`, `sites` (pointers of the `$ref`s after the pass) and `site_paths`; the cross-Path Merge-or-Split entries carry `origin` and `site_paths`. A Variant branch holds no entry range, so replacing a branch removes the entries of the nodes below it only. `kernel/certify.py` raises the interpreter's recursion limit while a chunk is checked (`CHECK_FRAMES`): a definition that refers to itself costs the compiled check more frames for each level of a document.

### Dependency_Miner (Requirements 9–12)

```python
class DependencyMiner:
    def presence(self, variant: View) -> Presence: ...                                # 9.1, 9.2 (bitsets per field)
    def cooccurrence(self, variant: View, p: Presence, groups: list[FieldGroup], ctx: Ctx) -> list[Rule]: ...  # 9.3–9.9
    def discriminator(self, view: View, variants: list[View], ctx: Ctx) -> TaggedUnion | None: ...  # 10
    def exclusions(self, view: View, groups: list[FieldGroup], branches: list[SchemaNode], ctx: Ctx) -> list[Exclusion]: ...  # 11
    def keys_refs_fds(self, model: SchemaModel, root: View, ctx: Ctx) -> list[Annotation]: ...  # 12 (as built: the root view; the pass indexes the Paths itself)
```

- **Co-occurrence.** Antecedent rows ⊆ consequent rows is tested with packed bitsets. The redundancy reduction of 9.5 works on the implication graph: required fields and Field_Group cliques are treated as given, and each strongly connected component collapses to a canonical cycle in code-point order. Edges implied transitively are dropped, which produces a canonical transitive reduction. Each candidate that passes the Support filter is its own Decision_Point, compared against the Variant subschema without it. A rule that every object satisfies changes only the model bits and the Record's presence terms, so each candidate is scored by exchanging those terms (`MDLScorer.presence_bits`), which equals full scoring. A candidate's Confidence is `(count(a) + 1) / (count(a) + 2)` (see Open Decisions).
- **Decision trees** (`rules.decision_trees`) are an in-house categorical tree with binary splits `P == v`, grown greedily while DL decreases and post-pruned when collapsing a split lowers DL (10.2). Each tree is limited by `trees.max_depth`, and only the top `trees.max_values` values of each feature are kept (Resource_Parameters). Value groups are the partition of a property's values induced by its retained splits. As built: a feature is a sibling property whose values are all scalars, and an object without it is in a category of its own. Growth takes at each leaf the split that lowers the `CAT` bits of the target classes most, while one lowers them at all; of splits that lower them equally, one on a property every object holds is taken before one on a property some objects lack, and then the smaller name (a field that is present exactly in the objects of one tag value splits as well as the tag does, and before this rule the tree took whichever name sorted first, so a tag was found or not by its name); pruning then goes bottom-up and keeps a split only when the tree with it, the cost of the split counted (`MDLScorer.tree_bits`), is shorter than the tree without it. One tree is trained per field that some but not all objects hold (the field itself is not a feature of its own tree) and one for Variant membership. A tested value is a group alone and the untested values of the property are one group. A candidate's description length is that of the objects under an `anyOf` of the Naive_Merge schemas of its value groups, each object assigned to its group. The `discriminator` Decision_Point is always resolved by description length (`always_mdl`), with ties to the smallest name; an entry is written where there is a candidate, and where the Technique is not in effect and a tree could have been trained the entry records the Fallback_Behavior. The search runs before the children of the Path are inferred, so it reads sibling values that a value-level flag raised below may later leave out. Whether the Discriminator's values are a Closed_Enum is asked of the Value_Inferrer over all objects of the Path in a context that records nothing; the judgment is in the branch records (`details.closed_enum`). The fallback branch is never closed and gets no Field_Groups or rules. The untested values of a Discriminator form one group, so a dedicated branch may carry a long `enum`. A value of the selected Discriminator that is flagged in its branch leaves the Discriminator required there, and the branch's `const` or `enum` names only the values a non-flagged member holds.
- **Exclusions.** Maximal sets of members that never co-occur are the maximal cliques of the never-co-occur graph (Bron–Kerbosch with pivoting, canonical order). Confidence is `1 − exp(−E)`, where E is the expected number of objects with two or more members under independence (11.2). "Already enforced" (11.3) is tested with the Validator on witness objects built from observed values. If no witness can be built, the rule is kept, which is redundant but sound. As built: the miner runs once per Record Path, after the dependencies of every branch and after the Tagged_Union branches are completed, over all objects of the Path. A member is present in an object that holds one of its fields; only the `exclusion.max_members` most frequent members take part and the search stops after `exclusion.max_cliques` maximal sets, and the decision entries say when a limit was reached. E is summed member by member without subtraction, so it is exactly 0 where at most one rate is not; `1 − exp(−E)` reaches 1 in floating point near E = 37. A witness is the first observed object of one member with the other member's fields added from the first observed object of that member, in both directions; a candidate one of whose pairs has no witness is kept. A rule is scored on the Record schema of the Path's objects: one `CAT` over (no member, member 1, …, member k) in place of one `CAT(present, absent)` per member (`MDLScorer.exclusion_bits`), plus the model bits of the `not` form. The `exclusion_rule` Decision_Point is `always_mdl` and `cutoff_selects`: where description length selects no rule, a candidate whose Confidence reaches `exclusion.min_confidence` is selected by that cut-off, recorded as a `priority` resolution whose cut-off names the threshold; the two lengths are in the entry's details (`description_lengths`), since a priority resolution compares no scores. The rules of a schema object share one `not` (`not_form`). Where the schema object admits other types than objects, the subschema under `not` names `"type": "object"` as well, because `required` holds of every value that is no object and the `not` would reject it. `branch_form_allowed` answers False until the Kernel's disjointness check is there (51), so the `oneOf` form (`exclusion_branches`) is built and tested but never emitted, and the rule's details give the reason. With the Technique not in effect, the entry records the Fallback_Behavior at each Path where two members are never held together.
- **Keys, references, and FDs.** These run after structure inference over the final logical Paths. Confidence is `1 − p_chance`, with p depending only on (n, d) so that 12.5 holds:
  - Key: `p = n!/nⁿ`, the chance that n draws from n equally likely values are all distinct.
  - FD: `p = 2^−(n−d)`, where each repeated determinant occurrence is a fair test.
  - Inclusion: `p = 2^−d_A`.

  The Learned_Thresholds calibrate the scale.

  As built (task 56): the pass is `deps/keys.py`. It mines a Path only when the Path has a subschema of its own (one that stands at no other Path; a `$ref` counts, and an annotation is then written beside it), so the Paths inside a Shared_Definition used at two sites or inside a recursive one are left out. The enclosing object of a dependency is the nearest one. The three Decision_Point kinds are selected by the Learned_Threshold alone (`cutoff_only` in the registry): a candidate at or above it is the one candidate offered, and one below it is recorded with the outcome `none`, its Confidence and the threshold. The three Learned_Thresholds are fitted to one objective, the F1 of the candidates found on one half of a validation collection against those that still hold on the other half. A candidate the other half cannot test (it holds no value at the Path, or no object with the determinant and the dependent) is left out: counted as holding, such candidates were five in six of the references on real validation schemas and the cut-off was fitted to 0.0. The number of examples stored with a fitted cut-off is the number of candidates tested.

### Value_Inferrer (Requirements 13–16)

```python
class ValueInferrer:
    def infer_scalar(self, view: View, ctx: Ctx) -> ScalarNode: ...
    def key_constraint(self, keys: KeyView, ctx: Ctx) -> Constraint | None: ...      # 4.4 propertyNames
    def decide_bound(self, q: np.ndarray, kw: BoundKeyword, ctx: Ctx) -> BoundDecision: ...  # 16.2, 16.7
```

Order at a scalar view:

1. `type` (13.1, 13.2), from the `type` Baseline_Rule, so its record names `baseline:type` (26.13).
2. String candidates from latent type (13.3), Format detection (13.4), the Semantic_Type_Classifier (13.5, 13.7), and Corpus_Advisor suggestions (24).
3. Withhold any candidate that rejects a non-flagged string (13.6).
4. MDL selection among the survivors (13.8, 24.7).
5. Closed-or-Open-Enum (15). The producer of the outcome is the Technique that served it, `values.enum_estimation` when description length decided, whatever the state of `decide.mdl`. The open candidate is the Path as it would be emitted open: the type, the selected Format or Pattern, and the bounds of step 7, which are found for it without being recorded (15.6). Both candidates carry the selected Format or Pattern.
6. Pattern induction, if there is no Format and the view is not a Closed_Enum (14).
7. Bounds, if the view is not a Closed_Enum (16).

The enum is decided after the string Constraint so that the open candidate is coded as in the Judgment-call table below. Coded by type alone, it lost to the closed candidate on every Path of long values each seen in two documents, dates and bounded numbers included (found in 21, decided 2026-12-11). Free text of that kind still closes: listing a literal once is shorter than coding it twice, and the Good–Turing charge is zero without singletons. Whether the MDL path needs a further charge is left to the M2 evaluation; the Decision_Model is the primary resolver.

Format checks run once per distinct value through cached validators `{"format": f}` with `validate_formats=True`. A `hostname` candidate also needs one satisfying string with two or more labels and a letter in the last one (13.10): single-label hostnames are ordinary words, and `1.5`, `1.2.3` and `192.168.0.1` satisfy the Format without being domain names, so they are no evidence of it. The rule rides in a spare bit of the cached verdict mask, so it costs nothing extra.

**Pattern induction** (`values/induction.py`) is FlashProfile-style. It is a module of its own because `values/patterns.py`, the safe regex AST, imports no other module and no regex engine.

- Each string is tokenized into atoms: maximal runs of `[0-9]`, `[a-z]`, `[A-Z]`, and single literal characters. Strings are grouped into profiles by atom-class sequence.
- Each profile yields sub-patterns at increasing generality: exact run lengths, then `{min,max}` ranges, then class widening (`[0-9]` or `[a-z]` → `[A-Za-z]` → `[0-9A-Za-z]`), then `+`.
- Profiles are merged greedily by smallest DL increase until at most `patterns.max_alternatives` remain.
- Every candidate is checked against all distinct values with the Validator (14.7). Induction stops at `patterns.attempt_budget` candidates (14.8).

As built, a **rung** is a class level (as observed, letters widened, letters and digits widened), a way of writing run lengths (exact, range, `+`), and a limit on the sub-patterns; `induce_at(strings, rung)` is a function of the set of strings alone, which is what Document_Support re-runs on the other folds. The rungs in order:

1. Exact lengths at the observed classes: one group per class sequence and vector of run lengths. While there are more groups than the limit, the two groups of one class sequence whose union costs least (its part of `M_re` plus its strings under the character code, minus the same for the two) are merged, their lengths becoming a range. The rung is taken with the limit `patterns.max_alternatives` and then with each smaller limit down to 1, so candidates of fewer sub-patterns compete too. It gives no Pattern for more than 64 groups (the merge is quadratic; the range rung covers such strings). The merge to a smaller limit goes on from the merge to the larger one, and the cost of a pair of groups is computed once, when one of the two is new (`induction.Merger`); the rungs of one set of strings share one merge, in `induce` and in each fold of `pattern_support`. The groups are those of a merge started again for each limit.
2. `{min,max}` ranges at each of the three class levels: one sub-pattern per class sequence at that level.
3. `+` at each of the three class levels.

A rung gives no Pattern when the strings have more class sequences at its level than its limit: literals are never generalized, so sub-patterns of different class sequences are merged only by the wider class levels. At a wider level neighbouring runs of one class are one run, so a string still splits in one way. A run longer than 1,000 is written `+`, to stay inside the fragment, and a string holding a lone surrogate has no Pattern. Candidates that print alike are evaluated once.

Selection (14.2) offers the retained, non-withheld candidates and the candidate "no Pattern", which holds the type and the length bounds the Path would get without a Pattern. The entry of the decision carries `step: pattern induction`, the number of candidates evaluated, the sample when one was drawn, and `attempt_budget_exhausted` when the budget ended the induction. With `values.pattern` not in effect the entry is the Fallback_Behavior with the indicator `values.pattern` (a Decision_Point may name the serving Technique whose step it is, `DecisionPoint.absent`); with no serving Technique in effect it is the kind's one fallback entry, naming the first of them. Re-induction in the soundness stage (`reinduce`) takes the candidate with the lowest description length over the strings alone, fewer sub-patterns and then the earlier rung on a tie, and has no "no Pattern" option: removal is the table's next row.

For the keys of a Map (4.4), `key_constraint` runs Format detection and then induction over the keys, each key counted once per object that holds it, and scores a candidate as the Map node with the Constraint under `propertyNames`, so the keys are coded under it.

Patterns are printed from a **safe regex AST**:

- Only the ASCII classes `[0-9]`, `[a-z]`, `[A-Z]`, `[A-Za-z]`, and `[0-9A-Za-z]` appear.
- Literals are escaped only when they are ECMA syntax characters (`^$\.*+?()[]{}|/`). Other characters, including non-ASCII ones, are emitted raw.
- Quantifiers apply only to ASCII classes or to `(?:…)` groups. A group under a quantifier holds something: jsonschema-rs does not compile `(?:)*` or `(?:(?:))+`, though Python `re` and `regress` do, so the constructor and the parser both refuse a repetition whose operand is built from empty concatenations alone (found by Property 24, 2026-12-11). A group with an empty alternative, `(?:|)*`, compiles everywhere and stays in the fragment. A repeated astral character is written `(?:😀){2}`, which behaves the same in UTF-16 and code-point engines.
- Every pattern is anchored as `^(?:alt1|…|altk)$(?!\n)`. Python's `$` also matches before a final newline, and the lookahead rules that out, so all three engines require a full-string match (14.4, 14.5). The default fancy-regex engine supports the lookahead.
- Adjacent atoms with overlapping classes are merged, so a string's decomposition under a pattern is unique. The MDL_Scorer computes pattern data bits with its own matcher.

The safe regex AST is the Pattern_Fragment of the requirements. The fragment's two size limits (a repetition count of at most 1,000 and groups nested at most 32 deep) are checked by the parser, so a Pattern beyond them counts as outside the fragment and is decided by the oracle. Its meaning is fixed by the Kernel's `Regex` module: `InLang` defines the language of an AST, and `Matches` decides it by derivatives (K10). The three engines are tested against that one reference (Property 24) instead of only against each other, so "they agree" also means "they agree on the right answer". The printer here and the parser in the adapter are inverse on the fragment (Property 62). Patterns from other sources (latent types, the Semantic_Type_Classifier mapping, corpus suggestions) that do not parse in the AST carry `details.pattern_fragment = false` in their Provenance_Record (14.5), and a corpus suggestion whose keyword is outside the Kernel_Fragment is rejected with reason `keyword` (24.5).

### Outlier_Detector and Version_Detector (Requirements 17–18)

```python
class OutlierDetector:
    def document_scores(self, store: ObservationStore, ctx: Ctx) -> dict[str, np.ndarray]: ...   # 17.1
    def flags_from_scores(self, scores: dict[str, np.ndarray], ctx: Ctx) -> FlagSet: ...
    # 17.2/17.3 run inside DecisionEngine through exception-bearing candidates

class VersionDetector:
    def ordering(self, store: ObservationStore, opts: InputOptions, ctx: Ctx) -> Ordering: ...  # 18.2–18.4, 18.11
    def segment(self, store: ObservationStore, order: Ordering, ctx: Ctx) -> Segmentation: ...  # 18.1, 18.5
```

**Document features** for IF and LOF:

- Raw key-path presence and type bits hashed into `outliers.hash_dims` buckets with BLAKE2b.
- Size, depth, key count, and array count.
- Mean and maximum type rarity, `−log2 P(type | path)`.
- Maximum robust z-score (median/MAD) of numbers and string lengths.

Rows are sorted canonically before fitting, which makes the fit independent of document order. IF uses `random_state` from the seed stream. LOF uses `novelty=True` and is fitted on a sample when the document count exceeds `sample.lof`. Anomaly scores are `−score_samples(X)`.

**As built (task 48).** The module is `robust/outliers.py`. The counts and z-scores enter the features as `log2(1 + x)`. The Learned_Thresholds are `iforest.score`, `lof.score` and `lof.n_neighbors`, fitted on the objective "F1 of flagging the corrupt documents": each validation collection gets one Negative_Document of the Mutation_Operators for every ten of its own, at seeded places, and the injected indices are the truth; `lof.n_neighbors` is fitted first, over the sizes 5, 10, 20, 35 and 50 and the ends of its range, each judged at its best `lof.score`. The `document_outlier` entry at `$` is a `priority` resolution with the flagged count and, per Technique, its threshold and sample; with neither Technique in effect it is the engine's fallback entry.

**Value and form exceptions (17.2, 17.3), as built.** The walk builds candidates that reject rows in four places, each only while `robust.mdl_exceptions` is in effect, at a view of one column, and for at most the share `exceptions.max_share` of the values decided over:

- *Type* (before anything else at a Path with two or more kinds of value): widening against flagging the values of one kind, both scored as Naive_Merge schemas. Integers and numbers are one kind.
- *Format or Latent_Type* (`string_constraint`): a candidate that fails some strings is offered as rejecting them, beside the candidates that fail none, or beside no Constraint.
- *Bound* (`bound`, numbers only): the ladder without the most extreme distinct value. It is offered only when it is shorter than every limit of the ladder, those Document_Support withholds included; otherwise a withheld limit would hand the decision to the candidate that discards the document.
- *Structural form* (at a Record Path, before the hybrid partition and Variant grouping): for the rarest Object_Signatures, at most `exceptions.max_forms`, flagging the form's objects against keeping them, where keeping is the cheaper of a Variant of its own and one schema for all. After a flag the Record-or-Map decision is made again on the remaining objects.

The type and form steps are `value_exception` decisions with `details.step`. The rows of a selected candidate become Flagged_Items at once, each with one report entry (document, Path, pointer, `robust.mdl_exceptions` with the two description lengths, the loosened keywords or the Variant), and the rest of the Path is decided without them. A view is stale only when a later flag removes one of its own rows (the row, its document, or an ancestor); `View.refreshed()` gives the view without them. Worker units return the flags they raised. `exceptions.max_share` is not in the requirements: description length alone sets aside whatever is too rare to pay for its own schema, which depends on the count of such values and not on their share (three arrays among twenty values were flagged without it). A flagged member's key is still held by its object (9.2): the presence statistics count it, so flagging a value changes no `required`, Object_Signature or presence rule, and only the value leaves the values of its Path. A decision that is tried and not kept (the Closed_Enum judgment of a Discriminator, the open bounds of an enum candidate, the Pattern of a partition's entry keys) is made in a context whose report is thrown away, and no candidate that rejects rows is built there; the walk ends by checking that the Flagged_Documents are the documents the report's outlier entries name.

**Abandonment (17.9), as built.** When the score Techniques would flag every document, none is flagged, and no exception candidate is offered in the walk that follows, so that the run keeps no Flagged_Item. Otherwise, after the walk, when the Flagged_Documents (flagged, or holding a flagged value) are every document, every flag and the walk's report entries are discarded and the schema is inferred again with no rejecting candidate. The report's `outliers` section then holds `abandoned` and `discarded`. After emission, each flagged whole document is validated against the emitted schema and the failing keyword locations are its `loosened` list.

**Change points** use PELT (ruptures) with a custom Bernoulli cost. Each segment pays the KT code length of its feature bits, so the criterion is MDL plus a learned per-change penalty `changepoint.penalty` and minimum segment length `changepoint.min_segment`. When the document count exceeds `sample.changepoint`, PELT runs on a seeded sample (kept in Ordering_Key order). Each boundary is then refined by a linear scan between the neighboring sampled documents. Dates are compared after normalizing to UTC, with `date` values read as midnight UTC.

**Version outputs** (`pipeline/versions_out.py`). Each Schema_Version is emitted as its own file with `$schema` at its root. To build the combined schema, each version's root is placed under the combined `anyOf` without `$schema`. Its `$defs` entries are hoisted to the combined root with a `v<i>-` name prefix, and its `$ref`s are rewritten to match. Diffs compare (logical Path, keyword) → value maps between consecutive versions.

### MDL_Scorer (Requirement 19)

```python
@dataclass(frozen=True)
class Score:
    model_bits: float; data_bits: float; exception_bits: float
    n_rejected: int; n_scored: int
    @property
    def total(self) -> float: return math.fsum((self.model_bits, self.data_bits))

class MDLScorer:
    def score(self, node: SchemaNode, view: View) -> Score: ...
    def model_bits(self, node: SchemaNode) -> float: ...
    def data_bits(self, node: SchemaNode, view: View) -> tuple[float, float, int]: ...  # data, exceptions, n_rejected
```

As built (task 19), `score` and `data_bits` also take `root=` and `assignments=`, `presence_bits` takes `properties=`, and an empty schema object `{}` at a child position of a candidate stands for the Naive_Merge schema of the Observations there (local scoring); the fixed numbers of the encoding are listed in `mdl.scorer.ENCODING_CONSTANTS` with their source.

The scorer works on per-view statistics such as type counts, value-id histograms, length histograms, and presence bitsets. Per-distinct-value costs are multiplied by counts and summed with `math.fsum`, so results are bit-identical for any multiset order. The encoding is specified in Key Algorithms.

### DecisionEngine

```python
@dataclass(frozen=True)
class Candidate:
    technique: str                 # producing Technique id
    order_key: tuple               # documented candidate order (19.4)
    node: SchemaNode               # partial schema expressing the outcome
    outcome: Any                   # e.g. "record" | "map", grouping id, bound value
    rejects: RowSet = EMPTY        # rows it would reject (exception candidates)
    withheld: Mapping | None = None  # Document_Support facts when the rule refutes it (4.12, 14.9, 15.9, 16.9)

class DecisionEngine:
    def resolve(self, dp: DecisionPoint, candidates: Sequence[Candidate], view: View,
                features: Callable[[], np.ndarray] | None = None) -> Resolution: ...
```

The resolution order is:

1. If an enabled Decision_Model technique serves the Decision_Point kind, use it. The Model_Bundle selects the model as follows: when `decide.weak_supervision` is enabled and a WS-trained model exists, use it. Otherwise use the synthetic-only model (23.8, 23.9). If no model exists for the kind, record the substitution and fall through (22.14).
2. If `decide.mdl` is enabled, use argmin DL. Ties go to fewer model bits, then registry priority, then `order_key` (19.3, 19.4, 28.6).
3. If enabled techniques produced candidates, use registry priority (19.7, 28.7).
4. Otherwise apply the Decision_Point's Fallback_Behavior (28.4).

A winner chosen by step 1 or step 3 then goes through the exception check described below (17.2, 17.3). This includes a step 1 winner chosen in bits between the two classes after equal probabilities. Step 3 selects a widening candidate when one is offered (a Technique's before one the analyzer offers itself, which has no Technique and ranks last), so the check always has a widening winner to compare with.

A `DecisionPointSpec` can declare a tie rule that a requirement mandates, and the engine applies it before the generic 19.4 chain:

| Decision_Point | DL tie goes to | Req |
|---|---|---|
| Record-or-Map | Record | 4.10 |
| Tuple-or-List | List | 7.10 |
| Array pattern | the schema of 7.2–7.4 | 7.8 |
| Pattern selection | no Pattern, then fewer sub-patterns | 14.2 |
| Closed-or-Open-Enum | open | 15.6 |
| Bounds | the candidate nearest the observed extreme | 16.7 |
| MDL exceptions | widening | 17.2, 17.3 |

Candidates with `rejects ≠ ∅` are offered only when `robust.mdl_exceptions` is enabled. If such a candidate wins, the rejected rows become Flagged_Items (17.2, 17.3). Ties favor the widening candidate.

Candidates with `withheld` set (Document_Support, `decide/support.py`) take part in no step, as if the Technique had not produced them, and the decision's `details["withheld"]` lists each with its label and facts in canonical order. A withheld Judgment_Call candidate removes one of the Decision_Model's classes, so step 1 is skipped at a point with a withheld candidate and steps 2–4 resolve it among the rest; the model's one-candidate-per-class check stays intact. See "Document_Support" under Key Algorithms.

Exception encoding does not depend on `decide.mdl` (17.2, 17.3). When the MDL step runs, exception-bearing candidates compete in its pool as above. When step 1 or step 3 selects a widening winner W and eligible exception-bearing candidates exist, the engine runs an exception check: the best exception-bearing candidate E (lowest DL; ties by the mandated tie rule, fewer model bits, then canonical order) replaces W only when `DL(E) < DL(W)`, so ties go to widening. This is the MDL step's rule restricted to W plus the exception-bearing candidates. W and each exception-bearing candidate are scored by their precomputed score or `MDLScorer.score(node, view)`.

- If E wins, the method is `mdl`. The resolution lists W and the exception-bearing candidates with DL scores, Confidence is the MDL posterior over that set, the cut-off is "MDL comparison" with those scores, and the rejected rows become Flagged_Items. Any fallback indicator from the earlier step is kept (the Decision_Model's, or `decide.mdl` "disabled" for priority among two or more candidates).
- If W survives, the earlier step's method, Confidence, and cut-off stand, and the compared description lengths go in the decision's details.

Step 4 runs no exception check: when no serving Technique can act, the Fallback_Behavior applies to every candidate, exception-bearing ones included (28.4). Keeping the check outside the MDL step keeps the ablations of `decide.mdl` and `robust.mdl_exceptions` independent.

MDL Confidence is the normalized code-length posterior `2^−DL(c) / Σ 2^−DL(c')`. Decision_Model Confidence is the calibrated probability (22.12). The engine writes the method, all candidates with scores, the cut-off source and value (20.7), and any fallback indicator (26.3, 26.10, 28.12). Each cut-off source is one of 20.1's: "MDL comparison" with the compared DLs; "Decision_Model comparison" with the calibrated probabilities of the compared outcomes and the Decision_Model artifact (`dm.<kind>.synthetic` or `dm.<kind>.weak`); a model-selection criterion name with its scores; or a Learned_Threshold name with its value. When a Decision_Model gives equal probabilities and MDL breaks the tie, the source is "MDL comparison" with the tied outcomes' scores (22.12, 20.7). A constant Fallback_Behavior, or a priority selection with no Learned_Threshold applied, records that no cut-off was applied (20.7).

### Decision_Models and Semantic_Type_Classifier (Requirements 21–22)

```python
class DecisionModel:                        # wraps a calibrated sklearn classifier
    kind: JudgmentKind; trained_with: Literal["synthetic", "synthetic+weak"]
    feature_version: str
    def predict_proba(self, x: np.ndarray) -> np.ndarray: ...   # columns ordered by kind.classes

def featurize(kind: JudgmentKind, view: View, candidates: Sequence[Candidate], ctx: Ctx) -> np.ndarray: ...

class SemanticTypeClassifier:
    def predict(self, view: View, name: str | None, parent: str | None) -> tuple[str, float]: ...
    mapping: Mapping[str, FormatOrPattern | None]   # semantic type → Format or Pattern (13.5)
```

Features per Judgment_Call kind (`learn/features.py`, versioned) are listed below. Every kind also includes the MDL difference between its two outcomes, normalized by `n_scored`, and hashed name tokens for the field and its parent.

| Kind | Features |
|---|---|
| Record-or-Map | n objects; distinct keys; keys/object mean and std; key-frequency entropy; singleton-key fraction f1/#keys; Chao1(keys)/#keys; fraction of keys matching integer, UUID, date, or hex patterns; key length mean and std; value-type entropy across keys; mean pairwise key-set Jaccard (seeded sample of pairs) |
| Closed-or-Open-Record | n objects; #keys; f1 and f2 of key occurrences; Good–Turing unseen-key mass; mean optional-key presence; depth; key-set stability between the first and second halves in canonical order |
| Tuple-or-List | length mean, std, and distinct-length ratio; modal-length share; per-position type entropy minus pooled type entropy; distinct element kinds; maximum length |
| Closed-or-Open-Enum | the six statistics of 15.1; S_obs/n; Chao1/S_obs; value JSON type; mean string length; fraction of values that look like identifiers |
| Merge-or-Split | number of candidate groups; min, mean, and max pairwise key-set Jaccard; type agreement on shared keys; group-size entropy; presence of a scalar field whose value predicts the group (max mutual information) |

The module's docstring defines every feature, its value for a zero denominator included. Four definitions settle what the table leaves open. The two halves behind the key-set stability are the even and the odd ranks of the objects sorted by key set; a plain cut of the sorted list would compare different key sets by construction. The mutual information counts only objects whose value another object has too, weighted by their share, so that an identifier predicts no group. The name features are counts of the tokens of the Path's last key step and of the one before it, in 16 buckets each. Entropies are in bits, with integers counted as numbers. The candidate for the outcome Split carries the candidate Variant of each object, since the view alone does not tell it. `feature_spec()` is `{"version", "entries"}`, with one registered entry per featurizer, and the analyzers hand `featurize` to the DecisionEngine as a callable, so nothing is computed while no Decision_Model is in effect.

The model is `HistGradientBoostingClassifier(random_state=seed, early_stopping=False)`, calibrated with `CalibratedClassifierCV(FrozenEstimator(m), method="sigmoid")` on validation examples (21.4), in one fold that holds them all: the model is frozen, so folds would change nothing but ask for five examples of each class. A calibrated model that gives every validation example the same class is omitted (22.11): its answer does not depend on the data, so the MDL comparison decides instead. Inside workers, `threadpoolctl` limits OpenMP to one thread for determinism. The Semantic_Type_Classifier is a multiclass HGB over Sherlock-style aggregate features of a seeded value sample (character-class fractions, length statistics, distinct ratio, parse rates for int/float/date, per-Format satisfaction rates, character entropy) plus hashed name and parent tokens. Its classes are the ten Formats, a documented set of Pattern-mapped types (country code, currency, E.164 phone, language tag, hex color, semver), and `none`.

As built (task 57): the featurizer is `semantic_features` in `learn/features.py`, with its own version and the entry `semantic` in `feature_spec()`; it gives 66 features over a sample of at most 1,000 strings, a constant of the featurizer. The Model_Bundle holds the classifier as two artifacts, the model (`values.semantic.SemanticModel`) and the mapping of its classes, and a run reads the mapping of its bundle. The model's classes are the semantic types the training split has. It is not calibrated with `CalibratedClassifierCV`, which takes its classes from the validation labels and fails when the validation split lacks one of the model's: the model holds one sigmoid per class, fitted one against the rest on the validation rows by Platt's method, and divides each row by its sum. Training, calibration and metrics are in `learn/semantic_model.py`. `semantic.min_probability` is fitted on what the calibrated classifier would emit for the fields of the validation-split collections, and is omitted when the classifier is right for none of them. In the Value_Inferrer the classifier is one more source of string candidates, after Format detection; a Constraint both offer stays the candidate of Format detection. A prediction that gives no candidate is a `rejected` entry of kind `semantic_type` in the report. The Technique is in effect when the bundle holds the threshold, the model and the mapping, looked at in that order. The shipped bundles hold none of the three.

### Corpus_Advisor (Requirements 24–25)

```python
def normalize_name(name: str) -> tuple[str, ...]: ...     # 24.2: split on _, -, lower/digit→upper; casefold

class CorpusIndex:                                         # stored in the Model_Bundle
    def lookup(self, name: tuple[str, ...], parent: tuple[str, ...] | None) -> list[Suggestion]: ...
    def cf_scores(self, siblings: Sequence[tuple[str, ...]]) -> list[Suggestion]: ...
    def nearest(self, paths: frozenset[str], k_next: int, exclude: frozenset[str]) -> list[Neighbor]: ...

class CorpusAdvisor:
    def suggest(self, view: View, ctx: Ctx) -> list[Candidate]: ...                   # 24.3–24.9
    def nearest_known(self, model: SchemaModel, ctx: Ctx) -> NearestReport: ...       # 25
```

The index is a SQLite file holding counts per (name), (parent, name), and (name, constraint), plus a table of normalized Path sets. MinHash signatures are computed from those Path sets at load time with hash functions seeded from the Run_Configuration seed (25.1). The bundle can carry a signature cache for the default seed, which is used only when the run seed matches. Suggestible keywords are `format`, `pattern`, `enum`, `minimum`, `maximum`, `minLength`, and `maxLength`. CF scores are a noisy-OR over `P(constraint | sibling name)` estimated from the training-split co-occurrence counts. The harness passes `corpus.exclude_ids` to filter held-out groups (30.6).

**Name-based suggestions as built (24.1 to 24.9).** The code is in `corpus/index.py` and `corpus/advisor.py`.

- The index file has three tables, each with a row per schema identifier, so that a reader can leave out the schemas of `corpus.exclude_ids`: `schemas(schema_id, source)`, `fields(name, parent, schema_id, definitions)`, and `constraints(name, parent, schema_id, keyword, value, definitions)`. A name is stored as the JSON list of its tokens and a Constraint value as canonical JSON text. An `enum` is stored with its values deduplicated and in canonical value order. The Path sets are in `corpus/paths.jsonl`, not in a table.
- A field definition is an entry under `properties` at any depth. Its parent-key context is the nearest enclosing property, through `items` and the combinators. A `$ref` is not followed, and a definition below `$defs` keeps the context of the place `$defs` stands in, which is none at the top of the schema.
- `CorpusIndex.lookup(name, parent, exclude)` takes the definitions whose context equals the Path's when at least one is left after exclusion, and every definition of the name otherwise. A Path with no object-key step before its last has the context "none", which matches the definitions at the top of a schema.
- `CorpusAdvisor.accepted(view, ctx)` returns the suggestions that meet the five conditions and lists the others as rejected with the first condition that fails. A container value counts as rejected for a suggested `enum`. A Constraint the Validator cannot compile counts as rejecting every value.
- An accepted `format` or `pattern` is one more source of the `string_constraint` Decision_Point. That kind is always resolved by description length (28.7), so a suggested Format competes in bits whatever the state of `decide.mdl`. Every other accepted suggestion is resolved at the `suggestion` Decision_Point after the bounds: its alternatives are the other suggestions of the keyword and the Constraint of that keyword the Path has already, which enters as the analyzer's own candidate. A suggested `enum` also competes with the Path's `const`, and replaces it when selected. With `decide.mdl` off the suggestion is selected, since a Technique's candidate goes before the analyzer's own. A suggestion equal to the Constraint the Path has is not a second candidate.
- A suggested `maxLength` or `minLength` can stand beside a suggested or detected Format. The rule that keeps length bounds away from a Format covers the Value_Inferrer's own bounds only.
- `corpus.name_suggest` reads `corpus.suggest_min_confidence` at `suggestion` and nothing at `string_constraint`. Thresholds are checked before artifacts, so a run on a Model_Bundle with neither records two substitutions for the Technique: the Corpus_Index at `string_constraint` and the Learned_Threshold at `suggestion`. A bundle with the threshold and no index records the index once for each of the two kinds.
- The objective of `corpus.suggest_min_confidence` is fitted in the Trainer's threshold stage, which hands the training-split index to the builder. An example is a field of a validation-split collection that ends in an object-key step. Its candidates are the suggestions that meet conditions 2 to 5, and its truth is the suggestible Constraints its source schema declares at the field. `fit_thresholds` called without an index omits the threshold for want of examples.

**Collaborative-filtering suggestions as built (24.4, task 58).**

- The index file has two more tables, keyed by schema identifier like the others: `siblings(sibling, schema_id, definitions)` and `sibling_constraints(sibling, schema_id, keyword, value, definitions)`; its `user_version` is 2. The siblings of a field definition are the other entries of the `properties` it is written in. For a normalized name, the first table counts the definitions that have a sibling of that name, and the second how many of those declare each Constraint. A definition counts once for a name, however many of its siblings have it, and never for itself; its own name counts only where another entry of the same `properties` normalizes to it. The entries of two `properties` are not siblings, also where both describe one object under `allOf`.
- `CorpusIndex.cf_scores(siblings, exclude)` takes the distinct normalized names. `P(c | s)` is the share of the definitions beside `s`, in the schemas that are not excluded, which declare `c`, and the score is `1 − Π(1 − P(c | sᵢ))` over the names with a definition beside them. The product is computed in exact fractions and rounded once, so one sibling gives exactly its share. The `declaring` and `definitions` of such a suggestion are the counts summed over the names. Suggestions of both kinds are now ranked by their Confidence as a float, then by keyword rank and value.
- In a run, the siblings of a field are the other members of the non-flagged objects that hold a value of the view (`corpus.advisor.sibling_keys`). This is narrower than every field observed at the parent object Path: a field that never occurs in one object with the field is no sibling, and below a Path split into Variants each Variant has its own. The field's own name takes no part, and a member whose key normalizes to the field's name is a sibling like any other. The members are read once per set of parent objects, so the fields every object holds share one reading.
- A Constraint both Techniques suggest is kept once: the higher Confidence, and at equal Confidence the suggestion of the Technique first in the serving order of `suggestion`, which is `corpus.name_suggest`. What is emitted or listed as rejected names the Technique whose suggestion was kept.
- `corpus.suggest_min_confidence` is the one cut-off of both Techniques. A Learned_Threshold names the Technique it is registered for and those it is shared with (`ThresholdSpec.shared_with`); each reader that lacks it gets its own substitution. The Trainer fits it on the suggestions of the suggesting Techniques its configuration enables, merged as in a run, and omits it only when both are off. A validation example takes its siblings from the objects of the collection that hold the field.
- `corpus.cf_suggest` needs the sibling tables. A Corpus_Index written before them serves the names and is `missing` for this Technique alone, under the artifact name `corpus.index`. The shipped Model_Bundles hold no index, so a default run records the same substitutions for this Technique as for `corpus.name_suggest`.
- Measured on 2,000 training-split schemas of the local copy of the real corpus: the two sibling tables hold 39,313 and 43,815 rows, beside 43,323 and 6,319 rows of the tables by name, and the sibling name with the most distinct Constraints (`name`) has 359. There is no cap on the suggestions of a Path. Each one below the Learned_Threshold is listed as rejected (24.6), so with such an index a field with common siblings can have some hundreds of entries in the report.

**The nearest known schema as built (25.1 to 25.7).**

- `PathSetIndex` in `corpus/index.py` holds one MinHash signature per schema of `corpus/paths.jsonl` (datasketch, `minhash.perm` permutations, a seed drawn from the run's seed for this use) and an LSH table per band, keyed by the bytes of the band's hash values. A candidate shares the bucket of at least one band with the query. `CorpusIndex.nearest(paths, k_next, exclude, perm=, bands=, seed=)` builds it once per (permutations, bands, seed, exclusion) from the schemas that are not excluded.
- The signatures are computed when the lookup first runs, which takes about 0.4 s for 2,000 schemas of 300 Paths each. The optional cache `corpus/minhash.seed-0.npz` is not written or read.
- Every normalized Path set holds the root `$`, so two schemas always share a Path and no retrieved candidate has similarity 0. `not_found` therefore means that LSH retrieved no schema. The Path set of an inferred schema is never empty.
- `CorpusAdvisor.nearest_known(model, ctx)` is called at the end of the Schema_Emitter stage, once, for the emitted schema. It writes one entry of kind `schema` to the `nearest` section: `status`, and for `found` and `not_found` the number of indexed schemas and of Paths of the inferred schema; for `found` also `nearest` (`id`, `source`, `similarity`, `shared`, `only_inferred`, `only_nearest`) and `next` (`id`, `source`, `similarity` each). The identifier is the schema's identifier in the Schema_Corpus, and ties are ranked by it.
- There is a fifth status, `missing_index`, for a Model_Bundle without a usable Corpus_Index or without its file of Path sets. The entry names the artifact and the reason, and the substitution is recorded with the fallback "no nearest known schema is looked up". The Technique serves no Decision_Point, so the substitution has the kind `nearest`, which `Substitution` accepts beside the Decision_Point kinds, and it is recorded when the lookup runs, not at the start of the run.
- Schema_Versions are not produced yet. `nearest_known` takes the position of a version and writes it into the entry, for the task that builds them.

### Schema_Emitter and Schema_Loader (Requirement 2, 26)

```python
class SchemaEmitter:
    def layout(self, model: SchemaModel) -> tuple[dict, dict[ConstraintId, str]]: ...   # JSON + pointer map
    def dumps(self, doc: dict) -> bytes: ...                     # canonical bytes
    def explanation(self, model: SchemaModel, pointers: dict[ConstraintId, str]) -> bytes: ...

class SchemaLoader:
    def load(self, source: bytes | str | dict | bool) -> SchemaModel: ...  # raises SchemaLoadError(check, line, col)
```

**Canonical output.** Keywords appear in a fixed rank order: `$schema`, `$id`, `$ref`, annotations, `type`, `enum`, `const`, `format`, `pattern`, numeric bounds, `properties`, `patternProperties`, `additionalProperties`, `propertyNames`, `required`, `dependentRequired`, object bounds, `prefixItems`, `items`, `contains`, array bounds, `uniqueItems`, `anyOf`, `oneOf`, `allOf`, `not`, `if`/`then`/`else`, `$defs`, `x-*` sorted, and `x-provenance` last.

- `properties`, `patternProperties`, `$defs`, and `dependentRequired` keys are in code-point order, and so are `required` and `dependentRequired` values.
- `type` follows the order null, boolean, integer, number, string, array, object. `enum` follows canonical value order: type rank, then value, with all numbers taken as one type and ordered by Number_Value (`0.5, 1, 1.5, 2`), and containers ordered by their canonical bytes.
- Bytes are `json.dumps(doc, indent=2, ensure_ascii=False, allow_nan=False) + "\n"` in UTF-8. The stdlib encoder handles big integers and is the only encoder used for schemas and explanation files, so output is byte-stable (2.3, 26.8).
- Integral floats are canonicalized to `int` before layout.

**Loader.** The loader parses with `parse_document` and checks the root kind. It picks the dialect from `$schema`, normalizing http/https and a trailing `#`, and falls back to 2020-12 with `dialect_assumed=True` (2.11). It then meta-validates with `jsonschema_rs.meta.validate` (2.12).

Draft translation (2.5) is a rewrite pass that records a pointer-rewrite map: `definitions`→`$defs`, array-form `items`→`prefixItems`, and so on. Every local `$ref` is rewritten through this map, so refs into renamed locations still resolve. Keywords adjacent to `$ref` in drafts 04–07 are dropped and recorded as ignored. Unsupported constructs are recorded with their pointers, and the model is marked partially supported (2.6). Annotations and `x-*` keywords are kept (2.10).

**Decisions of 2026-12-11 (2.5, 2.7, 2.9).** Four points the first implementation raised were decided as follows. (1) Draft-04 `integer` excludes a number written with a zero fraction and draft 2020-12 has no keyword for that meaning, so the emitted form of a draft-04 schema accepts `1.0` where the original rejects it; the loader lists each such `type` keyword in `SchemaModel.approximated`, and 2.9 excludes those documents. (2) In a schema of an older draft, a keyword or a Format that a later draft introduced is discarded and recorded as ignored, because the declared draft gives it no effect; annotation keywords and `$defs` are kept. The table of Formats per draft follows what the Validator asserts under each draft. (3) `definitions` becomes `$defs` under every dialect, the assumed one included, and references into it are rewritten; an entry whose name `$defs` already holds is ignored. (4) An empty `$defs` equals an absent one in Schema_Model equality, and the emitter does not write it.


### Validator (Requirements 29.3, 29.10)

```python
class Validator:
    def compile(self, schema: dict | bool) -> Compiled: ...      # cached by canonical-bytes digest; raises CompileError
    def is_valid(self, c: Compiled, instance: JSON) -> bool: ...
    def errors(self, c: Compiled, instance: JSON) -> list[ErrorInfo]: ...   # (keyword location pointer, instance pointer)
    def meta_errors(self, schema: dict, draft: Draft) -> list[str]: ...
    def satisfies_format(self, fmt: str, s: str) -> bool: ...
    def matches_pattern(self, pattern: str, s: str) -> bool: ...
```

The Validator always passes `validate_formats=True`, uses the default fancy-regex engine, and picks the draft class from the declared or assumed dialect. jsonschema-rs reports `schema_path` as an evaluation path, and `errors()` converts it to an absolute keyword location by following `$ref` hops. Compiled validators are rebuilt in each worker, since they are not shared across processes.

The Validator stays the only producer of verdicts the pipeline, the generator, and the harness act on (29.3). It also serves as the Kernel's Format_Oracle through `satisfies_format`, and as the oracle for a `pattern` outside the Pattern_Fragment through `matches_pattern`. The Kernel's own checker never replaces it: where both run (certification with `--cross-check`, the conformance tests), a different verdict is reported as a defect.

### Subschema_Checker

```python
class SubschemaChecker:
    def __init__(self, includes=adapter.includes, search=find_counterexample, validator=None): ...
    def relation(self, inferred: dict | bool, truth: dict | bool,
                 comparisons: int | None = None, samples: int | None = None) -> Relation | Undecided | Unsupported: ...
```

Each direction (inferred in truth, truth in inferred) gets one of three answers:

1. `yes`, when the Kernel's `Includes` answers yes. By K11 the inclusion then holds for every value, whatever the Formats and Patterns mean.
2. `no`, when `find_counterexample` (`io/counterexample.py`) returns a value that the Kernel's `Check` accepts for the one schema and rejects for the other (K1). The value is kept with the answer.
3. `undecided` otherwise. This says nothing about the two schemas.

Both directions settled give a `Relation`: equivalent, subset, superset, or incomparable. One that is not gives `Undecided`, which still holds the answer and the counterexample of the other. A document the adapter refuses (a construct outside the Kernel_Fragment, or a reference on an unguarded cycle) gives `Unsupported` with the document, the construct, and its pointer, and an exception gives `Unsupported` with its message (31.8). No answer rests on jsonsubschema.

The limits count work and not time: `subschema.comparisons` for `Includes`, `subschema.samples` for the search, each per direction. `Includes` also takes a limit on the length of a chain of questions, the constant `DEPTH` = 100, which keeps the compiled code within Python's recursion limit.

**The search.** `find_counterexample(a, b, oracle, samples)` proposes values in batches of 64: first every value, bound, length, and name either schema mentions, with its neighbours; then values written along a, along b, or along both, with up to two places changed. The Validator sorts out the proposals that are no counterexample, because it is faster; `Check` confirms what remains, and the shortest confirmed value of the batch is returned. The random stream is `rng(0, "counterexample", ...)` keyed by the digests of the two schemas, so a pair gets the same answer on every run. Nothing is claimed about the proposals.

Both steps are injectable, so Property 54 uses stubs.

### Kernel (Requirements 36–38)

The Kernel is the trusted core. It is small enough to read in a sitting, imports nothing from jsinfer, and uses no floating point. Everything else reaches it through one adapter.

```mermaid
flowchart LR
    subgraph U["Untrusted: proposes"]
        SA2["Structure / Value / Dependency<br/>inference, Decision_Models, MDL"]
        RLX["Soundness loop<br/>(relaxation candidates)"]
        EMT["Schema_Emitter"]
    end
    AD["adapter.py<br/>(trusted, no logic)"]
    subgraph K["Kernel: Dafny, verified, compiled to Python"]
        VAL["Valid (specification)"]
        CHK["Check  = Valid   (K1)"]
        WID["Widens ⇒ inclusion   (K3, K4)"]
        DSJ["Disjoint ⇒ no common value   (K6)"]
        NAI["NaiveOf / Join   (K2)"]
        CAN["Canon   (K7)"]
        REX["Matches = language   (K10)"]
        INC["Includes ⇒ inclusion   (K11)"]
    end
    ORA["Format_Oracle<br/>(Validator)"]
    SA2 -->|"oneOf branches"| AD
    RLX -->|"before, after"| AD
    EMT -->|"schema + documents"| AD
    AD --> K
    ORA -.-> CHK
    K -->|"yes / no, verdict + pointer"| AD
```

**Dafny modules** (`kernel/`, one module per file; ghost code and lemmas sit beside the functions they are about):

| Module | Contents | Proves |
|---|---|---|
| `Json` | `datatype Json = Null \| Bool(b) \| Num(n: real) \| Str(s: string) \| Arr(seq<Json>) \| Obj(seq<(string, Json)>)` with distinct keys in strictly increasing code-point order (well-formedness, which the adapter establishes by sorting), so that Dafny equality is JSON equality; `Size`; numbers compare by Number_Value | |
| `Schema` | `datatype Schema = True \| False \| Node(Keywords)`; `Keywords` has one optional field per keyword of 2.4 (the keywords that hold a sequence of subschemas, `properties`, `patternProperties`, `prefixItems`, `anyOf`, `oneOf`, and `allOf`, use the non-generic wrappers `PropertyList`, `PatternList`, and `SchemaList` in place of `Option<seq<...>>`, because Dafny cannot prove termination of a recursion through a generic wrapper); `datatype Pattern = Frag(Regex) \| Opaque(source: string)`; `Root(schema, defs: map<string, Schema>)`; schema well-formedness | |
| `Guard` | `Guard(root)`, which returns a rank per `$defs` entry or `None`; `Guarded`, `Ranks`, `RootRank`, and the `WithinRank` invariant that `Valid` carries | Guardedness is decidable, in both directions (8.9) |
| `Valid` | `ghost predicate Holds(root, ranks, rank, s, v, o: Oracles)`, the draft 2020-12 meaning of every keyword for a subschema evaluated at a rank; `Valid(root, v, o)` for the root schema and `ValidEntry(root, name, v, o)` for a `$defs` entry; `Keyword` and `KeywordHolds`, the meaning of one keyword of a schema object | Total on Guarded roots; a schema object accepts a value exactly when each of its keywords does (`HoldsByKeyword`) |
| `Check` | `function Check(root, v, o): Verdict` for the root schema and `CheckEntry(root, name, v, o)` for a `$defs` entry, with `Verdict = Accept \| Reject(keyword: Pointer, instance: Pointer)`; both require a Guarded root. Keywords are evaluated in one fixed order and the first failure is reported, at the keyword's own location in the document | K1 |
| `Naive` | `IsNaive(s)`, the Naive_Merge schemas in one fixed form (the four keywords `type`, `properties`, `required`, `items`; `$schema` is added at emission); `NaiveOf(v)`; `Join(a, b)`; `Fold(schemas)` and `MergeAll(docs)` for a non-empty collection; `NaiveRoot(s)`, the schema document of a Naive_Merge schema | K2; `Join` and `NaiveOf` return well-formed, Guarded documents without `$defs` |
| `Widen` | `Widens(root, root')` over `Walk(st, s, s')` and `Unchanged(root, root')`; `KeywordCount(root)`; `RemoveAt(root, pointer)`, returning `Removed(root)` or `NotRemovable`; `IsMonotone(root, pointer)` | K3, K4 |
| `Disjoint` | `Disjoint(root, b1, b2)` over two schema objects; `Decide(pattern, name)`, the one place that says what the Kernel decides about a Pattern (`Hit`, `Miss`, or `Unknown`, which is the answer for every `Opaque` Pattern); `Pairwise(root, branches)`; `At(root, pointer)`, the subschema a pointer names | K6 |
| `Canon` | `Canon(root)`, with the total order `Less` on Kernel values it sorts by and `SortDedup`; `Strip(root)`, which drops annotation and `x-` keywords; `Fold(root, pointer, name)` and `Unfold(root, pointer)`, each returning `Refolded(root)` or one of `NoSuchPlace`, `OtherEntry`, `NoReference`, `Unguarded` | K7, K8, K9 |
| `Build` | Reference constructors for the closing Constraints, each over a sequence of observed values: `EnumOf`, `BoundOk`, `RequiredOf`, `ClosedOver`, `TupleOver`, `UniqueOk`, `NamesOver`. A constructor that can be built only from suitable arguments (`BoundOk`, `ClosedOver`, `TupleOver`, `UniqueOk`) answers `Violated` for the others. The subschemas of `ClosedOver`, `TupleOver` and `NamesOver` are arguments | K5 |
| `Regex` | `datatype Regex = Empty \| Eps \| Class(set<char>) \| Cat \| Alt \| Star \| Repeat(min, max)`; `InLang` (specification); `Matches` by Brzozowski derivatives | K10 |
| `Include` | `Includes(depth, comparisons, a, b)`: whether every value `a` accepts, `b` accepts; yes or no-answer. It asks whether a *list* of schemas that all accept a value implies one more schema: `allOf` and `$ref` on the left add to the list, `anyOf` splits the question, members and elements are governed by what every schema of the list says of them. Questions about a smaller value that are already open count as answered (recursive schemas). Yes whenever `Widens` is | K11 |
| `Api` | The functions the adapter may call, and nothing else: `Guard`, `Check`, `CheckAll` (`Check` for a sequence of values, with the document admitted once), `NaiveOf`, `Join`, `Widens`, `Includes`, `KeywordCount`, `RemoveAt`, `IsMonotone`, `Strip`, `Canon`, `Fold` and `Unfold` (for tests), `Disjoint(root, pointer, pointer)` for two subschemas of one document, the seven constructors of `Build` (for tests), the well-formedness checks (`WellFormedValue`, `WellFormedRoot`, `WellFormedKeywords`), `UnguardedRefs`, and `Version`. None has a precondition: each first decides well-formedness and Guardedness and answers `Err(NotWellFormed \| NotGuarded \| BadPointer \| NotNaive \| Refused)` otherwise (`Refused`: a constructor of `Build` was given arguments that allow no Constraint) | Each entry point equals the inner function when the checks pass; `CheckAll` answers for each value what `Check` answers; K1, K2, K3, K4, K6 and K8 restated at the surface, and K5 for the constructors that take no subschema |

**The specification.** `Valid` is a direct transcription of the draft: a `Node` accepts a value when every keyword present accepts it. Three points make it a usable definition.

- *Oracles.* `Oracles(format: (string, string) -> bool, pattern: (string, string) -> bool)` are parameters. No lemma assumes anything about them, so every theorem holds whatever the Validator answers for a Format. This keeps ten Format grammars out of the trusted base while still treating `format` as an assertion.
- *Termination.* `Valid` recurses on `decreases Size(v), rank, s`, where `rank` is the `Guard` rank of the `$defs` entry being evaluated. A reference under `properties`, `items`, and the like is applied to a strictly smaller value. Any other reference must point to an entry of strictly lower rank, which is exactly what `Guard` checks: the graph of such unguarded references has no cycle. An unguarded root has no `Guard` result and the adapter refuses it.
- *References.* The Kernel knows `$ref` to `#/$defs/<name>` only, which is all the Inferrer emits (8.9; Open Decisions, Kernel reference targets).

**The checks the pipeline calls.**

- `Widens(S, S')` walks both schemas together with a flag for whether the current position is a Monotone_Position. At a Monotone_Position each keyword of S′ must be absent or no stronger than the same keyword of S: a superset for `type` and `enum`, a subset for `required` and each `dependentRequired` list, a looser bound, `Widens` again for each subschema, and the rules of 36.6 for `const`→`enum`, `oneOf`→`anyOf`, an added `anyOf` branch, the `oneOf` moved into a new `allOf` entry `{"anyOf": [...]}` beside an existing `anyOf`, and a property or tuple position added where the new subschema widens every subschema that could have governed it before (`additionalProperties` and every `patternProperties` entry, or `items`). A `false` subschema may become any schema. `properties`, `patternProperties`, and `prefixItems` are not Removable_Keywords: an entry of theirs may disappear only when its subschema widens to whatever governs that property or position afterwards. Elsewhere (inside `not`, `if`, or a `oneOf` branch, or inside a `$defs` entry that is referenced from such a place) the two subschemas must be identical. `KeywordCount` is the Removable_Keyword count of the glossary. `$defs` entries are compared by name. It is sound but not complete: it answers no for some true inclusions, and the caller then falls back (below).
- `Canon(root)` (as built, task 51.12 to 51.15) rewrites, at every schema object, `required`, `type` and each list of `dependentRequired` in code-point order and `enum` in the order `Less` (by type: null, boolean, number, string, array, object; then by value, containers by their first difference), each without duplicates, and removes `$schema` and `x-provenance` from the annotation field. K7 is stated against the ghost predicate `Same(a, b)`, the equality of Requirement 2 criterion 7. The entry point refuses a document that is not well-formed, a duplicated `required` entry among them.
- `Fold` and `Unfold` (as built) ask `Guard` about the document they would return and answer `Unguarded` otherwise; that this answer never comes for a Guarded document is not proven. K9 is `RefFold` over two documents related by `Rel` (one holds a `$ref` to its entry where the other holds the schema that is the entry), applied to the two functions by `FoldAccepts` and `UnfoldAccepts`; `AnyOfIntro` is stated on `Holds` under one root.
- The inclusion check does not call `Disjoint` (task 51.16): its rule for a right `oneOf` asks that the left side with each other branch accept nothing, which holds wherever `Disjoint` accepts every pair of branches.
- `Disjoint(b1, b2)` answers yes in two cases: both branches require a property whose `const`/`enum` sets share no value, or one requires a property the other cannot hold (its `properties` entry is `false`, or the name is unlisted and unmatched under `additionalProperties: false`). A branch that is a `$ref`, or in which a `patternProperties` or `propertyNames` Pattern the Kernel cannot decide could govern the property concerned, is never disjoint from anything; with the reference matcher (K10) a `Frag` Pattern is decided and the two further cases of Open Decisions (a matching `patternProperties` entry that is `false`, a `propertyNames` that rejects the name) are added. The emitter asks again whenever a later pass changes a branch (for example the Shared_Definition pass replacing a branch with a `$ref`) and falls back to `anyOf` on a no. As built (task 51): `required` says nothing of a value that is no object, so a yes also needs one of the two branches to accept objects only (`type` is `object`); two branches without `type` are both satisfied by any number, and are never disjoint. Case 1 reads the `properties` entry of each branch for the common property and nothing else of the branch, and a property behind a `$ref` constrains nothing. `Disjoint` reads only the two branches; the entry point takes the document and two JSON Pointers into it, and the adapter converts nothing but those.
- **`oneOf` in a run, as built (51.5 to 51.7).** `io.emit.branch_keyword` is the one place that decides between the two keywords. The Structure_Analyzer asks it when the walk closes an object-only Path, for the Variant branches and for the branches of a Tagged_Union: dedicated branches, and a fallback branch that names its values with `enum`, are accepted by the first case; the open fallback branch of 10.8 excludes the dedicated values with `not`, which the check does not read, so that list stays under `anyOf`. An Exclusion_Rule of which every object holds exactly one member is written under `oneOf` on a schema object that admits objects only and holds no branch list, when the Kernel accepts every pair; each branch names `"type": "object"` beside `required` and the `false` entries, because the check asks one branch of a pair to admit objects only (without it two branches accept the same number). Otherwise the rule stays in the `not` form with the reason in its record, and it is never an `anyOf` branch list. `recheck_one_of(model)` asks again about every `oneOf`, `$defs` entries included: a list no longer accepted goes under `anyOf` (beside an existing `anyOf`, into a new `allOf` entry), the branch form of a rule into the `not` form (`deps.exclusions.rewrite_as_not`, from the members in the rule's record), and the records concerned name the change. The pipeline calls it after the Shared_Definition pass and after the call points of keys and references; the soundness stage after each relaxation and after each removal round, where the change is a record like any other (`widening-check` where the Kernel accepts the model after it, `next-pass` otherwise). In the soundness stage a failure at the branch form of a rule, or inside one of its branches, is answered by the `not` form alone (`next-pass`), and the removal loop removes such a `oneOf` whole where it would have converted it. `emit_checked` refuses a model with a `oneOf` whose pairs the check does not accept; `layout` and `emit` make no such check, so a loaded schema is written as it is.
- `Includes(depth, comparisons, a, b)` is asked by the Subschema_Checker only. No schema the Inferrer emits depends on it.
- `Check` is used for Certificates, for confirming counterexamples, and in the conformance tests.

**Adapter** (`src/jsinfer/kernel/adapter.py`, trusted, kept under 300 lines):

```python
def to_json(value: JSON) -> K.Json: ...               # int -> exact; float -> BigRational(*x.as_integer_ratio()); -0.0 -> 0
def from_json(value: K.Json) -> JSON: ...
def to_root(model: SchemaModel | dict | bool) -> K.Root: ...      # raises KernelUnsupported(pointer, construct)
def from_root(root: K.Root) -> dict | bool: ...
def oracles(source) -> K.Oracles: ...   # satisfies_format / matches_pattern, memoized per distinct pair of arguments
def check(root, value, oracles) -> tuple[str, str] | None: ...    # None, or the pointers of the failing keyword and value
def check_all(root, values, oracles) -> list: ...                 # what check answers for each value
def widens(old, new) -> bool: ...
def includes(a, b, limit: tuple[int, int]) -> bool: ...            # (depth, comparisons)
def keyword_count(root) -> int: ...
def remove_at(root, pointer: str) -> K.Root: ...
def is_monotone(root, pointer: str) -> bool: ...
def strip(root) -> K.Root: ...
def naive_of(value: K.Json) -> K.Root: ...
def join(a: K.Root, b: K.Root) -> K.Root: ...
```

Each of the last eight is one call into `Api`; a declared error value raises `KernelRefused(error)`. So are `disjoint(root, pointer, pointer) -> bool` and, for tests, `build(constructor, values, *given)`, which returns the schema object of a `Build` constructor. The keyword table of the conversion (each keyword to its field of the Kernel's `Keywords`, and back) is `src/jsinfer/kernel/keywords.py`, a part of the adapter in a module of its own for the adapter's size; it imports no compiled code. The compiled Kernel is `src/jsinfer/kernel/_generated/`, translated with `--python-module-name jsinfer.kernel._generated` so that the files import each other inside the package unedited, and the adapter is the only module that imports it.

It converts and does nothing else: no defaulting, no reordering beyond sorting object members by key (a `Json` object is a sequence with distinct keys), no repair. A printed Pattern of the form `^(?:…)$(?!\n)` whose body parses in the safe regex AST becomes `Frag`; any other Pattern becomes `Opaque`. A wrong parse here cannot make a proof false, only make the Kernel's meaning of that Pattern differ from the engines', which conformance check (d) and `--cross-check` would show. The adapter round trip (36.5) is Property 62.

**Certificate** (`certificate.json`, canonical JSON, no timestamps):

```json
{
  "format": 1,
  "claim": "every covered document that is not flagged is accepted by its schema, and by the combined schema when one is listed, in the sense of the Kernel's Valid",
  "inputs": [{"path": "data/a.jsonl", "sha256": "…"}],
  "options": {"unwrap_arrays": false},
  "documents": 1200,
  "flagged": [17, 902],
  "schemas": [{"file": "schema.json", "sha256": "…", "covers": [[0, 1199]]}],
  "combined": null,
  "kernel": {"version": "1.0.0", "source_sha256": "…", "verified": true},
  "format_oracle": {"name": "jsonschema-rs", "version": "0.58.1"},
  "opaque_patterns": ["/properties/sku/pattern"]
}
```

`inputs` uses the Ingestor's source form of each file (the path relative to a supplied directory, or the supplied file path as given), and `certify` must be given the same input arguments. A run on in-memory documents lists one virtual input `<documents>` with the SHA-256 of the JSONL bytes the documents are ingested as; `certify` matches a file holding those bytes by digest. `covers` lists index ranges, several when a segment is not contiguous by index; they must not overlap and must together cover every document, or `certify` fails with cause `covers`. A Schema_Version names its segment and the combined schema names all documents. The failure causes are `input-digest`, `schema-digest`, `kernel-digest`, `document-count`, `covers`, `unsupported-schema`, `rejected-document`, and, with `--cross-check`, `verdict-difference`. With `--cross-check` the Validator, `format` asserted, is asked about every document the Kernel judged, in the same work units; each differing document is listed with the schema file, its index and both verdicts, `CertifyResult.verdict_differences` is their number (`None` when the cross-check did not run), and any difference fails the check even when the Kernel accepts every document. With `output.certify` the pipeline runs one more stage, Certification, after the Schema_Emitter: the schema file and the Certificate are written into a temporary directory and checked as the command checks them (documents given in memory as the one file matched with `<documents>`), before the run returns and so before the command writes any output; a failure is an `InferenceError` of that stage, and the `kernel` section of the report gains `certified: {documents, schemas}` on success. `opaque_patterns` lists, per schema file once there are several, the Constraints decided by the oracle rather than by the Kernel's own matcher, so a reader can see what the claim leans on. `certify` (`kernel/certify.py`) recomputes each digest, ingests with the Ingestor, converts through the adapter, and checks the documents with `CheckAll` in joblib chunks (38.8). Every failure that shows without checking a document is found first, and documents are checked only when there is none. A file that is no Certificate, or an input path that does not exist, is a `ConfigError` (exit 2). It imports nothing from `structure`, `values`, `deps`, `decide`, `mdl`, `learn`, or `pipeline`; an import lint enforces that (38.2).

**Verified-build stamp** (39.9). `scripts/verify.py verify` writes `src/jsinfer/kernel/verified.json` after a successful run, and the file ships as package data. The Kernel source digest, here and in the Certificate, is one function: the SHA-256 over the relative path and bytes of every file under `src/jsinfer/kernel/_generated/`, in code-point order of the paths. `src/jsinfer/kernel/stamp.py` compares it with the digest of the installed files. A mismatch does not stop a run; it sets `kernel.verified = false` in the report and the Certificate.

**Cost.** The compiled Kernel is ordinary Python over runtime `Seq` and `BigRational` objects, so it is far slower than jsonschema-rs. That is why it is off the default path: `Widens` and `Disjoint` run on schemas (small) a handful of times per run, and `Check` runs only when certifying. The feasibility step measured a two-keyword checker (`type` and `properties`) on a 100,000-document collection of the 29.6 shape (mean 1,430 bytes, nesting depth 10) on an Apple M4 Pro with 14 cores, which is faster than the Reference_Laptop: about 1,070 documents per second in one process and 6,700 with 8 worker processes over chunks of 2,000, so the collection is checked in about 15 seconds. Converting documents to Kernel values (1,960 documents per second) costs about as much as checking them against the nested schema (2,360), and the check's cost follows the number of schema nodes a document reaches. Conversion is adapter code, so it can be made faster without touching a proof.

### Trainer, Synthetic_Generator, Weak_Supervision_Module (Requirements 20–23)

```python
class SyntheticGenerator:
    def __init__(self, index: ValueIndex | None = None, resources: Mapping[str, Any] | None = None) -> None: ...
    def collection(self, schema: SchemaModel, schema_id: str, k: int, cfg: GeneratorConfig,
                   seed: int) -> GeneratedCollection: ...      # docs, sampled params, labels; SchemaExcluded when there is none
    def documents(self, schema: SchemaModel, n: int, seed_key: tuple) -> Iterator[JSON]: ...   # (seed, schema_id, k)

def build_value_index(schemas: Mapping[str, SchemaModel], split: SchemaSplit) -> ValueIndex: ...   # 22.3 (b); refuses held-out schemas
def generate_training_data(split: SchemaSplit, manifest: CorpusManifest, schema_ids: Iterable[str], cfg: GeneratorConfig,
                           seed: int, workers: int, resources: Mapping[str, Any] | None = None) -> TrainingData: ...   # 22.1, 22.8

def derive_labels(schema: SchemaModel, max_depth: int, max_paths: int | None = None) -> dict[tuple[Path, JudgmentKind], Label]: ...   # 22.4, 22.5; reused by 31.9
def semantic_label(field_subschema: SchemaNode, name: str, graph: SchemaGraph | None = None) -> Label: ...   # 21.6
def semantic_examples(collections: Iterable[GeneratedCollection]) -> Iterator[tuple]: ...   # (values, name, parent, label, split)

class LabelingFunction:
    id: str; kind: JudgmentKind; source: str; thresholds: tuple[str, ...]
    def vote(self, features: np.ndarray, thresholds: Mapping[str, float]) -> int: ...  # class index or ABSTAIN (-1)

class DawidSkene:
    def fit(self, L: np.ndarray, n_classes: int) -> "DawidSkene": ...   # L: examples × LFs, -1 = abstain
    def predict_proba(self, L: np.ndarray) -> np.ndarray: ...           # rows sum to 1; NaN rows when all abstain

class Trainer:
    def run(self, cfg: TrainingConfig, out_dir: Path) -> BundleId: ...
```

**Generator.**

- Seeding: each document's stream is `SeedSequence([seed, blake2b(schema_id), k, doc_index])`, which makes the output independent of the worker count (22.9).
- Collection parameters (22.2): a `GeneratorConfig` holds one named distribution (`constant`, `uniform` with both ends included, or `beta` on [0, 1]) for each of the collection size (default uniform 1 to 40), the presence rate (uniform 0 to 1), the array length (uniform 0 to 8), and the enum skew (uniform 0 to 2). A collection gets one size, one presence rate per optional field, the shortest and the longest array as two draws in order, and one skew s, which weights the enum value of rank r by r^−s. An optional field is named by the JSON Pointer of its subschema in the source schema, so a field of a shared definition has one rate. Every draw has its own stream, named by the seed, the schema, k, and what is drawn.
- Structure: at each value the generator puts together the subschemas that speak of it. It follows references, adds every `allOf` member and one branch of each `anyOf` and `oneOf`, and for `if` either the condition with `then`, or `else`. It then picks one type they all admit (without a `type`, one their keywords are about) and writes a value that meets their members, elements, and bounds jointly. Maps and Records with a schema-valued `additionalProperties` get as many further members as an array gets elements; A Record that declares `additionalProperties: true` has one more presence rate, recorded under the JSON Pointer of that keyword; an object of it gets, at that rate, one to three undeclared members with scalar values of any type, because without them its documents would look like those of a closed Record. The members take their names from one to five words drawn once per collection and Record (`undeclared` in the sampled parameters), so that a name comes back in other documents; with a new name each time, Document_Support withholds the closed candidate and the Judgment_Call gives no example. A Record that does not mention `additionalProperties` gets none, and its label is unknown. A Tuple has its whole prefix. An optional field, further member, or element for which no value is found is left out.
- Value sources follow the order of 22.3, for a scalar of the type picked. A source applies when it gives a value the subschema accepts (the Validator's verdict on what the subschema says of scalars), so an `enum` that no generated Format value is in falls through to source (b). Format generators cover the ten Formats. Own `enum` values come before own `examples` and `default`, and only they follow the skew. For source (b), the generator indexes the `examples`, `default`, and `enum` values of every field by normalized field name (24.2) across the training-split and validation-split schemas it is given, never held-out ones. The Corpus_Index cannot serve this lookup, since it holds training-split schemas only (24.1). Source (c) is for strings of fields that declare none of the ten Formats: `SEMANTIC_GENERATORS` has a generator for each semantic type, and the name picks it through `SEMANTIC_NAMES`, so the values of a field agree with its label. Without it a field named `country` held arbitrary words labeled `country-code`. A name whose type the subschema allows no value of (ten draws) falls through to source (d).
- Patterns are sampled by an in-house sampler over `re._parser` output, in which `\d`, `\w`, and `\s` are read as ECMA-262 does. Patterns it cannot handle fall back to rejection sampling.
- `$ref` recursion is capped at `synth.max_depth`. Beyond that depth the generator only picks the branches that end soonest and leaves out what is optional. Breadth is capped by `synth.max_nodes`: once a document holds that many values, optional properties, extra members, and array elements beyond the minimum are left out, so a wide recursive schema (for example a configuration schema whose many options recur under one of its own properties) still yields a document in bounded time. `synth.max_nodes` also bounds the Paths `derive_labels` opens for a collection. A schema whose collections, rejected attempts included, generate more than `synth.max_schema_nodes` values is excluded with that reason (22.8), so one pathological schema cannot stall a training run; the count is deterministic, so the exclusion is too.
- `not`, a `oneOf` whose other branches also accept, and an `else` whose condition holds are left to rejection by the Validator.
- Every emitted document is validated (22.7), in a training run against the schema file as it is written, not against the model loaded from it. The per-document attempt budget enforces 22.8. In the second half of the attempts, every other one leaves out what is optional and tries any type where the schema names none, so that a schema whose full documents are rarely valid is not given up.
- Ground truth beside the labels: for each generated object at an `anyOf` or `oneOf` with two or more object branches, the branch it was written along, with its document and place; for each declared field, the scalar values generated and its semantic type.

**Labels.** Labels are derived on the `$ref`-expanded model with the same Path stepping the Inferrer uses: `properties` adds a Key step, `patternProperties` and schema-valued `additionalProperties` add a MapVal step, and `items` and `prefixItems` add an Elem step. Conflicting labels across branches at one Path become unknown. `$ref`, `anyOf`, `oneOf`, `allOf`, `then`, and `else` add no step, since their subschemas speak of the same value; `not`, `if`, `contains`, and `propertyNames` are not entered. An object subschema is a schema object whose `type` names `object` or, without a `type`, one that holds `properties`, `patternProperties`, or `additionalProperties`; a branch that holds only `required` is a condition on an object described elsewhere and does not count for Split. Every Path reached has an entry for each kind, `unknown` included. A `$ref` is recursive when its target leads back to it, and at most `max_depth` recursive references are followed on the way to a Path. A schema whose fields refer back to it has exponentially many Paths in that depth, so `max_paths` can bound their number, shorter Paths first; the generator passes `synth.max_nodes`. `learn/labels.py` also fixes the class order of each kind (class 0: Record, closed, Tuple, closed, Merge), which the featurizers, the Decision_Models, `feature_spec.json`, and the DecisionEngine read from there.

**Semantic types (21.6).** The label of a field is the declared Format, when it is one of the ten; otherwise the type that the table `SEMANTIC_NAMES` in `learn/labels.py` gives its normalized name; otherwise `none`. A field whose `type` admits no string is `none`.

**Featurization** runs the real pipeline with an *oracle resolver*. Upstream Judgment_Calls take their ground-truth label when one is known, and MDL otherwise. Features are recorded at each Judgment_Call, and inferred Paths are aligned to schema Paths with `align(schema, path)`. This keeps the training contexts close to the true structure. Feature code is shared with inference (22.10). A key the schema does not list as a field aligns with `{*}`; an inferred `{*}` aligns only with a `{*}` of the schema. The runs use the Model_Bundle `bundles/empty`, which stays empty when a trained bundle becomes the default, so that no training run depends on an earlier one. The Training_Data identifier also covers the `synth.*` Resource_Parameters.

**Labeling_Functions.** Each Judgment_Call kind gets at least three LFs; every numeric cut-off is a Learned_Threshold `lf.<id>.*` or an MDL comparison (23.1).

| Kind | LFs |
|---|---|
| Record-or-Map | JXPlain key-entropy rule; key-pattern regularity; JSONoid dynamic-object rule; MDL Record vs Map |
| Closed-or-Open-Record | key-set stability; Good–Turing unseen-key mass; MDL |
| Tuple-or-List | JXPlain fixed-length heterogeneity rule; positional type entropy; MDL |
| Closed-or-Open-Enum | distinct ratio; Chao1/S_obs; JSONoid enum rule; MDL |
| Merge-or-Split | key-set Jaccard; discriminator presence; MDL |

**Dawid–Skene** uses EM with confusion matrices over non-abstain votes and Laplace smoothing. It is initialized from majority vote, and the iteration cap and tolerance are Resource_Parameters. It reads no ground truth (23.3).

**LF inputs.** A Labeling_Function votes from the Decision_Model feature vector of its Judgment_Call (the `learn.features` featurizers), so the statistics it reads (key entropy, Chao1, key-set Jaccard, the normalized MDL difference, ...) are computed exactly as for the synthetic examples. Class 0 is the first outcome of the kind (Record, Closed, Tuple, Closed, Merge); an MDL function votes the outcome with the shorter description length and abstains on a tie. Each `lf.<id>.*` cut-off is fitted on the validation-split synthetic examples by grid search over feature quantiles, maximizing correct minus wrong votes; a cut-off without validation examples of both classes is omitted with its reason, and its function then abstains.

**Weak examples.** Each kept collection is run through the pipeline with the oracle runs' configuration and a recording DecisionEngine that keeps the feature vector of every two-candidate Judgment_Call without forcing a label. Fetched collections are far larger than most Real_Datasets, so each collection also yields seeded random slices (the training configuration's `[weak_supervision] slice_sizes` × `slices_per_size`, drawn with `rng("ws.slice", id, size, i)`), each recorded separately. The label model is fitted per kind on all recorded vote rows. A row whose posterior is NaN (every function abstained) or tied is dropped; every other row becomes a weak example labeled with its most probable class and weighted by that probability, while the synthetic train examples keep weight 1. The weak examples join the train split only: the validation split, calibration, and the reported metrics stay synthetic, so `dm.<kind>.weak` and `dm.<kind>.synthetic` are measured on the same data.

**Weak supervision in the Trainer, as built (49).**

- *Enabling.* `[weak_supervision] enabled` in the training configuration is how the weak supervision Technique is enabled for a training run (23.2, 23.4); it is off by default, because it needs the two manifest files, and switching `decide.weak_supervision` off in the table `techniques` disables it as well. With it on and `unlabeled_manifest` or `real_datasets_manifest` not given or not readable, the run fails with a `TrainingError` before any stage. With it off, the cut-offs of the Labeling_Functions, the label models, and the weakly supervised Decision_Models are omitted with the reason that their Technique is disabled.
- *The functions.* Each is a `LabelingFunction` of `learn/labeling_functions.py` with a rule over the named features of its kind. Seventeen are defined: the twelve heuristics of the table and one MDL function per kind. A threshold function votes one class where its statistic is above its cut-off and the other class, or nothing, where it is not; `key_pattern` and `discriminator_presence` abstain below theirs. `jsonoid_dynamic_object` and `jxplain_fixed_length` have two cut-offs each. An MDL function votes by the sign of `mdl_difference`. A unit test parses the module and finds no number written in a comparison.
- *The cut-offs.* The fourteen `lf.<id>.<name>` are registered in `config/thresholds.py` with `trainer_only`: `read_by` does not return them and the enumeration of a bundle's Learned_Thresholds leaves them out, so a Model_Bundle without them is complete at inference. They are fitted by the fit of every Learned_Threshold: the grid is the quantiles of the statistic over the validation-split examples of the function's kind, the objective is the votes that are the label less the votes that are the other class, and ties go to the smallest value. The cut-offs of one function are fitted in order of name, one not yet fitted standing at the lower end of its range. A kind whose validation examples are all of one class leaves its cut-offs out with that reason and the class counts; a kind without validation examples, with the reason that there is no example.
- *The unlabeled manifest* is a JSON object `{"collections": [{"id": ..., "documents": <a path or a list of paths>}]}`, the paths relative to the file and read by the Ingestor with default input options. An entry is excluded, with its identifier (or `collections[<n>]` without one) and the reason, when it has no identifier or no location, repeats an identifier, has the identifier of a Real_Dataset, cannot be read, holds no parseable document, or holds only documents of Real_Datasets. A document is removed when it equals, as a JSON value, a document or a Negative_Document of a Real_Dataset.
- *Recording.* The whole of each kept collection and each slice is one inference run under the oracle configuration with a `RecordingEngine` that has no labels. A slice size the collection does not exceed gives no slice. The runs are spread over the workers and their results do not depend on the worker count. An inference run that fails stops the training run and names the collection and the part.
- *Weak examples.* `weak_labels` builds the vote matrix of a kind, fits one `DawidSkene` on it under `ds.max_iter` and `ds.tol`, and keeps the rows that have a label and one most probable class.
- *The models.* A kind with a weak example has its label model stored as `models/label_model.<kind>.json` (`ModelBundle.label_model(kind)` reads it; no inference run does) and a second Decision_Model trained by `train_decision_model(kind, examples, seed, weak)`: the same estimator and fit seed as the synthetic-only model, on the training-split examples at weight 1 and the weak examples at their probability. What is asked of the training examples (both classes present) is asked of the two together, so a kind can have a weak model and no synthetic-only one. Both are calibrated and measured on the validation-split examples alone. The model has `trained_with = "synthetic+weak"` and the artifact name `dm.<kind>.weak`; the reader takes `"weak"` and `"synthetic+weak"` for it. A kind whose Decision_Model Technique is off has neither model. A kind without a weak example has its label model and weak model omitted with that reason.
- *The statistics.* `labeling_statistics` gives the manifest entry of each Labeling_Function: coverage and conflict rate over the recorded Judgment_Calls of its kind (the whole collections and the slices), the estimated accuracy from the label model, and the measured accuracy over its votes at the labeled validation-split examples; each is `null` where it is not defined. `ws_examples` has an entry for every kind. Without weak supervision both are empty.
- *At inference.* `decide.weak_supervision` is implemented and on by default. A run on a Model_Bundle without a weak model of a kind uses the synthetic-only model and records the Fallback_Behavior of `judgment_model` with the reason `missing-model`; with the Technique off, `disabled`. The artifact that gave the probabilities is in the decision's details (`decision_model`), beside the "Decision_Model comparison" cut-off.

**Training order:**

1. Verify the Schema_Split and inputs (21.8).
2. Build the Corpus_Index (train split only).
3. Generate collections.
4. Featurize.
5. Fit LF thresholds on validation data.
6. Run weak supervision on the manifest collections, after leakage filtering (23.6, 23.7).
7. Train Decision_Models on the train split: one per kind, plus a second WS model per kind when weak supervision is enabled.
8. Train the Semantic_Type_Classifier.
9. Calibrate on the validation split.
10. Fit the remaining Learned_Thresholds on validation-split component objectives.
11. Write metrics and the manifest.
12. Write the bundle atomically (temp directory + rename).

The stages are functions registered by name in `STAGES`. A stage whose Technique is not enabled records its artifacts as omitted. Where examples are handed to a fit, their split tags are compared with the split the fit is for and with the Schema_Split (21.3). Any error of a stage becomes a `TrainingError` with the name of the stage.

**Training configuration.** `train.toml` has the tables `[inputs]` (`corpus_manifest`, `schema_split`, and an optional list `schemas`), `[run]` (`seed`, `workers`), `[generator]` (one distribution for each field of the `GeneratorConfig`, for example `size = {distribution = "uniform", low = 1, high = 40}`), `[techniques]`, and `[resources]` (every Resource_Parameter but `workers`). Paths are relative to the file. Each setting outside the last two tables has a `TrainingSetting` in a registry, with its default and its check; the last two are checked as a Run_Configuration checks them. One `ConfigError` names every offending setting. The manifest records every setting, the defaults included, with the paths as they were given. The Technique toggles decide which artifacts are made, and they hold in the runs that fit the Learned_Thresholds; the oracle runs of the featurization keep their own fixed set of Techniques.

Any unrecoverable stage error removes the temp directory and exits non-zero (21.8). Missing classes or examples omit the artifact and record why (20.8, 21.9, 22.11).

### Evaluation_Harness and Baseline_Adapters (Requirements 30–35)

```python
class BaselineAdapter(Protocol):
    name: str; label: str                       # label: "ReCG (reimplementation)" when applicable
    def available(self) -> Availability: ...    # 34.6
    def run(self, docs_jsonl: Path, out: Path, timeout_s: float) -> RunOutcome: ...  # schema | timeout | failure
    def describe(self) -> BaselineInfo: ...     # version/commit, args, runtime version (34.11)

class Harness:
    def build_split(self, cfg: BenchConfig) -> SchemaSplit: ...                          # 30
    def check_leakage(self, split: SchemaSplit, bundle: ModelBundle) -> None: ...        # 30.7, 30.8, 30.11
    def synthetic(self, cfg: BenchConfig) -> ResultSet: ...                              # 31, 32
    def real(self, cfg: BenchConfig) -> ResultSet: ...                                   # 33
    def ablation(self, cfg) -> AblationRun: ...; def robustness(self, cfg) -> RobustnessRun: ...
    def versioning(self, cfg) -> ResultSet: ...; def calibration(self, cfg) -> Calibration: ...  # 35
```

- **The split and the known schemas.** A known schema of a Real_Dataset that is no corpus file holds out the corpus schemas similar to it only when the Schema_Split is made (30.3). The split names each such schema it was made with by the SHA-256 of its file (`outside`), and `open_benchmark` refuses a split that lacks one of the configuration's: a Real_Dataset added since, or a schema file changed since, may have a copy in the training split.
- **Runs.** Each system run happens in its own child process (`subprocess` with `start_new_session=True`, so `os.killpg` kills the whole tree on timeout, 34.7), one at a time (34.3). A psutil sampler sums the RSS of the process tree (35.7, 29.7). All systems read the same JSONL file in the same order (34.2).
- **Baselines.** JSONoid runs as `java -jar jsonoid.jar --random-seed S docs.jsonl -w out.json` with default property set and equivalence relation (recorded). ReCG runs from an official command if configured, otherwise from `bench/baselines/recg.py`, an in-house cluster-and-generalize reimplementation labeled in every output (34.10). Naive_Merge calls `pipeline/naive_merge.py`.
- **Results.** Each (system, dataset, configuration) result is written to `results/<key>.json` via temp file + rename, and its completion marker `results/<key>.done` is written after the rename. `run_combination` asks the store (`bench/resume.py`) before it runs anything: a marker with a result that parses is reused, anything else that is there (a result without a marker, a marker without a result, a temporary file) is removed and the combination is computed again (35.9). The result a caller gets is the one the store reads back, so a row is the same whether it was computed or reused. The key is a digest of the system, the dataset with its Dataset_Group, training size, fold and contamination rate, the configuration identifier, the seed, and the system's stamp: its label, what `describe()` gives (version, arguments, options, runtime), the adapter's `resume_identity()` (for the Inferrer: whether and how its runs are certified, and the digest of the Model_Bundle's manifest), and the SHA-256 over every file of the installed `jsinfer` package; and the digest of the run's inputs: the bytes of the file of documents the system reads, the excluded schemas, and what the returned schema is evaluated with (the truth, the Positive_Documents and Negative_Documents, every `[resources]` setting of the configuration; for a fold, its held-out documents). So another number of held-out documents or folds, another mutation setting, an edited dataset, or another pool of corrupted documents reuses no stored result. Aggregation writes CSV and JSON from the same in-memory rows (35.8).
- **ReCG, as built.** `[baselines.recg]` may give `command` (a list of arguments, `{input}` and `{output}` standing for the two files), `draft`, `release` and `runtime`; the system is then "ReCG", and unavailable when the program of the command is not found. Without `command` the reimplementation runs as a child process, labeled "ReCG (reimplementation)" in every results file and summary table. The reimplementation reads the documents with the standard library, clusters the objects at a Path by their keys and the kinds of their values, merges clusters greedily under a description length of their keys, and chooses among a Record, a Map and a union of one Record per cluster by a two-part description length of its own; ties are broken by the seed.
- **Robustness study, as built.** The contamination rates are `[robustness] rates` of `bench.toml` (the registry of Resource_Parameters holds single numbers), each strictly between 0 and 1, checked when the configuration is read. The corrupted documents come from the Mutation_Operators run under further seeds (at most 16 rounds), without repetitions and without any document equal to a measurement Negative_Document; they and their positions are drawn from `rng(seed, "robustness", dataset, repr(rate))`. The uncontaminated runs have the keys of the synthetic benchmark's, so they are reused when that benchmark ran. A loosened Constraint is counted over the entries (logical Path, keyword), each `required` field being an entry of its own, with the JSON types and `enum` values of the schema objects that speak of one value taken together (`metrics.entries`, `metrics.loosened`). Files: `runs`, `aggregates`, `skipped` and `unavailable` as CSV and JSON, and the summary in Markdown and LaTeX.
- **Calibration study, as built.** The evaluation of a synthetic run that wrote an explanation file stores, in the result's details, every Constraint of the seven kinds with its Confidence and correctness (`metrics.judged_constraints`); a Constraint written as several entries has the lowest Confidence of them, and one without a Provenance_Record is counted and is in no bin. The study runs the synthetic benchmark with the Inferrer alone, so it reuses stored results, and writes `bins` and `calibration` (one curve for all kinds and one per kind) as CSV and JSON. The expected calibration error is `expected_calibration_error` of `learn/decision_models.py`, called with each Constraint as a one-class row.

**Certification of benchmark runs** (38.7). The Inferrer's adapter (`bench/baselines/inferrer.py`) calls `certify(..., cross_check=True)` on each run's outputs after the timed section ends, so 34.3's runtime is unaffected. The result (certified, failed with cause, or skipped because the collection exceeds `bench.certify_max_documents`, which has no limit by default) is stored with the run's resume record. A failed certification makes the run a failure under 31.13. The summary adds one table per Dataset_Group: runs certified, runs failed, and verdict differences between the Validator and the Kernel, which should all be zero and are reported precisely so that a non-zero count is visible.

## Data Models

### Path

```python
@dataclass(frozen=True, order=True)
class Step:
    kind: Literal[0, 1, 2]        # 0 = Key, 1 = Elem ([*]), 2 = MapVal ({*}); orders Key < Elem < MapVal
    key: str = ""                 # only for Key

Path = tuple[Step, ...]           # () is the root
```

Paths render as `$`, `.name` (or `["name"]` when the name is not an identifier), `[*]`, and `{*}`, for example `$.users[*].tags{*}`. They sort by step tuples, with keys in code-point order. Tuple positions are not Path steps. A Tuple's `prefixItems[i]` subschema is inferred from the element view filtered to position i, so the glossary rule "all elements of a List share one wildcard step" holds. An array's length counts every element, flagged ones included, so the prefix spans the longest array; a position whose elements are all flagged gets the subschema of an empty view (`{}` under Naive_Merge), so `items: false` never rejects a non-flagged array.

### Observation store and views

```python
class JType(IntEnum): NULL = 0; BOOLEAN = 1; INTEGER = 2; NUMBER = 3; STRING = 4; ARRAY = 5; OBJECT = 6
# INTEGER = any number with zero fractional part (1, 1.0, 1e3); NUMBER = non-integral

@dataclass
class Column:                     # one per shape path, e.g. ("{*}", "[*]", "{*}")
    parent: np.ndarray            # int64 row in the parent column (-1 at the root)
    doc: np.ndarray               # int32 document index
    jtype: np.ndarray             # uint8 JType
    key: np.ndarray               # int32 interned key id (object children) or -1
    pos: np.ndarray               # int32 array position (array children) or -1
    value: np.ndarray             # int32 interned scalar id or -1
    size: np.ndarray              # int32: code points (string), elements (array), keys (object)
    by_key: dict[int, np.ndarray] # sorted rows per key id (built lazily)

@dataclass(frozen=True)
class ViewPart: column: ShapePath; rows: np.ndarray       # sorted int64, never contains flagged rows

@dataclass(frozen=True)
class View:
    path: Path                    # logical Path (or a representative for union views)
    parts: tuple[ViewPart, ...]   # >1 part only for Shared_Definition / recursion unions
    def child_key(self, k: str) -> "View": ...      # rows with key k whose parent ∈ rows (Record)
    def child_map(self) -> "View": ...              # all object children (Map wildcard)
    def elements(self, pos: int | None = None) -> "View": ...
    def subset(self, mask: np.ndarray) -> "View": ...   # Variants, branches, samples
```

- **Value table.** Each scalar is interned by its canonical key: `(type_rank, value)`, where integral numbers become `int(x)` and booleans are kept apart from numbers. This is JSON Schema instance and `enum` equality (12.1, 15.1). Each id maps to one canonical representative, and integral values are emitted as integers.
- **Child views.** A child view is computed with `np.searchsorted` membership of `parent` in the parent rows, so total work is O(observations · log).
- **Flags.** A `FlagSet` holds flagged documents and flagged `(column, row)` items. A row is excluded from every view when it is flagged, belongs to a flagged document, or has a flagged ancestor (17.4).
- **Stats.** `ViewStats` is computed with vectorized numpy: type counts, value-id counts, length and size histograms, and per-key presence bitsets over the objects. It is cached by `(view digest, flag epoch)`.

### Schema_Model and Constraints

```python
@dataclass
class SchemaNode:
    boolean: bool | None = None                    # boolean schema true/false
    kw: dict[str, Any] = field(default_factory=dict)
    # subschema-valued keywords hold SchemaNode, list[SchemaNode], or dict[str, SchemaNode]
    nid: int = 0                                   # stable id assigned at creation (never reused)

@dataclass
class SchemaModel:
    root: SchemaNode
    dialect_assumed: bool = False
    ignored: list[tuple[str, str]] = ()            # (pointer, keyword)
    unsupported: list[tuple[str, str]] = ()        # (pointer, keyword); non-empty ⇒ partially supported
    provenance: dict["ConstraintId", "ProvenanceRecord"] = ...

@dataclass(frozen=True, order=True)
class ConstraintId:
    nid: int; keyword: str; item: str | int | None = None    # e.g. (17, "required", "email")
```

`SchemaModel.__eq__` implements the equality of 2.7. It compares keywords at equal pointer locations, treats `required`, `enum`, `type`, and `dependentRequired` lists as sets, and ignores `$schema`, provenance, `x-provenance`, `ignored`, and `dialect_assumed`. Constraint granularity, and therefore explanation-file keys (26.5), follows this table:

| Constraint | Keyword(s) | Pointer form |
|---|---|---|
| type | `type` | `…/type` |
| required entry | `required[i]` | `…/required/<i>` (index after canonical sort) |
| object kind (Record-or-Map provenance) | `properties`, `patternProperties`, `additionalProperties` | `…/properties`, … (on `type` if the node has no keys, 4.11) |
| closed record | `additionalProperties: false` | `…/additionalProperties` |
| key constraint | `propertyNames`, and the `format` or `pattern` inside it (one record) | `…/propertyNames`, `…/propertyNames/format` |
| list or tuple | `items`, `prefixItems` | `…/items`, `…/prefixItems` |
| array pattern parts | `contains`, `x-array-pattern` | `…/contains`, `…/x-array-pattern` |
| enum, const, format, pattern | same | `…/enum`, … |
| bound | each of the 12 bound keywords | `…/maximum`, … |
| uniqueness | `uniqueItems` | `…/uniqueItems` |
| branch | each `anyOf` / `oneOf` element | `…/anyOf/<i>` |
| conjunction | `allOf` | `…/allOf` (emitted only by relaxation, when a `oneOf` is converted beside an existing `anyOf`) |
| co-occurrence / Field_Group entry | `dependentRequired[k]` | `…/dependentRequired/<k>` |
| exclusion | `not` | `…/not` (or the `oneOf` branches, 11.5) |
| shared reference | `$ref` | `…/$ref` |
| annotations | `x-latent-type`, `x-key`, `x-references`, `x-functional-dependency` | `…/x-…` |

`$defs`, `$schema`, annotation keywords, and the container keywords themselves (for example `properties/<name>`) are not Constraints.

### Provenance_Record

```python
@dataclass(frozen=True)
class Support: consistent: int; total: int; ratio: float     # ratio = consistent/total (1.0 when total = 0)

@dataclass(frozen=True)
class CandidateScore:
    technique: str | None; outcome: str; score: float | None
    model_bits: float | None = None; data_bits: float | None = None
    exception_bits: float | None = None; n_rejected: int | None = None; n_scored: int | None = None

@dataclass(frozen=True)
class ProvenanceRecord:
    technique: str                       # Technique id, "fallback:<decision point>" (28.12), or "baseline:<rule>" (26.13)
    support: Support
    confidence: float                    # [0, 1]
    fallback: FallbackInfo | None        # technique, reason ("disabled" | "missing-threshold" | "missing-model")
    resolution: Resolution | None        # method, selected, candidates: tuple[CandidateScore, ...]
    cutoff: Cutoff | None                # source ("MDL comparison" | "Decision_Model comparison" | "BIC" | threshold name), value or scores; None = no cut-off applied (20.7)
    sample: SampleInfo | None            # sampled, total (26.4)
    changes: tuple[RelaxationRecord, ...] = ()    # 3.6
    details: Mapping[str, JSON] = {}     # e.g. Good–Turing statistics, expected count, judgment outcome
```

By default, Confidence is the Laplace rule of succession `(consistent + 1) / (total + 2)` for Constraints with no alternative (types, observed `required`). Otherwise it is the MDL posterior, the calibrated Decision_Model probability, the corpus conditional frequency (24.3), or the kind-specific formulas in 11.2 and 12.5.

**Baseline_Rule markers (26.13).** `type` and each `required` entry come from the two Baseline_Rules, which every run applies and no Technique serves. Their records name `baseline:type` or `baseline:required` (`core.provenance.BASELINE_RULES`, built with `baseline_technique(rule)` or `ProvenanceRecord.baseline`), carry the Laplace Confidence, and have no `fallback` and no `resolution`; soundness relaxations still append to `changes`. Neither a baseline nor a fallback marker is a Technique id, so neither may appear in a `FallbackInfo`, a `CandidateScore`, a Learned_Threshold's Techniques, or a report entry that names a Technique.

### Run_Configuration

```toml
# effective-config.toml (written by every run; read by --config)
[run]
seed = 0
model_bundle = "bundles/default"          # identifier or path
workers = 8                               # Resource_Parameter; default = os.cpu_count()

[input]
unwrap_arrays = false
ordering_key = ""                         # Path string, "" = auto (18.3/18.4)

[output]
inline_provenance = false
certify = false                           # run the Kernel's check before the outputs are kept (38.5)

[corpus]
exclude_ids = []                          # set by the harness (30.6)

[techniques]                              # every registered id; unset ⇒ registry default
"decide.mdl" = true
"values.bounds" = true
# ...

[resources]
"soundness.max_passes" = 5
# ...
```

```python
@dataclass(frozen=True)
class RunConfiguration:
    seed: int; model_bundle: str; workers: int
    input: InputOptions; output: OutputOptions; corpus: CorpusOptions
    techniques: Mapping[str, bool]           # fully resolved (one entry per registered id)
    resources: Mapping[str, int | float]     # fully resolved
    provenance_of: Mapping[str, Literal["default", "file", "flag"]]   # 20.5, 27.3
    @classmethod
    def resolve(cls, flags: Mapping, file: Mapping | None) -> "RunConfiguration": ...   # flag > file > default
    def to_toml(self) -> str: ...
    @classmethod
    def from_toml(cls, text: str) -> "RunConfiguration": ...
```

`resolve` validates against `SettingSpec(name, type, range)` tables. It raises `ConfigError` listing every offending setting (27.11, 29.11), every unknown Technique id along with the registered list (28.9), and every enabled-with-disabled-prerequisite pair (28.8), the default state included: with `structure.hybrid_record_map` on by default, disabling `decide.mdl` alone is a `ConfigError` naming both (the strict reading of 28.8; the Evaluation_Harness disables dependents transitively for ablations, 35.10). Enabling a Technique registered as unimplemented is also a `ConfigError`, which lets the registry be complete from day one while techniques are still being built.

### Technique registry

```python
@dataclass(frozen=True)
class TechniqueSpec:
    id: str; area: str; tier: Literal["must", "should", "could"]
    default_enabled: bool; implemented: bool
    prerequisites: tuple[str, ...]
    superlinear: bool; sample_param: str | None
    thresholds: tuple[str, ...]               # Learned_Thresholds it reads

@dataclass(frozen=True)
class DecisionPointSpec:
    kind: str; fallback_doc: str
    serving: tuple[str, ...]                  # Technique ids in priority order; serves() and rank() derive from it
    tie_rule: str | None                      # name of the mandated description-length tie rule
    gates: tuple[tuple[str, str], ...]        # (serving Technique, Technique that must also be enabled)
    fallback: Callable[[View], Outcome]       # constant outcome; invokes no Technique (28.3)
```

The 35 Techniques of Table 1 are below. Default state is enabled for every implemented Technique. The only declared prerequisite is `structure.hybrid_record_map` → `decide.mdl`, because 4.5 is defined purely as an MDL comparison. Other Techniques use the MDL_Scorer internally (for example 13.8, 14.2, 15.6, 16.2) and do not depend on the `decide.mdl` toggle, which only governs generic Decision_Point selection (19.3).

| Area | Technique ids | Tier |
|---|---|---|
| Variants | `variants.minhash_lsh`, `variants.dbscan`, `variants.hdbscan`, `variants.bernoulli_mixture` | Must |
| Field groups | `groups.fpgrowth_slim` (Should), `groups.bmf` (Could) | |
| Structure | `structure.hybrid_record_map`, `structure.shared_defs`, `structure.recursion` (Should); `structure.array_grammar` (Could) | |
| Rules | `rules.cooccurrence` (Must); `rules.decision_trees`, `rules.exclusion` (Should); `rules.keys`, `rules.fd_ind` (Could) | |
| Values | `values.latent_type`, `values.format`, `values.enum_estimation`, `values.bounds` (Must); `values.pattern` (Should); `values.semantic_type` (Could) | |
| Robustness | `robust.isolation_forest`, `robust.lof`, `robust.mdl_exceptions` (Should); `robust.change_point` (Could) | |
| Decisions | `decide.mdl`, `decide.dm_record_map`, `decide.dm_closed_record`, `decide.dm_tuple_list`, `decide.dm_closed_enum`, `decide.dm_merge_split` (Must); `decide.weak_supervision` (Should) | |
| Corpus | `corpus.name_suggest`, `corpus.nearest_schema` (Should); `corpus.cf_suggest` (Could) | |

Decision_Point kinds, serving Techniques in priority order, and Fallback_Behaviors:

| Decision_Point kind | Served by (priority) | Fallback_Behavior | Req |
|---|---|---|---|
| `record_or_map` | `decide.dm_record_map`, `decide.mdl` | Record | 4.10 |
| `record_map_partition` | `structure.hybrid_record_map` | no partition | 4.5 |
| `closed_or_open_record` | `decide.dm_closed_record`, `decide.mdl` | open (matches Naive_Merge) | 4.7 |
| `variant_grouping` | `variants.minhash_lsh`, `variants.dbscan`, `variants.hdbscan`, `variants.bernoulli_mixture` (selection by `decide.mdl`) | one Variant | 5.10 |
| `merge_or_split` (at one Path, or across Paths for `$defs`) | `decide.dm_merge_split`, `decide.mdl` | keep separate (split) | 5.11, 8.3 |
| `field_groups` | `groups.fpgrowth_slim`, `groups.bmf` | no Field_Groups | 6.9 |
| `tuple_or_list` | `decide.dm_tuple_list`, `decide.mdl` | List | 7.10 |
| `array_pattern` | `structure.array_grammar` | schema of 7.2–7.4 | 7.5 |
| `shared_definition` | `structure.shared_defs`, `structure.recursion` (always by description length; equal lengths give inline) | inline | 8.7, 8.8 |
| `cooccurrence_rule` | `rules.cooccurrence` (MDL if `decide.mdl`, else Confidence threshold) | no rules | 9.9 |
| `discriminator` | `rules.decision_trees` | none | 10.6 |
| `exclusion_rule` | `rules.exclusion` | none | 11.7 |
| `key` / `reference` / `fd` | `rules.keys` / `rules.fd_ind` | none | 12.9, 12.10 |
| `string_constraint` (Format/Pattern) | `values.latent_type`, `values.format`, `values.semantic_type`, `corpus.name_suggest`, `corpus.cf_suggest`, `values.pattern` | none | 13.9, 14.6 |
| `closed_or_open_enum` | `decide.dm_closed_enum` (only while `values.enum_estimation` is on), `values.enum_estimation` | open | 15.7 |
| `bound` | `values.bounds` | omit | 16.8 |
| `document_outlier` | `robust.isolation_forest`, `robust.lof` | not flagged | 17.7 |
| `value_exception` | `robust.mdl_exceptions` | widen | 17.8 |
| `version_split` | `robust.change_point` | single schema | 18.10 |
| `suggestion` | `corpus.name_suggest`, `corpus.cf_suggest` | no suggestion | 24.8 |
| `relaxation` | `decide.mdl` | documented candidate order (least widening first: add value/type, loosen to next bound candidate, re-induce, then remove) | 3.3 |
| `judgment_model` | `decide.weak_supervision` | synthetic-only Decision_Model | 23.9 |

With every Technique disabled, each fallback reproduces Naive_Merge exactly: Record, open, one Variant, List, no enums, bounds, Formats, or rules, `required` = present in all objects, and the integer rule. `type` and `required` come from the Baseline_Rules, so their records name `baseline:type` and `baseline:required` in this run as in every other (26.13). Requirement 28.5 is checked both structurally and with the Subschema_Checker.

### Learned_Thresholds and Resource_Parameters

```python
@dataclass(frozen=True)
class ThresholdSpec:
    name: str; technique: str; decision_point: str
    objective: str                            # registered objective function name
    admissible: tuple[float, float]; integer: bool
    grid: Callable[[ValidationExamples], Sequence[float]]   # candidate values (quantiles of the statistic); the range ends are always tried
```

Fitting is a deterministic grid search that maximizes the objective on validation-split examples. Ties go to the smallest value. The fitted value, objective value, example count, and Training_Data id are stored (20.3, 20.4). The grid is the 33 quantiles, in steps of 1/32, of the statistic the Learned_Threshold is compared with, as the examples hold it, and both ends of the admissible range. `learn/fitting.py` holds the fit and the `OBJECTIVES` registry of objective functions and their example builders.

- *Grouping objective.* An example is a Path of a collection with objects written along two or more object branches; an object under nested choices has their combination as its class. The score is the mean adjusted Rand index over the examples. The statistics are the pairwise key-set Jaccards and signature distances, the objects per signature and per branch, and the signatures per branch.
- *Co-occurrence objective.* An example is a Path labeled `record` and `merged` where the documents hold an object; Maps are left out, since the Inferrer mines none. The declared rules are those that bind every object at the Path: what stands below `then`, `else`, or one of several object branches is not counted. F1 is computed over all examples together, so a schema without a rule still counts against rules of chance. When no validation-split schema declares a rule at such a Path there is no example, and both Learned_Thresholds are omitted. The statistics are the Support counts of the mined candidates and their Laplace Confidences.

| Learned_Threshold | Objective on validation data |
|---|---|
| `lsh.keyset_jaccard`, `dbscan.eps`, `dbscan.min_samples`, `hdbscan.min_cluster_size` | adjusted Rand index of the grouping versus ground-truth branches |
| `cooccur.min_support`, `cooccur.min_confidence` | F1 of emitted `dependentRequired` versus the source schema |
| `tagged.branch_support` | F1 of Tagged_Union branches versus the source schema |
| `exclusion.min_confidence` | F1 of Exclusion_Rules versus the source schema |
| `lf.<id>.*` | correct minus wrong votes of the Labeling_Function on the validation-split synthetic examples (read only by the Trainer, so a bundle without them is complete at inference) |
| `keys.min_confidence`, `ind.min_confidence`, `fd.min_confidence` | F1 where "true" means the candidate found on one half of a collection still holds on the other half (schemas rarely declare keys or FDs); a candidate of which the other half holds no value is no example, and a reference's values are looked for among its key's values in the whole collection |
| `semantic.min_probability` | F1 of the emitted Format/Pattern versus the declared Format |
| `iforest.score`, `lof.score`, `lof.n_neighbors` | F1 of flagging mutation-generated corrupt documents injected into validation collections |
| `changepoint.penalty`, `changepoint.min_segment` | boundary F1 (within `train.cp_tolerance` documents) on concatenations of validation schemas and their mutated successors |
| `corpus.suggest_min_confidence` | F1 of accepted suggestions versus source constraints |

Resource_Parameters and their defaults: `ingest.chunk_size` 2,000; `soundness.max_passes` 5; `minhash.perm` 128; `lsh.bands` 32; `variants.max_components` 10; `variants.em_max_iter` 100 and `variants.em_tol` 1e-6 (Bernoulli-mixture EM); `fpgrowth.min_support` 2 objects; `fpgrowth.max_itemsets` 2,000 (and itemsets of at most 8 fields); `exclusion.max_members` 64 and `exclusion.max_cliques` 2,000 (the maximal cliques of the co-absence graph are exponential in the members); `shared_defs.max_sites` 64, `shared_defs.max_rounds` 32 and `shared_defs.max_merges` 16; `hybrid.max_fields` 64 (the top-j partitions scored at an object Path); `patterns.max_alternatives` 4; `patterns.attempt_budget` 200; `trees.max_depth` 4; `trees.max_values` 32; `outliers.hash_dims` 256; `iforest.n_estimators` 200; `exceptions.max_forms` 16 (the rarest structural forms of a Path judged as exceptions) and `exceptions.max_share` 0.01 (the largest share of the values of a Path one candidate may set aside); sample sizes `sample.dbscan` 5,000 signatures, `sample.hdbscan` 5,000 signatures, `sample.lof` 20,000 documents, `sample.fpgrowth` 50,000 objects, `sample.bmf` 20,000, `sample.trees` 50,000, `sample.fd` 100,000, `sample.patterns` 20,000 distinct values, `sample.changepoint` 20,000; `nearest.ref_depth` 8; `nearest.max_paths` 20,000; `nearest.next` 5; `synth.collections_per_schema` 3; `synth.doc_attempts` 50; `synth.max_depth` 6; `synth.max_nodes` 2,000; `synth.max_schema_nodes` 200,000; `train.max_schemas` 2,000; `train.grid_steps` 32; `ece.bins` 15; `bootstrap.resamples` 2,000; `subschema.comparisons` 10,000; `subschema.samples` 2,000; `bench.run_timeout_s` 1,800; `bench.synth_attempts` 20,000; `bench.certify_max_documents` 0 (no limit); `split.train` 0.70, `split.val` 0.10, `split.heldout` 0.20; `split.max_cutoff` 0.9; `mutation.target` 5; `mutation.attempts` 50; `mutation.site_limit` 20; `ds.max_iter` 100; `ds.tol` 1e-6.

`train.max_schemas` caps the training-split and validation-split schemas one training run uses, together; its default is chosen so that training fits the 29.9 budget on the Reference_Laptop. When the splits hold more, the Trainer samples each split's sorted schema ids in proportion to the split's size with `rng("train.subset", split)`, and the manifest lists the schemas used per split (21.2); schemas left out by the cap are not excluded schemas. Each split gets its share rounded to the nearest, and at least one schema if it has any and the cap is 2 or more, since nothing can be calibrated without a validation-split schema.

`train.grid_steps` is the number of steps between the quantiles tried for a Learned_Threshold; with both ends of its range, at most three values more are tried. The other caps of a training run are `synth.collections_per_schema`, `synth.max_nodes`, `synth.max_schema_nodes`, `synth.doc_attempts`, and the upper end of the generator's size distribution. The seconds and the counts of a run go to its observer (`Trainer.run(cfg, out_dir, observer)`), not into the manifest.

### Model_Bundle and training manifest

```
bundle-<uuid>/
  manifest.json            # 20.4, 20.8, 21.2, 21.5, 21.9, 22.2, 22.6, 22.8, 22.11, 23.5, 23.6, 23.7
  thresholds.json          # ThresholdRecord per Learned_Threshold
  feature_spec.json        # featurizer version, dims, class orders (guards 22.10)
  models/
    dm.<kind>.synthetic.joblib, dm.<kind>.weak.joblib
    semantic_type.joblib, semantic_mapping.json
    label_model.<kind>.json
  corpus/
    index.sqlite           # name/context/constraint counts (training split)
    paths.jsonl            # schema id, source, normalized Path set
    minhash.seed-0.npz     # optional signature cache for the default seed
```

Main manifest fields:

- **Identity:** `bundle_id`, `created` (excluded from 21.7 comparison), `trainer_version`, `training_config`, `seed`.
- **Inputs:** `schema_split {id, seed}`, `schemas {train: [...], val: [...]}`, `excluded_schemas [{id, reason}]`, `unlabeled_collections [...]`, `ws_excluded [...]`, `ws_removed_docs`.
- **Generation:** `collections [{schema_id, k, split, sampled_params}]`, `example_exclusions {kind: {cause: count}}`.
- **Artifacts:** `omitted_artifacts [{artifact, reason, class_counts}]`, `metrics {model: {n_val, acc, macro_f1, ece_before, ece_after}}`, `labeling_functions [{id, kind, source, coverage, conflict, est_acc, measured_acc}]` (null where a function never votes), `ws_examples {kind: n}`.
- **Integrity:** `artifacts {name: {path, sha256}}` lists every file under `models/` and `corpus/` with the SHA-256 of its bytes.

Lists and object keys of the manifest have one fixed order, and models are pickled with a fixed protocol and without compression, so two equal runs write the same bytes but for `bundle_id` and `created`; `comparable(manifest)` removes these two. The writer refuses to write an artifact that the manifest lists as omitted.

Joblib files are pickles, and unpickling can run arbitrary code, so only trusted bundles should be loaded; the user documentation says so. The reader verifies an artifact's SHA-256 before it unpickles or reads the file, and treats a missing file or a digest mismatch as a missing artifact: the Fallback_Behavior applies and the substitution is recorded with cause `checksum` (21.10). The digest catches corrupted or swapped files, not a malicious bundle whose manifest matches its files. `thresholds.json` and `feature_spec.json` are plain JSON, validated when read. The loader checks `feature_spec.json` against the running featurizer and treats a mismatch as a missing model (21.10).

### Inference_Report and explanation file

`report.json` is canonical JSON with these top-level sections:

| Section | Contents |
|---|---|
| `run` | effective config, seed, bundle id, jsinfer and CPython versions, locked package versions via `importlib.metadata` |
| `ingestion` | errors, skipped count |
| `thresholds` | Learned_Thresholds read, with value and bundle id |
| `resources` | Resource_Parameters read, with value and default/user origin |
| `substitutions` | missing or invalid models and thresholds, with fallbacks applied |
| `outliers` | Flagged_Items, abandonment |
| `versions` | ordering key choice, change-point criterion values, segments |
| `decisions` | per Decision_Point: kind, Path, method, candidates and scores, cut-off source |
| `rejected` | Field_Groups, rules, enums, Formats, Patterns, suggestions, `$defs`, keys |
| `soundness` | counts per version (3.4), removed Constraints, and per change whether the Widening check accepted it or the next pass covered it (3.5) |
| `kernel` | Kernel version, digest of its compiled source, the verified-build stamp (39.9), and, when `output.certify` is on, the documents and schemas checked |
| `nearest` | nearest known schema results |
| `timings` | per-stage wall-clock seconds |
| `status` | `ok` or `failed` with stage and error |

`explanation.json` is `{"format": 1, "records": {<JSON Pointer>: ProvenanceRecord}}`, with pointers sorted in code-point order and written by the same canonical encoder (26.5, 26.8).

`certificate.json` is described under Components, Kernel. It holds no timing, timestamp, or worker count, so it is byte-identical across the runs 27.5 compares (38.6); the certify runtime of 38.8 goes to the command's own output. One Resource_Parameter, `certify.max_rejections` (default 20), caps the rejections `certify` reports (38.3).

## Key Algorithms

### MDL encoding

All lengths are in bits. `DL(candidate) = M(node) + D(node, view)`, where D includes the exception bits.

**Primitive codes** (`mdl/codes.py`):

| Code | Definition |
|---|---|
| `LN(n)`, n ≥ 1 | Rissanen universal integer code: `log2(2.865064) + log2 n + log2 log2 n + …` (positive terms only) |
| `LN0(n)`, n ≥ 0 | `LN(n + 1)` |
| `LZ(z)` | `1 + LN0(abs(z))` (sign bit) |
| `UNI(k)` | `log2 k` (0 when k ≤ 1) |
| `SUB(r, p)` | `LN0(r) + log2 C(p, r)`, a subset of size r from p |
| `CAT(c₁…c_k)` | KT/Dirichlet(½) sequence code: `log2 Γ(n + k/2) − log2 Γ(k/2) − Σᵢ [log2 Γ(cᵢ + ½) − log2 Γ(½)]`, computed with `math.lgamma`. It depends only on the counts |
| `STR(s)` | `LN0(b) + 8b`, where b = UTF-8 byte length |
| `NUM(x)` | integer: `LZ(x)`. Non-integral: shortest decimal `m·10^e` with m having no trailing zeros, coded as `LZ(m) + LZ(e)` |
| `BOUND(v)` | `UNI(3)` family flag plus the family part: decimal `LZ(m) + LZ(e)` (the minimal `m·10^e`), zero `0`, or integer limit `UNI(16)`. Round numbers and 0 are cheap |
| `U(v)` (universal value) | `UNI(7)` type tag plus: null 0; boolean 1; number `NUM`; string `STR`; array `LN0(len) + Σ U(e)`; object `LN0(#k) + Σ (STR(k) + U(val))` |

**Model bits.** `M(node) = LN0(#kw) + Σ_kw [UNI(|KW|) + M_kw]`, where |KW| is the size of the supported keyword vocabulary:

| Keyword | `M_kw` |
|---|---|
| `type` | `SUB(k, 7)` |
| `properties` | `LN0(p) + Σ (STR(name) + M(sub))` |
| `required` | `SUB(r, p)` |
| `additionalProperties` | `1 + [M(sub) if schema]`. The value `false` (a closed Record) costs exactly 1 bit: it pays no `UNI(\|KW\|)` and is not counted in `#kw`, so that a closed Record costs one model bit more than the open one, as the Judgment-call table states |
| `patternProperties` | `LN0(q) + Σ (M_re + M(sub))` |
| `propertyNames`, `contains`, `not` | `M(sub)` |
| `items` | `1 + [M(sub) if schema]` |
| `prefixItems` | `LN0(len) + Σ M(sub)` |
| `enum` | `LN0(m) + Σ U(v)` |
| `const` | `U(v)` |
| `format` | `UNI(10)` |
| `pattern` | `M_re` |
| any bound | `BOUND(v)` |
| `uniqueItems` | 0 |
| `anyOf` / `oneOf` | `LN0(b) + Σ M(branch)` |
| `dependentRequired` | `LN0(e) + Σ [UNI(p) + SUB(k, p − 1)]` |
| `$ref` | `UNI(D)` |
| `$defs` | `LN0(D) + Σ M(def)` (names are derived, so they cost 0 bits) |
| `x-latent-type` | `UNI(6)` |
| `x-array-pattern` | grammar size |
| other `x-` annotations | constant |

`M_re` for a safe-regex AST is `LN0(#alternatives)` plus, per alternative, `LN0(#tokens)` plus per token `UNI(#token kinds)`, plus `8·bytes` for a literal or `UNI(5)` for a class, plus the quantifier `LN0(min) + LN0(max − min)` (or a 1-bit unbounded flag).

**Data bits** are computed recursively over the view, for accepted rows A and rejected rows R:

- **Exceptions.** `EXC = 1 + [CAT(|A|, |R|) + Σ_{r∈R} U(v_r) if R ≠ ∅]`. Each rejected Observation costs at least `UNI(7) > 0`, which is finite (19.2). These bits are reported as `exception_bits`.
- **Type choice.** `CAT(type counts)` over the listed types, or over all 7 when `type` is absent.
- **enum / const.** `CAT(member counts)` replaces the type-specific value code for those rows. `const` costs 0.
- **integer.** With both bounds, `UNI(max − min + 1)` per value. With only a minimum, `LN0(v − min)`; with only a maximum, `LN0(max − v)`. Unbounded, `LZ(v)`. Exclusive bounds shift the range by 1.
- **number (non-integral).** Per value `LN0(d)` for d decimal places, plus `UNI((max − min)·10^d + 1)` with both bounds; with only a minimum, `LN0(⌊(v − min)·10^d⌋)`, and with only a maximum, `LN0(⌊(max − v)·10^d⌋)`, as for an integer; unbounded, `LZ(m)`. Without the one-sided code a minimum alone saved nothing, and since the minimum is decided first with the maximum omitted, no non-integral Path ever got a bound (found in 21, decided 2026-12-11).
- **string.**
  - Length: `UNI(maxLength − minLength + 1)`, one-sided `LN0`, or `LN0(len)` when unbounded.
  - Characters with a `pattern`: the alternative index `UNI(b)` plus, per token, `log2|class|` per character, 0 for literals, and the repetition count as `UNI(max − min + 1)` or `LN0`.
  - Characters with a `format`: `len · log2|Σ_f|`, using a documented per-Format alphabet size (for example 16 for date/time Formats, 17 for `uuid`, 64 for `email`, `hostname`, and `uri`).
  - Otherwise: `8 · utf8len`.

  These alphabet sizes are encoding constants, not decision cut-offs.
- **boolean.** `CAT(true, false)`. **null:** 0.
- **array.** The length is coded like an integer under `minItems`/`maxItems`. A List codes elements under `items`. A Tuple codes position i under `prefixItems[i]`, and positions past the prefix use `items` or become exceptions under `items: false`. `contains` and `uniqueItems` act only as rejection checks.
- **Record.**
  - Each optional property costs `CAT(present, absent)` over the objects. Required properties cost 0.
  - For a `dependentRequired` antecedent → consequent, the consequent's presence is coded only on objects without the antecedent. A Field_Group's presence is coded once.
  - Unknown keys are exceptions when the record is closed. When it is open, `CAT(no extras, extras)` is charged over the objects, plus `LN0(#extra) + Σ (STR(k) + U(v))` for each object that has extras.
  - Child values are coded under their subschemas.
- **Map.** Per object, the key count (bounded uniform or `LN0`), each key under `propertyNames` (as a string) or `STR`, and each value under the value schema.
- **anyOf / oneOf.** `CAT(branch counts)` over the analyzer's assignment of rows to branches (for relaxation scoring: the cheapest accepting branch), plus each branch's data bits. The cheapest accepting branch of a row is that of the row coded alone under each branch that accepts it and everything below it; as built, each branch's own keywords are asked once for all rows, the rows only one branch may accept are scored together under it (all its rows when nothing is rejected, the halves in turn otherwise), and only a row several branches may accept is coded alone. A view of few rows finds its children by binary search in the children's parent rows, so that coding one row does not pass over a whole column.

**Local scoring.** Every candidate at a Decision_Point is scored on the same view (19.3). Descendants a candidate implies are represented by their Naive_Merge subschemas (types and keys, recursively), not by full inference. This keeps scoring O(rows) per candidate while still rewarding child type homogeneity, for example when a Map's values share one type.

**Judgment-call MDL comparisons** (used when the Decision_Model is disabled or missing):

| Judgment_Call | Candidate A | Candidate B |
|---|---|---|
| Record-or-Map | Record: key literals in model bits, presence bits per optional key | Map: one value schema, key literals in data bits |
| Closed-or-Open-Record | closed: +1 model bit plus `f1_keys × mean EXC(singleton-key objects)` (Good–Turing expected unseen keys) | open: `CAT(n, 0)` extras flag |
| Tuple-or-List | `prefixItems` (max length) + `items: false` | single `items` |
| Closed-or-Open-Enum (15.6) | closed: `enum` literals + `CAT(value counts)` + `f1 × mean EXC(singleton values)` | open: type, Format, Pattern, and bound coding only |
| Merge-or-Split | merged: one object schema (union properties, intersection `required`) | `anyOf` of the groups + `CAT(group sizes)` |

The closed candidates charge for expected future exceptions, which models the Good–Turing unseen mass. A collection whose values (or keys) are all singletons therefore rarely closes. 15.5 forces "open" in the extreme case regardless.

### Bound selection (16.2, 16.7)

For one side, the candidates are: omit; the observed extreme; 0; the extreme rounded outward to 1 and to 2 significant digits; and, when all quantities are integers, the 16 signed and unsigned 8/16/32/64-bit limits. Violated candidates are removed, as are negative candidates for lengths and counts. The minimum is decided first with the maximum omitted. The maximum is then decided given the chosen minimum, because the uniform code couples the two. DL ties go to the candidate nearest the extreme, with "omit" treated as farthest. Candidates, the outward rounding, and every comparison with an observed quantity use exact `Fraction` values of the Number_Values, never float arithmetic (16.10), and an integral result is emitted as an `int` literal, so the bound the Validator reads is exactly the candidate that was compared.

### Document_Support (4.12, 14.9, 15.9, 16.9)

The closing Constraints over-fit small Document_Collections. Many Real_Datasets leave only one document, or a handful, to infer from in each fold, and a schema inferred from so few rejects held-out documents through `additionalProperties: false` on user-keyed objects, enums of every observed value, Patterns synthesized from two strings, and bounds at the observed extremes. Every one of those decisions counts Observations at the Path, which arrays and Maps inflate far beyond the document count; none sees how many documents the evidence came from, and the synthetic training draws collection sizes uniformly from 1 to 40, so the Decision_Models rarely see the regime.

Document_Support is the one mechanism that addresses all four families: a closing Constraint candidate is withheld unless it survives leave-one-document-out validation on the collection — for every non-flagged document, the Constraint inferred from the other documents' Observations accepts that document's Observations. It is a validation, not a cut-off (nothing is thresholded; a candidate the collection itself refutes is removed), and it needs no re-inference, since each family has a closed form computed from the `doc` field of the Observations (`decide/support.py`):

| Family | Survives iff | Facts recorded |
|---|---|---|
| Closed_Enum (15.9) | every distinct value occurs in ≥ 2 documents | `documents`, `single_document_values` |
| Closed Record (4.12) | every key under `properties` is held in ≥ 2 documents | `documents`, `single_document_keys` |
| Tuple (7.11) | the arrays of ≥ 2 documents reach the last position (the maximum length) | `documents`, `single_document_positions` |
| Bound rung (16.9) | ≥ 2 documents attain the extreme, or the rung's value recomputed from the extreme over the other documents still covers the observed extreme | `documents`, `leave_one_out_value` |
| Induced Pattern rung (14.9, 14.10) | some fold holds a string no other fold holds, and for each of ≤ 3 document folds, the Pattern induced at that rung from the other folds matches every string only that fold holds | `documents`, `fold`, `held_out`, `unmatched`; or `held_out: 0`, `untested: true` |

With one document nothing can be held out, so every closing Constraint is withheld. The Baseline_Rules `type` and `required` are not Decision_Points and are unaffected: a run with every Technique off must still equal Naive_Merge (28.5), which lists `required` from one document as from many. The rule makes the Good–Turing charges of 15.6 and the closed Record inert in practice without changing them: a value or key with Document_Support ≥ 2 occurs ≥ 2 times, so `f1 = 0` whenever the closed candidate is not withheld.

When the only candidates left are structural and no MDL step runs (for example a closed Record withheld with `decide.mdl` off), the Fallback_Behavior resolves the point and the decision records the serving Technique with the fallback reason `withheld`, a fourth `FallbackReason` beside `disabled`, `missing-threshold`, and `missing-model`.

Withholding never adds a Constraint, so soundness (Requirement 3) is unaffected, and results depend only on the documents and their order (27.6). Pattern folds cost at most three extra inductions per string Path.

### Soundness check and relaxation (Requirement 3)

```mermaid
flowchart TD
    A["Compile covering schema per segment"] --> B["Validate every non-flagged doc<br/>(parallel chunks, including docs left out of samples)"]
    B -->|all valid| Z["Recompute Support of changed Constraints (3.6),<br/>record counts (3.4), and emit"]
    B -->|failures| H{"pass count below soundness.max_passes?"}
    H -->|yes| C["Map errors to ConstraintIds<br/>(evaluation path → keyword location)"]
    C --> D["Group failures by Constraint; collect failing values"]
    D --> E["Widening candidates from the relaxation table"]
    E --> F["DecisionEngine: MDL over the failing node's instances + failing values,<br/>else candidate order"]
    F --> W{"Kernel: Widens(before, after)?"}
    W -->|yes: kind a| G["Apply and record provenance and kind (3.5, 3.6)"]
    W -->|"no, and the edit is a re-induced Pattern: kind b"| G
    W -->|"no, otherwise"| X["Drop the candidate; take the next one<br/>(removal is always accepted, K4)"]
    X --> F
    G --> B
    H -->|no| R["Removal loop: remove each failing Constraint, re-validate (3.7)<br/>at most KeywordCount rounds (3.8)"]
    R --> Z
```

Four properties of this loop are established outside it rather than argued from its code.

- **Monotonicity (3.5).** Each applied change is passed, as the whole covering schema before and after, to the Kernel's `Widens`. A yes means every JSON value accepted before is accepted after (K3), and the change is recorded as kind *a*. The table below is written so that every row but one gets a yes. The exception is re-inducing a Pattern on the union of the old strings and the failing ones: the new Pattern is a different language, not a superset the check can see. That change is recorded as kind *b*, and the pass that follows, which validates every non-flagged document again, is what shows no document was lost. A candidate that gets a no and is not that row is a bug in the table; it is dropped, logged in the report as `soundness.rejected_edits`, and the next candidate is tried.
- **Fragment closure (2.13, 8.9).** Before its first pass the stage converts each covering schema through the adapter. A schema outside the Kernel_Fragment, or one that is not Guarded, stops the run there as an internal error, so every run that produces outputs also produces a Certificate.
- **Termination (3.8).** The removal loop reads `KeywordCount` of the covering schema from the Kernel when it starts and stops with an internal error if it exceeds that many rounds. K4 proves the bound is never reached: each round removes at least one assertion keyword or `false` subschema, and a schema with none accepts everything.
- **The final check (3.9).** The stage returns the model together with a token holding the model's canonical digest, taken right after a pass with no failure. The Schema_Emitter recomputes the digest over the model without Provenance_Records and `x-` keywords and refuses to write when it differs. Provenance finalization, which runs after the last pass, therefore cannot change a Constraint unnoticed (K8 covers the annotations it does add).

Relaxation table. Every operation only widens the schema; the last column is how 3.5 is established:

| Failing keyword | Widening candidates | 3.5 |
|---|---|---|
| `type` | add the missing types (`number` beside `integer` for non-integral values, since `Widens` compares the names as sets); remove | a |
| `enum` / `const` | add the values (`const` becomes `enum`); remove | a |
| `format` | remove | a |
| `pattern` | re-induce on the union (Validator-checked); remove | b for re-induction; a for removal |
| bounds | next looser candidate from the bound ladder that accepts the values; remove | a |
| `required[i]`, `dependentRequired[k]`, `uniqueItems`, `contains`, `propertyNames`, `not` | remove | a |
| `additionalProperties: false` | add the new properties with Naive_Merge subschemas; remove (open) | a |
| `items: false` | replace with the Naive_Merge `items` of the extra elements; remove | a |
| `anyOf` (no branch matches) | relax one branch (branch-local errors come from validating each branch separately); add a branch inferred from the failing values; remove | a |
| `oneOf` (0 or ≥ 2 matches) | convert to `anyOf` (not offered alone when no branch matches, since converting cannot fix that; beside an existing `anyOf`, the converted branches become a new `allOf` entry `{"anyOf": [...]}`); convert plus each `anyOf` candidate; remove | a |
| boolean `false` subschema (outside `items` and `additionalProperties`) | replace with the Naive_Merge of the failing values; replace with `true` (its removal) | a |

A row marked *a* that relaxes a branch or adds one is *b* when the branch edit itself is a re-induced Pattern. `Widens` accepts a `false` subschema becoming any schema, since `false` accepts nothing, which covers the rows that replace `false` with a Naive_Merge subschema.

Two rules keep this monotone (3.5), and they are the same two the Widening check enforces through Monotone_Positions. Constraints inside a `not` or an `if` are never edited; only the whole `not`, or the `if` together with its `then` and `else`, can be removed (widening an `if` condition can narrow the schema). An edit whose node is also reached inside a `not` or an `if` (possible only through a `$defs` entry referenced from both places, which the Inferrer never emits) removes that keyword as part of the candidate rather than withholding the candidate, so the removal loop always has a candidate. Any edit inside a `oneOf` branch also converts that `oneOf` to `anyOf`, since widening one branch can make a previously valid document match two branches. Edits inside a `$defs` entry widen every referencing site, which stays monotone. Failures are processed in target order (the JSON Pointer of the target's node, then keyword, then item, in code-point order), never in document order, so the loop is deterministic and order-insensitive (27.6; Open Decisions, Soundness processing order). Removal is offered last for every failing keyword, `anyOf` and `oneOf` as a whole included, which the removal loop needs; `properties`, `patternProperties`, and `prefixItems` are never removed, because removing them can narrow the schema. A removed subschema that a remaining `$ref` targets moves to the root `$defs` (`relaxed`, `relaxed-2`, …), and its references follow it.

### Determinism and reproducibility (Requirement 27)

- **Seeds.** `rng(purpose, *keys) = np.random.default_rng(SeedSequence(seed, spawn_key=(h(purpose), *map(h, keys))))`, where `h` is a 32-bit BLAKE2b digest of canonical bytes. Streams are keyed by Technique and Path, never by execution order. The default seed is the constant 0 (27.2). sklearn estimators get `random_state` from these streams. Python's `hash()` is never used for anything that reaches output.
- **Ordering.** Sets and dicts are sorted before iteration (keys, Paths, values, signatures, candidates) using code-point and canonical-value orders. A lint test bans iterating a `set` in `src/` without `sorted`.
- **Static rules** (27.14). `tests/unit/test_source_lint.py` walks the AST of every module under `src/jsinfer/` and fails on: iteration over a set or frozenset expression without `sorted`; the builtin `hash()`; and any use of `time`, `datetime.now`/`utcnow`, `os.urandom`, `secrets`, `uuid.uuid1`/`uuid4`, or the module-level `random` and `numpy.random` functions outside an allow-list of four modules: `core/workers.py` and `pipeline/infer.py` (stage timings and the two run timestamps, which 27.12 exempts), `bench/measure.py`, and `learn/bundle.py` (the unique Model_Bundle identifier and its creation timestamp, which 21.7 exempts). The compiled Kernel under `kernel/_generated/` is compiler output and is not scanned; its determinism follows from the Dafny functions being pure. Random streams come only from `core.determinism.rng`. These are the criteria whose Verification_Method is Static.
- **Parallelism.** Work units (document chunks, top-level Paths) are defined by data, not by the worker count. joblib returns results in submission order, and reductions are integer counts or `math.fsum`. Each task (flattening, Ingestor parsing, soundness validation) runs with the OpenMP and BLAS pools that threadpoolctl controls limited to one thread (`core.workers.single_threaded`), with one worker too, where tasks run in the calling process, so a task sees one thread whatever the worker count. The limit is not safe when several host threads run inference at once, and does not reach a library first loaded inside a task (the task modules load numpy and scikit-learn at import, so the limit reaches both).
- **Canonical output.** Schemas, explanation files, and reports use the canonical stdlib encoder. Stored documents keep the key order they were written in (`canonical_bytes`); every digest is taken over the form with object keys in code-point order (`sorted_canonical_bytes`), so key order never changes a digest. Timings and timestamps live only in the `timings` and `run` sections, which 27.12 excludes.
- **Order-insensitivity** (27.6). Value and key ids are assigned in sorted order, and every decision depends on multisets. IF and LOF fit on canonically sorted feature rows. The soundness stage processes failing targets in target order (node pointer, keyword, item) and scores relaxations on multisets. Only sampling and change-point detection depend on document order.
- **Checks.** Property 46 runs each example in three subprocesses, `PYTHONHASHSEED` 0 with 1 worker, 1 with 2 workers, and `random` with 4 workers, each writing to a different output directory, so every pair of runs differs in all three respects (a 3×3 grid would help attribute a difference but find no more). The subprocesses are long-lived drivers that call `cli.main` per run and restart after staggered run counts, so cold and warm runs are compared and `random` draws new seeds.

### Sampling for super-linear Techniques (29.8)

`sample_rows(view, k, rng) = sorted(rng.choice(n, size=k, replace=False))` when `n > k`, applied to Observations (rows) for the Technique's view. Techniques marked `superlinear` in the registry are DBSCAN, HDBSCAN, LOF, FP-growth, BMF, decision trees, FD/IND discovery, pattern induction (over distinct values), and change points. Constraints derived from a sample are still checked against all non-flagged Observations (14.7, 3.2). Support always uses all Observations, and the sample counts go into the Provenance_Record (26.4).

### Evaluation harness details

- **Corpus and splits** (30):
  - SchemaStore is loaded from a pinned git commit (`src/schemas/json`, `src/test/<name>`, `src/negative_test/<name>`, catalog versions), and JSONSchemaBench from a pinned dataset revision.
  - Normalized Path sets are MinHashed. Exact Jaccard is computed on LSH candidate pairs.
  - The near-duplicate cut-off comes from a 1–3 component Gaussian mixture on the logit of candidate-pair similarities, selected by BIC. The selected value is where the highest-mean component's posterior reaches 0.5, or 1.0 when BIC picks one component; the effective cut-off is that value capped at `split.max_cutoff` (default 0.9), so pairs at or above the cap always group (Open Decisions).
  - Groups are formed by union-find over catalog versions and over pairs above the cut-off.
  - Forced held-out groups (Real_Dataset schemas) are assigned first. The remaining groups are shuffled by seed, stably sorted by descending size, and each is assigned to the split with the largest deficit relative to its target proportion.
  - The split file stores everything 30.4 lists.
- **Mutations** (32, `learn/mutations.py`) replace one site with a violation form, generate from the mutated schema, and keep distinct candidates that the ground truth rejects:

  | Operator | Violation form at the site |
  |---|---|
  | remove required field | f's property → `false`, f removed from `required` |
  | add undeclared property | new property name added to `properties` and `required` |
  | change type | `type` → a disjoint type set |
  | enum non-member | `enum`/`const` → `const` of a fresh value of the same type |
  | violate Pattern | `pattern: p` → `not: {pattern: p}` |
  | violate Format | `format: f` → `type: string, not: {format: f}` |
  | violate numeric bound | `maximum: m` → `exclusiveMinimum: m`, and so on; `multipleOf: k` → `not: {multipleOf: k}` |
  | violate length or count bound | `maxLength: L` → `minLength: L+1`, and the analogues for items and properties |
  | reorder Tuple positions | swap two differing `prefixItems` entries |
  | pair Discriminator with other fields | branch A's `const` → branch B's value |
  | break Co_Occurrence_Rule | entry `a → [b…]` → `required: [a]` plus `not: {required: [b]}` |
  | combine exclusive fields | `not: {required: [a, b]}` → `required: [a, b]` (for `oneOf`: one branch requiring both groups) |
  | duplicate element | `uniqueItems: true` → `not: {uniqueItems: true}` |
- **Metrics:**
  - Recall, negative rejection rate, and harmonic mean follow 31.3–31.5. Undefined values (`None`) propagate (31.14).
  - Judgment accuracy reuses `derive_labels` on the inferred schema (31.9).
  - Constraint precision and recall align Paths with `align()` (31.10).
  - The inclusion relation (31.7) is reported as a secondary table with its coverage: the share of pairs whose relation is settled, undecided, and unsupported. Unsupported pairs are those with a construct outside the Kernel_Fragment, such as `multipleOf`. Recall and negative rejection stay the headline metrics.
  - The 95% percentile bootstrap uses `bootstrap.resamples` seeded resamples. The paired test resamples schema or dataset pairs, and its two-sided p-value is `min(1, 2·min(P*(Δ ≤ 0), P*(Δ ≥ 0)))` (35.1, 35.2).
  - ECE is the count-weighted mean absolute gap over non-empty equal-width bins (21.5, 35.6).
- **Real datasets** (33): manifest entries and SchemaStore test sets are cleaned per 33.5. Folds come from a seeded permutation split into min(k, n) parts (33.3). Negatives are generated when none are supplied (33.4).

### Performance budget (29.6, 29.7)

The design point is 100k documents, ≤ 2 KB each, ≤ 1,000 Paths, depth 10, 8 cores.

| Stage | Estimate | Peak memory |
|---|---|---|
| Ingestion and flattening | ~60–120 s across 8 workers (pure-Python walk, about 10M Observations) | columns ~40 B/row → ~0.4 GB; DocumentStore ~0.2 GB; value tables ~0.5–1 GB |
| Inference | vectorized per view; super-linear techniques capped by their samples | small |
| Soundness validation | ~10–20 s (jsonschema-rs plus an orjson re-parse) | small |

The remaining budget is held for MDL scoring and clustering. Worker memory is bounded by memmapped inputs and per-chunk partial stores. A nightly benchmark (`tests/perf`) generates the reference collection and checks the median of 3 runs, plus the summed peak RSS from psutil. Training (29.9) is bounded by `synth.collections_per_schema`, `train.max_schemas`, and sample caps, and is profiled on the Reference_Laptop.

### Delivery plan

| Milestone | Contents (Must unless noted) |
|---|---|
| M1 Core | Paths, store and views, Ingestor, Naive_Merge, Emitter and Loader, Validator, config and registry (all 35 Techniques registered), report, provenance skeleton |
| M2 Decisions | MDL_Scorer, DecisionEngine, Record/Map, closed record, Tuple/List, Variants (all 4 groupings) with Merge/Split, types, latent types, Formats, enums, bounds, co-occurrence, soundness loop |
| M3 Learning | Synthetic_Generator, labels, featurizers, Decision_Models and calibration, Learned_Threshold fitting, bundle |
| M4 Harness | corpus loader, splits, leakage, mutations, synthetic and real benchmarks, Naive_Merge and JSONoid adapters, metrics, bootstrap, ablation, reporting |
| M5 Should | hybrid Record/Map, Field_Groups (FP-growth), `$defs` and recursion, Tagged_Unions, exclusions, patterns, IF/LOF, MDL exceptions, weak supervision, name suggestions, nearest schema, ReCG adapter, robustness, calibration, resume |
| M6 Could | array grammar, keys/FD/IND, Semantic_Type_Classifier, change points and versioning study, CF suggestions, BMF |
| M0 Feasibility and Kernel core (first) | Pin Dafny and Z3; a small Dafny `Json` + `Check` for `type` and `properties` compiled to Python and called through a stub adapter; measure documents per second on the 29.6 collection; decide Dafny or a fallback (Open Decisions). Then `Json`, `Schema`, `Valid`, `Check` (K1), `Naive` (K2), `Widen` (K3, K4), `Strip` (K8); the adapter; `verify` and `trace`; the registers and the verified-build stamp |
| Kernel work inside M1 and M2 | The 27.14 lint; Validator/Kernel and Naive_Merge conformance (Properties 61, 62); `Widens` wired into the soundness loop, the 3.8 bound, the 3.9 digest; the Certificate and `certify` (Properties 60, 63) |
| Kernel work inside M5 | `Build` (K5), `Disjoint` and `oneOf` emission (K6, Property 64), `Canon` (K7), `RefFold` (K9); `--cross-check`, `output.certify`, harness certification with cross-checking (38.7); solver seeds and the mutation audit |
| Kernel work inside M6 | `Regex` (K10) and the reference leg of Property 24; the user documentation of the guarantees; the final traceability pass |

M0 comes before M1: the Kernel core depends on nothing else, and the soundness stage of M2 is built on it rather than retrofitted.

## Correctness Properties

*A property is a characteristic or behavior that should hold true across all valid executions of a system-essentially, a formal statement about what the system should do. Properties serve as the bridge between human-readable specifications and machine-verifiable correctness guarantees.*

PBT applies to this feature. Most of the system consists of parsers, serializers, data transformations, and decision logic over generated inputs. The properties below are the set that remains after removing properties that others imply. Configuration-specific fallbacks, CLI wiring, training-run contents, and performance targets are covered by example, integration, and smoke tests (see Testing Strategy).

Properties come in two strengths. A **Kernel theorem** (K1–K11) is proven in Dafny for every schema, value, and oracle; no input can falsify it. A **property** (1–65) is tested on generated inputs. Where a theorem exists, the property tied to it has a different role: there the property does not carry the guarantee; it checks that the code outside the Kernel matches the thing the theorem is about.

### Kernel theorems

Each is a lemma in the named module, verified with no `assume` and no axiom outside the Trusted_Assumption register. The proof idea is given so the size of each is visible.

| | Statement | Module, lemma | Proof idea | Establishes |
|---|---|---|---|---|
| K1 | `Check(r, v, o).Accept? <==> Valid(r, v, o)`, and a `Reject` names a keyword v fails (`Check.NamesFailure`); the same for a `$defs` entry (`Check.CheckEntryCorrect`) | `Check.CheckCorrect` | Induction on the measure of `Valid`; `Check` mirrors it keyword by keyword | 36.3, 38 |
| K2 | `Join` is associative, commutative, idempotent; `Valid(NaiveOf(v), v)`; `Join(a, NaiveOf(v)) == a ==> Valid(a, v)` (a schema that absorbs a value's schema accepts the value). The stronger-looking `Valid(a, v) ==> Valid(Join(a, b), v)` is false: `NaiveOf({})` accepts `{"k": 1}`, and its join with `NaiveOf({"k": "x"})` does not | `Naive.JoinSemilattice`, `Naive.JoinSound` | Structural induction on the two schemas; types are sets, `required` is intersection, `properties` is a pointwise join | 3.1, 27.5, 27.6, 28.5 for the Baseline_Rules |
| K3 | `Widens(r, r') ==> forall v :: Valid(r, v) ==> Valid(r', v)`; reflexive, transitive | `Widen.WidensSound`, `Widen.WidensIsReflexive`, `Widen.WidensIsTransitive` | Induction on the measure of `Valid` (`Mono`), one lemma per keyword; what is kept under `not`, `if` and `oneOf` refers only to entries that do not change and so accepts the same values in both roots (`Same`). Reflexivity for roots whose references resolve; transitivity when the middle root holds every entry both ends hold | 3.5, 28.5 |
| K4 | `RemoveAt` of a Removable_Keyword at a Monotone_Position is accepted by `Widens` and lowers `KeywordCount` (the Removable_Keyword count); `KeywordCount(r) == 0 ==> forall v :: Valid(r, v)` | `Widen.RemovalProgress`, `Widen.EmptyAcceptsAll`, `Widen.RemovalRunIsBounded` | Induction on the pointer, with a case per removed keyword; the second by induction on the schema | 3.7, 3.8 |
| K5 | Each `Build` constructor, given a finite set of values, yields a Constraint all of them satisfy | `Build.*Sound` | Direct from the definitions, one short lemma each | 4.8, 7.3, 7.4, 9.7, 12.7, 15.3, 16.6 |
| K6 | All pairs `Disjoint` ==> at most one branch accepts any v, so `oneOf` and `anyOf` over them agree | `Disjoint.DisjointSound`, `Disjoint.OneOfIsAnyOf` | The two syntactic cases each give a property on which the branches contradict | 5.5, 10.7 |
| K7 | `Canon` is idempotent and preserves `Valid`; `Canon(a) == Canon(b)` iff a and b are equal with the four lists read as sets | `Canon.CanonFaithful` | Sorting and deduplicating a list does not change its set, and two lists with one set sort to one list (`Canon.SortGoesByMembers`) | 2.3, 2.7 |
| K8 | `Valid(r, v) <==> Valid(Strip(r), v)` | `Canon.AnnotationsNeutral` | `Valid` never reads the stripped fields | 26.11, 3.9 |
| K9 | A value one schema accepts, `anyOf` over the list accepts; folding a subschema into a `$defs` entry identical to it, or unfolding one, preserves `Valid` | `Canon.AnyOfIntro`, `Canon.RefFold` | Unfold `Valid` once; the folded document is Guarded because `Fold` asks `Guard` | 8.2, 8.4, 18.8 |
| K10 | `Matches(e, s) <==> InLang(e, s)`, and `InLang` is a set of whole strings | `Regex.MatchesCorrect` | Brzozowski: `InLang(e, [c] + s) <==> InLang(Deriv(e, c), s)` and `Nullable(e) <==> InLang(e, [])` | 37.10; 14.3, 14.4, 14.5 |
| K11 | `Includes(depth, comparisons, a, b) ==> forall v, o :: Valid(a, v, o) ==> Valid(b, v, o)`; and a value `Check` accepts for a and rejects for b shows that `Includes(a, b)` is false under every limit | `Include.IncludesSound`, `Include.CounterexampleRefutes` | Induction on the size of the value and then on the limit: every goal `Start` gives for a question implies it (one lemma per group of keywords), and a remembered question is used only for a smaller value | 37.11, 36.11, 31.7 |

What these do not say: that the Python outside the Kernel calls them correctly (the conformance properties 61–62 and the Certificate cover that), or that a K5 constructor is the code that builds an `enum` in `values/enums.py` (it is the rule that code is tested against; Property 23 and the final pass tie them together).

### Ingestion and schema I/O

### Property 1: Ingestion matches the reference model
*For any* generated input tree of `.json`, `.jsonl`, `.ndjson`, and other files (mixed-case extensions, dotfiles, symlinks, nested directories, LF/CRLF, blank and whitespace-only lines, invalid documents and constructs that RFC 8259 forbids), with array unwrapping on or off, the Ingestor's documents, indices, skipped entries (path, line, reason), and skipped count equal those of a straightforward reference enumerator.
**Validates: Requirements 1.1, 1.2, 1.3, 1.5, 1.7, 1.9, 1.11**

### Property 2: Parsing fidelity
*For any* JSON value, including integers outside the 64-bit range and arbitrary Unicode strings, serialized as UTF-8 with or without a single leading BOM, ingestion yields a value equal to the original with every integer preserved exactly.
**Validates: Requirements 1.4, 1.6**

### Property 3: Schema emit/load round trip
*For any* Schema_Model produced by the Inferrer (including each Schema_Version), *for any* generated Schema_Model in the supported keyword grammar, and *for any* fully supported Schema_Corpus schema loaded once, emitting and then loading yields a fully supported Schema_Model equal to the original under the equality of 2.7.
**Validates: Requirements 2.4, 2.7, 2.8**

### Property 4: Emitted schemas are well-formed and canonical
*For any* Schema_Model, the emitted document validates against the draft 2020-12 meta-schema, carries `$schema` only at the root, uses an `x-` prefix for every keyword outside the 2020-12 vocabularies, and is byte-identical across every permutation of the order in which its Constraints were added.
**Validates: Requirements 2.1, 2.2, 2.3**

### Property 5: Draft translation preserves verdicts
*For any* generated draft-04/06/07/2019-09 schema in the translatable grammar, any generated instance, and every SchemaStore test document of a fully supported schema, the Validator's verdict against the original schema under its declared draft equals its verdict against the emitted form of the loaded schema, with `format` asserted.
**Validates: Requirements 2.5, 2.9, 34.5**

### Property 6: Loader accounting
*For any* supported schema into which unsupported constructs, unknown non-vocabulary keywords, annotations, and `x-` keywords are injected at random pointers, the loaded model omits exactly the unsupported and unknown keywords and records each with its pointer. It retains the annotations and `x-` keywords, is marked partially supported if and only if an unsupported construct was injected, and records an assumed dialect if and only if no recognized `$schema` is declared.
**Validates: Requirements 2.6, 2.10, 2.11**

### Soundness

### Property 7: Soundness on non-flagged documents
*For any* Document_Collection and any valid Run_Configuration (random Technique toggles that respect prerequisites, small `soundness.max_passes`, and sampling enabled), every parsed document that is not a Flagged_Document validates with `format` asserted against the schema of its covering Schema_Version (or the single schema), and against the combined schema when versions are emitted. The emitted model's digest equals the digest taken after the last clean validation pass, and a model changed after that pass (injected by the test) is refused by the Schema_Emitter.
**Validates: Requirements 3.1, 3.2, 3.3, 3.7, 3.9, 8.3**
**Method:** Checked in every run (3.9); this property tests the check itself. With `output.certify` on, the same claim is re-established on the Kernel's `Valid` (K1).

### Property 8: Relaxation monotonicity
*For any* schema, any set of documents, and any sequence of operations from the relaxation table (including edits inside `oneOf` branches and removals of `not`), every document that validated before an operation still validates after it. Every operation other than a Pattern re-induction is accepted by the Kernel's `Widens` and recorded as kind *a*; a re-induction is recorded as kind *b*; and an edit that narrows the schema (injected by the test: a change inside a `not`, a removal inside a `oneOf` branch without the conversion) is refused.
**Validates: Requirements 3.5**
**Method:** Proof (K3) for kind *a*; this property checks that the loop consults the check and that the table's rows are within what the check accepts.

### Property 9: Soundness bookkeeping
*For any* run, including runs where over-tight Constraints are injected before the soundness stage:
- the validated-document count equals the parsed documents minus the Flagged_Documents of each schema;
- the first-pass failure count is at most the validated count;
- the number of change records equals the number of relaxations plus removals;
- every relaxed Constraint's Support is consistent with the post-change data;
- the removal loop runs at most `KeywordCount` rounds of the schema it started from.
**Validates: Requirements 3.4, 3.6, 3.8**

### Structure

### Property 10: Object nodes match their classification
*For any* collection and any non-flagged object Path:
- If the Path is a Record, `properties` lists exactly the observed keys. If closed, the schema rejects an otherwise valid object with an added unknown key. If open, it accepts that object.
- If the Path is a Map, the node has a single `additionalProperties` value schema, no `properties` or `required`, and any `propertyNames` Constraint accepts every observed key.
- If the Path is a hybrid, the Record fields and Map entries partition the keys, the recorded partition DL is strictly below both pure encodings, and any `patternProperties` Pattern matches every Map key and no Record field.
**Validates: Requirements 4.2, 4.3, 4.4, 4.5, 4.6, 4.8, 4.9**

### Property 11: Variant partition invariant
*For any* object Path with two or more Object_Signatures and every enabled grouping Technique, the candidate Variants partition the non-flagged objects. Objects with equal signatures share a Variant, the Variant count lies in [1, #signatures], and clustering noise never produces Flagged_Items.
**Validates: Requirements 5.1, 5.2, 5.9**

### Property 12: Variant branch emission
*For any* Path emitted with two or more Variants, there is exactly one branch per Variant, and each branch's `properties` ⊆ the fields observed in its Variant. `oneOf` is used if and only if every pair of branches is disjoint under the definition of 5.5. A merged Variant's schema has the union of fields, a `required` set equal to the intersection, and the union of observed types per field.
**Validates: Requirements 5.4, 5.5, 5.6**

### Property 13: Field_Groups are well-formed and hold
*For any* Variant, every selected Field_Group has at least two fields, contains no Base_Field, is disjoint from the other selected groups, and is all-or-none in every non-flagged object of the Variant. It is emitted as a complete `dependentRequired` clique, and every Base_Field is in `required` in every branch of the family.
**Validates: Requirements 6.5, 6.6, 6.7, 6.8**

### Property 14: Array nodes match their classification
*For any* array Path with at least one element:
- A List emits `items` inferred from all elements and no `prefixItems`.
- A Tuple emits `prefixItems` of length equal to the maximum observed length, plus `items: false` when no array is longer.
- A Path with only empty arrays emits neither keyword.
**Validates: Requirements 7.2, 7.3, 7.4, 7.9**

### Property 15: Array_Pattern soundness and precision
*For any* collection of arrays, the selected Array_Pattern matches every non-flagged array. When it is expressible, the constructed `prefixItems`/`items`/`contains` schema accepts every observed array and rejects every generated array whose element-kind sequence the pattern does not match.
**Validates: Requirements 7.5, 7.6**

### Property 16: Shared definitions are faithful
*For any* emitted schema with `$defs`:
- every `$ref` resolves;
- expanding non-recursive refs yields a schema that gives the same verdicts on all observed documents;
- definition names equal those produced by the reference naming rule of 8.5.

*For any* recursive collection inferred from trees of depth ≤ d, generated trees of depth d + k (with the same node shape) validate.
**Validates: Requirements 8.2, 8.4, 8.5**

### Inter-field rules

### Property 17: Mining primitives equal brute-force references
*For any* small generated object set, the following match exhaustive reference implementations (with exact Jaccard in place of MinHash when the permutation count is maximal):
- LSH candidate groups;
- FP-growth frequent itemsets;
- Co_Occurrence_Rule candidates;
- maximal Exclusion_Rule candidates;
- Key_Constraint candidates (collection and array scope);
- Reference_Constraint candidates;
- Functional_Dependency candidates.
**Validates: Requirements 5.7, 6.3, 9.3, 11.1, 12.1, 12.2, 12.3, 12.4**

### Property 18: Required means always present
*For any* Variant, a field is in `required` if and only if it is present (with any value, including `null`) in every non-flagged object of the Variant. This set equals the Variant's Base_Fields.
**Validates: Requirements 6.1, 9.1, 9.2, 9.7**

### Property 19: Emitted rules hold and are irredundant
*For any* collection:
- every emitted `dependentRequired` entry, Exclusion_Rule (`oneOf` or `not` form), `x-key`, `x-references`, and `x-functional-dependency` holds on all non-flagged Observations;
- no emitted rule has Support or Confidence below its Learned_Threshold;
- the emitted Co_Occurrence_Rules derive every selected rule, and none is derivable from the others plus `required`;
- `uniqueItems` appears only on Lists of scalars that carry a selected Key_Constraint;
- an Exclusion_Rule schema rejects a generated object that combines two members.
**Validates: Requirements 9.5, 9.6, 11.5, 11.6, 12.6, 12.7, 12.8**

### Property 20: Tagged unions are exact
*For any* object Path with a selected Discriminator:
- the Discriminator is present in every object and is a string, integer, or boolean;
- every retained tree split lowers DL;
- dedicated branches carry disjoint `const`/`enum` sets and require the Base_Fields plus the fields common to their group;
- the fallback branch exists if and only if 10.5 or 10.8 applies;
- every non-flagged object validates against exactly one branch.
**Validates: Requirements 10.1, 10.2, 10.4, 10.5, 10.7, 10.8**

### Property 21: Confidence functions are monotone
*For any* expected co-presence counts E₁ < E₂ at one Path, the Exclusion_Rule Confidence satisfies c(E₁) < c(E₂) within [0, 1]. *For any* two Key, Reference, or FD candidates of one kind with equal distinct-to-observation ratios, the candidate with more Observations has Confidence ≥ the other's.
**Validates: Requirements 11.2, 12.5**

### Values

### Property 22: Scalar typing
*For any* scalar Path:
- `type` lists exactly the observed JSON types, with `integer` used if and only if every number has a zero fractional part (`1.0` and `1e3` included) and never together with `number`;
- `x-latent-type` equals a reference classifier's common Latent_Type of the strings, with mixed integer and decimal strings reported as decimal;
- the Format candidate set equals the Formats that at least one string satisfies under the Validator.
**Validates: Requirements 13.1, 13.2, 13.3, 13.4**

### Property 23: Value Constraints are sound
*For any* collection and Run_Configuration, every emitted `format`, `pattern` (including `propertyNames` and `patternProperties` keys), `enum`/`const`, bound, and accepted corpus suggestion accepts every non-flagged value at its Path under the Validator with `format` asserted. At most one Format or Pattern from Requirement 13 is emitted per Path, and no induced Pattern appears on a Path with a selected Format or a Closed_Enum.
**Validates: Requirements 13.6, 13.8, 14.1, 14.3, 14.7, 15.3, 16.6, 24.5**

### Property 24: Pattern anchoring and dialect agreement
*For any* pattern from the safe regex AST and any string (including non-ASCII, astral, `\n`, `\r`, and U+2028 characters, and trailing line terminators), Python `re.search`, the ECMA-262 engine (`regress`), and the Validator return the same result as the Kernel's `Matches` on the AST. That result is true if and only if the unanchored body matches the entire string.
**Validates: Requirements 14.4, 14.5, 39.6**
**Method:** Proof (K10) for the reference; this property ties the three engines to it.

### Property 25: Enum statistics and closure rules
*For any* multiset of scalar values, the computed n, S_obs, f1, f2, Good–Turing, and Chao1 values equal the reference formulas under `enum` equality (`1` equals `1.0`). A Path with f1 = S_obs is judged open, and an emitted `enum` lists each distinct value exactly once (`const` when S_obs = 1).
**Validates: Requirements 15.1, 15.3, 15.5**

### Property 26: Bounds come from the candidate ladder
*For any* set of observed quantities (numbers, string lengths, item counts, key counts), each emitted bound belongs to the candidate set of 16.2, is satisfied by every quantity, and is non-negative for lengths and counts. With a scorer stubbed to produce ties, the selected candidate is the one nearest the observed extreme.
**Validates: Requirements 16.2, 16.3, 16.4, 16.5, 16.7**

### Robustness and versioning

### Property 27: Outlier bookkeeping
*For any* anomaly scores and thresholds, a document is flagged if and only if some enabled detector's score strictly exceeds its threshold. Support totals equal the counts of non-flagged Observations. The report has exactly one entry per Flagged_Item. When flags would cover every document, all flags are dropped and the abandonment is recorded.
**Validates: Requirements 17.1, 17.4, 17.5, 17.9**

### Property 28: Ordering and segmentation
*For any* collection:
- the Ordering_Key is chosen per 18.2–18.4, and falls back to document index when any document breaks the configured timestamp Path;
- the segments are contiguous, cover every document, and number one more than the accepted change points;
- the recorded criterion value of the selected segmentation is ≤ that of zero change points;
- the combined schema has one `anyOf` branch per version in order;
- each diff equals the reference set difference of (Path, keyword) → value maps.
**Validates: Requirements 18.2, 18.3, 18.4, 18.5, 18.6, 18.7, 18.8, 18.11**

### Decisions and learning

### Property 29: MDL_Scorer is well-formed and invariant
*For any* candidate schema node and view:
- model bits, data bits, and their sum are finite and non-negative;
- each rejected Observation adds a positive, finite exception cost;
- the result is bit-identical for every permutation of the view's rows and every chunking of the store.
**Validates: Requirements 19.1, 19.2, 19.6**

### Property 30: DecisionEngine resolution order
*For any* Decision_Point, candidate list (with forced ties), stub Decision_Models, and toggle state, the engine:
- picks the higher calibrated probability when a Decision_Model applies, preferring the weakly supervised model when that Technique is on;
- otherwise picks the minimum DL, breaking ties by the Decision_Point's mandated tie rule if it has one, then model bits, then priority, then candidate order;
- otherwise picks by priority, or else applies the Fallback_Behavior;
- offers exception-bearing candidates only when MDL exception encoding is on; they compete in the MDL step and, even when MDL selection is off, are compared in bits against the winner of a Decision_Model or priority step, with ties going to widening;
- records every candidate with its score, the method, and the resulting Confidence.
**Validates: Requirements 5.3, 6.2, 7.8, 9.4, 10.3, 13.8, 14.2, 17.2, 17.3, 19.3, 19.4, 19.5, 19.7, 22.12, 22.13, 23.8, 23.9, 24.7, 26.3, 28.6, 28.7**

### Property 31: Cut-off provenance
*For any* run, every resolved Decision_Point records either a cut-off source that is "MDL comparison", "Decision_Model comparison" (with the Decision_Model artifact), a model-selection criterion name, or a registered Learned_Threshold, along with the value or the compared scores or probabilities; or, for a constant Fallback_Behavior or a priority selection with no Learned_Threshold applied, that no cut-off was applied. Every Learned_Threshold and Resource_Parameter read is listed in the report with its value and origin.
**Validates: Requirements 20.1, 20.5, 20.7**

### Property 32: Missing artifacts degrade to fallbacks
*For any* Model_Bundle with a random subset of Decision_Models, the Semantic_Type_Classifier, the Corpus_Index, or Learned_Thresholds removed or set out of range, the run completes. Each affected Decision_Point uses its Fallback_Behavior (or MDL for Decision_Models), and each substitution is recorded with the reason.
**Validates: Requirements 20.6, 21.10, 22.14, 24.9**

### Property 33: Generator correctness and determinism
*For any* compilable supported schema, seed, and worker count, every emitted document validates against the source schema. Two runs with the same seed produce byte-identical documents and labels in the same order.
**Validates: Requirements 22.7, 22.9**

### Property 34: Label derivation is consistent
*For any* supported schema, `derive_labels` assigns each (Path, kind) the label dictated by the keyword rules of 22.4, or unknown per 22.5. Evaluating Judgment_Call accuracy of a schema against itself yields 1 for every kind with at least one known label.
**Validates: Requirements 22.4, 22.5, 31.9**

### Property 35: Feature parity
*For any* collection and Judgment_Call, the feature vector computed by the Trainer's featurization pass equals the vector the Inferrer computes at the same view.
**Validates: Requirements 22.10**

### Property 36: Label model and LF statistics are well-formed
*For any* vote matrix with abstentions, Dawid–Skene posteriors lie in [0, 1] and sum to 1 per example, and no label is produced for an example where every LF abstains. LF coverage, conflict rate, and measured accuracy equal their reference definitions.
**Validates: Requirements 23.3, 23.5**

### Property 37: Leakage guards
*For any* manifest of unlabeled collections, Schema_Split, and training manifest:
- Real_Dataset collections and documents equal to Real_Dataset documents never reach weak supervision;
- the benchmark aborts before any run if the training manifest lists a held-out group member, a Real_Dataset collection, or an unknown schema id;
- the benchmark proceeds when none of these is present.
**Validates: Requirements 23.6, 30.7, 30.8, 30.11**

### Schema corpus

### Property 38: Field-name normalization
*For any* token sequence rendered as camelCase, PascalCase, snake_case, kebab-case, or SCREAMING_SNAKE_CASE, all renderings normalize to the same tuple, and normalization is idempotent. A token is lowercase letters followed by digits, and a single-letter token is not followed by another token: the capitalized styles would otherwise produce a digit-to-uppercase transition or a run of uppercase letters, which the rule of 24.2 reads differently from the separated styles.
**Validates: Requirements 24.2**

### Property 39: Suggestions are ranked and accounted for
*For any* generated Corpus_Index content and Path, name-based suggestion Confidences equal the conditional frequencies (with the parent context when it matches), in descending order. CF scores lie in [0, 1]. Duplicate suggestions keep the higher Confidence. Every rejected suggestion is reported with the condition it failed, and no suggestion originates from an excluded schema id.
**Validates: Requirements 24.3, 24.4, 24.6, 30.6**

### Property 40: Nearest known schema
*For any* indexed corpus and query Path set:
- reported similarities are exact Jaccard values in (0, 1], ranked descending with ties by source id, and at most `nearest.next` follow the top one;
- shared and only-in lists are the sorted set differences;
- no result comes from an excluded id;
- querying with the Path set of any indexed schema reports a Nearest_Known_Schema with similarity 1.0.
**Validates: Requirements 25.1, 25.2, 25.3, 25.7, 30.6**

### Explainability

### Property 41: Provenance completeness
*For any* run, every Constraint in every emitted schema has exactly one Provenance_Record. Each record names a registered Technique id, a fallback marker, or a Baseline_Rule marker (`baseline:type` on a `type` Constraint, `baseline:required` on a `required` entry, with no fallback indicator and no resolution), consistent ≤ total, ratio = consistent/total, and Confidence in [0, 1]. For Constraints inside `$defs`, totals include the Observations of every referencing Path. Every Judgment_Call outcome and Good–Turing record is present.
**Validates: Requirements 4.1, 4.7, 7.1, 15.8, 26.1, 26.2, 26.13**

### Property 42: Explanation file integrity
*For any* run, every key of the explanation file resolves to exactly one Constraint in the top-level emitted schema and never to `x-provenance`, and every Constraint is the target of exactly one key. Loading the file and writing it again produces identical bytes.
**Validates: Requirements 26.5, 26.7, 26.8**

### Property 43: Annotation and report neutrality
*For any* collection:
- the schemas emitted with inline provenance on and off accept and reject the same generated documents and load to equal Schema_Models;
- each inline record equals its explanation-file entry;
- disabling nearest-schema lookup leaves the schema and explanation bytes unchanged.
**Validates: Requirements 25.5, 26.6, 26.11**

### Operation and configuration

### Property 44: Configuration round trip and precedence
*For any* Run_Configuration, writing it to TOML and reading it back yields an equal configuration. *For any* assignment of each setting to a flag, the file, or neither, the resolved value comes from the flag, otherwise the file, otherwise the default.
**Validates: Requirements 27.3, 27.4**

### Property 45: Invalid configurations stop before ingestion
*For any* configuration containing unknown settings, wrongly typed or out-of-range values (including worker or sample sizes < 1), or unregistered Technique ids, the Inferrer exits non-zero before reading any document. Its error names every offending setting and lists the registered ids when an id is unknown.
**Validates: Requirements 27.11, 28.9, 29.11**

### Property 46: Byte-identical reproducibility
*For any* collection and Run_Configuration, runs with worker counts in {1, 2, 4}, different `PYTHONHASHSEED` values, and different output directories produce byte-identical schemas (or versions, diffs, and combined schema) and explanation files. Their reports are equal after removing timings, timestamps, and the worker count.
**Validates: Requirements 27.5, 27.12**

### Property 47: Order-insensitivity
*For any* collection and any permutation of its documents, with no sampling and change-point detection off, the inferred Schema_Models are equal.
**Validates: Requirements 27.6**

### Property 48: Technique isolation
*For any* subset of Technique toggles that respects prerequisites:
- the effective state of each other Technique is unchanged;
- no Provenance_Record names a disabled Technique;
- every Decision_Point whose serving Techniques are all disabled is resolved by its Fallback_Behavior;
- each such resolution records the Decision_Point, the fallback indicator, and the reason in the Provenance_Record.
**Validates: Requirements 26.10, 28.2, 28.4, 28.11, 28.12**

### Property 49: All Techniques off equals Naive_Merge
*For any* collection, the schema emitted with every Technique disabled is structurally equal to the Naive_Merge output, with no relaxation, removal, or Flagged_Item. As cross-checks, the Kernel's `Widens` accepts the change in both directions, the Subschema_Checker reports the two as equivalent, and Naive_Merge uses only `$schema`, `type`, `properties`, `items`, and `required`, with the integer rule.
**Validates: Requirements 28.5, 34.4**

### Property 50: Seeded uniform sampling
*For any* row count n, sample size k, and seed, the sample has exactly min(n, k) distinct rows, is identical for the same seed and purpose, and is applied only when n > k. Provenance then records the sampled count and the total.
**Validates: Requirements 26.4, 29.8**

### Evaluation harness

### Property 51: Split integrity
*For any* corpus, seed, and valid proportions:
- every near-duplicate group lies in one split;
- every Real_Dataset schema and its group (or similar corpus schemas) are held out;
- two runs with equal inputs produce identical assignments;
- deviation flags mark exactly the splits whose share deviates by more than 0.05.

Invalid proportions are rejected without writing a split.
**Validates: Requirements 30.2, 30.3, 30.4, 30.10**

### Property 52: Evaluation data preparation
*For any* Held_Out_Schema and seed, held-out Positive_Documents are disjoint (as JSON values) from every training collection. *For any* Real_Dataset, the documents that fail parsing, positives the known schema rejects, and negatives it accepts are excluded and recorded. Fold assignment is a deterministic partition into min(k, n) folds that is shared by all systems.
**Validates: Requirements 31.1, 33.3, 33.5**

### Property 53: Metric definitions
*For any* verdict vectors and Constraint sets:
- recall, negative rejection rate, and the harmonic mean follow their formulas, with 0 when R = N = 0;
- a zero denominator yields undefined, and undefined inputs propagate to the harmonic mean;
- aggregates skip undefined values and report their count;
- per-operator rejection rates are "not applicable" for operators with zero negatives;
- Constraint precision and recall of a schema against itself are 1.
**Validates: Requirements 31.3, 31.4, 31.5, 31.10, 31.14, 32.8, 33.7, 33.9**

### Property 54: Inclusion relation mapping
*For any* pair of answers (yes, no with a counterexample, undecided) from stubbed steps, the reported relation is equivalent, subset, superset, or incomparable as defined when both directions are settled, and undecided otherwise, with the answer and the counterexample of each direction kept. *For any* schema with a construct outside the Kernel_Fragment at any pointer, the result is "unsupported" and names the schema, the construct, and the pointer.
**Validates: Requirements 31.7, 31.8**

### Property 55: Negative correctness and mutation discipline
*For any* supported ground-truth schema and seed:
- each mutated schema differs from the original at exactly one applicable site;
- there is one mutated schema per site, or a seeded subset when the per-operator limit applies;
- every retained Negative_Document is rejected by the ground-truth schema with `format` asserted and is labeled with its operator, schema id, and site pointer;
- reruns produce identical mutated schemas and negatives.
**Validates: Requirements 32.2, 32.3, 32.4, 32.5, 32.9, 32.10**

### Property 56: Statistical summaries
*For any* sample of per-dataset values and seed:
- the bootstrap CI satisfies lower ≤ upper and is reproducible;
- the CI is marked not computable with fewer than two values or pairs;
- the paired-test mean difference equals the mean of the pairwise differences, and its p-value lies in [0, 1];
- *for any* confidence/correctness pairs, the ECE equals the count-weighted mean of |mean confidence − accuracy| over non-empty equal-width bins, with empty bins reported at count zero.
**Validates: Requirements 21.5, 35.1, 35.2, 35.6**

### Property 57: Study construction
*For any* default Run_Configuration, the ablation set contains one configuration per enabled Technique, each disabling that Technique and, transitively, every Technique that would lose a prerequisite (the disabled set is recorded). *For any* contamination rate in (0, 1) and collection, corrupted documents make up the configured fraction of the result (with the documented rounding) and are disjoint from the measurement negatives.
**Validates: Requirements 35.3, 35.4, 35.10**

### Property 58: Results serialization and aggregation
*For any* result set, the CSV and JSON outputs contain identical values. Timeouts, failures, and missing values are excluded from means and counted per system, metric, and Dataset_Group. Paired comparisons use only datasets where both systems returned a schema.
**Validates: Requirements 34.9, 35.8, 35.12**

### Property 59: Benchmark resume
*For any* interruption point in a benchmark run, restarting with the same configuration and seed reuses exactly the combinations whose results were fully written and recomputes the rest. The final results equal those of an uninterrupted run, except the measured `seconds` and `peak_rss_mb` of recomputed combinations, which are new measurements. "The same configuration" includes the code and the Model_Bundle: every resume key carries a digest of the `jsinfer` sources and of the bundle manifest (`bench/resume.py`), so neither a code change nor a retrained bundle reuses a stored result. Results of `unavailable` systems are not stored, since no system ran.
**Validates: Requirements 35.9**

### Verification

### Property 60: Emitted schemas are in the Kernel_Fragment and Guarded
*For any* collection and Run_Configuration, every emitted schema document (the single schema, each Schema_Version, and the combined schema, with and without inline provenance) converts through the adapter without a `KernelUnsupported` error, `Guard` returns a rank for it, and every `$ref` in it names an entry of its own `$defs`.
**Validates: Requirements 2.13, 8.9**

### Property 61: The Validator and the Kernel's checker agree
*For any* Guarded schema of the Kernel_Fragment (generated; emitted by the Inferrer in any property test; or a fully supported corpus schema whose references the Kernel knows) and any JSON value (generated, a SchemaStore test file, or a mutation of an accepted value), the Validator with `format` asserted and the Kernel's `Check` with the adapter's oracles return the same verdict, and a `Reject` names a keyword location that is among the Validator's errors.
**Validates: Requirements 29.3, 36.3, 38.4, 39.6**

### Property 62: The adapter and the pipeline conform to the Kernel
*For any* JSON value (big integers, `1.0`, `-0.0`, astral characters, deep nesting) and any Schema_Model of the Kernel_Fragment:
- converting to the Kernel and back gives an equal value or an equal Schema_Model (2.7 equality);
- a model outside the fragment or not Guarded raises `KernelUnsupported` naming the construct and its pointer;
- the pipeline's `naive_merge` of any collection equals the Kernel's fold of `Join` over `NaiveOf`, for every order and every chunking of the documents;
- the Schema_Emitter's output, loaded back, has the canonical form `Canon` computes for the model;
- the safe-regex printer and the adapter's Pattern parser are inverse.
**Validates: Requirements 36.4, 36.5, 39.6**

### Property 63: Certificates check, and only when true
*For any* run, `certify` on the run's own Certificate, inputs, and outputs exits 0 and reports the run's document and schema counts, and two runs under the conditions of Property 46 write byte-identical Certificates. *For any* single tampering (one byte of an input file or schema file changed, the index of a Flagged_Document the schema rejects removed from `flagged`, a non-flagged document replaced by a value the schema rejects (with the Certificate's digest of that file recomputed, so that the check and not the digest is what fails), a Constraint tightened so that a document fails, the Kernel digest altered), `certify` exits 4 and names that cause; for a rejected document it gives the index and a failing keyword's pointer.
**Validates: Requirements 38.1, 38.2, 38.3, 38.5, 38.6**

### Property 64: Disjointness is consulted before `oneOf`
*For any* collection and Run_Configuration, every `oneOf` in an emitted schema has branches that the Kernel's `Disjoint` accepts pairwise, and every non-flagged instance at its Path is accepted by exactly one branch.
**Validates: Requirements 5.5, 10.7, 36.7**
**Method:** Proof (K6) that the check implies the conclusion; this property checks the emitter asks.

### Property 65: Inclusion answers hold for values
*For any* two Kernel_Fragment schemas (a schema and an edited copy, two unrelated schemas, two recursive schemas) and each direction: when the Subschema_Checker answers yes, no sampled value that the Validator accepts for the left schema is rejected for the right one; when it answers no, the Validator accepts the counterexample for the left schema and rejects it for the right one.
**Validates: Requirements 31.7, 36.11**
**Method:** Proof (K11, K1) for the Kernel's answers; this property ties the adapter and the search to them.

## Error Handling

| Condition | Behavior | Exit / API | Req |
|---|---|---|---|
| Rejected supplied path (missing, unreadable, wrong extension) | Error naming the path and reason; nothing ingested | exit 2 / `ConfigError` | 1.10 |
| Invalid configuration, unknown setting or Technique id, unmet prerequisite, unimplemented Technique enabled, unloadable Model_Bundle | All offending settings reported in one message, before ingestion; no outputs | exit 2 / `ConfigError` | 27.11, 28.8, 28.9, 29.11 |
| Unparseable document or unreadable file under a directory | Skipped, recorded with path, line, and reason; counted; ingestion continues | continue | 1.7, 1.11 |
| Zero parsed documents | No schema; error message | exit 3 / `NoDocumentsError` | 1.8 |
| jsonschema-rs cannot compile a schema | `CompileError` naming the schema and cause. During inference, an emitted pattern that fails to compile is a bug and is caught by the pattern Validator check. In generation, the schema is excluded | per context | 29.10, 22.8 |
| Missing or invalid Learned_Threshold, Decision_Model, Semantic_Type_Classifier, or Corpus_Index | Fallback_Behavior applied; substitution recorded; run continues | continue | 20.6, 21.10, 22.14, 24.9 |
| Soundness failures after `soundness.max_passes` | Removal loop until valid; removals reported | continue | 3.7 |
| All documents would be flagged | Flags discarded; abandonment recorded | continue | 17.9 |
| Unrecoverable stage error (anything not covered above) | Partial report naming the stage, error, and completed stage timings. The temp output directory is deleted, so no schema or explanation file remains | exit 1 / `InferenceError` | 27.10, 27.13 |
| Schema_Loader input not JSON, bad root, or meta-invalid | `SchemaLoadError(check, line, col)`; no model | raise | 2.12 |
| `explain` failures | Message naming the input and cause; no record printed | exit 2 | 26.12 |
| Model changed after the last clean validation pass | Schema_Emitter refuses to write; reported as an internal error at `Schema_Emitter` | exit 1 / `InferenceError` | 3.9 |
| Relaxation candidate the Widening check refuses (other than a re-induced Pattern) | Candidate dropped and recorded under `soundness.rejected_edits`; the next candidate is tried, ending at removal | continue | 3.5 |
| Removal loop exceeds `KeywordCount` rounds | Internal error; K4 says this cannot happen | exit 1 / `InferenceError` | 3.8 |
| Covering schema outside the Kernel_Fragment or not Guarded | The soundness stage converts every covering schema through the adapter before its first pass, so this is found in every run: `KernelUnsupported(pointer, construct)`, reported as an internal error at `Soundness`; no outputs | exit 1 / `InferenceError` | 2.13, 8.9, 36.5 |
| `certify`: digest mismatch, unsupported schema, changed Kernel source, or a rejected document | Cause reported; rejected documents listed up to `certify.max_rejections` | exit 4 / `CertifyError` | 38.3 |
| `certify --cross-check`: Validator and Kernel verdicts differ | Each difference listed with schema, document index, and both verdicts | exit 4 | 38.4 |
| Installed Kernel differs from the verified build | Run completes; `kernel.verified = false` in the report and the Certificate; `certify` says so | continue | 39.9 |
| Trainer: held-out or unknown schema, or a stage failure | Bundle temp directory removed; error lists ids or the stage | non-zero | 21.8 |
| Trainer: no examples or a single class for a kind, or a calibrated model that gives one class only | Artifact omitted with reason and class counts; training continues | continue | 20.8, 21.9, 22.11 |
| Bad weak-supervision manifest entry | Entry excluded with reason | continue | 23.7 |
| Baseline not startable | Marked unavailable everywhere | continue | 34.6 |
| Baseline or Inferrer timeout | Process group killed; timeout recorded | continue | 34.7, 31.13 |
| Baseline failure or invalid output | Exit status and stderr recorded | continue | 34.8, 31.13 |
| Schema outside the Kernel_Fragment or not Guarded, or an internal error in the Subschema_Checker | Relation reported as unsupported with the construct and its pointer, or the error | continue | 31.8 |
| Limit on comparisons and on sampled values reached without an answer | Direction reported as undecided; the other keeps its answer | continue | 31.7, 31.8 |
| Leakage or missing training manifest | Benchmark aborts before any run; overlaps listed | non-zero | 30.8, 30.11 |
| Invalid split proportions | Stops without writing a split | non-zero | 30.10 |

Other notes:

- Every file write goes to a temp file or directory under the target location and is then renamed atomically, so an interrupted run never leaves partial outputs (27.10, 35.9).
- Errors raised inside joblib workers are re-raised in the parent with the stage name attached.
- Two RFC 8259 edge cases that the Validator may not accept are treated as parse failures with an explicit reason: number literals that overflow an IEEE double, and strings with unpaired surrogate escapes (see Open Decisions).

## Testing Strategy

### Layers

| Layer | Tooling | Scope |
|---|---|---|
| Unit (example) | pytest | Specific examples, configuration fallbacks (for example 4.10, 5.10, 6.9, 9.9, 15.7, 16.8), error paths, and CLI argument parsing. Kept small, because property tests cover input variety |
| Proof | Dafny + Z3, `scripts/verify.py verify` | Kernel theorems K1–K11, for all inputs. Runs in CI on every change under `kernel/`, and nightly |
| Proof hygiene | `scripts/verify.py verify` and `audit` | No unregistered `assume`, axiom, `{:verify false}`, `{:extern}`, or bodyless declaration (39.2); compiled Python regenerated and compared byte for byte (39.3); each proof under three solver seeds within the resource limit (39.4); the mutation register (39.5) |
| Traceability | `scripts/verify.py trace` | Every acceptance criterion has one Verification_Method and existing evidence (39.7) |
| Property-based | Hypothesis | Properties 1–64, each implemented by exactly one property test |
| Data-driven corpus properties | pytest parametrized over the pinned corpus | Properties 3 and 5 for corpus schemas and SchemaStore tests: a fixed random subset in CI, the full corpus nightly |
| Integration | pytest + subprocess | CLI end to end, a tiny training run (`tiny_bundle`), Trainer reproducibility (two runs, 21.7), API/CLI equality (27.9), stdin closed (27.1), worker count (29.4), and the JSONoid adapter (skipped when Java is absent) |
| Benchmark smoke | `jsinfer bench` on a five-schema fixture corpus with stub baselines | Harness wiring, failure, timeout, and unavailable paths, resume, and the CSV/JSON/Markdown/LaTeX outputs |
| Smoke | pytest | Registry completeness (28.1, 28.3), lock file with one version per package (29.5), a lint ensuring no validator other than jsonschema-rs is imported (29.3), and `list-techniques`/`list-thresholds` output |
| Performance (nightly, Reference_Laptop) | `tests/perf` with psutil | 29.6 and 29.7 on the generated 100k-document collection (median of 3); 29.9 run manually |

### Property test configuration

- Every property test runs at least 100 examples: the Hypothesis profile `ci` sets `max_examples=100` and `derandomize=True`, and `nightly` uses 500. Expensive properties (7, 46) keep generated collections small (≤ 50 documents, depth ≤ 4) so that 100 examples stay within CI time. Property 46 runs its configurations as subprocesses.
- Each test carries a tag comment naming the property:

  ```python
  # Feature: json-schema-inference, Property 7: Soundness on non-flagged documents
  @settings(max_examples=100)
  @given(collection=collections(), config=run_configs())
  def test_soundness(collection, config): ...
  ```

- **Shared strategies** in `tests/strategies.py`:
  - JSON values (big integers, Unicode, astral characters, line terminators, `1.0`/`1e3`);
  - document collections with planted structure (Maps, Variants, Tagged_Unions, Field_Groups, Tuples, recursion, and rare outliers), generated from random schemas by the Synthetic_Generator;
  - Schema_Models in the supported grammar;
  - older-draft schemas;
  - safe regex ASTs paired with adversarial strings;
  - Run_Configurations with random toggles that respect prerequisites;
  - file trees;
  - vote matrices;
  - corpus index contents.
- **Fixtures.** `tiny_bundle` is trained once per session from the 30 hand-written fixture schemas in `tests/fixtures/corpus/` (no SchemaStore or JSONSchemaBench content) and cached by content hash, under the configuration `tests/fixtures/tiny-train.toml`; the hash covers the corpus, the configuration, the sources, and the versions of Python and the numeric packages. `empty_bundle`, made by the bundle writer, has no artifacts and exercises the fallback paths. Tests for components that depend on models use stub Decision_Models with fixed probabilities.
- **Differential tests.** The Inferrer with every Technique off is compared against `naive_merge.py` (Property 49). Mining primitives are compared against brute-force references (Property 17).

### Why some criteria are not property tests

The following are covered by integration, smoke, or example tests rather than PBT:

- training-run contents and timing (20.3, 20.4, 21.1–21.4, 22.1, 22.2, 22.6, 23.4, 24.1, 29.9);
- performance targets (29.6, 29.7);
- environment and installation checks (29.1, 29.5);
- CLI and registry wiring;
- configuration-specific fallbacks.

Their behavior does not vary meaningfully with input, or they are too costly to run 100 times.

### Proof workflow (Requirement 39)

`scripts/verify.py` has three subcommands, all reading `verification/`:

| Command | Steps | Fails when |
|---|---|---|
| `verify` | (1) check the installed Dafny and Z3 against `toolchain.toml` (version and SHA-256); (2) scan `kernel/*.dfy` for `assume`, `{:axiom}`, `{:verify false}`, `{:extern}`, and declarations without a body, and compare with `trusted.toml`; (3) `dafny verify` with the per-proof resource limit and Dafny's own time limit turned off (`--verification-time-limit:0`), since a time limit depends on the machine, run once under each solver seed of `toolchain.toml` (`seed_count = 3`, `seeds = [1, 2, 3]`) as `dafny measure-complexity --random-seed <seed>`, because `dafny verify` takes no seed in the pinned version; that command runs the same verifier once and writes the same log; (4) `dafny translate py --python-module-name jsinfer.kernel._generated` into a temp directory and compare with `src/jsinfer/kernel/_generated/` byte for byte; (5) write `verified.json` | the toolchain differs; an unregistered escape is found; a proof fails, times out, or passes under some seeds only; the committed Python is stale |
| `audit` | For each entry of `mutations.toml` (a theorem, a kind, a file, a search string that occurs exactly once, its replacement, a lemma), apply it to a copy of `kernel/` in a temporary directory and run `dafny verify` on the changed file and the files whose modules import its modules, the other files given as libraries; `--only K7` tries one theorem and `--jobs N` several entries at a time | a mutation leaves every proof passing; the proofs that fail are not of the lemma the entry names (a proof over the resource limit is not a proof that fails); the search string does not occur exactly once; Dafny refuses the changed source before any proof; a theorem the Kernel holds lacks an entry of either kind |
| `trace` | Parse the criteria out of `requirements.md`; read `traceability.csv` (`criterion, method, evidence`); resolve each evidence reference: a lemma by name in `kernel/`, a test by node id, a static rule by test name, a benchmark table by its title in `reporting.py` | a criterion has no row or two primary rows; evidence does not resolve; a "FOR ALL" criterion has method Example or Inspection; a Table 2 criterion has a weaker method than the table gives |

`mutations.toml` holds two kinds of entry per theorem. A *code* mutation changes an executable function (for example `Widens` accepting a raised `minimum`, `Join` taking the union of `required`, `Disjoint` ignoring `patternProperties`, `Check` comparing string length in UTF-16 units). A *statement* mutation weakens a hypothesis (dropping the Monotone_Position flag from K3, the Guarded precondition from K1, the pairwise condition from K6). Both must turn the named proof red. Dafny proves each lemma against the statements of the lemmas it calls, so a code mutation is caught by the inner lemma that compares the changed function with the specification (for K1, `Check.PassesDecides`, on which `Check.CheckCorrect` rests), and that is the lemma the entry names; a statement mutation is caught by the changed lemma, or, where the weakened hypothesis is a function of the Kernel (`Widens` in K3), by the lemma that used the part taken away. The note beside each theorem's lemma in `kernel/` names the same two mutations. This is the same idea as mutation testing, applied to proofs: it shows each theorem is sensitive to the thing it claims to protect.

`trusted.toml` starts with the entries 39.8 lists and no Dafny escapes at all; the Kernel is designed to need none, because the oracles are parameters rather than `{:extern}` functions.

**Assurance levels.** The user documentation states each guarantee with its method, in these words:

| Guarantee | Method | Depends on |
|---|---|---|
| A certified schema accepts every non-flagged input document | Proof (K1) applied per run | Dafny, Z3, the Dafny compiler and runtime, CPython, the Ingestor, the adapter, the Format_Oracle being a fixed function |
| An uncertified run's schema accepts them | Checked by jsonschema-rs in the run (3.9) | jsonschema-rs, the Ingestor |
| Relaxation never rejects a previously accepted value | Proof (K3) per change; Checked for re-induced Patterns | as the first row |
| `oneOf` branches match at most once | Proof (K6) | as the first row |
| Same inputs, same bytes | Static (27.14) and Property (46, 47); Proof (K2) for the Naive_Merge part | the lint's coverage; test inputs |
| The schema is a good description of the data | Measured (Requirements 31–35) | the benchmarks |

The last row is the reminder that verification here protects soundness and reproducibility, and says nothing about quality; that is what the Evaluation_Harness is for.

## Open Decisions

| Decision | Assumption in this design |
|---|---|
| Verification tool (36.1) | Dafny, compiled to Python, as designed, with no limit on harness certification (`bench.certify_max_documents` has no limit). Reasons: the verified code is the code that runs, with no native build for users; mathematical integers and reals fit JSON numbers exactly; the proof style (pre- and postconditions, lemmas, SMT automation) suits ten medium-sized theorems better than interactive proof. The feasibility step settled the one open risk, speed: with the full checker assumed three times slower per document than the two-keyword one measured (see Kernel, Cost), certifying the 29.6 collection takes about half a minute with 8 workers, and certifying every run of the synthetic and real benchmarks takes minutes against benchmark runs of hours. The two fallbacks considered and not needed were limiting harness certification to collections up to `bench.certify_max_documents`, and Lean 4 with a native checker. |
| Kernel reference targets (36.2, 8.9) | The Kernel resolves `$ref` to `#/$defs/<name>` only. Every schema the Inferrer emits has that form, including entries the soundness loop moves to `$defs`. A corpus schema with another local pointer (`#`, `#/properties/a`) is outside what the adapter converts and is skipped by Property 61's corpus leg, with the count reported. 36.2 limits the Kernel to this form, which keeps a JSON Pointer resolver out of the trusted code. |
| Strings in the Kernel (36.2) | Sequences of Unicode scalar values. Unpaired surrogates never reach it: they are parse failures (RFC 8259 literals, below). `minLength`/`maxLength` count scalar values, which is the code-point count of 16.3. |
| Numbers in the Kernel (Number_Value) | `real`, compiled to an exact rational. The adapter maps a Python `int` exactly and a `float` through `as_integer_ratio()`, so `1.0` and `1` are the same `Num`, `-0.0` is `0`, and there is no NaN or infinity to map because the Ingestor rejects them. `multipleOf` is not in the Kernel_Fragment, so no division is needed. |
| Which K5 constructors production calls (37.5) | None directly. `Build` states the construction rules and proves them; `values/` and `structure/` build the same Constraints on numpy columns for speed. Property 23 and the final pass (3.9) connect the two. Calling `Build` from production was rejected: it would put the adapter on a per-Path hot path for no added guarantee, since the final pass checks the outcome. |
| What the Widening check sees (3.5) | The whole covering schema before and after each applied change, not the edited fragment, so `$defs` edits and their referencing sites are judged together. Cost is linear in schema size per change; relaxations are rare. If profiling shows otherwise, compare only the `$defs` entry or root subtree that changed, which `Widens` supports by construction. |
| Certifying by default (38.5) | Off. The default run ends with the jsonschema-rs pass (3.9) in any case; certification adds the Kernel's slower pass. The harness turns it on for every benchmark run (38.7), outside the measured runtime. |
| Official ReCG availability | Not publicly available. The adapter runs an official command if one is configured, otherwise `bench/baselines/recg.py`, labeled "ReCG (reimplementation)" everywhere (34.10). |
| How inclusion is decided (31.7, 31.8) | The Kernel's `Includes` (K11) for yes and a counterexample confirmed by the Kernel's `Check` for no; decided 2026-12-16 in place of jsonsubschema 0.0.8, which the earlier design used. The reason is that jsonsubschema calls schemas included that are not. Beside draft-04 coverage only (no `format`, `contains`, `propertyNames`, `if`/`then`/`else`, `dependentRequired`, or recursive `$ref`) and errors on an `enum` with an object or array and on a `not` over object or array keywords, it takes `not integer` and `not number` for equivalent, and task 29 found these uses it decides wrongly, each with a value that refutes the answer: (a) a `oneOf` with two branches that accept numbers (it rewrites the `oneOf` with a `not` over a numeric type); (b) an `enum` or `const` with exactly one of the two booleans (it takes `{"type": "boolean"}` for a subschema of `{"enum": [true]}`); (c) `multipleOf` beside an upper bound (with a factor above the bound it takes the schema for one that accepts nothing); (d) two schemas that apply to one value (through `allOf`, `anyOf`, `oneOf`, `not`, or keywords beside these or beside a `$ref`) and both accept a type for which one of them has a keyword that gets lost when jsonsubschema makes one schema of them: any array or object keyword, an exclusive bound or `multipleOf`, a `pattern` or a listed string; (e) a `oneOf` with a branch that has such a keyword, since the branches are combined with each other's negations; (f) a length beside a `pattern`; (g) a `pattern` with an alternation outside every group or an anchor inside it (`^a|b$` is reported equivalent to `^(a|b)$`); (h) `prefixItems` without `items: false`, because a longer prefix is compared with a shorter one by the common positions only; (i) a `maxProperties` equal to the number of names listed in `properties`, in `patternProperties`, or in both. Two more uses are decided wrongly only against certain other schemas, where schema objects that apply to the same part of a value meet: (j) an `additionalProperties` with a schema of its own against a Record that lists further properties or whose `additionalProperties` accepts nothing (jsonsubschema takes a Map of integers for a subschema of a Record with a string property, and of a closed Record); (k) `patternProperties` against a schema with other Patterns or other properties. Refusing all of these kept the answers right as far as was known, with no proof that the list is complete, and cost coverage: of 48 questions made from hand-written truth schemas it left 32 open, and the Kernel's check with the search leaves none. jsonsubschema stays in the development group. `tests/inclusion_crosscheck.py` holds the scan that refuses these uses, the shim, and the child-process runner, and Properties 49 and 65 ask it on a share of their examples, because it does not depend on the Kernel. What `Includes` does not settle is listed in the as-built notes of task 65. jsonschema-rs's experimental `covers` is not used. |
| Closed-or-Open-Record Judgment_Call | A fifth Judgment_Call kind. Labels come from `additionalProperties` (22.4). The resolution order is the Decision_Model, then MDL with the Good–Turing unseen-key charge, then the fallback "open" (so all-off matches Naive_Merge). Under MDL alone the Good–Turing charge is not expected to let the closed candidate win, even on large collections, so closing a Record rests on the Decision_Model, and the closed clauses of Properties 10 and 41 run only when a Decision_Model closes one. This is accepted: the training metrics of milestone M3 report whether the normalized MDL-difference feature carries signal for this kind, and the Good–Turing charge is reconsidered only on that evidence. |
| Performance targets and Reference_Laptop (8 cores, 16 GB, SSD); 100k docs in ≤ 10 min and ≤ 8 GB; training ≤ 6 h | Adopted as stated. Resource_Parameter defaults are listed in Data Models. The training budget is met by capping `synth.collections_per_schema` and `train.max_schemas`. |
| Scope: draft 2020-12 output, batch, single machine, SchemaStore + JSONSchemaBench | Adopted. |
| RFC 8259 literals outside what the Validator accepts (doubles that overflow, unpaired surrogates) | Treated as parse failures with an explicit reason. The alternative is to keep them as `Decimal` or raw strings if a smoke test at milestone M1 shows that jsonschema-rs accepts them. |
| jsonschema-rs with Python integers beyond 64 bits as instances | Assumed supported (the docs describe arbitrary-precision numbers). This is verified by a smoke test at milestone M1. |
| Default Technique states | Every implemented Technique is enabled by default. The only declared prerequisite is hybrid Record/Map → MDL selection. |
| Confidence null models for keys, FDs, and references (12.5) | `n!/nⁿ`, `2^−(n−d)`, and `2^−d_A`. These depend only on (n, d) so the monotonicity requirement holds, and the Learned_Thresholds absorb their scale. |
| Merge-or-Split across Paths (8.3) | Uses the same Decision_Model kind, trained on per-Path labels (22.4) over a "set of object groups" feature space. A dedicated cross-Path label source would be a requirements change. |
| Merge-or-Split at one Path (5.3) | Binary: every candidate Variant merges into one Variant, or all stay separate. This matches the two Decision_Model classes and the MDL comparison of the merged schema against the `anyOf` of the groups. Partial merges, which 5.3's wording would allow, are left to the grouping step, whose DL-driven merges (the LSH greedy merge, the noise assignment, BIC) decide which signatures share a candidate Variant. |
| Disjoint branches for `oneOf` (5.5) | Read only from the branches' own keywords. A property's value set is its `const` and `enum` (intersected when both appear), compared under JSON Schema equality; a property with neither is unconstrained. A branch does not permit a field when its `properties` entry is `false`, a matching `patternProperties` entry is `false`, the field is unlisted and unmatched under `additionalProperties: false`, or `propertyNames` rejects the name. Anything the test cannot read (a `$ref` branch, a Pattern or `propertyNames` schema the Validator cannot compile) counts as overlapping, so the emitter falls back to `anyOf`, which is always sound. With open branches, `oneOf` therefore needs a common required property with disjoint `const`/`enum` sets. A closed Record puts `additionalProperties: false` inside each branch, because next to an `anyOf` with no `properties` it would reject every key. |
| Tuple positions and flagged elements (7.1, 7.3, 7.4, 7.9) | Array lengths count every element, flagged ones included, so the Tuple prefix spans the longest array and `items: false` is sound. "Elements observed" means non-flagged elements: a Path whose arrays hold only flagged elements resolves no Tuple-or-List, like an empty-only Path. Both `prefixItems` and `items: false` carry the Tuple-or-List record, as separate Constraints. |
| Co_Occurrence_Rule Confidence (9.8) | The Laplace rule of succession over the antecedent's objects, `(count(a) + 1) / (count(a) + 2)`. Every candidate holds on every non-flagged object of the Variant, so the empirical share of `a`-objects that also hold `b` is always 1. Because this Confidence only grows with the Support count, `cooccur.min_confidence` acts as a second minimum Support count while MDL selection is disabled. Under MDL the Confidence is the MDL posterior. |
| Co-occurrence thresholds under MDL (9.4, 20.6) | Both `cooccur.min_support` and `cooccur.min_confidence` are registered at `cooccurrence_rule`, so the Technique is in effect only when the Model_Bundle holds both, even while MDL selects. With a Model_Bundle that lacks them, no Co_Occurrence_Rules are emitted (Fallback_Behavior "no rules"); likewise `variants.minhash_lsh`, `variants.dbscan`, and `variants.hdbscan` offer no grouping, and only `variants.bernoulli_mixture` groups. The Trainer fits these thresholds. |
| Independent Co_Occurrence_Rule decisions (9.4) | Each candidate that passes the Support filter is its own `cooccurrence_rule` Decision_Point, compared against the Variant subschema without it, not added one at a time. With no other `dependentRequired` entries in the Record, the rules inside one strongly connected component are therefore selected all or none, so the canonical cycle edges are selected rules. |
| Support of Constraints inside Variant branches (26.2) | The components record `Support(n_variant, n_variant)` over the Variant's own non-flagged objects, matching 9.1's per-Variant classification; the 9.6 Support count of a Co_Occurrence_Rule goes in the record's details. Provenance finalization then recomputes every Support over the instances evaluated at the Constraint's node, so a Constraint inside an `anyOf`/`oneOf` branch counts every instance the branch accepts. That equals the Variant's own objects when no object of another Variant satisfies the branch (always under `oneOf`); with overlapping `anyOf` branches it can be more. The final Support is the recomputed one. |
| One antecedent with Field_Group and co-occurrence entries (6.6, 9.4) | They merge into one `dependentRequired[k]` entry, which is one Constraint. Field_Group selection combines the two Provenance_Records and passes its cliques to co-occurrence mining as given rules, which are not emitted again. |
| Soundness passes (3.3, 3.7) | One pass is one validation of every validated document. Passes 1 to `soundness.max_passes − 1` are each followed by relaxation; when pass `soundness.max_passes` still finds failures, the removal loop runs instead, so `soundness.max_passes = 1` removes without relaxing. The report's `passes` counts every validation, the removal loop's included. |
| Soundness counts (3.4) | Counted per change record. `relaxations` counts the records written under 3.3 plus the removal loop's guard records that relax rather than remove (a `oneOf` converted so that a removal inside one of its branches stays monotone); `removals` counts the removal loop's removal records. The change records therefore number `relaxations + removals`. |
| What a removal is (3.6, 3.7) | One RemovedConstraint per removal record. Removing a whole `anyOf` or `oneOf` is one entry at `…/anyOf` (or `…/oneOf`), and replacing a `false` subschema with `true` counts as a removal. Pointers come from the emitted layout just before the change, so `…/required/<i>` uses the emitted index. |
| Instances a relaxation is scored on (3.3) | The instances the failing node is evaluated on, found by walking the validated documents along the schema rather than through ObservationStore Path views. `anyOf`/`oneOf` branches, `contains`, `then`, and `else` see only the instances they apply to, `not` contents are skipped, and the failing values are added when the walk misses them. The instances are flattened into a small ObservationStore whose root view each candidate is scored on, by an MDL_Scorer rooted at that candidate's relaxed copy so `$ref` hops see edited `$defs`. The Decision_Point's Path is the node's logical Path (fewest steps, then Path order). |
| Support and Confidence after soundness (3.6, 26.2) | The Support of each Constraint whose record received a change is recomputed once, at the end of the stage, over the final model and the validated documents; `consistent` equals `total` except for `anyOf`/`oneOf` branch Constraints, whose consistent count is the instances the branch accepts. Confidences are not updated by the soundness loop; provenance finalization refreshes the Laplace defaults from the recomputed Support. |
| `allOf` created by a relaxation (3.5, 3.6) | Converting a `oneOf` beside an existing `anyOf` puts the converted branches in a new `allOf` entry `{"anyOf": [...]}`. The Change lists the owner's `allOf` Constraint in `after_ids` (and in `before_ids` when the `allOf` already existed), so under 3.3 the soundness loop gives it a Provenance_Record from the relaxation decision. |
| Closed_Enum beside other types (15.3, walk step 4) | `enum` and `const` list only scalar values but apply to every instance type, so in a shared schema object they would reject the Path's arrays and objects. The scalar part then becomes its own `anyOf` branch, after any Variant branches and before the branch of the remaining types. |
| Branches added by the mixed-type rule (5.4, 5.5, 26.3) | A mixed node is always `anyOf`: the remaining-types and Closed_Enum branches require nothing and permit every field, so no pair with them is disjoint under 5.5. Variant branches carry `details.variant`; the added branches carry `details.branch` (`remaining_types` or `closed_enum`) and `details.types`. The remaining-types branch of a split Path takes the Merge-or-Split decision's record, and the branches made for a Closed_Enum take the Closed-or-Open-Enum decision's record. Support counts the branch's rows among every row at the Path, and Variant-branch totals at a mixed Path count every row too; provenance finalization recomputes them. |
| Key Constraint inside `propertyNames` (4.4, 26.1) | The `format` (or Pattern) inside a Map's `propertyNames` subschema has its own pointer (`…/propertyNames/format`) and shares the Provenance_Record of the `propertyNames` Constraint, since one decision produced both. Finalization gives that record one Support over the keys: total counts the keys of the non-flagged objects, consistent the keys the subschema accepts (a flagged member's key is part of its Flagged_Item). |
| In-memory documents (27.9) | Python values are ingested as the lines of a virtual `.jsonl` file named `<documents>`: `io.ingest.documents_to_jsonl` writes value k as line k + 1, exactly as `json.dumps(value, ensure_ascii=True, separators=(",", ":"))` writes it, so an in-memory run equals a run on a file holding the same documents. Non-JSON values are rejected, never converted. Every value at any depth must be a `dict` with `str` keys, a `list`, `str`, `int`, `float`, `bool`, or `None` (the types 27.9 lists; subclasses are written as their base type, as `json` writes them); anything else (tuples, sets, bytes, `Decimal`, non-`str` keys) raises `TypeError`, and a container that contains itself raises `ValueError`, each naming the document's position and the JSON Pointer, before any stage runs. `json.dumps`'s conversions are not applied, since they can merge keys (`{1: "a", "1": "b"}`) and change data without a record. Values inside the domain that a `.jsonl` file cannot carry as JSON jsinfer accepts (NaN and infinities, written as `NaN`/`Infinity`/`-Infinity`; unpaired surrogates, written as escapes; integers past the conversion limit, written in full; nesting past `MAX_NESTING_DEPTH`, which is 120) fail at parsing exactly as in such a file and are skipped and recorded at their lines (1.7, 1.11), so 27.9 holds for them too. |
| Pipeline stages and run-level hooks (27.8, 28.4) | Stages are timed under the components that run them: `Run_Configuration`, `Model_Bundle`, `Ingestor`, `ObservationStore`, `Outlier_Detector`, `Version_Detector`, `Structure_Analyzer`, `Soundness`, `Schema_Emitter`. While their Techniques are not in effect, the `document_outlier` and `version_split` Decision_Points record their Fallback_Behaviors at `$`. A Technique registered as implemented whose pipeline step is missing raises `NotImplementedError`, which the stage runner reports like any other stage error: `InferenceError` with it as the cause. |
| Learned_Thresholds of emitted rules (Property 19) | `cooccur.min_support` bounds the Support count of every emitted or selected rule under either selection method (9.6). `cooccur.min_confidence` is the selection cut-off only while MDL selection is disabled (9.8). Under MDL no Learned_Threshold applies to Confidence: the rule's description length is strictly below the subschema's without it, and its Confidence is the MDL posterior of the two (at least 1/2). |
| Annotation payloads (12.1–12.4, Property 19) | Not fixed by the requirements; Property 19 reads `x-key` as a scope string (`collection` or `array`) or an object with `scope`, `x-references` as a Path string or an object with `path` (the referenced Path, which carries an `x-key`), and `x-functional-dependency` as one or more `{"determinant": P, "dependent": Q}` objects with absolute Path strings below the annotated object node, through Key steps only. The key, reference, and FD Techniques emit these shapes. |
| Provenance finalization (26.1, 26.2, 26.4) | Runs after the soundness check, inside the `Soundness` stage, and recomputes the Support of every emitted Constraint with the soundness check's walk (`pipeline.soundness.count_instances`): non-flagged documents only, never entering a Flagged_Item or counting a flagged member's key, with verdicts taken modulo Flagged_Items. Constraints inside `$defs` count the instances of every referencing site, and an unreferenced `$defs` entry gets Support (0, 0). `not` contents are not walked, so their Constraints get Support (0, 0), and Constraints inside `if` count every instance they see as consistent. The Exclusion_Rule's Constraint is the `not` keyword (or each `oneOf` branch), whose Support is the Path's objects; the `required` entries inside the `not` share the rule's record, keep its kind-specific Confidence (`rules.exclusion` is in `KIND_SPECIFIC_CONFIDENCE`), and keep Support (0, 0), which states that no instance is validated *against* them. `sample` is kept, and Support always counts every Observation, never the sample alone. |
| One record per Constraint (26.1, 26.7) | An emitted Constraint without a Provenance_Record, or a record of no emitted Constraint, is an internal error: finalization raises `ProvenanceError`, which fails the run as `InferenceError` at `Soundness`, and the Schema_Emitter refuses to write such a model's explanation file or inline provenance. Constraints inside a subschema that a 3.3 relaxation creates (Naive_Merge properties, elements, or branches, a replaced `false` subschema) get the relaxation decision's record. The one gap is an `allOf` created by a removal-loop guard (3.7), which has no decision behind it; no component emits the node shape that needs it. |
| Default Confidences (26.2) | Finalization refreshes the Laplace default from the final Support when the record resolves no Decision_Point (Baseline_Rule records, annotations such as `x-latent-type`) or was resolved by priority or a Fallback_Behavior, and its Technique is not in `core.provenance.KIND_SPECIFIC_CONFIDENCE`; an untouched record must also hold exactly the Laplace value of its Support. MDL posteriors, Decision_Model probabilities, and the kind-specific Confidences of `rules.cooccurrence`, `rules.exclusion`, `rules.keys`, `rules.fd_ind`, `values.semantic_type`, `corpus.name_suggest`, and `corpus.cf_suggest` are kept, relaxed records included. A Technique that adds a kind-specific Confidence joins that list. |
| Inline provenance (26.6, 26.11) | The Run_Configuration setting `output.inline_provenance` (default off) adds one `x-provenance` keyword, last, to each schema object that holds at least one Constraint. Its value maps each Constraint's JSON Pointer relative to the schema object, with a leading `/` (`/type`, `/required/0`, `/anyOf/1`, `/dependentRequired/a~1b`), to the record, in code-point order, so the object's pointer plus the key is the explanation-file key. Schema objects without Constraints and boolean schemas get none. The pointer map and the validation verdicts are the same either way, the Schema_Loader keeps the keyword as an `x-` annotation that 2.7 equality ignores, and with the setting off the bytes are those of a layout without provenance. |
| `explain` (26.9, 26.12) | `explain(schema, explanation, pointer)` lives in `io/explain.py` (it needs the loaders, which import `core.provenance`) and is re-exported from `core.provenance`. An `os.PathLike` is read as a file and messages name its path; `bytes` and `str` are the document's content, never a path; parsed values and an `ExplanationFile` are accepted too. It returns the text, so the CLI owns the streams. Checks run in order `read`, `parse`, `syntax`, `resolve`, `entry`, each an `ExplainError` naming the input and the cause. A pointer to a schema object (the root, `properties/<name>`, `$defs/<name>`, `prefixItems/<i>`) is an error rather than a listing, and its message lists that object's Constraint pointers; so are `x-provenance` and locations inside it, non-Constraint keywords, a whole `required`/`dependentRequired`/`anyOf`/`oneOf` (whose entries are the Constraints), and locations inside a keyword's value. Fields print as `name: value` in a fixed order, only those the record holds, with numbers exactly as the explanation file writes them. |
| Public API surface (27.9, 27.13) | `jsinfer` exports `infer`, `infer_files`, `load_schema`, `emit_schema`, `explain`, `load_explanation`, `RunConfiguration`, `InferenceResult`, and the exception types, loaded lazily (PEP 562) so `import jsinfer` stays light. The schema file is `schema.json`. `InferenceResult.versions`, `combined`, and `diffs` are empty unless change-point detection accepts a change point. A non-JSON value reaching `run_pipeline` through a value source (not through `infer()`, which checks first) fails the run as `InferenceError` with the `TypeError` as its cause. |
| Invalid configurations (27.11, 28.9, 29.11, Property 45) | `RunConfiguration` validates itself when built, so the API cannot receive an invalid configuration: `RunConfiguration.resolve(flags, file)` raises one `ConfigError` before `infer` or `infer_files` reads a document, and for the API that raise is Property 45's "exits non-zero". The error holds one problem per offending setting, each naming the setting and its source (flag or configuration file), plus the accepted values for a wrong type or an out-of-range value; all unregistered ids share one problem that lists every registered id. Property 45 leaves out unparseable configuration files, unloadable Model_Bundles, prerequisite and unimplemented-Technique problems, and an unusable `--out`; unit tests cover them. |
| CLI failed runs (1.8, 27.10, 27.11) | Exit 1 (a stage error or a failed write) and exit 3 replace only `DIR/report.json`, atomically, with the partial report; the other files of an earlier run in `DIR` are kept, not deleted, and a failed write deletes the temp directory. Exit 2 writes nothing and creates no directory. Problems are reported together, before anything is read: malformed flags, an unreadable configuration file, the problems `RunConfiguration.resolve` finds, then an unusable `--out` (a `ConfigError`). An `--out` is also unusable when an output file would replace a supplied input file. A failed write undoes the renames already made, and its partial report names `Schema_Emitter` as the failed stage. When the file cannot be read, the flags are checked on their own and prerequisite problems, which depend on the file's Technique states, are left out. An unloadable Model_Bundle and rejected input paths are found later by the pipeline's `Model_Bundle` and `Ingestor` stages, still before any document is read. |
| CLI settings flags (27.3, 28.9) | `--set KEY=VALUE` reads VALUE as one TOML value, and keeps it as a string when it is not one, so the type error names it (`--set workers=four`); the string settings `model_bundle` and `input.ordering_key` take VALUE verbatim, so a flag never gives them a wrong type. `--technique ID=on\|off` is `--set techniques.ID=true\|false`, and a setting given more than once takes its last value across both options. A switch other than `on`/`off` is rejected only for a registered id: an unregistered id is reported as unregistered, with every registered id, whatever its switch, as for `--set`. Input paths come before the options; argparse does not take them after. |
| Standard input (27.1) | No command reads standard input or prompts. When descriptor 0 is closed, `cli.main` first opens `os.devnull` on it, inheritable: otherwise the next pipe the process opens takes descriptor 0, and loky workers of a run with more than one worker inherit it and die at interpreter startup. Opening the descriptor changes process-wide state, which only the CLI may do. The API copes too, with a scoped reservation: `run_pipeline` holds `os.devnull` on a closed descriptor 0 only while a run with `workers > 1` is in progress and closes it when the run ends (`core.workers.reserved_stdin`; shared by concurrent runs, never taking over a descriptor 0 the program opened, a no-op outside POSIX). The integration tests cover a terminal, no descriptor 0, `/dev/null`, and an open pipe that is never written. API/CLI equality (27.9) compares `schema.json`, `explanation.json`, and `effective-config.toml` byte for byte, and `report.json` after removing the 27.12-exempt fields, with `infer_files` only, since an in-memory run names its input `<documents>`. |
| Soundness processing order (3.3, 3.7, 27.6) | Within a pass, and in the removal loop, failure groups are processed in target order: the JSON Pointer of the target's node in the layout at the start of the pass, token by token, then keyword, then item, all in code-point order. Each relaxation is scored against the model as relaxed so far. Node ids are not used, because they are not a function of the model: they come from a process-wide counter in creation order (the analyzer's walk, then every relaxation candidate built, kept or not), and nothing renumbers the model before this stage; pointers are, and `decide.relax` merges the branch-local failures of `relax-branch` in the same order. Rejected: ordering by first failing document index and then Constraint id, which lets the document order decide which target is relaxed first when several fail (with `maxItems: 0` and `minItems: 2` both failing at one node, `maxItems` can be removed under one document order and loosened under another). The documents and values a relaxation is scored on are multisets, so the target order makes the stage order-insensitive. Also rejected: scoring every group of a pass against one snapshot, whose candidates can conflict (two edits of one node, an edit inside an `anyOf` that another candidate removes, `oneOf` conversions) and would need merge rules and new pass counts. The order is a fixed canonical tie-break, so the result stays greedy rather than jointly optimal. Relaxation and removal records list the triggering document indices (3.6), which change with the document order. |
| Normalized Path sets of recursive schemas (25.1, 30.2) | Recursive corpus schemas (large configuration schemas, meta-schemas) can make the `$ref` expansion to `nearest.ref_depth` exponential when the same subschema is re-expanded at the same Path through every branch. The walk therefore visits each (subschema, Path) pair once, which changes no Path set, and the Resource_Parameter `nearest.max_paths` (default 20,000) stops opening new Paths once a schema's set reaches it, so grouping and the Corpus_Index see a bounded prefix of a pathological schema's Path set. The near-duplicate cut-off has a second hazard: a corpus holds many exact duplicates (pairs at 1.0), and with that spike and no gap below it the mixture's highest-mean component can reach posterior 0.5 only just below 1.0, so that only exact duplicates and catalog versions would group, while fitting without the duplicates can select a modal boundary far below any near-duplicate level. The BIC-selected cut-off is therefore capped at the Resource_Parameter `split.max_cutoff` (default 0.9; 30.2), so pairs at or above the cap always group. The cap is not set lower because grouping is transitive: a markedly lower cut-off fuses large numbers of schemas into one group. The split file records both the selected and the effective cut-off. |
| Corpus manifest and training fixtures (21.2, 21.8, 22.3) | A minimal corpus manifest file model is defined in `bench/splits.py`, next to `SchemaSplit`: per schema its source identifier, its source (`schemastore`, `jsonschemabench`, or `fixture`), and the path of its schema file relative to the manifest. The Trainer reads training-split and validation-split schemas by id from it. The corpus loader writes the same model from the pinned checkouts, extended with test-file paths and catalog versions. The 30 schemas behind `tiny_bundle` are hand-written in `tests/fixtures/corpus/`, with their own manifest and fixture Schema_Split, rather than a vendored SchemaStore subset, which avoids licensing and attribution obligations. Source (b) of 22.3 uses a value index local to the Synthetic_Generator (Generator, above). |
| Run metadata (27.8, 27.12) | The report's `run` section holds the effective Run_Configuration, the seed, the Model_Bundle id, the jsinfer and CPython versions, the installed version of every package in `pipeline.infer.LOCKED_PACKAGES`, and UTC start and finish timestamps (`YYYY-MM-DDTHH:MM:SS.ffffffZ`): `started` is taken before the `Run_Configuration` stage and `finished` when the run completes or fails, so partial reports carry both. `LOCKED_PACKAGES` is the runtime dependency closure of `uv.lock` under every marker. It leaves out jsinfer itself (`jsinfer_version`) and the dev group, and a package not installed on the interpreter (typing-extensions from Python 3.13) is left out of the report. The lock file is not shipped with the package, so the tuple is static: `tests/unit/test_run_metadata.py` checks it against `uv.lock`, and every dependency change must update it. `comparable_json` removes exactly `timings`, the two timestamps, and the worker count (in `run`, and as the Resource_Parameter `workers` in `resources`; the recorded configuration leaves it out). |
| Resource_Parameter and Learned_Threshold reads (20.1, 20.5, 20.7, Property 31) | Every Resource_Parameter read goes through `config.resources.ResourceReader`, which lists it in the report with its value and origin (`default`, `file`, or `flag`); `ResourceReader.value` reads without listing. A component lists a read only when the Technique that needs it runs (for example the VariantAnalyzer's `minhash.perm`, `lsh.bands`, `sample.dbscan`, `sample.hdbscan`, and `variants.*`), besides the pipeline's own `workers`, `ingest.chunk_size`, and `soundness.max_passes`. Checking whether the Model_Bundle holds a Learned_Threshold, which decides whether a Technique is in effect (20.6), is not a read, so `cooccur.min_confidence` is not listed while MDL selects co-occurrence rules. BIC (the Bernoulli mixture, 5.2) is the only model-selection criterion used as a cut-off. A priority selection carries the selected Technique's Learned_Threshold cut-off when it reads one at that kind (`lsh.keyset_jaccard`), and no cut-off otherwise. A relaxation that changes an existing Constraint records its resolution in that Constraint's `changes` and its cut-off in the report's `relaxation` entry. "Decision_Model comparison" cut-offs occur only where a `decide.dm_*` Technique resolves the Decision_Point. |
| Techniques not in effect and fallback indicators (20.6, 26.10, 28.4, 28.11, 28.12, Property 48) | A Technique is in effect at a kind when it is enabled, its serving gate (15.7) is enabled, and the Model_Bundle holds a valid value of every Learned_Threshold it reads there. The DecisionEngine treats an enabled Technique that is not in effect like a disabled one, with fallback reason `missing-threshold` (or `missing-model`) instead of `disabled`; whether a value was missing or invalid is in `Substitution.cause`. When no server of a kind is in effect, the fallback indicator names the kind's first serving Technique in priority order, which need not be the Technique the user toggled: with `decide.mdl` off, Record-or-Map, Tuple-or-List, and Merge-or-Split name their `decide.dm_*` Decision_Model, and with `values.enum_estimation` off, Closed-or-Open-Enum names `decide.dm_closed_enum`. Fallback indicators, including those of decision summaries embedded in `details`, are the only place a Provenance_Record may name a disabled Technique, since 26.10 requires them to. A Fallback_Behavior that produces no Constraint (one Variant, no rules, an open enum, no bound) is recorded only in the report's decision entry (20.7). The Substitution for a missing grouping threshold names what actually resolves `variant_grouping` (the grouping Techniques that remain in effect, or the one-Variant Fallback_Behavior when none is), not always "Fallback_Behavior of variant_grouping: one Variant". |

If any of these assumptions is wrong, or the design exposes a gap in the requirements (for example, the cross-Path Merge-or-Split labels), return to the requirements first.
