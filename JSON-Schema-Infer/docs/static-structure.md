# Static structure of jsinfer

What the project is made of and how the parts depend on each other. How the
parts act during a run is in [runtime-behavior.md](runtime-behavior.md).

The diagrams show the code as it is built. Where a planned part appears, it has
a dashed border and the word "planned". Capitalized terms such as Decision_Point
are defined in the glossary of the
[requirements](../.kiro/specs/json-schema-inference/requirements.md).

**Contents**

1. [The system and its surroundings](#1-the-system-and-its-surroundings)
2. [Repository layout](#2-repository-layout)
3. [Packages and their layers](#3-packages-and-their-layers)
4. [Modules of each package](#4-modules-of-each-package)
5. [The trust boundary](#5-the-trust-boundary)
6. [The Kernel](#6-the-kernel)
7. [Classes: documents and observations](#7-classes-documents-and-observations)
8. [Classes: schema and provenance](#8-classes-schema-and-provenance)
9. [Classes: the run context and the DecisionEngine](#9-classes-the-run-context-and-the-decisionengine)
10. [Classes: structure and value inference](#10-classes-structure-and-value-inference)
11. [Classes: soundness and results](#11-classes-soundness-and-results)
12. [Configuration and registries](#12-configuration-and-registries)
13. [Techniques and the Decision_Points they serve](#13-techniques-and-the-decision_points-they-serve)
14. [Model_Bundle and training](#14-model_bundle-and-training)
15. [Certificates and subschema answers](#15-certificates-and-subschema-answers)
16. [Benchmark data](#16-benchmark-data)
17. [Output files](#17-output-files)

## 1. The system and its surroundings

```mermaid
flowchart LR
    user([User or program])
    docs[/"JSON documents<br>.json, .jsonl, .ndjson"/]
    toml[/"Configuration file<br>TOML"/]
    corpus[/"Schema corpus<br>and Schema_Split"/]

    subgraph jsinfer
        cli["Command line<br>cli.py"]
        api["Python API<br>jsinfer.infer, infer_files, certify, ..."]
        core["Inference pipeline"]
        trainer["Trainer"]
        certify["Certificate check"]
        kernel["Verified Kernel<br>Dafny, compiled to Python"]
        bundle[("Model_Bundle")]
    end

    out[/"schema.json, explanation.json, report.json,<br>effective-config.toml, certificate.json"/]

    user --> cli & api
    docs --> core
    toml --> cli
    cli --> core & trainer & certify
    api --> core & certify
    corpus --> trainer --> bundle --> core
    core --> out --> certify
    core --> kernel
    certify --> kernel
    docs --> certify
```

The pipeline searches for a good schema and is not trusted. The Kernel checks
what the pipeline produces, and the Kernel is proven correct.

## 2. Repository layout

```mermaid
flowchart LR
    root["JSON-Schema-Infer/"]
    root --> src["src/jsinfer/<br>the Python package"]
    root --> kernel["kernel/<br>Dafny sources and proofs"]
    root --> scripts["scripts/verify.py<br>toolchain, verify, trace"]
    root --> verification["verification/<br>pinned toolchain, trusted items,<br>traceability table"]
    root --> tests["tests/"]
    root --> specs[".kiro/specs/json-schema-inference/<br>requirements, design, tasks"]
    root --> docs["docs/<br>tutorial and diagrams"]

    src --> generated["kernel/_generated/<br>Python compiled from kernel/*.dfy"]
    src --> bundles["bundles/default, bundles/empty<br>Model_Bundles shipped with the package"]
    tests --> unit["unit/"]
    tests --> property["property/"]
    tests --> integration["integration/"]
    tests --> fixtures["fixtures/"]

    kernel -. "compiled by scripts/verify.py" .-> generated
```

## 3. Packages and their layers

The main direction of use, from top to bottom. A package also imports from
packages further down, past the next layer; those arrows are left out here, and
the table below is complete.

```mermaid
flowchart TB
    subgraph L1["Entry points"]
        direction LR
        cli["cli.py"]
        api["__init__.py"]
        bench["bench"]
    end
    subgraph L2["Orchestration"]
        direction LR
        learn["learn"]
        pipeline["pipeline"]
    end
    subgraph L3["Inference"]
        direction LR
        structure["structure"]
        deps["deps"]
        values["values"]
    end
    subgraph L4["Decisions"]
        direction LR
        decide["decide"]
        mdl["mdl"]
    end
    subgraph L5["Boundaries"]
        direction LR
        io["io"]
        kernel["kernel"]
        corpus["corpus"]
    end
    subgraph L6["Foundations"]
        direction LR
        core["core"]
        config["config"]
    end
    L1 --> L2 --> L3 --> L4 --> L5 --> L6
```

Every import between packages, taken from the source:

| Package | Imports from lower layers or its own | Imports from a higher layer |
|---|---|---|
| `cli.py`, `__init__.py` | `pipeline`, `kernel`, `io`, `core`, `config`; `cli.py` also `learn` | |
| `bench` | `learn`, `structure`, `corpus`, `io`, `core`, `config` | |
| `pipeline` | `structure`, `decide`, `io`, `kernel`, `core`, `config` | |
| `learn` | `pipeline`, `structure`, `deps`, `values`, `decide`, `corpus`, `io`, `core`, `config` | `bench` |
| `structure` | `deps`, `values`, `decide`, `mdl`, `core`, `config` | `learn`, `pipeline` |
| `deps` | `structure`, `decide`, `mdl`, `core` | |
| `values` | `decide`, `mdl`, `io`, `core` | `learn` |
| `decide` | `mdl`, `io`, `kernel`, `core`, `config` | `learn`, `pipeline`, `values` |
| `mdl` | `io`, `core` | `pipeline`, `values` |
| `io` | `kernel`, `core`, `config` | `learn` |
| `kernel` | `io`, `core`, `config` | |
| `corpus` | `core` | `learn` |
| `core` | `config` | `io` |
| `config` | `core` | |

So the layers are a reading aid and not a rule of the code. The imports from a
higher layer exist mostly for these reasons:

| Import | What it is for |
|---|---|
| `structure`, `values`, `decide` → `learn` | The features of a Judgment_Call and the loading of a Model_Bundle live in `learn` |
| `structure`, `decide`, `mdl` → `pipeline` | `pipeline/naive_merge.py` builds the Naive_Merge schema that candidates are compared against |
| `learn` → `bench` | The trainer reads the Schema_Split, whose classes live in `bench/splits.py` |

## 4. Modules of each package

Foundations and boundaries:

```mermaid
flowchart LR
    subgraph config
        c1["registry.py<br>Techniques and Decision_Points"]
        c2["run_config.py<br>RunConfiguration"]
        c3["resources.py<br>resource settings"]
        c4["thresholds.py<br>Learned_Thresholds"]
        c5["tables.py<br>shared TOML table reading"]
    end
    subgraph core
        k1["jsonvalue.py<br>JSON types and equality"]
        k2["paths.py<br>Path and Step"]
        k3["observations.py<br>ObservationStore"]
        k4["views.py<br>View and FlagSet"]
        k5["schema_model.py<br>SchemaModel"]
        k6["provenance.py<br>ProvenanceRecord"]
        k7["report.py<br>ReportBuilder"]
        k8["workers.py<br>parallel units"]
        k9["determinism.py, sampling.py,<br>stats.py, stdin.py"]
    end
    subgraph io
        i1["ingest.py<br>reads documents"]
        i2["load.py<br>reads schemas"]
        i3["emit.py<br>writes schemas"]
        i4["explain.py<br>writes and reads explanations"]
        i5["validator.py<br>jsonschema-rs"]
        i6["subschema.py, counterexample.py<br>compares schemas"]
    end
    subgraph kernel
        n1["_generated/<br>compiled Dafny"]
        n2["adapter.py<br>converts values and schemas"]
        n3["certify.py<br>checks a certificate"]
        n4["stamp.py, verified.json<br>digest of the proven sources"]
    end
    config ~~~ core ~~~ io ~~~ kernel
```

Inference, decisions and orchestration:

```mermaid
flowchart LR
    subgraph pipeline
        p1["infer.py<br>the stages of a run"]
        p2["naive_merge.py<br>the baseline schema"]
        p3["soundness.py<br>validate and relax"]
    end
    subgraph structure
        s1["analyzer.py<br>walks the Paths"]
        s2["record_map.py<br>Record or Map, closed or open"]
        s3["variants.py<br>object Variants"]
        s4["arrays.py<br>tuple or list"]
        s5["nodes.py<br>Built and Slot"]
    end
    subgraph values
        v1["inferrer.py<br>scalar schemas"]
        v2["types.py, latent.py, formats.py,<br>enums.py, bounds.py, patterns.py"]
    end
    subgraph deps
        d1["presence.py<br>required fields"]
        d2["cooccurrence.py<br>dependentRequired"]
    end
    subgraph decide
        e1["engine.py<br>DecisionEngine"]
        e2["context.py<br>InferenceContext"]
        e3["support.py<br>Document_Support"]
        e4["relax.py<br>relaxation candidates"]
    end
    subgraph mdl
        m1["codes.py<br>code lengths"]
        m2["scorer.py<br>MDLScorer"]
    end
    pipeline ~~~ structure ~~~ values ~~~ deps ~~~ decide ~~~ mdl
```

Learning and benchmarks:

```mermaid
flowchart LR
    subgraph learn
        l1["trainer.py<br>the stages of training"]
        l2["synth.py, synth_values.py<br>labeled synthetic documents"]
        l3["labels.py<br>oracle answers from a schema"]
        l4["features.py<br>features of a Judgment_Call"]
        l5["decision_models.py<br>the classifiers"]
        l6["fitting.py<br>fits the Learned_Thresholds"]
        l7["bundle.py<br>ModelBundle, TrainingManifest"]
    end
    subgraph corpus
        o1["normalize.py<br>normalized Path sets of schemas"]
    end
    subgraph bench
        b1["corpus_loader.py<br>loads the pinned checkouts"]
        b2["real.py<br>Real_Datasets"]
        b3["splits.py<br>CorpusManifest, SchemaSplit"]
        b4["leakage.py<br>leakage check, open_benchmark"]
        b5["runner.py<br>BenchConfig"]
    end
    learn ~~~ corpus ~~~ bench
```

The package `robust` is an empty place for the planned outlier and version
Techniques.

## 5. The trust boundary

```mermaid
flowchart TB
    subgraph untrusted["Not trusted: may be wrong without making an accepted certificate false"]
        search["structure, values, deps, decide, mdl, learn, pipeline"]
    end
    subgraph checked["Checked by the proofs"]
        spec["Specification: Valid, MonotonePosition, ..."]
        algo["Algorithms: Check, NaiveMerge, Widens, Includes"]
        algo -- "proven against" --> spec
    end
    subgraph trusted["Trusted without proof"]
        dafny["Dafny, its solver and its Python compiler"]
        adapter["kernel/adapter.py<br>and its callers, such as certify.py"]
        ingest["io/ingest.py parsing"]
        oracle["Validator as the oracle for<br>Format and Pattern"]
        python["CPython"]
    end

    search -- "a schema and a certificate" --> adapter
    adapter --> algo
    ingest --> adapter
    oracle --> adapter
```

The register of trusted items is
[verification/trusted.toml](../verification/trusted.toml). It names every item
in the trusted box except `certify.py`, which is also unproven Python.

## 6. The Kernel

Dafny modules in [kernel/](../kernel/). Each arrow means "imports".

```mermaid
flowchart BT
    Json["Json<br>values and equality"]
    Schema["Schema<br>syntax of the Kernel_Fragment"]
    Guard["Guard<br>recursion is guarded"]
    Valid["Valid<br>the meaning of a schema"]
    Check["Check<br>K1: decides Valid"]
    Naive["Naive<br>K2: Naive_Merge is a join"]
    Widen["Widen<br>K3: the widening check is sound<br>K4: removal at a Monotone_Position widens"]
    Canon["Canon<br>K8: annotations do not change the meaning"]
    Include["Include<br>K11: the inclusion check is sound"]
    Api["Api<br>the functions Python calls"]

    Schema --> Json
    Guard --> Schema
    Valid --> Guard
    Check --> Valid
    Naive --> Valid
    Widen --> Valid
    Canon --> Valid
    Include --> Check
    Include --> Widen
    Api --> Check & Naive & Widen & Canon & Include
```

Imports that follow from the drawn ones are left out.

From the sources to a call in Python:

```mermaid
flowchart LR
    dfy["kernel/*.dfy"] -- "scripts/verify.py" --> gen["_generated/*.py"]
    dfy -- "digest" --> stamp["verified.json"]
    gen --> adapter["adapter.py"]
    adapter --> f1["check, check_all"]
    adapter --> f2["widens, remove_at,<br>is_monotone, keyword_count"]
    adapter --> f3["includes"]
    adapter --> f4["naive_of, join, strip"]
    f1 --> certify["certify.py"]
    f2 --> soundness["pipeline/soundness.py"]
    f3 --> subschema["io/subschema.py"]
    stamp --> certify
```

## 7. Classes: documents and observations

```mermaid
classDiagram
    direction LR
    class Ingestor {
        +ingest()
        +ingest_files()
        +ingest_bytes()
        +ingest_documents()
    }
    class IngestResult {
        files
        digests
        skipped
    }
    class DocumentStore {
        +documents()
        +iter_chunks()
    }
    class DocOrigin {
        source
        line
        element
    }
    class ParseError {
        path
        line
        description
    }
    class ObservationStore {
        n_docs
        keys
        values
    }
    class Column {
        parent
        doc
        jtype
        key
        pos
        value
        size
    }
    class View {
        path
        epoch
        +child_key()
        +child_map()
        +elements()
        +of_type()
        +subset()
    }
    class ViewPart {
        column
        rows
    }
    class FlagSet {
        +flag_document()
        +flag_item()
    }

    Ingestor ..> IngestResult : returns
    IngestResult *-- DocumentStore : store
    IngestResult *-- "*" DocOrigin : origins
    IngestResult *-- "*" ParseError : errors
    ObservationStore ..> DocumentStore : built from
    ObservationStore *-- "*" Column : one per shape path
    View *-- "1..*" ViewPart
    View --> ObservationStore
    View --> FlagSet : leaves out flagged rows
    ViewPart ..> Column : names rows of
```

An Observation is one row of a Column: one value of one document. A shape path
replaces every key by `{*}` and every array index by `[*]`, so an object with
thousands of different keys still fills a single column. Source:
[observations.py](../src/jsinfer/core/observations.py),
[views.py](../src/jsinfer/core/views.py).

## 8. Classes: schema and provenance

```mermaid
classDiagram
    direction LR
    class SchemaModel {
        dialect_assumed
        ignored
        unsupported
        translations
        +resolve()
        +nodes()
        +constraints()
    }
    class SchemaNode {
        boolean
        kw
        nid
        +children()
    }
    class ConstraintId {
        nid
        keyword
        item
    }
    class ProvenanceRecord {
        technique
        confidence
        details
    }
    class Support {
        consistent
        total
        ratio
    }
    class Resolution {
        method
        selected
    }
    class CandidateScore {
        technique
        outcome
        score
        model_bits
        data_bits
        exception_bits
    }
    class FallbackInfo {
        technique
        reason
    }
    class Cutoff {
        source
        value
    }
    class SampleInfo {
        sampled
        total
    }
    class RelaxationRecord {
        kind
        before
        after
        documents
        monotonicity
        removed
    }

    SchemaModel *-- SchemaNode : root
    SchemaNode *-- "*" SchemaNode : subschemas in kw
    SchemaModel *-- "*" ProvenanceRecord : one per ConstraintId
    ConstraintId ..> SchemaNode : nid
    ProvenanceRecord *-- Support
    ProvenanceRecord *-- "0..1" Resolution
    ProvenanceRecord *-- "0..1" FallbackInfo
    ProvenanceRecord *-- "0..1" Cutoff
    ProvenanceRecord *-- "0..1" SampleInfo
    ProvenanceRecord *-- "*" RelaxationRecord : changes
    Resolution *-- "*" CandidateScore : candidates
```

Every Constraint of an emitted schema has one ProvenanceRecord, which
`jsinfer explain` prints. Source:
[schema_model.py](../src/jsinfer/core/schema_model.py),
[provenance.py](../src/jsinfer/core/provenance.py).

## 9. Classes: the run context and the DecisionEngine

```mermaid
classDiagram
    class InferenceContext {
        registry
        rng
        in_effect
        +enabled()
    }
    class RunConfiguration
    class ModelBundle
    class ResourceReader
    class ThresholdReader
    class ReportBuilder
    class Validator
    class MDLScorer {
        +score()
    }
    class FlagSet
    class StageRunner {
        +run()
    }
    class DecisionEngine {
        +resolve(point, candidates, view, features)
    }
    class RecordingEngine {
        answers from the source schema
    }
    class DecisionPoint {
        kind
        path
        details
    }
    class Candidate {
        technique
        outcome
        node
        order_key
        rejects
        withheld
    }
    class Decision {
        outcome
        confidence
        cutoff
        fallback
    }
    class Score {
        model_bits
        data_bits
        exception_bits
    }

    InferenceContext *-- RunConfiguration : config
    InferenceContext *-- ModelBundle : bundle
    InferenceContext *-- ResourceReader : resources
    InferenceContext *-- ThresholdReader : thresholds
    InferenceContext *-- ReportBuilder : report
    InferenceContext *-- Validator
    InferenceContext *-- MDLScorer : scorer
    InferenceContext *-- FlagSet : flags
    InferenceContext *-- StageRunner : stages
    InferenceContext *-- DecisionEngine : engine
    DecisionEngine <|-- RecordingEngine : used in training
    DecisionEngine ..> DecisionPoint : resolves
    DecisionEngine ..> Candidate : compares
    DecisionEngine ..> Decision : returns
    Candidate o-- "0..1" Score
    Decision --> "0..1" Candidate : selected
    MDLScorer ..> Score : computes
```

Source: [context.py](../src/jsinfer/decide/context.py),
[engine.py](../src/jsinfer/decide/engine.py).

## 10. Classes: structure and value inference

```mermaid
classDiagram
    direction LR
    class StructureAnalyzer {
        +analyze()
        +infer()
        +walk()
    }
    class ValueInferrer {
        +infer_scalar()
        +decide_array_bounds()
        +decide_map_bounds()
    }
    class Built {
        node
        records
    }
    class Slot {
        parent
        keyword
        item
        view
        +fill()
    }
    class RecordMapOutcome {
        kind
        keys
        closed
    }
    class VariantOutcome {
        views
        merged
    }
    class Grouping {
        technique
        labels
    }
    class Signatures {
        entries
        counts
    }
    class ArrayOutcome {
        kind
        length
    }
    class Presence {
        fields
        bits
        counts
    }
    class Rule {
        antecedent
        consequent
        support
        confidence
    }

    StructureAnalyzer --> ValueInferrer : scalars and bounds
    StructureAnalyzer ..> Built : produces
    Built *-- "*" Slot : subschemas still to infer
    StructureAnalyzer ..> RecordMapOutcome : objects
    StructureAnalyzer ..> VariantOutcome : Records
    StructureAnalyzer ..> ArrayOutcome : arrays
    StructureAnalyzer ..> Presence : required fields
    VariantOutcome *-- Signatures
    VariantOutcome o-- "0..1" Grouping
    Rule ..> Presence : mined from
```

Source: [structure/](../src/jsinfer/structure/),
[values/](../src/jsinfer/values/), [deps/](../src/jsinfer/deps/).

## 11. Classes: soundness and results

```mermaid
classDiagram
    direction LR
    class FailureGroup {
        pointer
        keyword
        failures
    }
    class Relaxation {
        kind
        order_key
        root
        reinduced
    }
    class Change {
        kind
        pointer
        before
        after
        removed
    }
    class Draft {
        an editable copy of the schema
    }
    class Sound
    class SchemaModel
    class CleanPass {
        digest
    }
    class SchemaEmitter {
        +layout()
        +explanation()
        +emit()
    }
    class InferenceResult {
        schema_bytes
        explanation_bytes
        certificate
        +files()
    }
    class ExplanationFile {
        records
    }
    class InferenceReport {
        sections
    }

    FailureGroup ..> Relaxation : candidates for
    Relaxation *-- "1..*" Change
    Draft ..> Relaxation : makes
    Sound *-- SchemaModel : model
    Sound *-- CleanPass : token
    SchemaEmitter ..> CleanPass : emit_checked requires it
    InferenceResult *-- SchemaModel : schema
    InferenceResult *-- ExplanationFile : provenance
    InferenceResult *-- InferenceReport : report
```

A CleanPass holds the digest of a model for which a whole validation pass found
no failure. `emit_checked` refuses a model without one, or a model changed
since. Source: [relax.py](../src/jsinfer/decide/relax.py),
[soundness.py](../src/jsinfer/pipeline/soundness.py),
[emit.py](../src/jsinfer/io/emit.py).

## 12. Configuration and registries

```mermaid
classDiagram
    direction LR
    class RunConfiguration {
        seed
        model_bundle
        workers
        input
        output
        corpus
        techniques
        resources
        provenance_of
        +resolve()
        +to_toml()
    }
    class TrainingConfig {
        settings
        +load()
    }
    class BenchConfig {
        settings
        +load()
    }
    class Setting {
        name
        default
        problem
    }
    class TechniqueSpec {
        id
        area
        tier
        default_enabled
        implemented
        prerequisites
        sample_param
    }
    class DecisionPointSpec {
        kind
        serving
        fallback
        tie_rule
        gates
        always_mdl
    }
    class ThresholdSpec {
        name
        objective
        admissible
        grid
    }
    class SettingSpec {
        name
        type
        range
        default
    }

    RunConfiguration ..> TechniqueSpec : turns on or off
    RunConfiguration ..> SettingSpec : resource values
    TrainingConfig ..> Setting : read through
    BenchConfig ..> Setting : read through
    DecisionPointSpec --> "*" TechniqueSpec : serving, in priority order
    TechniqueSpec --> "*" ThresholdSpec : needs
    ThresholdSpec --> DecisionPointSpec : decision_point
```

Source: [config/](../src/jsinfer/config/).

## 13. Techniques and the Decision_Points they serve

Built: 15 of the 35 registered Techniques, all enabled by default. A Technique
still takes part only when its thresholds and models are in the Model_Bundle.
The default bundle has none, so a default run skips the yellow ones.

```mermaid
flowchart LR
    classDef learned fill:#fff3c4,stroke:#b58900,color:#222
    subgraph T["Techniques"]
        rm["decide.dm_record_map"]:::learned
        cr["decide.dm_closed_record"]:::learned
        ms["decide.dm_merge_split"]:::learned
        tl["decide.dm_tuple_list"]:::learned
        ce["decide.dm_closed_enum"]:::learned
        mdl["decide.mdl"]
        bm["variants.bernoulli_mixture"]
        vg["variants.minhash_lsh<br>variants.dbscan<br>variants.hdbscan"]:::learned
        co["rules.cooccurrence"]:::learned
        lt["values.latent_type<br>values.format"]
        en["values.enum_estimation"]
        bo["values.bounds"]
    end
    subgraph D["Decision_Points"]
        d1{{"record_or_map"}}
        d2{{"closed_or_open_record"}}
        d3{{"merge_or_split"}}
        d4{{"tuple_or_list"}}
        d5{{"closed_or_open_enum"}}
        d6{{"variant_grouping"}}
        d7{{"cooccurrence_rule"}}
        d8{{"string_constraint"}}
        d9{{"bound"}}
        d10{{"relaxation"}}
    end
    rm --> d1
    cr --> d2
    ms --> d3
    tl --> d4
    mdl --> d1 & d2 & d3 & d4 & d10
    ce --> d5
    en --> d5
    bm --> d6
    vg --> d6
    co --> d7
    lt --> d8
    bo --> d9
```

| Decision_Point | Fallback_Behavior when no Technique decides |
|---|---|
| `record_or_map` | Record |
| `closed_or_open_record` | open |
| `merge_or_split` | split |
| `tuple_or_list` | List |
| `closed_or_open_enum` | open |
| `variant_grouping` | one Variant |
| `cooccurrence_rule` | no rules |
| `string_constraint` | no constraint |
| `bound` | omit the bound |
| `relaxation` | the documented order, least widening first |

Registered but not built:

```mermaid
flowchart LR
    classDef planned stroke-dasharray: 5 5
    g["groups<br>fpgrowth_slim, bmf"]:::planned
    s["structure<br>hybrid_record_map, shared_defs,<br>recursion, array_grammar"]:::planned
    r["rules<br>decision_trees, exclusion, keys, fd_ind"]:::planned
    v["values<br>pattern"]:::planned
    o["robust<br>isolation_forest, lof,<br>mdl_exceptions, change_point"]:::planned
    w["decide<br>weak_supervision"]:::planned
    c["corpus<br>name_suggest, cf_suggest, nearest_schema"]:::planned
    g ~~~ s ~~~ r
    v ~~~ o ~~~ w ~~~ c
```

Source: [registry.py](../src/jsinfer/config/registry.py). The command
`jsinfer list-techniques` prints the current state.

## 14. Model_Bundle and training

```mermaid
flowchart LR
    subgraph bundle["A trained Model_Bundle directory"]
        manifest["manifest.json<br>TrainingManifest"]
        thresholds["thresholds.json<br>Learned_Thresholds"]
        spec["feature_spec.json"]
        models["models/*.joblib<br>Decision_Models"]
    end
    subgraph api["learn/bundle.py"]
        MB["ModelBundle"]
        MB --> m1["decision_model()"]
        MB --> m2["threshold()"]
        MB --> m3["semantic_classifier()<br>semantic_mapping()<br>corpus_index()"]
        missing["Missing(cause)"]
    end
    bundle --> MB
    m1 & m2 & m3 -. "when the artifact is absent" .-> missing
```

```mermaid
classDiagram
    direction LR
    class ModelBundle {
        +open()
        +decision_model()
        +threshold()
    }
    class DecisionModel {
        kind
        trained_with
        feature_version
        classifier
        +predict_proba()
    }
    class TrainingManifest {
        training_config
        seed
        schema_split
        excluded_schemas
        metrics
        bundle_id
        trainer_version
    }
    class Omission {
        artifact
        reason
    }
    class Missing {
        cause
    }
    ModelBundle *-- "*" DecisionModel
    ModelBundle ..> Missing : returns when absent
    TrainingManifest ..> Omission : omitted_artifacts
```

The Trainer writes the Semantic_Type_Classifier as two artifacts, its model
(`models/semantic_type.joblib`) and the mapping of its classes to a Format or
a Pattern (`models/semantic_mapping.json`). A bundle that lacks either, or
whose `semantic` entry in `feature_spec.json` is not the running featurizer's,
answers `Missing`, and the run goes on without the classifier. The bundles
shipped with the package hold neither.

## 15. Certificates and subschema answers

```mermaid
classDiagram
    direction LR
    class CertifyResult {
        documents
        flagged
        schemas
        seconds
        verified
        rejected
    }
    class Rejection {
        file
        index
        origin
        keyword
        instance
    }
    class CertifyError {
        cause
    }
    class SubschemaChecker {
        +relation()
    }
    class Relation {
        name: equivalent, subset, superset or incomparable
    }
    class Undecided
    class Unsupported {
        cause
        document
        construct
        pointer
    }
    class Direction {
        answer: yes, no or undecided
    }
    class Counterexample {
        value
    }

    CertifyResult *-- "*" Rejection
    CertifyError ..> CertifyResult : raised in place of
    SubschemaChecker ..> Relation : returns
    SubschemaChecker ..> Undecided : or returns
    SubschemaChecker ..> Unsupported : or returns
    Relation *-- "2" Direction
    Undecided *-- "2" Direction
    Direction *-- "0..1" Counterexample
```

A "yes" of a Direction rests on the proven inclusion check (K11). A "no" always
has a Counterexample that the proven Check confirmed. Source:
[certify.py](../src/jsinfer/kernel/certify.py),
[subschema.py](../src/jsinfer/io/subschema.py).

## 16. Benchmark data

```mermaid
classDiagram
    direction LR
    class Benchmark
    class BenchConfig {
        seed
        systems
        training_sizes
        folds
    }
    class Checkout {
        path
        revision
    }
    class CorpusManifest
    class ManifestEntry {
        id
        source
        path
        positives
        negatives
        catalog
    }
    class SchemaSplit {
        id
        seed
    }
    class SplitEntry {
        id
        group
        split
    }
    class CutoffChoice {
        selected
        effective
        components
    }
    class Proportion {
        configured
        realized
        deviates
    }
    class RealDatasets
    class RealDataset {
        documents
        schema
        corpus_id
        ordering_key
    }
    class ExcludedDataset {
        id
        reason
    }
    class Omitted {
        id
        reason
    }
    class ModelBundle

    Benchmark *-- BenchConfig : config
    Benchmark *-- CorpusManifest : corpus
    Benchmark *-- SchemaSplit : split
    Benchmark *-- RealDatasets : real_datasets
    Benchmark *-- ModelBundle : bundle
    BenchConfig *-- "*" Checkout
    CorpusManifest *-- "*" ManifestEntry
    CorpusManifest *-- "*" Omitted
    SchemaSplit *-- "*" SplitEntry
    SchemaSplit *-- "0..1" CutoffChoice
    SchemaSplit *-- "*" Proportion
    RealDatasets *-- "*" RealDataset
    RealDatasets *-- "*" ExcludedDataset
```

`open_benchmark` returns a Benchmark only after the leakage check has passed.
Running the systems, the metrics and the benchmark report are planned and not
built. Source: [bench/](../src/jsinfer/bench/).

## 17. Output files

```mermaid
flowchart LR
    run["InferenceResult.files()"]
    run --> schema["schema.json<br>the inferred schema"]
    run --> explanation["explanation.json<br>one record per Constraint,<br>by JSON Pointer"]
    run --> report["report.json"]
    run --> effective["effective-config.toml<br>every setting as used"]
    run --> certificate["certificate.json<br>digests of inputs, schema and Kernel"]

    report --- r1["run, ingestion, status, timings"]
    report --- r2["decisions, rejected, substitutions"]
    report --- r3["soundness, kernel"]
    report --- r4["thresholds, resources,<br>outliers, versions, nearest"]

    certificate -. "names by digest" .-> schema
    explanation -. "points into" .-> schema
```
