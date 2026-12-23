# Runtime behavior of jsinfer

What happens, and in which order, when the project runs. What the parts are is
in [static-structure.md](static-structure.md).

The diagrams show the code as it is built. Steps that have a place in the code
but no Technique yet have a dashed border and the word "planned". Capitalized
terms are defined in the glossary of the
[requirements](../.kiro/specs/json-schema-inference/requirements.md).

**Contents**

*Inferring a schema*

1. [A run from the command line](#1-a-run-from-the-command-line)
2. [The stages of a run](#2-the-stages-of-a-run)
3. [The states of a run](#3-the-states-of-a-run)
4. [Reading the configuration](#4-reading-the-configuration)
5. [Reading the documents](#5-reading-the-documents)
6. [Building the ObservationStore](#6-building-the-observationstore)
7. [Parallel work](#7-parallel-work)
8. [The walk over the Paths](#8-the-walk-over-the-paths)
9. [Finding the Variants of an object](#9-finding-the-variants-of-an-object)
10. [Finding Co_Occurrence_Rules](#10-finding-co_occurrence_rules)
11. [Inferring a scalar](#11-inferring-a-scalar)
12. [Resolving one Decision_Point](#12-resolving-one-decision_point)
13. [Whether a Technique is in effect](#13-whether-a-technique-is-in-effect)
14. [The soundness loop](#14-the-soundness-loop)
15. [Relaxing one failure group](#15-relaxing-one-failure-group)
16. [Emitting the result](#16-emitting-the-result)

*Other activities*

17. [Checking a certificate](#17-checking-a-certificate)
18. [Explaining a Constraint](#18-explaining-a-constraint)
19. [Comparing two schemas](#19-comparing-two-schemas)
20. [Training a Model_Bundle](#20-training-a-model_bundle)
21. [Verifying the Kernel](#21-verifying-the-kernel)
22. [Preparing a benchmark](#22-preparing-a-benchmark)

## 1. A run from the command line

```mermaid
sequenceDiagram
    actor User
    participant CLI as cli.py
    participant Pipe as pipeline/infer.py
    participant Ingest as Ingestor
    participant Analyze as StructureAnalyzer
    participant Sound as Soundness
    participant Kernel
    participant Emit as SchemaEmitter

    User->>CLI: jsinfer infer data/ -c run.toml --out out/
    CLI->>CLI: read flags and file, check every setting
    CLI->>Pipe: infer_files(inputs, config)
    Pipe->>Ingest: read and parse the documents
    Ingest-->>Pipe: DocumentStore, origins, errors
    Pipe->>Pipe: flatten into the ObservationStore
    Pipe->>Analyze: infer(root view)
    Analyze-->>Pipe: SchemaModel with provenance
    Pipe->>Sound: run_soundness(model, documents)
    loop until a pass finds no failure
        Sound->>Sound: validate every document
        Sound->>Kernel: does the relaxed schema widen the old one?
        Kernel-->>Sound: yes or no
    end
    Sound-->>Pipe: model and CleanPass token
    Pipe->>Emit: emit_checked(model, token)
    Emit-->>Pipe: schema, explanation
    Pipe->>Pipe: write the certificate
    Pipe-->>CLI: InferenceResult
    CLI->>User: five output files, exit code 0
```

## 2. The stages of a run

`run_pipeline` in [infer.py](../src/jsinfer/pipeline/infer.py) runs these
stages in this order. The report has the time of each.

```mermaid
flowchart TB
    classDef planned stroke-dasharray: 5 5
    s1["1. Run_Configuration<br>check the settings, record versions and the Kernel stamp"]
    s2["2. Model_Bundle<br>open it, build the InferenceContext,<br>record what is missing"]
    s3["3. Ingestor<br>read and parse the documents"]
    s4["4. ObservationStore<br>flatten the documents into columns"]
    s5["5. Outlier_Detector<br>planned: today no document is flagged"]:::planned
    s6["6. Version_Detector<br>planned: today all documents are one version"]:::planned
    s7["7. Structure_Analyzer<br>infer a schema for every Path"]
    s8["8. Soundness<br>validate, relax, recompute the Support"]
    s9["9. Schema_Emitter<br>schema, explanation, certificate"]
    r(["InferenceResult"])
    s1 --> s2 --> s3 --> s4 --> s5 --> s6 --> s7 --> s8 --> s9 --> r
    s3 -- "DocumentStore" --> s8
    s4 -- "ObservationStore" --> s7
```

## 3. The states of a run

```mermaid
stateDiagram-v2
    [*] --> Configuring
    Configuring --> Running : settings and Model_Bundle accepted
    Configuring --> Refused : ConfigError
    Running --> NoDocuments : no document could be parsed
    Running --> Failed : InferenceError in a stage
    Running --> Inferred : all stages done
    Inferred --> Written : the five files are in place
    Inferred --> Failed : the outputs cannot be written

    Refused --> [*] : exit 2, nothing written
    NoDocuments --> [*] : exit 3, partial report.json
    Failed --> [*] : exit 1, partial report.json
    Written --> [*] : exit 0
```

An input path that cannot be used is a ConfigError as well, and is found before
any document is parsed. Exit code 4 belongs to `jsinfer certify`.

## 4. Reading the configuration

```mermaid
flowchart LR
    flags["Flags<br>--set, --technique"] --> merge{"For each setting:<br>first source that gives it"}
    file["Configuration file"] --> merge
    defaults["Defaults"] --> merge
    merge --> check{"All names and<br>values valid?"}
    check -- "no" --> error["ConfigError lists every problem"]
    check -- "yes" --> config["RunConfiguration<br>remembers where each value came from"]
    config --> effective["effective-config.toml"]
```

Flags win over the file, and the file wins over the defaults.

## 5. Reading the documents

```mermaid
flowchart TB
    start(["Input paths"]) --> list["List the files, in a fixed order"]
    list --> read["Read the bytes, compute the SHA-256 digest"]
    read --> kind{"File type"}
    kind -- ".json" --> one["One document, or one per array element<br>when input.unwrap_arrays is on"]
    kind -- ".jsonl, .ndjson" --> lines["One document per line"]
    one & lines --> units["Parse in worker processes"]

    subgraph parse["For each document"]
        orjson["Parse with orjson"]
        orjson --> exact{"Failed, or a large number that<br>may have lost digits?"}
        exact -- "yes" --> std["Parse again with the standard library"]
        exact -- "no" --> limits
        std --> limits{"Valid JSON, depth at most 120,<br>no lone surrogate, no overflow?"}
    end
    units --> orjson
    limits -- "yes" --> keep["Add to the DocumentStore<br>with its origin"]
    limits -- "no" --> skip["Record a ParseError, skip the document"]
    keep & skip --> any{"At least one document?"}
    any -- "yes" --> done(["IngestResult"])
    any -- "no" --> none(["NoDocumentsError"])
```

Source: [ingest.py](../src/jsinfer/io/ingest.py).

## 6. Building the ObservationStore

```mermaid
flowchart LR
    docs["DocumentStore"] --> c1["Chunk 1"] & c2["Chunk 2"] & c3["Chunk n"]
    c1 --> p1["PartialStore"]
    c2 --> p2["PartialStore"]
    c3 --> p3["PartialStore"]
    p1 & p2 & p3 --> merge["Merge: sort all keys and values,<br>give each its final id"]
    merge --> store["ObservationStore"]
```

How one document becomes rows:

```mermaid
flowchart LR
    doc["Document 0<br>{ id: 7, tags: [ a, b ] }"]
    doc --> r0["Column $<br>1 row: object"]
    doc --> r1["Column $.{*}<br>2 rows: key id, value 7<br>key tags, array of size 2"]
    doc --> r2["Column $.{*}[*]<br>2 rows: a at position 0<br>b at position 1"]
    r2 -. "parent row" .-> r1 -. "parent row" .-> r0
```

Because the ids come from the sorted keys and values, they do not depend on the
chunks, on the order of the documents, or on the number of workers.

## 7. Parallel work

All parallel work goes through [workers.py](../src/jsinfer/core/workers.py).

```mermaid
sequenceDiagram
    participant Main as Main process
    participant Pool as Worker processes

    Main->>Main: split the work into units
    alt workers = 1
        Main->>Main: run the units in order, in this process
    else more workers
        Main->>Pool: submit all units
        Note over Pool: each unit uses one thread
        Pool-->>Main: results, in the order of the units
    end
    opt a unit fails
        Main->>Main: raise StageError with the name of the stage
    end
```

Where units are used during inference:

```mermaid
flowchart LR
    a["Ingestor<br>unit: some documents"] --> b["ObservationStore<br>unit: one chunk"]
    b --> c["Structure_Analyzer<br>unit: one child of the root Path"]
    c --> d["Soundness<br>unit: some documents"]
```

The Structure_Analyzer writes its shared data to one file, and every worker maps
it into memory. Each unit has a report of its own. The main process joins the
reports and renumbers the schema nodes in the order of the Paths, so that the
output is the same for every number of workers:

```mermaid
sequenceDiagram
    participant Main as StructureAnalyzer
    participant File as Temporary file
    participant W as Worker

    Main->>Main: decide the root Path
    Main->>File: store, flags, configuration, bundle, answers
    loop each child Path
        Main->>W: file name, Path, rows
        W->>File: map into memory
        W->>W: walk the whole subtree
        W-->>Main: Built and a report
    end
    Main->>Main: join the reports, renumber the nodes
    Main->>Main: fill the slots of the root, add its required fields and rules
```

## 8. The walk over the Paths

This is done for one View, that is, for all values at one Path.

```mermaid
flowchart TB
    start(["View of one Path"]) --> empty{"Any values?"}
    empty -- "no" --> any["Empty schema: accepts everything"]
    empty -- "yes" --> split["Look at objects, arrays<br>and scalars separately"]

    split --> obj["Objects"]
    obj --> rom{{"record_or_map"}}
    rom -- "Map" --> map["additionalProperties holds the value schema,<br>bounds on the number of properties"]
    rom -- "Record" --> closed{{"closed_or_open_record"}}
    closed --> variants["Find the Variants"]
    variants --> record["One object schema,<br>or anyOf with one per Variant"]

    split --> arr["Arrays"]
    arr --> tol{{"tuple_or_list"}}
    tol -- "Tuple" --> tuple["prefixItems, items: false"]
    tol -- "List" --> list["items, bounds on the length"]

    split --> sca["Scalars"] --> scalar["Infer a scalar"]

    map & record & tuple & list & scalar --> lay["Lay out one node:<br>shared schema object, or anyOf"]
    lay --> below["For each slot: walk the child View"]
    below --> start
    below -- "children done" --> close["For each Record: required fields<br>and Co_Occurrence_Rules"]
    close --> done(["Built: node and records"])
```

The six-sided boxes are Decision_Points, which section 12 resolves. Source:
[analyzer.py](../src/jsinfer/structure/analyzer.py).

## 9. Finding the Variants of an object

```mermaid
flowchart TB
    start(["Objects of one Record Path"]) --> sig["Object_Signatures: the distinct sets<br>of keys with their types, with counts"]
    sig --> g1["bernoulli_mixture"] & g2["minhash_lsh"] & g3["dbscan"] & g4["hdbscan"]
    g1 & g2 & g3 & g4 -- "one grouping from each Technique in effect" --> select{{"variant_grouping"}}
    select --> count{"More than one group?"}
    count -- "no" --> one(["One Variant"])
    count -- "yes" --> ms{{"merge_or_split"}}
    ms -- "merged" --> one
    ms -- "split" --> many(["One Variant per group"])
```

Source: [variants.py](../src/jsinfer/structure/variants.py).

## 10. Finding Co_Occurrence_Rules

A rule says: an object that has field *a* also has field *b*.

```mermaid
flowchart TB
    start(["Objects of one Variant"]) --> on{"rules.cooccurrence<br>in effect?"}
    on -- "no" --> none(["No rules"])
    on -- "yes" --> mine["Mine: every pair where all objects<br>with a have b, and b is optional"]
    mine --> support{"Enough objects<br>have a?"}
    support -- "no" --> drop["Drop and report"]
    support -- "yes" --> decide{{"cooccurrence_rule<br>with or without the rule"}}
    decide -- "rule" --> reduce["Keep a smallest set<br>that implies the others"]
    reduce --> emit(["dependentRequired"])
```

Source: [cooccurrence.py](../src/jsinfer/deps/cooccurrence.py).

## 11. Inferring a scalar

```mermaid
flowchart TB
    start(["Scalar values of one Path"]) --> type["type"]
    type --> str{"Any strings?"}
    str -- "yes" --> latent["Latent type, as the annotation x-latent-type"]
    latent --> sc{{"string_constraint<br>format or nothing"}}
    str -- "no" --> enum
    sc --> enum{{"closed_or_open_enum"}}
    enum -- "closed" --> const["const for one value,<br>enum for several"]
    enum -- "open" --> bound{{"bound<br>once per candidate bound"}}
    bound --> num["Numbers: minimum, maximum"]
    bound --> len["Strings without a format:<br>minLength, maxLength"]
    const & num & len --> done(["Scalar node and its records"])
```

Source: [inferrer.py](../src/jsinfer/values/inferrer.py).

## 12. Resolving one Decision_Point

Every choice in the sections above goes through `DecisionEngine.resolve`.

```mermaid
flowchart TB
    start(["Decision_Point with candidates"]) --> filter["Drop candidates whose Technique is not in effect<br>or that Document_Support withholds"]
    filter --> dm{"Decision_Model in effect,<br>and nothing withheld?"}
    dm -- "yes" --> prob{"Are the two<br>probabilities equal?"}
    prob -- "no" --> m1["Take the more probable class<br>method: decision_model"]
    prob -- "yes" --> m2
    dm -- "no" --> mdl{"Candidates left, and decide.mdl on<br>or the kind always uses it?"}
    mdl -- "yes" --> m2["Take the shortest description length<br>method: mdl"]
    mdl -- "no" --> prio{"A candidate from<br>a Technique left?"}
    prio -- "yes" --> m3["Take the first in priority order<br>method: priority"]
    prio -- "no" --> m4["Take the Fallback_Behavior<br>method: fallback"]
    m1 & m2 & m3 & m4 --> report["Write the decision to the report"]
    report --> done(["Decision, with a template<br>for Provenance_Records"])
```

Equal description lengths are broken in a fixed order: the wider candidate, the
tie rule of the kind, fewer model bits, the priority order. Candidates that
treat some values as exceptions need `robust.mdl_exceptions`, which is planned,
so they are dropped today. Source: [engine.py](../src/jsinfer/decide/engine.py).

What the report then holds for one decision:

```mermaid
sequenceDiagram
    participant A as StructureAnalyzer
    participant E as DecisionEngine
    participant S as MDLScorer
    participant R as ReportBuilder

    A->>E: resolve(record_or_map at $.prices, Record and Map)
    E->>E: which Techniques are in effect?
    E->>S: score(Record), score(Map)
    S-->>E: model bits + data bits + exception bits
    E->>R: kind, path, method, every candidate with its score
    E-->>A: Decision: Map
    A->>A: build the Map node, one Provenance_Record per Constraint
```

## 13. Whether a Technique is in effect

This is asked once for every Technique at every Decision_Point it serves, when
the Model_Bundle is opened. The answer holds for the whole run.

```mermaid
flowchart TB
    start(["Technique and Decision_Point"]) --> e{"Enabled?"}
    e -- "no" --> r1["Not in effect: disabled"]
    e -- "yes" --> t{"All its Learned_Thresholds<br>there and valid?"}
    t -- "no" --> r2["Not in effect: missing threshold"]
    t -- "yes" --> m{"Its model, if it needs one,<br>in the Model_Bundle?"}
    m -- "no" --> r3["Not in effect: missing model"]
    m -- "yes" --> yes(["In effect"])
    r2 & r3 --> sub["Report a substitution:<br>what takes its place"]
```

Source: [context.py](../src/jsinfer/decide/context.py).

## 14. The soundness loop

```mermaid
flowchart TB
    start(["SchemaModel from the analyzer"]) --> frag{"Inside the Kernel_Fragment<br>and Guarded?"}
    frag -- "no" --> fail(["InferenceError"])
    frag -- "yes" --> pass["Validate every document that is not flagged"]
    pass --> failed{"Any failure?"}
    failed -- "no" --> token["CleanPass: digest of this model"]
    token --> support["Recompute the Support<br>of every Constraint"]
    support --> done(["Sound model"])
    failed -- "yes" --> group["Group the failures by Constraint"]
    group --> limit{"Fewer passes than<br>soundness.max_passes (5)?"}
    limit -- "yes" --> relax["Relax each group"]
    limit -- "no" --> remove["Remove each failing Constraint,<br>checked by the Kernel"]
    relax --> pass
    remove --> fewer{"Fewer keywords<br>than before?"}
    fewer -- "yes" --> pass
    fewer -- "no" --> fail
```

The loop ends: there are at most five passes that relax, and after that every
round leaves fewer keywords in the schema. Source:
[soundness.py](../src/jsinfer/pipeline/soundness.py).

## 15. Relaxing one failure group

```mermaid
sequenceDiagram
    participant S as Soundness
    participant R as relax.py
    participant E as DecisionEngine
    participant K as Kernel

    S->>R: does the group still fail on the current model?
    alt an earlier change solved it
        R-->>S: nothing to do
    else still failing
        S->>R: candidates for this Constraint
        R-->>S: edits, least widening first, removal last
        loop until an edit is accepted
            S->>E: resolve(relaxation, candidates)
            E-->>S: one edit
            S->>K: widens(old schema, edited schema)?
            alt yes
                K-->>S: every value accepted before is still accepted
                S->>S: apply the edit, add the change to the provenance
            else no
                K-->>S: not shown
                S->>S: report a rejected edit, drop this candidate
            end
        end
    end
```

An edit that induces a Pattern again is the one exception: it may be applied
without a "yes", and the next pass checks it. Its Technique is planned.

## 16. Emitting the result

```mermaid
flowchart TB
    start(["Model and CleanPass"]) --> same{"Digest of the model<br>equal to the token?"}
    same -- "no" --> fail(["InferenceError,<br>nothing is written"])
    same -- "yes" --> schema["Write the schema bytes"]
    schema --> expl["Explanation: one record<br>per JSON Pointer"]
    expl --> cert["Certificate: digests of the inputs,<br>the schema and the Kernel"]
    cert --> result(["InferenceResult"])
    result --> tmp["Write each file under<br>a temporary name"]
    tmp --> rename["Rename into place"]
```

Writing to disk is done by the command line only. The Python API returns the
bytes.

## 17. Checking a certificate

`jsinfer certify` uses none of the code that inferred the schema.

```mermaid
flowchart TB
    start(["certificate.json, the inputs, the output directory"]) --> read["Read the Certificate and the input files"]
    read --> claims["Check the claims"]

    subgraph checks["All are checked, and every failure is listed"]
        c1["Input digests"]
        c2["Kernel digest"]
        c3["Schema digests"]
        c4["Schema inside the Kernel_Fragment"]
        c5["Covered ranges leave no document out"]
        c6["Number of documents"]
    end
    claims --> checks
    checks --> ok{"All correct?"}
    ok -- "no" --> error(["CertifyError, exit 4"])
    ok -- "yes" --> run["Run the Kernel's Check on every covered<br>document, in worker processes"]
    run --> rej{"Any document rejected?"}
    rej -- "yes" --> error
    rej -- "no" --> done(["CertifyResult, exit 0"])
```

A Certificate or an input path that cannot be read is a ConfigError, exit 2.
Comparing the Kernel with the Validator here (`--cross-check`) is planned.
Source: [certify.py](../src/jsinfer/kernel/certify.py).

## 18. Explaining a Constraint

```mermaid
sequenceDiagram
    actor User
    participant CLI as cli.py
    participant X as io/explain.py

    User->>CLI: jsinfer explain schema.json explanation.json /properties/id/type
    CLI->>X: explain(schema, explanation, pointer)
    X->>X: read both files, find the Constraint and its record
    alt found
        X-->>CLI: Technique, Support, confidence, candidates, changes
        CLI-->>User: the text, exit 0
    else a file cannot be used, or no such Constraint
        X-->>CLI: ExplainError
        CLI-->>User: the message, exit 2
    end
```

## 19. Comparing two schemas

The SubschemaChecker answers how an inferred schema A relates to a true schema
B. The question is asked in both directions.

```mermaid
flowchart TB
    start(["Schemas A and B"]) --> frag{"Both inside the<br>Kernel_Fragment?"}
    frag -- "no" --> uns(["Unsupported"])
    frag -- "yes" --> dir["For A in B, then for B in A"]

    subgraph one["One direction"]
        inc{"Kernel Includes:<br>proven inside?"}
        inc -- "yes" --> yes["yes"]
        inc -- "not shown" --> prop["Propose values in batches of 64,<br>up to subschema.samples"]
        prop --> pre{"Validator: accepted by the first,<br>rejected by the second?"}
        pre -- "no, more left" --> prop
        pre -- "yes" --> conf{"Kernel Check<br>confirms it?"}
        conf -- "yes" --> no["no, with a counterexample"]
        conf -- "no" --> prop
        pre -- "none left" --> und["undecided"]
    end
    dir --> inc
    yes & no & und --> both{"Both directions<br>decided?"}
    both -- "no" --> u(["Undecided"])
    both -- "yes" --> rel(["Relation"])
```

| A in B | B in A | Relation |
|---|---|---|
| yes | yes | equivalent |
| yes | no | subset |
| no | yes | superset |
| no | no | incomparable |

Source: [subschema.py](../src/jsinfer/io/subschema.py),
[counterexample.py](../src/jsinfer/io/counterexample.py).

## 20. Training a Model_Bundle

```mermaid
flowchart TB
    classDef planned stroke-dasharray: 5 5
    a["Verify the inputs<br>corpus, split, configuration"]
    b["Build the Corpus_Index<br>planned"]:::planned
    c["Generate synthetic collections<br>from the training and validation schemas"]
    d["Featurize<br>run the analyzer and take every answer from the source schema"]
    e["Fit the labeling thresholds<br>planned"]:::planned
    f["Weak supervision<br>planned"]:::planned
    g["Train the Decision_Models<br>training split"]
    h["Train the Semantic_Type_Classifier<br>training split"]
    i["Calibrate the Decision_Models and the classifier<br>validation split"]
    j["Fit the Learned_Thresholds<br>validation split"]
    k["Write the metrics and the manifest"]
    l["Write the Model_Bundle<br>temporary directory, then rename"]
    a --> b --> c --> d --> e --> f --> g --> h --> i --> j --> k --> l
    l --> done(["bundle identifier"])
```

A planned stage runs, but only records what it leaves out. A failing stage ends
the run with a TrainingError that names it, and no bundle is written. Source:
[trainer.py](../src/jsinfer/learn/trainer.py).

How one training example is made:

```mermaid
sequenceDiagram
    participant G as SyntheticGenerator
    participant L as labels.py
    participant P as run_pipeline
    participant E as RecordingEngine

    G->>G: draw documents from a corpus schema
    G->>G: keep those the Validator accepts
    L->>L: read the true class at each Path from the source schema
    G->>P: the collection
    L->>E: the labels
    loop each Judgment_Call
        P->>E: resolve(point, candidates, features)
        E->>E: record the features and the label
        alt the schema gives an answer
            E-->>P: that answer, so the walk goes on correctly
        else it gives none
            E-->>P: the usual decision, the label is unknown
        end
    end
```

## 21. Verifying the Kernel

`python scripts/verify.py verify`:

```mermaid
flowchart TB
    a{"Installed Dafny and Z3<br>are the pinned ones?"}
    a -- "yes" --> b{"Every escape in kernel/<br>is in trusted.toml?"}
    b -- "yes" --> c{"All proofs pass within<br>the resource limit?"}
    c -- "yes" --> d["Compile to Python again"]
    d --> e{"Same bytes as<br>_generated?"}
    e -- "yes" --> f["Write verified.json"]
    f --> ok(["exit 0"])
    e -- "no, with --write" --> w["Replace _generated"] --> f
    a & b & c & e -- "no" --> bad(["exit 1"])
```

At run time, the stamp in `verified.json` tells whether the Kernel in use is the
one that was proven. The report and `jsinfer certify` say so.

## 22. Preparing a benchmark

```mermaid
flowchart TB
    classDef planned stroke-dasharray: 5 5
    a["Load the corpus<br>check the revision of every checkout"]
    b["Load the Real_Datasets"]
    subgraph split["Make the Schema_Split"]
        c["Normalize each schema to a set of Paths,<br>in worker processes"]
        d["Find similar pairs: MinHash and LSH,<br>then the exact Jaccard similarity"]
        e["Choose the cut-off: Gaussian mixture,<br>at most 0.9"]
        f["Join similar schemas into groups"]
        g["Hold out the groups of the<br>Real_Datasets' known schemas"]
        h["Assign the other groups, largest first,<br>to the split furthest below its share"]
        c --> d --> e --> f --> g --> h
    end
    a --> c
    b --> g
    h --> file[/"split.json"/]
    file --> train["Train a Model_Bundle"]
    file & train --> open["open_benchmark"]
    open --> fits{"Split made from this corpus,<br>known schemas held out?"}
    fits -- "no" --> e1(["SplitFileError"])
    fits -- "yes" --> leak{"Bundle trained on anything<br>that is held out?"}
    leak -- "yes" --> e2(["LeakageError"])
    leak -- "no" --> ready(["Benchmark"])
    ready --> run["Run the systems, measure, report<br>planned"]:::planned
```

A group is never divided between two splits. Source:
[bench/](../src/jsinfer/bench/).
