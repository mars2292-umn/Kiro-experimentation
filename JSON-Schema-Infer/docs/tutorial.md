# Getting to know jsinfer

You have a pile of JSON documents and no description of them. `jsinfer` reads
them and writes the JSON Schema that describes them: which fields exist, which
are required, what their values look like, and which rules connect them.

This guide has four parts:

1. [What jsinfer does](#1-what-jsinfer-does), the ideas in five minutes
2. [A first run](#2-a-first-run), a tutorial you can type along with
3. [Using it on your own data](#3-using-it-on-your-own-data), by task
4. [How it works, component by component](#4-how-it-works-component-by-component)

It describes the complete system. A few parts of it are still being built; if
your copy lacks one, `jsinfer --help` and `jsinfer list-techniques` show what it
has.

---

## 1. What jsinfer does

### More than a list of fields

A simple tool takes every key it has seen, notes its type, and stops. The result
is correct but says little. `jsinfer` looks for three kinds of knowledge:

| Kind | Questions it answers |
|---|---|
| **Structure** | Is this object a record with fixed fields, or a map whose keys are data? Are there several kinds of object in the same place? Is this array a list or a tuple? Does the same shape occur in several places, or inside itself? |
| **Rules between fields** | Which fields are required? Which appear only together, or never together? Does `type: "circle"` decide which other fields follow? Is this value a unique key, or a reference to one? |
| **Values** | Is this string a date, an email address, a code with a fixed pattern? Is this a closed set of choices? What range is plausible beyond the values seen? |

### Four ideas behind it

**Short descriptions win.** Most questions above have several possible answers.
`jsinfer` compares them by *description length*: the bits needed to write down
the schema, plus the bits needed to write down the data once the schema is known.
A schema that is too loose makes the data expensive. One that is too detailed is
expensive itself. The shortest total is the best balance, and it needs no
hand-tuned limits.

**Experience helps.** Some judgments, such as "record or map?", are easier if you
have seen many schemas. `jsinfer` can use small classifiers trained on thousands
of real schemas. They are classical models over hand-built features. No language
model is involved anywhere.

**Search is free to be wrong; the check is not.** Clustering and learned models
cannot be proven right. So `jsinfer` does not trust them. Whatever they propose
is checked by a small core, the *Kernel*, that is written in a language for
verified programs and mathematically proven correct.

**Every claim has a reason.** For each constraint in the schema you can ask which
method produced it, how much data supports it, and what the alternatives were.

### What you can rely on

- The schema accepts every document you gave it, except those that `jsinfer`
  reports as outliers.
- A run writes a *certificate* of that fact, which can be checked again without
  any of the code that inferred the schema.
- The same data, settings and models give the same output, byte for byte, on the
  same installation, whatever the number of processor cores used.
- A run never asks you anything. It finishes on its own or tells you why not.

What nobody can promise is that the schema is the one the author of the data had
in mind. `jsinfer` sees examples, not intentions.

---

## 2. A first run

### Install

You need Python 3.11 or later and [uv](https://docs.astral.sh/uv/). In the
project directory:

```sh
uv sync
source .venv/bin/activate
jsinfer --help
```

### Make some data

Save this as `make_orders.py` and run it with `python make_orders.py`. It writes
300 orders of a small web shop, one JSON document per line. About a third of them
use a coupon.

```python
import json
import random

rng = random.Random(1)
with open("orders.jsonl", "w") as out:
    for n in range(300):
        order = {
            "id": 1000 + n,
            "placed": f"2026-{rng.randint(1, 12):02}-{rng.randint(1, 28):02}",
            "status": rng.choice(["new", "paid", "shipped"]),
            "email": f"user{rng.randint(1, 200)}@example.com",
            "items": [{"sku": rng.randint(1, 500), "quantity": rng.randint(1, 9)} for _ in range(rng.randint(1, 5))],
        }
        if rng.random() < 0.3:
            order["coupon"] = rng.randint(1, 10**6)
            order["discount"] = rng.randint(5, 50)
        out.write(json.dumps(order) + "\n")
```

### Infer the schema

```sh
jsinfer infer orders.jsonl --out out
```

The command prints nothing when all goes well. The directory `out` now holds five
files:

| File | What it is for |
|---|---|
| `schema.json` | The schema. Use it with any validator for JSON Schema draft 2020-12 |
| `explanation.json` | The reason for each constraint |
| `report.json` | What happened during the run: skipped documents, every decision, timings |
| `effective-config.toml` | Every setting of the run. Pass it back with `-c` to repeat the run |
| `certificate.json` | The claim that the schema accepts the documents, ready to be checked |

### Read the schema

These are some parts of `out/schema.json`. Details can differ a little with the
version and the trained models you use.

```json
"status": {
  "type": "string",
  "enum": ["new", "paid", "shipped"]
}
```

Three values, each seen many times. `jsinfer` judged that the set is complete.

```json
"placed": {
  "type": "string",
  "format": "date",
  "x-latent-type": "date"
}
```

In JSON this is only a string, but every one of them is a date. The keyword
starting with `x-` is a note for the reader. Validators ignore it.

```json
"discount": {
  "type": "integer",
  "minimum": 5,
  "maximum": 50
}
```

The bounds describe a plausible range. They may lie outside the values seen:
for `id`, the data ends at 1299 and the schema says 1300.

```json
"additionalProperties": false,
"required": ["email", "id", "items", "placed", "status"]
```

`coupon` and `discount` are missing from `required`, because most orders do not
have them. `additionalProperties: false` says that no other field may appear.
Section 3 shows how to turn such judgments off.

### Let the rule between two fields appear

Coupon and discount always come together. To report such a rule, `jsinfer` has to
know how much evidence is enough, and that limit is learned from real schemas. It
is stored in a *model bundle*. With a trained bundle:

```sh
jsinfer infer orders.jsonl --out out --set model_bundle=bundles/my-bundle
```

```json
"dependentRequired": {
  "coupon": ["discount"],
  "discount": ["coupon"]
}
```

If you have no trained bundle yet, continue without one. Section 3 shows
[how to train it](#train-your-own-models).

### Ask for a reason

Every constraint has an address in the schema, written as a JSON Pointer:

```sh
jsinfer explain out/schema.json out/explanation.json /properties/status/enum
```

The output is long. These are the lines to look at first, with the numbers
shortened:

```text
producer: values.enum_estimation
support.consistent: 300
support.total: 300
confidence: 1.0
resolution.method: mdl
resolution.selected: closed
resolution.candidates[0].outcome: closed
resolution.candidates[0].score: 645.1
resolution.candidates[1].outcome: open
resolution.candidates[1].score: 12136.8
```

Read it like this: the constraint came from the method that estimates closed
sets. All 300 values agree with it. Two answers were compared by description
length (`mdl`). Listing the three values costs 645 bits, and leaving the field
open costs 12,137. The shorter one won.

### Check the certificate

```sh
jsinfer certify out/certificate.json --input orders.jsonl --out out
```

```text
documents checked: 300
flagged documents, not checked: 0
schemas checked: 1
```

The proven Kernel has now checked all 300 documents against the schema. If you
change one byte of the schema or of the data and run it again, it refuses:

```text
jsinfer: schema-digest: schema.json has another content
```

### Use the schema

Any validator will do. This one is installed with `jsinfer`:

```python
import json
import jsonschema_rs

schema = json.load(open("out/schema.json"))
validator = jsonschema_rs.validator_for(schema, validate_formats=True)

order = json.loads(open("orders.jsonl").readline())
print(validator.is_valid(order))                          # True
print(validator.is_valid({**order, "status": "lost"}))    # False
```

Many validators check `format` only when you ask them to, as done here.

That is the whole cycle: infer, read, ask why, certify, use.

---

## 3. Using it on your own data

### Give it documents

```sh
jsinfer infer data.jsonl more-data/ --out out
```

- `.jsonl` and `.ndjson` files hold one document per line.
- A `.json` file holds one document. If yours is one large array of documents,
  add `--set input.unwrap_arrays=true`.
- A directory is searched with all its subdirectories.
- A document that is not valid JSON is skipped and listed in `report.json`. The
  run goes on.

How much data do you need? A few documents give a schema with types and required
fields. To justify a closed set, a range or a closed record, the evidence must
come from several documents: `jsinfer` leaves one document out at a time and
withholds a limit that the left-out document would break. A few hundred documents
are a good start. The design target is 100,000 documents of up to 2 KB in ten
minutes on a laptop.

### Change settings

Settings come from three places. A flag wins over the file, and the file wins
over the default.

```toml
# run.toml
[run]
seed = 7
workers = 4

[techniques]
"values.bounds" = false

[resources]
"soundness.max_passes" = 3
```

```sh
jsinfer infer orders.jsonl -c run.toml --set seed=1 --technique values.bounds=on --out out
```

The settings you are most likely to want:

| Setting | Effect |
|---|---|
| `model_bundle` | The trained models to use: a bundle shipped with the package by its name (`bundles/default`), or a directory by its path. A directory with the name of a shipped bundle is given as `./bundles/default` |
| `workers` | Number of processes. It changes the speed, never the result |
| `input.unwrap_arrays` | Read an array in a `.json` file as many documents |
| `input.ordering_key` | The field with the time of a document, for finding schema versions |
| `output.inline_provenance` | Write the reasons into the schema as well |
| `output.certify` | Check the certificate before any output is kept |

A wrong name or value stops the run before any document is read, and the message
names every problem.

### Choose what it looks for

Each method of finding something is called a *technique*, and each has a switch.

```sh
jsinfer list-techniques
```

| I want... | Switch |
|---|---|
| no closed sets of values (`enum`, `const`) | `--technique values.enum_estimation=off` |
| no ranges and length limits | `--technique values.bounds=off` |
| no formats such as `email` or `date` | `--technique values.format=off` |
| no flagged outliers | turn off `robust.isolation_forest`, `robust.lof` and `robust.mdl_exceptions` |
| one schema, even if the data changed over time | `--technique robust.change_point=off` |
| objects that accept unknown fields | turn off `decide.dm_closed_record` and `decide.mdl` |

The last one has a price: `decide.mdl` also serves other decisions. When nothing
can decide a question, a documented fallback applies, which is always the careful
answer: an open object, a plain list, no rule. With every technique off you get
the simple schema of fields, types and required fields.

### Call it from Python

```python
from pathlib import Path

import jsinfer

result = jsinfer.infer([{"id": 1}, {"id": 2}])      # parsed documents
result = jsinfer.infer_files(["orders.jsonl"])      # or files and directories

result.document          # the schema as a dict
result.report["status"]  # {'state': 'ok'}

config = jsinfer.RunConfiguration.resolve({"seed": 7, "techniques.values.bounds": False}, None)
result = jsinfer.infer_files(["orders.jsonl"], config)

out = Path("out")
out.mkdir(exist_ok=True)
for name, data in result.files().items():           # the same five files
    (out / name).write_bytes(data)

jsinfer.certify(out / "certificate.json", ["orders.jsonl"], out)
```

The library writes no file by itself. Problems are raised as `ConfigError`
(a setting or a path), `NoDocumentsError` (nothing could be read),
`InferenceError` (a stage failed; it carries the report so far) and
`CertifyError`.

### Work with data that has mistakes in it

Real collections contain broken records. If one document in ten thousand has
`"age": "unknown"`, should `age` accept strings? Usually not. `jsinfer` can flag
such a document or value as an outlier, infer the schema from the rest, and tell
you:

- `report.json`, section `outliers`, lists each flagged item, why it was flagged,
  and what it would have loosened.
- The certificate names the flagged documents, so it never claims more than it
  should.

Look at this list before you use a schema. A flagged document is sometimes the
first example of something new.

### Work with data that changed over time

If the format of your documents changed at some point, one schema for all of them
would be vague. Tell `jsinfer` where the time is:

```sh
jsinfer infer events.jsonl --set input.ordering_key='$.created' --out out
```

Without this setting it looks for a date field that every document has, and
otherwise uses the order of the documents. When it finds a change, the output
holds one schema per period, the differences between them, and one combined schema
that accepts them all.

### Train your own models

Training reads a *corpus*, a large set of existing schemas. It generates example
documents from each schema. The right answers are known, because the schema is
known, and the models learn from them.

1. Describe the corpus in `bench.toml` and divide it into parts for training,
   validation and testing:

   ```sh
   jsinfer split -c bench.toml
   ```

2. Write a `train.toml`:

   ```toml
   [inputs]
   corpus_manifest = "corpus/manifest.json"
   schema_split = "split.json"

   [run]
   seed = 0
   workers = 8
   ```

3. Train. Each stage prints a line when it is done, and the last line names the
   new bundle. A full training run is meant to fit into six hours on a laptop.

   ```sh
   jsinfer train -c train.toml --out bundles
   ```

4. Use the bundle with `--set model_bundle=bundles/<name>`, and look at what it
   learned with `jsinfer list-thresholds --bundle bundles/<name>`.

A bundle contains Python pickles, and loading a pickle can run code. Use only
bundles you trust.

### Measure the quality

```sh
jsinfer bench synthetic -c bench.toml
jsinfer bench real -c bench.toml
```

The first command takes schemas that were kept away from training, generates
documents, infers a schema, and compares. The second uses real documents with
known schemas. Both run `jsinfer` next to other tools and write tables.

### When something goes wrong

| Exit code | Meaning | What to do |
|---|---|---|
| 0 | Success | |
| 1 | A stage failed, or the output could not be written | Read the message and `status` in `report.json` |
| 2 | A setting, a path or the usage is wrong | The message names it. Nothing was read |
| 3 | No valid document found | See `ingestion` in `report.json` |
| 4 | The certificate does not hold | The message says what differs |

| What you see | Likely reason |
|---|---|
| A field has no `enum` although you expected one | Some value was seen in one document only, so the set may not be complete |
| The schema rejects new documents with an extra field | The object was judged closed. See "Choose what it looks for" |
| A bound is too tight for tomorrow's data | Ranges come from the data you gave. Add data or switch bounds off |
| A rule you know is missing | Look in `rejected` in the report. It may have had too little support |
| `certify` reports other input files | Give the same paths, in the same form and order, as in the run |

**Before you share a schema:** `enum`, `const`, bounds and patterns contain
values from your documents, and so do the report and the explanation file. Look
through them if the data is confidential.

---

## 4. How it works, component by component

This is the path from your documents to the schema:

```mermaid
flowchart TB
    docs[/"Documents"/] --> ing["Ingestor"]
    ing --> store["Observation store"]
    store --> out["Outlier_Detector"]
    out --> ver["Version_Detector"]
    ver --> ana["Structure_Analyzer"]
    ana <--> val["Value_Inferrer"]
    ana <--> dep["Dependency_Miner"]
    adv["Corpus_Advisor"] --> val
    ana --> snd["Soundness check"]
    snd <--> ker["Kernel"]
    snd --> emi["Schema_Emitter"]
    emi --> files[/"Schema, explanation,<br>report, certificate"/]
    dec{{"DecisionEngine"}} --- ana
    dec --- val
    dec --- dep
    bun[("Model bundle")] --> dec
    bun --> adv
```

The components in the middle *propose*, the DecisionEngine *chooses*, and the
Soundness check with the Kernel *verifies*. The names in this part are the ones
used in the code and the specification.

### Reading the data

#### Ingestor

Reads files and directories and turns each document into exact values. It uses a
fast parser first and a slower, exact one when a number might lose digits. It
gives every document an index and remembers the file and line it came from, so
that later messages can name the place.

*You meet it as:* the section `ingestion` of the report.

#### Observation store

Takes the documents apart. Every value becomes one row in a table, next to its
place in the document, such as `$.items[*].sku`. All other components ask
questions of these tables, for example "all values under `status`". This is why
an object with a hundred thousand different keys is no problem: it fills one table
and does not create a hundred thousand fields.

### Cleaning and dividing the data

#### Outlier_Detector

Finds documents and values that do not belong. It works in two ways. Two
statistical methods, Isolation Forest and Local Outlier Factor, score whole
documents. A third method weighs each odd value: is it shorter to describe it as
an exception, or to widen the schema for it? Flagged items take no part in the
inference. If everything would be flagged, nothing is.

*Techniques:* `robust.isolation_forest`, `robust.lof`, `robust.mdl_exceptions`.

#### Version_Detector

Puts the documents in the order of time and looks for points at which their
structure changes. It chooses the number of changes itself, and zero is the usual
answer. Each period then goes through the rest of the pipeline on its own.

*Technique:* `robust.change_point`.

### Finding the structure

#### Structure_Analyzer

Walks through the documents from the top down. At each place it asks:

**Record or map?** In a record the keys are field names. In a map the keys are
data, such as user ids:

```json
{"u00017": 12, "u48211": 40}
```

```json
{
  "type": "object",
  "propertyNames": {"pattern": "^(?:u[0-9]{5})$(?!\\n)"},
  "additionalProperties": {"type": "integer", "minimum": 0, "maximum": 50}
}
```

Some objects are both, with a few fixed fields beside many data keys. They are
split into the two parts.

**Closed or open?** Are the fields of this record all there are? Only then does
the schema get `additionalProperties: false`.

**One kind of object or several?** Suppose a list of events holds clicks with a
position and purchases with an amount. Merging them would make every field
optional and lose the point. The analyzer groups the objects by their fields,
tries several groupings, and decides whether to keep the groups apart:

```json
{
  "oneOf": [
    {"properties": {"kind": {"const": "click"}, "x": {}, "y": {}}, "required": ["kind", "x", "y"]},
    {"properties": {"kind": {"const": "purchase"}, "amount": {}, "currency": {}}, "required": ["amount", "currency", "kind"]}
  ]
}
```

It writes `oneOf` only if the Kernel confirms that no object fits two branches,
and `anyOf` otherwise.

**Which optional fields form a group?** Coupon and discount from part 2 are such
a group. Its members appear all together or not at all.

**List or tuple?** In a list all elements are alike. In a tuple the position has a
meaning, as in `[48.1, 11.6, "wgs84"]`. Lists get `items` and tuples get
`prefixItems`. Arrays with a richer order, such as a header followed by pairs, are
described in the note `x-array-pattern`.

**Seen before?** A shape that occurs in several places, such as an address for
billing and one for shipping, is written once under `$defs` and referred to. A
shape that contains itself, such as a comment with replies, refers to itself:

```json
"$defs": {
  "replies": {
    "type": "object",
    "properties": {
      "text": {"type": "string"},
      "replies": {"type": "array", "items": {"$ref": "#/$defs/replies"}}
    }
  }
}
```

*Techniques:* the groups `variants.*`, `groups.*` and `structure.*`.

#### Dependency_Miner

Finds the rules between the fields of an object:

| Rule | Example | In the schema |
|---|---|---|
| Required | every order has an `id` | `required` |
| Together | a `coupon` comes with a `discount` | `dependentRequired` |
| Tagged union | `kind: "click"` means `x` and `y` follow | one branch per value of `kind`, with `const` or `enum` |
| Never together | either `iban` or `card` | `oneOf` or `not` |
| Key | `id` is different in every document | note `x-key`, or `uniqueItems` for a list of plain values |
| Reference | each `customer_id` occurs among the customers' ids | note `x-references` |
| Dependency | `zip` determines `city` | note `x-functional-dependency` |

The last three are notes, because JSON Schema has no keyword for them. A rule can
hold by chance when there is little data, so each one needs enough support, and
the limit is learned.

*Techniques:* the group `rules.*`.

### Describing the values

#### Value_Inferrer

Looks at the numbers, strings and other plain values at one place:

1. **Type.** `1.0` and `1e3` count as integers, as in JSON Schema.
2. **Hidden types.** Strings that are all dates, numbers or booleans get the note
   `x-latent-type`.
3. **Format.** Email addresses, URIs, UUIDs, dates, IP addresses and others. A
   classifier also recognizes meanings such as currency or country codes.
4. **Closed set or open?** From how often values repeat, it estimates how many
   values it has *not* seen yet. If the answer is "probably none", it writes
   `enum`, or `const` for a single value.
5. **Pattern.** For strings that have a common form but no known format, such as
   `AB-1234`, it builds a regular expression. It uses only expressions that mean
   the same in every common engine.
6. **Bounds.** Smallest and largest numbers, and the lengths of strings, arrays
   and maps. It considers the extreme value seen, a rounded one, zero, and no
   bound at all.

*Techniques:* the group `values.*`.

#### Corpus_Advisor

Knows what real schemas say. If a field is called `email`, most schemas give it
`format: email`, so it suggests that. It also looks at the neighbors of a field:
next to `lat`, a field `lon` is probably a longitude. A suggestion is used only if
every value in your data agrees with it.

After the inference it names the public schemas closest to yours. Perhaps your
files follow a known standard. The result is in the section `nearest` of the
report.

*Techniques:* the group `corpus.*`.

### Making decisions

#### DecisionEngine

Every choice in the sections above goes through this one component, in the same
order:

```mermaid
flowchart TB
    q(["A question with several answers"]) --> a{"Is there a trained<br>model for it?"}
    a -- "yes" --> m["Ask the model"]
    a -- "no" --> b{"Is description length<br>switched on?"}
    b -- "yes" --> l["Take the shortest description"]
    b -- "no" --> c{"Did any technique<br>offer an answer?"}
    c -- "yes" --> p["Take the technique with<br>the highest priority"]
    c -- "no" --> f["Take the careful fallback"]
    m & l & p & f --> r["Write down the question, the answers<br>and the reason"]
```

Because there is only one such place, each decision is recorded in the same form
and each technique can be switched off without disturbing the others.

*You meet it as:* the section `decisions` of the report, and every explanation.

#### MDL_Scorer

Computes the description length, in bits. MDL stands for *minimum description
length*. The score has a part for the schema, a part for the data, and a part for
exceptions. It depends only on counts, so the order of the documents does not
matter.

*Technique:* `decide.mdl`.

#### Decision_Models

Five small classifiers, one for each judgment that is hard to settle by counting:
record or map, closed or open record, tuple or list, closed or open set, merge or
split. Each also reports a probability that has been calibrated: of the answers
given with 80 %, about 80 % should be right.

*Techniques:* the group `decide.dm_*`.

### Making sure

#### Soundness check

Takes the finished schema and validates every document that is not flagged. If one
fails, the responsible constraint is loosened by the smallest step that helps, for
example by adding a value to an `enum`. If that does not settle it after a few
rounds, the constraint is removed. Nothing is written before a full round passes
without a failure.

*You meet it as:* the section `soundness` of the report.

#### Kernel

The part that is proven. It is written in Dafny, a language whose verifier checks
that a program does what its specification says. The program is then compiled to
Python, so the proven code is the code that runs. It answers a few precise
questions:

| Question | What is proven about the answer |
|---|---|
| Does this schema accept this document? | Yes and no are both right |
| Does the changed schema accept everything the old one did? | "Yes" is always right |
| Can a value fit two of these branches? | "No value can" is always right |
| Does schema A accept only what schema B accepts? | "Yes" is always right |

For the last three, the Kernel may say "not shown" although the fact is true. It
never confirms something false. What the proofs themselves take for granted, for
example that Python works correctly, is listed in
[verification/trusted.toml](../verification/trusted.toml).

#### Certificates

The certificate names the input files, the schema and the Kernel by their
checksums and states how many documents there were and which were flagged.
`jsinfer certify` compares all of this and runs the Kernel on every document. It
uses none of the code that inferred the schema, so a mistake in the inference
cannot hide itself. With `--cross-check` it also compares the answers with those
of an independent validator.

A certificate says that the schema *accepts the documents*. It does not say that
the schema is a good one.

### Writing and comparing schemas

#### Schema_Emitter and explanations

Writes the schema in one fixed layout: the same order of keywords, the same
spacing. Two runs can therefore be compared with `diff`. It writes the explanation
file at the same time, with one record for each constraint.

#### Schema_Loader and Validator

The loader reads existing schemas, in drafts 04 to 2020-12, and translates them to
the current draft. The validator answers quickly whether a document fits a schema.
It is the library `jsonschema-rs`, and the soundness check and the benchmarks use
it.

#### Subschema_Checker

Compares two schemas: are they equivalent, is one stricter, or neither? A "yes"
comes from the Kernel. A "no" comes with an example document that fits one schema
and not the other. If it finds neither, it says "undecided".

### Learning

#### Trainer and model bundle

Produces everything that is learned, in one directory: the Decision_Models, the
classifier for the meaning of strings, the limits (*learned thresholds*) that
rules must pass, and the index of known schemas. A manifest records what went into
it.

A missing part never stops a run. The technique that needs it steps aside, its
fallback takes over, and the report lists the substitution.

#### Synthetic_Generator

Writes random documents that fit a given schema. This is the source of training
examples with known answers, and also of test documents for the benchmarks.

#### Weak_Supervision_Module

Adds examples from real documents without a known schema. Several simple rules of
thumb vote on each question, and a small statistical model works out how far each
rule can be trusted.

### Measuring

#### Evaluation_Harness

Answers the question "is it any good?" with experiments:

- **Synthetic round trip:** schema → documents → inferred schema. Does it accept
  new valid documents, and reject invalid ones?
- **Real data** with schemas written by people. This result counts most.
- **Comparison** with other tools: JSONoid, ReCG and a simple merge.
- **Studies:** what each technique contributes, how the tool copes with damaged
  documents, and whether it finds version changes.

Schemas used for testing, and near copies of them, are kept out of training. The
harness checks this before every benchmark and stops if it is not so.

### Holding it together

#### Configuration and registry

One table lists all techniques: what each one decides, what it needs, and what
happens without it. `jsinfer list-techniques` prints it. The whole configuration
of a run can be written to a file and read back without loss.

---

## Where to go next

- **The code in pictures:** [static-structure.md](static-structure.md) shows the
  parts, [runtime-behavior.md](runtime-behavior.md) shows what they do during a
  run.
- **The exact rules:** the
  [requirements](../.kiro/specs/json-schema-inference/requirements.md) define
  every term and guarantee, and the
  [design](../.kiro/specs/json-schema-inference/design.md) explains the methods.
- **Changing the Kernel:** the [README](../README.md) describes how to install the
  proof tools.

### Words used here

| Word | Meaning |
|---|---|
| Constraint | One statement in a schema, such as one `maximum` or one entry of `required` |
| Technique | A method that can be switched on and off |
| Support | How many of the values seen agree with a constraint |
| Confidence | An estimate, from 0 to 1, that a constraint also holds for new documents |
| Fallback | What happens when no technique can decide |
| Flagged | Left out of the inference as an outlier |
| Model bundle | The directory with everything that was learned |
| Corpus | A collection of existing schemas to learn from and test on |
