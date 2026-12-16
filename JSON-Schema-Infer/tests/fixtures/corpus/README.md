# Fixture corpus

Thirty small draft 2020-12 schemas written for this project, with the corpus manifest (`manifest.json`, source
`fixture`) and a Schema_Split (`split.json`) that assigns them to all three splits. Nothing here is copied from
SchemaStore or JSONSchemaBench.

Both the training and the validation split have every class of every Judgment_Call kind. Three schemas are there for a
purpose of their own: the Validator cannot compile `bad-pattern`, no document satisfies `impossible-order`, and
`sensor-config-v2` is in the near-duplicate group of `sensor-config`. `tests/unit/test_fixture_corpus.py` checks what
the corpus has to contain.
