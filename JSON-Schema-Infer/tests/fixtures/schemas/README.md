# Schema fixtures

Small schemas written for this project, each with documents it accepts (`positives`) and documents it rejects
(`negatives`). Together they use every keyword the Schema_Loader supports and every construct draft translation
rewrites or discards, with at least two schemas per draft. Nothing here is copied from SchemaStore or
JSONSchemaBench.

The `corpus_schema` test parameter (`tests/conftest.py`) yields one `(name, schema, positives, negatives)` entry per
file. A test that takes it runs once per entry and names no schema and no count.
