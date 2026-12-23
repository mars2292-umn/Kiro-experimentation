"""The Semantic_Type_Classifier: its features, its model and mapping, and its candidates in the Value_Inferrer (tasks 57.1 to 57.3)."""

from __future__ import annotations

import dataclasses
from pathlib import Path
from typing import Any

import numpy as np
import pytest

from jsinfer.bench.splits import TRAIN, VAL
from jsinfer.config import thresholds
from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.determinism import canonical_bytes, rng
from jsinfer.core.jsonvalue import JType
from jsinfer.core.observations import build_store
from jsinfer.core.provenance import KIND_SPECIFIC_CONFIDENCE
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.decide.context import DISABLED, MISSING_MODEL, MISSING_THRESHOLD
from jsinfer.io.load import load_schema
from jsinfer.io.validator import Validator
from jsinfer.learn.bundle import SEMANTIC_CLASSIFIER, SEMANTIC_MAPPING, TECHNIQUE_OFF, Omission
from jsinfer.learn.features import SEMANTIC_CLASSES, SEMANTIC_FEATURES, SEMANTIC_SAMPLE, SEMANTIC_VERSION, feature_spec, name_bucket, semantic_features, semantic_sample
from jsinfer.learn.semantic_model import NO_TRAINING_ROW, NO_VALIDATION_ROW, ONE_TYPE, SemanticRows, calibrate_semantic, semantic_metrics, train_semantic_model
from jsinfer.learn.fitting import NEVER_RIGHT, NO_EXAMPLE, ThresholdRecord, fit_threshold, fit_thresholds, semantic_f1, semantic_validation
from jsinfer.learn.labels import PATTERN_TYPES
from jsinfer.learn.synth import Distribution, GeneratorConfig, SyntheticGenerator
from jsinfer.learn.synth_values import SEMANTIC_GENERATORS
from jsinfer.learn.trainer import oracle_configuration
from jsinfer.values import semantic
from jsinfer.values.inferrer import REJECTS_STRINGS, ScalarNode, ValueInferrer
from jsinfer.values.patterns import in_fragment
from jsinfer.values.semantic import BELOW_THRESHOLD, MAPPING, MIN_PROBABILITY, NO_CONSTRAINT, PATTERNS, TECHNIQUE, SemanticModel, SemanticTypeClassifier, platt
from tests.conftest import write_bundle

KIND = "string_constraint"
CURRENCIES = ["USD", "EUR", "GBP", "JPY", "SEK", "NOK", "CHF", "PLN", "CAD", "AUD", "BRL", "INR"]
EMAILS = [f"user{i}@example.com" for i in range(12)]
QUIET = {"techniques.values.enum_estimation": False, "techniques.values.pattern": False}
"""Without the Closed_Enum and without pattern induction, so that a Pattern at the Path is the classifier's."""


def stream(*key: Any) -> Any:
    return lambda: rng(0, "test", *key)


def never() -> Any:
    raise AssertionError("the stream is asked for only when the strings are sampled")


def named(vector: np.ndarray) -> dict[str, float]:
    return dict(zip(SEMANTIC_FEATURES, vector.tolist(), strict=True))


# --- 57.1 the featurizer -------------------------------------------------------------------------


def test_the_entry_of_the_featurizer() -> None:
    entry = feature_spec()["entries"]["semantic"]
    assert entry == {"version": SEMANTIC_VERSION, "dimension": len(SEMANTIC_FEATURES), "features": list(SEMANTIC_FEATURES), "classes": list(SEMANTIC_CLASSES)}
    assert len(set(SEMANTIC_FEATURES)) == len(SEMANTIC_FEATURES) and SEMANTIC_CLASSES[-1] == "none" and len(SEMANTIC_CLASSES) == 17  # noqa: PLR2004


def test_the_features_of_a_few_strings() -> None:
    found = named(semantic_features({"a@b.co": 2, "X_1@y.org": 1}, "userEmail", "contact", Validator(), never))
    # 21 characters: 6 + 6 + 9. Lower case 4 + 4 + 4, upper case 1, digits 1, punctuation 2 + 2 + 3.
    assert (found["char_lower"], found["char_upper"], found["char_digit"]) == (12 / 21, 1 / 21, 1 / 21)
    assert (found["char_punctuation"], found["char_space"], found["char_other"]) == (7 / 21, 0, 0)
    assert (found["has_at"], found["has_dot"], found["has_underscore"], found["has_plus"]) == (1, 1, 1 / 3, 0)
    assert (found["length_mean"], found["length_min"], found["length_max"]) == (7, 6, 9)
    assert found["length_std"] == pytest.approx(np.std([6, 6, 9])) and found["distinct_ratio"] == 2 / 3
    assert (found["format_email"], found["format_uuid"], found["parse_integer"]) == (1, 0, 0) and found["char_entropy"] > 0
    assert {name for name, value in found.items() if name.startswith("name_") and value} == {f"name_{name_bucket(token)}" for token in ("user", "email")}
    assert [value for name, value in found.items() if name.startswith("parent_") and value] == [1]
    numbers = named(semantic_features({"12": 1, "-3": 1, "1.5": 1, "2024-01-02": 1}, None, None, Validator(), never))
    assert (numbers["parse_integer"], numbers["parse_decimal"], numbers["parse_date"], numbers["format_date"]) == (0.5, 0.25, 0.25, 0.25)
    assert not any(value for name, value in numbers.items() if name.startswith(("name_", "parent_")))
    odd = semantic_features({"": 3, "é\u2003ß": 1}, "", None, Validator(), never)  # the empty string, and no ASCII character
    assert np.isfinite(odd).all() and named(odd)["char_other"] == 2 / 3 and named(odd)["char_space"] == 1 / 3 and named(odd)["length_min"] == 0
    with pytest.raises(ValueError, match="at least one string"):
        semantic_features({}, "a", None, Validator(), never)


@pytest.mark.parametrize("strings", [{"b": 2, "a": 1, "c@d": 5}, {f"s{i}": 1 + i % 4 for i in range(700)}], ids=["all of them", "a sample"])
def test_the_vector_is_the_same_for_any_order_of_the_strings(strings: dict[str, int]) -> None:
    validator = Validator()
    orders = [dict(strings), dict(reversed(list(strings.items()))), dict(sorted(strings.items(), key=lambda item: hash(item[0]) % 97))]
    vectors = [semantic_features(order, "name", "parent", validator, stream("a")).tobytes() for order in orders]
    assert len(set(vectors)) == 1 and len(vectors[0]) == 8 * len(SEMANTIC_FEATURES)


def test_the_strings_are_sampled_only_past_the_sample_size() -> None:
    exact = {f"s{i}": 2 for i in range(SEMANTIC_SAMPLE // 2)}
    assert semantic_sample(exact, never) == sorted(exact.items())
    many = {f"s{i}": 3 for i in range(SEMANTIC_SAMPLE)}
    kept = semantic_sample(many, stream("a"))
    assert sum(count for _, count in kept) == SEMANTIC_SAMPLE and all(1 <= count <= many[text] for text, count in kept)
    assert kept == semantic_sample(many, stream("a")) and kept != semantic_sample(many, stream("b"))
    assert [text for text, _ in kept] == sorted(text for text, _ in kept)


# --- 57.2 the mapping and the model ---------------------------------------------------------------


def test_every_class_maps_to_a_format_a_pattern_or_nothing() -> None:
    validator = Validator()
    assert tuple(MAPPING) == SEMANTIC_CLASSES and MAPPING["none"] is None and MAPPING["email"] == {"format": "email"}
    assert tuple(PATTERNS) == PATTERN_TYPES and all(MAPPING[name] == {"pattern": source} for name, source in PATTERNS.items())
    for name, source in PATTERNS.items():
        assert in_fragment(source)
        values = [SEMANTIC_GENERATORS[name](rng(0, "values", name, number)) for number in range(200)]
        assert all(validator.matches_pattern(source, value) for value in values), name
    refused = {
        "country-code": ["us", "USA", "U1", "US\n"], "currency": ["usd", "US", "USDX"], "phone": ["12345678", "+012345", "+1", "+1234567890123456"],
        "language-tag": ["EN", "e", "en_US", "en-", "en-US-x-y-z"], "hex-color": ["#12", "123456", "#GGGGGG", "#12345"], "semver": ["1.2", "1.2.3.4", "v1.2.3", "1.2.3-"],
    }  # fmt: skip
    assert not [(name, value) for name, values in refused.items() for value in values if validator.matches_pattern(PATTERNS[name], value)]
    taken = {"language-tag": ["en", "zh-Hant-TW", "es-419", "fil"], "semver": ["1.2.3", "1.0.0-rc.1+build.5", "10.20.30+abc"], "phone": ["+14155552671"]}
    assert all(validator.matches_pattern(PATTERNS[name], value) for name, values in taken.items() for value in values)


def test_the_sigmoid_of_a_class() -> None:
    generator = np.random.default_rng(0)
    scores = generator.normal(size=400)
    positive = scores + generator.normal(size=400) > 0
    a, b = platt(scores, positive)
    assert a < 0 and abs(b) < 0.5  # a higher score is a higher probability, and the two classes are even  # noqa: PLR2004
    # The fit is where the gradient of the loss against Platt's targets is zero.
    targets = np.where(positive, (positive.sum() + 1) / (positive.sum() + 2), 1 / ((~positive).sum() + 2))
    p = 1 / (1 + np.exp(a * scores + b))
    assert abs(float(np.sum(scores * (targets - p)))) < 1e-4 and abs(float(np.sum(targets - p))) < 1e-4  # noqa: PLR2004
    # Finite when the scores tell the two apart, and when there is no positive row: the probability is then small.
    a, b = platt(np.array([-5.0, 5.0]), np.array([False, True]))
    assert np.isfinite([a, b]).all() and a < 0
    a, b = platt(np.array([1.0, 2.0, 3.0]), np.array([False, False, False]))
    assert 1 / (1 + np.exp(a * 2.0 + b)) == pytest.approx(0.2)


def rows_of(labels: list[str], splits: list[str], seed: int = 0) -> SemanticRows:
    """Rows whose first feature tells the label, and nothing else does."""
    generator = np.random.default_rng(seed)
    matrix = generator.normal(size=(len(labels), len(SEMANTIC_FEATURES)))
    matrix[:, 0] = [SEMANTIC_CLASSES.index(label) + generator.normal(scale=0.1) for label in labels]
    return SemanticRows(matrix, tuple(labels), tuple(splits), tuple(f"schema-{row % 7}" for row in range(len(labels))))


def test_training_calibration_and_metrics() -> None:
    labels = ["email", "none", "currency", "uuid"] * 60
    rows = rows_of([*labels, *labels[:80], "semver"], [TRAIN] * 240 + [VAL] * 81)
    model = train_semantic_model(rows, 0)
    assert isinstance(model, SemanticModel) and model.sigmoids is None and model.feature_version == SEMANTIC_VERSION
    assert model.classes == ("email", "uuid", "currency", "none")  # in the order of the classes, and no type the training split lacks
    val = rows.part(VAL)
    calibrated = calibrate_semantic(model, val)
    assert calibrated.classifier is model.classifier and len(calibrated.sigmoids) == 4 and all(a < 0 for a, _ in calibrated.sigmoids)  # noqa: PLR2004
    found = calibrated.predict_proba(val.features)
    assert found.shape == (81, 4) and np.allclose(found.sum(axis=1), 1) and (found >= 0).all()
    assert calibrated.predict_proba(val.features[0]).shape == (1, 4)
    metrics = semantic_metrics(model, calibrated, val, 10)
    # 80 of the 81 rows can be right: the model has no column for the type of the last one.
    assert metrics.n_val == 81 and metrics.acc == pytest.approx(80 / 81) and 0.7 < metrics.macro_f1 < 0.85  # noqa: PLR2004
    assert 0 <= metrics.ece_before <= 1 and 0 <= metrics.ece_after <= 1
    # The same seed, the same model; and a row of another split is refused.
    again = calibrate_semantic(train_semantic_model(rows, 0), val)
    assert again.predict_proba(val.features).tobytes() == found.tobytes() and again.sigmoids == calibrated.sigmoids
    with pytest.raises(ValueError, match="validation split"):
        calibrate_semantic(model, rows)
    with pytest.raises(ValueError, match="validation split"):
        semantic_metrics(model, calibrated, rows.part("heldout"))


def test_a_classifier_that_cannot_be_trained_is_omitted_with_the_reason() -> None:
    assert train_semantic_model(rows_of(["email", "none"], [VAL, VAL]), 0) == Omission(SEMANTIC_CLASSIFIER, NO_TRAINING_ROW)
    assert train_semantic_model(rows_of(["email", "none"], [TRAIN, TRAIN]), 0) == Omission(SEMANTIC_CLASSIFIER, NO_VALIDATION_ROW)
    assert train_semantic_model(rows_of(["none", "none", "email"], [TRAIN, TRAIN, VAL]), 0) == Omission(SEMANTIC_CLASSIFIER, ONE_TYPE, {"none": 2})


# --- 57.2 the Learned_Threshold -------------------------------------------------------------------

SCHEMA = {
    "type": "object", "required": ["email", "note", "count"],
    "properties": {"email": {"type": "string", "format": "email"}, "note": {"type": "string"}, "count": {"type": "integer"}},
}  # fmt: skip


class ByFormat:
    """A model that calls a field of e-mail addresses ``email`` at 0.9, and any other field ``hostname`` at 0.4."""

    classes = ("email", "hostname", "none")

    def predict_proba(self, x: np.ndarray) -> np.ndarray:
        return np.array([[0.9, 0.05, 0.05] if named(np.asarray(x).reshape(-1))["format_email"] == 1 else [0.3, 0.4, 0.3]])


class Always:
    classes = ("uuid", "none")

    def predict_proba(self, x: np.ndarray) -> np.ndarray:
        return np.array([[0.7, 0.3]])


def generated(schema: Any, split: str | None = VAL) -> Any:
    cfg = GeneratorConfig(size=Distribution("constant", {"value": 20}))
    return dataclasses.replace(SyntheticGenerator().collection(load_schema(canonical_bytes(schema)), "s", 0, cfg, 0), split=split)


def test_the_threshold_is_fitted_on_what_the_classifier_would_emit() -> None:
    config, spec = oracle_configuration(0), thresholds.spec(MIN_PROBABILITY)
    assert (spec.technique, spec.decision_point, spec.objective, spec.admissible) == (TECHNIQUE, KIND, thresholds.SEMANTIC_F1, (0.0, 1.0))
    held = generated(SCHEMA)
    assert {scalar.name: scalar.label for scalar in held.fields} == {"email": "email", "note": "none", "count": "none"}
    val = semantic_validation(ByFormat(), [held, generated(SCHEMA, TRAIN)], config, "data")
    # One example for each field of the validation-split collection that was given a string: the integers are no example.
    truths = {example.truth.pointer: example.truth for example in val}
    assert len(val) == 2 and {example.collection.split for example in val} == {VAL} and val.unfit is None  # noqa: PLR2004
    email, note = truths["/properties/email"], truths["/properties/note"]
    assert (email.declared, email.emitted, email.probability) == (("format", "email"), ("format", "email"), 0.9)
    assert (note.declared, note.emitted, note.probability) == (None, ("format", "hostname"), 0.4)  # lower-case words name a host
    assert sorted(val.statistics[MIN_PROBABILITY]) == [0.4, 0.9]
    # At or below 0.4 the note is given a Format it does not declare; above 0.9 nothing is emitted.
    assert [semantic_f1(val, spec, value, {}) for value in (0.0, 0.4, 0.41, 0.9, 0.91)] == [pytest.approx(2 / 3), pytest.approx(2 / 3), 1.0, 1.0, 0.0]
    record = fit_threshold(spec, val)
    assert isinstance(record, ThresholdRecord) and (record.value, record.objective_value, record.n_examples) == (0.9, 1.0, 2)
    assert fit_thresholds([held], config, "data", [MIN_PROBABILITY], built={thresholds.SEMANTIC_F1: val})[MIN_PROBABILITY] == record


def test_a_threshold_that_cannot_be_fitted_is_omitted_with_the_reason() -> None:
    config, spec = oracle_configuration(0), thresholds.spec(MIN_PROBABILITY)
    # A candidate that rejects a string of the field is not emitted: this classifier is right nowhere.
    never_right = semantic_validation(Always(), [generated(SCHEMA)], config, "data")
    assert len(never_right) == 2 and all(example.truth.emitted is None for example in never_right)  # noqa: PLR2004
    assert fit_threshold(spec, never_right) == Omission(MIN_PROBABILITY, NEVER_RIGHT)
    # No field declares a semantic type, and the Trainer has no classifier: no example.
    plain = {"type": "object", "required": ["note"], "properties": {"note": {"type": "string"}}}
    assert fit_threshold(spec, semantic_validation(ByFormat(), [generated(plain)], config, "data")) == Omission(MIN_PROBABILITY, NO_EXAMPLE)
    assert fit_thresholds([generated(SCHEMA)], config, "data", [MIN_PROBABILITY]) == {MIN_PROBABILITY: Omission(MIN_PROBABILITY, NO_EXAMPLE)}
    off = config.with_flags({f"techniques.{TECHNIQUE}": False})
    assert fit_thresholds([generated(SCHEMA)], off, "data", [MIN_PROBABILITY]) == {MIN_PROBABILITY: Omission(MIN_PROBABILITY, TECHNIQUE_OFF)}


# --- 57.3 candidates in the Value_Inferrer --------------------------------------------------------


class Stub:
    """A classifier that gives one semantic type one probability, whatever the strings."""

    def __init__(self, semantic_type: str, probability: float, classes: tuple[str, ...] = SEMANTIC_CLASSES) -> None:
        self.classes = classes
        self.row = np.full(len(classes), (1 - probability) / (len(classes) - 1))
        self.row[classes.index(semantic_type)] = probability
        self.asked: list[np.ndarray] = []

    def predict_proba(self, x: np.ndarray) -> np.ndarray:
        self.asked.append(np.asarray(x))
        return np.array([self.row])


def at(values: list[Any], *keys: str) -> View:
    documents = values
    for key in reversed(keys):
        documents = [{key: value} for value in documents]
    held = root_view(build_store(documents, 3), FlagSet())
    for key in keys:
        held = held.child_key(key)
    return held


@pytest.fixture
def context(make_ctx: Any, tmp_path: Path) -> Any:
    """``context(stub, least=0.6, mapping=MAPPING, **settings)``: a run whose bundle holds the threshold, with the stub as its classifier."""

    def build(stub: Any = None, least: float | None = 0.6, mapping: Any = MAPPING, **settings: Any) -> Any:
        held = {} if least is None else {MIN_PROBABILITY: {"value": least}}
        bundle = write_bundle(tmp_path / f"bundle-{len(list(tmp_path.iterdir()))}", thresholds=held)
        models = {name: value for name, value in ((SEMANTIC_CLASSIFIER, stub), (SEMANTIC_MAPPING, mapping)) if value is not None}
        return make_ctx(RunConfiguration.resolve({**QUIET, **settings}), bundle, models)

    return build


def infer(ctx: Any, values: list[Any], *keys: str) -> ScalarNode:
    return ValueInferrer().infer_scalar(at(values, *(keys or ("price", "currency"))), ctx)


def listed(ctx: Any, kind: str = semantic.REPORT_KIND) -> list[dict[str, Any]]:
    return [entry for entry in ctx.report.build()["rejected"] if entry["kind"] == kind]


def substitutions(ctx: Any) -> list[tuple[str, str, str, str]]:
    return [(e["name"], e["technique"], e["kind"], e["reason"]) for e in ctx.report.build()["substitutions"] if e["technique"] == TECHNIQUE]


def test_a_prediction_at_the_threshold_gives_the_candidate_of_its_type(context: Any) -> None:
    stub = Stub("currency", 0.6)
    ctx = context(stub)
    assert ctx.in_effect(TECHNIQUE, KIND) == (True, None)
    found = infer(ctx, CURRENCIES)
    assert found.node.kw["pattern"] == PATTERNS["currency"] and "format" not in found.node.kw
    record = found.records["pattern"]
    assert (record.technique, record.confidence) == (TECHNIQUE, 0.6) and record.details == {"semantic_type": "currency", "probability": 0.6}
    assert TECHNIQUE in KIND_SPECIFIC_CONFIDENCE  # finalization leaves the probability as the Confidence
    (entry,) = [entry for entry in ctx.report.build()["decisions"] if entry["kind"] == KIND]
    assert [candidate["technique"] for candidate in entry["candidates"]] == [TECHNIQUE] and entry["selected"] == f"pattern: {PATTERNS['currency']}"
    assert [(read["name"], read["value"]) for read in ctx.report.build()["thresholds"]] == [(MIN_PROBABILITY, 0.6)]
    assert listed(ctx) == [] and substitutions(ctx) == []
    # The classifier saw the features of the strings and of the two names, once.
    (asked,) = stub.asked
    seen = named(asked)
    assert seen["char_upper"] == 1 and seen["length_mean"] == 3 and seen[f"name_{name_bucket('currency')}"] == 1 and seen[f"parent_{name_bucket('price')}"] == 1  # noqa: PLR2004


def test_a_prediction_below_the_threshold_gives_no_candidate_and_is_listed(context: Any) -> None:
    ctx = context(Stub("currency", 0.59))
    found = infer(ctx, CURRENCIES)
    assert "pattern" not in found.node.kw and TECHNIQUE not in {record.technique for record in found.records.values()}
    (entry,) = listed(ctx)
    assert (entry["path"], entry["candidate"], entry["reason"]) == ("$.price.currency", "currency", BELOW_THRESHOLD)
    assert entry["details"] == {"technique": TECHNIQUE, "probability": 0.59, "threshold": 0.6}


@pytest.mark.parametrize(("stub", "mapping"), [(Stub("none", 0.95), MAPPING), (Stub("currency", 0.95), {**MAPPING, "currency": None}), (Stub("iban", 0.95, ("iban", "none")), MAPPING)])
def test_a_type_that_maps_to_nothing_gives_no_candidate_and_is_listed(context: Any, stub: Stub, mapping: dict[str, Any]) -> None:
    ctx = context(stub, mapping=mapping)
    found = infer(ctx, CURRENCIES)
    assert set(found.node.kw) == {"type", "minLength", "maxLength"}
    (entry,) = listed(ctx)
    assert (entry["candidate"], entry["reason"], entry["details"]["probability"]) == (stub.classes[int(stub.row.argmax())], NO_CONSTRAINT, 0.95)


def test_a_candidate_that_rejects_a_string_is_withheld_and_reported(context: Any) -> None:
    ctx = context(Stub("currency", 0.9))
    found = infer(ctx, [*CURRENCIES, "usd", "usd"])
    assert "pattern" not in found.node.kw and found.flagged is False
    (entry,) = listed(ctx, "pattern")
    assert (entry["candidate"], entry["reason"]) == (PATTERNS["currency"], REJECTS_STRINGS)
    assert entry["details"] == {"technique": TECHNIQUE, "rejected_strings": 2, "semantic_type": "currency", "probability": 0.9}
    assert listed(ctx) == []  # the prediction gave a candidate: it is the candidate that is on record


def test_the_disabled_technique_asks_no_classifier(context: Any) -> None:
    stub = Stub("currency", 0.9)
    ctx = context(stub, **{f"techniques.{TECHNIQUE}": False})
    assert ctx.in_effect(TECHNIQUE, KIND) == (False, DISABLED)
    found = infer(ctx, CURRENCIES)
    assert "pattern" not in found.node.kw and stub.asked == [] and listed(ctx) == [] and substitutions(ctx) == []
    assert ctx.report.build()["thresholds"] == []


def test_without_the_classifier_the_mapping_or_the_threshold_there_is_no_candidate_and_one_substitution(context: Any) -> None:
    stub = Stub("currency", 0.9)
    lacking = [
        (context(None), MISSING_MODEL, (SEMANTIC_CLASSIFIER, TECHNIQUE, KIND, "missing")),
        (context(stub, mapping=None), MISSING_MODEL, (SEMANTIC_MAPPING, TECHNIQUE, KIND, "missing")),
        (context(stub, least=None), MISSING_THRESHOLD, (MIN_PROBABILITY, TECHNIQUE, KIND, "missing")),
        (context(stub, least=1.5), MISSING_THRESHOLD, (MIN_PROBABILITY, TECHNIQUE, KIND, "invalid")),
    ]
    for ctx, reason, substitution in lacking:
        found = infer(ctx, CURRENCIES)
        assert ctx.in_effect(TECHNIQUE, KIND) == (False, reason)
        assert "pattern" not in found.node.kw and listed(ctx) == [] and substitutions(ctx) == [substitution]
        assert ctx.report.build()["thresholds"] == []
    assert stub.asked == []


def test_a_format_the_format_detection_offers_too_is_its_candidate(context: Any) -> None:
    ctx = context(Stub("email", 0.9))
    found = infer(ctx, EMAILS, "email")
    assert found.node.kw["format"] == "email" and found.records["format"].technique == "values.format"
    assert listed(ctx) == []
    # With the Format detection off, the classifier's candidate is the one at the Path, with its probability.
    alone = context(Stub("email", 0.9), **{"techniques.values.format": False})
    record = infer(alone, EMAILS, "email").records["format"]
    assert (record.technique, record.confidence, record.details["semantic_type"]) == (TECHNIQUE, 0.9, "email")


def test_a_mapped_pattern_outside_the_fragment_is_marked(context: Any) -> None:
    ctx = context(Stub("currency", 0.9), mapping={**MAPPING, "currency": {"pattern": "^[A-Z]{3}$"}})
    record = infer(ctx, CURRENCIES).records["pattern"]
    assert record.technique == TECHNIQUE and record.details["pattern_fragment"] is False


def test_predict_gives_the_most_probable_type_and_its_probability() -> None:
    stub = Stub("hex-color", 0.7)
    classifier = SemanticTypeClassifier(stub, MAPPING, Validator(), lambda *key: rng(0, *key))
    view = at(["#fff", "#a0b1c2", "#fff", 7, None], "theme", "color")
    assert classifier.predict(view.of_type(JType.STRING), "color", "theme") == ("hex-color", pytest.approx(0.7))
    assert named(stub.asked[0])["has_hash"] == 1 and named(stub.asked[0])["distinct_ratio"] == 2 / 3
    assert classifier.constraint("hex-color") == ("pattern", PATTERNS["hex-color"]) and classifier.constraint("uuid") == ("format", "uuid")
    assert classifier.constraint("none") is None and classifier.constraint("unknown") is None
    assert semantic.names_of(view.path) == ("color", "theme") and semantic.names_of(view.path[:1]) == ("theme", None) and semantic.names_of(()) == (None, None)
    # Of two types with the same probability, the first in the order of the classes.
    even = Stub("email", 1 / len(SEMANTIC_CLASSES))
    assert SemanticTypeClassifier(even, MAPPING, Validator(), lambda *key: rng(0, *key)).predict_strings({"x": 1}, None, None)[0] == SEMANTIC_CLASSES[0]
