"""The synthetic and the real-data benchmark on fixtures, with the Inferrer, Naive_Merge and stub Baselines (tasks 39.3 and 39.6)."""

from __future__ import annotations

import json
import tomllib
from pathlib import Path
from typing import Any

import pytest

from jsinfer.bench.baselines.base import AVAILABLE, Availability, BaselineInfo, Failure, Measurement, RunOutcome, Schema, Timeout, Translation, unavailable
from jsinfer.bench.baselines.inferrer import InferrerAdapter, default_configuration
from jsinfer.bench.baselines.naive import NaiveMergeAdapter
from jsinfer.bench.harness import Harness, NotBuilt, adapters_of
from jsinfer.bench.baselines.recg import RecgAdapter
from jsinfer.bench.leakage import LeakageError
from jsinfer.bench.real import GENERATED, PARSE_FAILURE, POSITIVE_REJECTED, REAL_METRICS, SUPPLIED, assign_folds
from jsinfer.bench.runner import BenchConfig, Excluded, Missing, Result, ResultSet, metric_names, result_file
from jsinfer.bench.splits import HELDOUT, TRAIN, VAL, CorpusManifest, ManifestEntry, Omitted, SchemaSplit, SplitEntry, content_digest
from jsinfer.bench.synthetic import METRICS, NOT_GENERATED, data_directory
from jsinfer.io.validator import Validator
from jsinfer.learn.mutations import OPERATOR_NAMES
from jsinfer.learn.bundle import TrainingManifest, write_bundle

ORDER = {
    "type": "object",
    "properties": {"id": {"type": "integer", "minimum": 0, "maximum": 5000}, "state": {"enum": ["new", "paid", "sent"]}, "tags": {"type": "array", "items": {"type": "string", "maxLength": 5}, "maxItems": 3}},
    "required": ["id", "state"],
    "additionalProperties": False,
}
SCHEMAS: dict[str, Any] = {
    "a": {"type": "object"},
    "b": {"type": "string"},
    "order": ORDER,
    "order-2": {**ORDER, "required": ["id"]},
    "point": {"type": "object", "properties": {"x": {"type": "number", "minimum": -100, "maximum": 100}, "y": {"type": "number", "minimum": -100, "maximum": 100}, "label": {"type": "string", "minLength": 1, "maxLength": 8}}, "required": ["x", "y"]},
    "odd": {"type": "object", "properties": {"n": {"type": "integer"}}},
}
PLACES = {"a": ("a", TRAIN), "b": ("b", VAL), "order": ("order", HELDOUT), "order-2": ("order", HELDOUT), "point": ("point", HELDOUT), "odd": ("odd", HELDOUT)}


class Stub:
    """A Baseline that ends each run as ``ending(number of the run)`` says, and writes nothing."""

    def __init__(self, name: str, ending: Any, state: Availability = AVAILABLE) -> None:
        self.name, self.label = name, f"{name} (stub)"
        self.ending, self.state = ending, state
        self.read: list[bytes] = []

    def available(self) -> Availability:
        return self.state

    def run(self, docs_jsonl: Path, out: Path, timeout_s: float) -> RunOutcome:
        self.read.append(docs_jsonl.read_bytes())
        return self.ending(len(self.read), timeout_s)

    def describe(self) -> BaselineInfo:
        return BaselineInfo("0", (), {}, "none")


def systems(*stubs: Stub) -> list[Any]:
    inferrer = InferrerAdapter(default_configuration(0, "bundles/default", workers=1), cross_check=False, configuration="default")
    return [inferrer, NaiveMergeAdapter(), *stubs]


def configuration(directory: Path, known: tuple[str, ...] = (), **data: Any) -> BenchConfig:
    """The inputs of a benchmark; ``known`` names the files of the known schemas from outside the corpus the split is made with."""
    for id, schema in SCHEMAS.items():
        (directory / f"{id}.json").write_text(json.dumps(schema), encoding="utf-8")
    CorpusManifest(tuple(ManifestEntry(id, "fixture", f"{id}.json") for id in SCHEMAS), directory / "m").write(directory / "corpus.json")
    outside = tuple(sorted(content_digest((directory / name).read_bytes()) for name in known))
    split = SchemaSplit("s", 0, tuple(SplitEntry(id, *PLACES[id]) for id in SCHEMAS), synthetic_exclusions=(Omitted("odd", "is partially supported"),), outside=outside)
    split.write(directory / "split.json")
    manifest = TrainingManifest({}, 0, {"id": "s", "seed": 0}, {"train": ["a"], "val": ["b"]})
    if not (directory / "bundle").exists():  # a second start in the directory keeps the Model_Bundle of the first
        (directory / write_bundle(directory, {}, [], manifest)).rename(directory / "bundle")
    tables = {
        "run": {"model_bundle": "bundle", "workers": 1, "seed": 5, "out": "out"},
        "corpus": {"manifest": "corpus.json", "split": "split.json"},
        "data": data,
        "certify": {"cross_check": False},
        "resources": {"bench.run_timeout_s": 300.0},
    }  # fmt: skip
    return BenchConfig.from_tables(tables, directory)


def of(found: ResultSet, system: str, dataset: str | None = None) -> list[Result]:
    return [result for result in found.results if result.system == system and dataset in (None, result.combination.dataset)]


def test_the_synthetic_benchmark_on_three_held_out_schemas(tmp_path: Path) -> None:
    config = configuration(tmp_path, training_sizes=[6, 25], heldout_documents=40)
    failing = Stub("failing", lambda number, limit: Failure("error exit", "the run exited with status 3", 3, "boom", Measurement(0.1, 5.0)))
    absent = Stub("absent", None, unavailable("not installed"))
    absent.configuration = "elsewhere"  # type: ignore[attr-defined]
    found = Harness(systems(failing, absent)).synthetic(config)
    assert {one.configuration for one in found.results if one.system == "absent"} == {"elsewhere"} and {one.configuration for one in found.results if one.system != "absent"} == {"default"}
    by_operator = found.datasets["order"]["negatives_by_operator"]
    assert sum(by_operator.values()) == found.datasets["order"]["negative_documents"] and list(by_operator) == list(OPERATOR_NAMES) and 0 in by_operator.values()
    for one in found.results:
        if one.system == "naive_merge" and one.combination.dataset == "order":  # what a schema lets through is not counted as rejected
            counts = one.details["operators"]
            assert {name: held["produced"] for name, held in counts.items()} == by_operator
            assert sum(held["rejected"] for held in counts.values()) == round(one.metrics["negative_rejection"] * sum(by_operator.values())) < sum(by_operator.values())

    assert [(one.id, one.reason, one.detail) for one in found.excluded] == [("odd", NOT_GENERATED, "is partially supported")]
    assert [system.name for system in found.unavailable] == ["absent"] and found.runs == ()
    order = [(schema, size, system) for schema in ("order", "order-2", "point") for size in (6, 25) for system in ("inferrer", "naive_merge", "failing", "absent")]
    assert [(one.combination.dataset, one.combination.training_size, one.system) for one in found.results] == order
    assert {one.combination.group for one in found.results} == {"synthetic-6", "synthetic-25"} and {one.combination.seed for one in found.results} == {5}
    assert sorted(found.datasets) == ["order", "order-2", "point"] and found.datasets["order"]["heldout_documents"] == 40
    assert found.datasets["order-2"]["near_duplicate_group"] == ["order", "order-2"] and found.datasets["order"]["negative_documents"] > 0

    names = metric_names(METRICS)
    for system in ("inferrer", "naive_merge"):
        for result in of(found, system):
            assert result.outcome == "schema", (system, result.detail, result.stderr)
            assert list(result.metrics) == list(names) and not any(isinstance(value, Missing) for value in result.metrics.values()), result.metrics
            assert result.metrics["recall"] is not None and 0 <= result.metrics["recall"] <= 1 and result.metrics["runtime_s"] > 0
            assert result.details["inclusion"]["relation"] in ("equivalent", "subset", "superset", "incomparable", "undecided")
            held = json.loads(result_file(config.out, result.key).read_text(encoding="utf-8"))
            assert held["complete"] is True and held["schema"] == result.schema and held["details"] == result.details
    assert all(result.certification is not None and result.certification.state == "certified" for result in of(found, "inferrer"))
    assert all(result.certification is None for result in of(found, "naive_merge"))
    # Every system read the same file, which holds the training collection of the size.
    lines = [content.count(b"\n") for content in failing.read]
    assert lines == [6, 25] * 3 and failing.read[:2] == [(data_directory(config.out, "order") / f"train-{size}.jsonl").read_bytes() for size in (6, 25)]
    compiled = Validator().compile(ORDER)
    assert all(Validator().is_valid(compiled, json.loads(line)) for line in failing.read[1].splitlines())
    # Naive_Merge accepts what it saw and more: with 25 documents of a closed record it accepts every held-out one.
    assert of(found, "naive_merge", "order")[1].metrics["recall"] == 1.0
    for result in of(found, "failing"):
        assert result.outcome == "error exit" and result.metrics == dict.fromkeys(names, Missing("error", "error exit")) and result.exit_status == 3
        assert json.loads(result_file(config.out, result.key).read_text(encoding="utf-8"))["stderr"] == "boom"
    for result in of(found, "absent"):
        assert result.outcome == "unavailable" and result.metrics == dict.fromkeys(names, Missing("unavailable", "not installed"))
        assert not result_file(config.out, result.key).exists()
    assert len(list(config.out.glob("*.json"))) == 18
    # The Inferrer was kept from the near-duplicate group of the schema it was evaluated on.
    run = config.out / "runs" / of(found, "inferrer", "order-2")[0].key
    assert tomllib.loads((run / "run-config.toml").read_text(encoding="utf-8"))["corpus"]["exclude_ids"] == ["order", "order-2"]
    alone = config.out / "runs" / of(found, "inferrer", "point")[0].key
    assert tomllib.loads((alone / "run-config.toml").read_text(encoding="utf-8"))["corpus"]["exclude_ids"] == ["point"]


def people(count: int) -> list[dict[str, Any]]:
    return [{"id": number, "name": f"p{number}", **({"tags": ["x"] * (number % 3)} if number % 2 else {})} for number in range(count)]


PERSON = {
    "type": "object",
    "properties": {"id": {"type": "integer", "minimum": 0}, "name": {"type": "string"}, "tags": {"type": "array", "items": {"type": "string"}}},
    "required": ["id", "name"],
}


def lines(*entries: Any) -> str:
    return "".join((entry if isinstance(entry, str) else json.dumps(entry)) + "\n" for entry in entries)


def test_the_real_benchmark_on_datasets_of_2_4_and_12_documents(tmp_path: Path) -> None:
    (tmp_path / "person.json").write_text(json.dumps(PERSON), encoding="utf-8")
    (tmp_path / "two.jsonl").write_text(lines({"id": 1, "state": "new"}, {"id": 2, "state": "paid", "tags": ["a"]}), encoding="utf-8")
    (tmp_path / "four.jsonl").write_text(lines(*people(4)), encoding="utf-8")
    (tmp_path / "four-bad.jsonl").write_text(lines({"id": "x", "name": "n"}, {"name": "n"}, [1]), encoding="utf-8")
    twelve = people(12)
    (tmp_path / "twelve.jsonl").write_text(lines(*twelve[:5], "{broken", {"id": -4, "name": "n"}, *twelve[5:]), encoding="utf-8")
    definitions = [
        {"id": "two", "documents": "two.jsonl", "corpus_schema": "order"},
        {"id": "four", "documents": "four.jsonl", "schema": "person.json", "negatives": "four-bad.jsonl"},
        {"id": "twelve", "documents": "twelve.jsonl", "schema": "person.json"},
        {"id": "gone", "documents": "nowhere.jsonl", "schema": "person.json"},
        {"id": "one", "documents": "one.jsonl", "schema": "person.json"},
    ]
    (tmp_path / "one.jsonl").write_text(lines(people(1)[0], {"id": -1, "name": "n"}), encoding="utf-8")
    (tmp_path / "real.json").write_text(json.dumps({"datasets": definitions}), encoding="utf-8")
    config = configuration(tmp_path, ("person.json",), real_datasets="real.json", folds=3)

    def ending(number: int, limit: float) -> RunOutcome:  # the fourth run is the second fold of `four`
        return Timeout(limit, "too slow", Measurement(limit, 9.0)) if number == 4 else Schema({}, {}, Translation("2020-12", False), Measurement(0.5, 9.0))  # noqa: PLR2004

    slow = Stub("slow", ending)
    found = Harness(systems(slow)).real(config)

    assert found.datasets == {
        "two": {"n": 2, "folds": 2, "excluded_documents": 0, "negatives": GENERATED, "negative_documents": found.datasets["two"]["negative_documents"], "no_negatives": "", "size_group": "2"},
        "four": {"n": 4, "folds": 3, "excluded_documents": 0, "negatives": SUPPLIED, "negative_documents": 3, "no_negatives": "", "size_group": "3 to 5"},
        "twelve": {"n": 12, "folds": 3, "excluded_documents": 2, "negatives": GENERATED, "negative_documents": found.datasets["twelve"]["negative_documents"], "no_negatives": "", "size_group": "11 to 30"},
    }  # fmt: skip
    assert found.datasets["two"]["negative_documents"] > 0 and found.datasets["twelve"]["negative_documents"] > 0
    assert [(one.id, one.reason, one.document) for one in found.excluded if one.document] == [
        ("twelve", PARSE_FAILURE, "twelve.jsonl:6"), ("twelve", POSITIVE_REJECTED, "twelve.jsonl:7"), ("one", POSITIVE_REJECTED, "one.jsonl:2"),
    ]  # fmt: skip
    datasets = [one for one in found.excluded if not one.document]
    assert [one.id for one in datasets] == ["gone", "one"] and datasets[1] == Excluded("one", "fewer than 2 positive documents remain", "1 remain")
    assert "nowhere.jsonl" in datasets[0].reason

    # One result per system and dataset, and one stored run per fold.
    assert [(one.combination.dataset, one.system) for one in found.results] == [(dataset, system) for dataset in ("two", "four", "twelve") for system in ("inferrer", "naive_merge", "slow")]
    assert all((one.combination.group, one.combination.fold, one.combination.seed) == ("real", None, 5) for one in found.results)
    assert [(one.combination.dataset, one.system, one.combination.fold) for one in found.runs] == [
        (dataset, system, fold) for dataset, folds in (("two", 2), ("four", 3), ("twelve", 3)) for system in ("inferrer", "naive_merge", "slow") for fold in range(folds)
    ]  # fmt: skip
    assert sorted(path.stem for path in config.out.glob("*.json")) == sorted(run.key for run in found.runs) and len(found.runs) == 24

    names = metric_names(REAL_METRICS)
    validator = Validator()
    for system in ("inferrer", "naive_merge"):
        for result in of(found, system):
            assert result.outcome == "schema", (system, result.detail)
            assert list(result.metrics) == list(names) and not any(isinstance(value, Missing) or value is None for value in result.metrics.values()), result.metrics
            assert result.details["fold_outcomes"] == ["schema"] * len(result.details["folds"])
    # The folds every system was run on are those of the seed, and each system read the same files in the same order.
    folds = assign_folds(12, 3, 5, "twelve")
    kept = twelve
    outside = [lines(*(document for position, document in enumerate(kept) if position not in fold)) for fold in folds]
    assert [json.loads(line) for line in slow.read[5].decode().splitlines()] == [json.loads(line) for line in outside[0].splitlines()]
    assert [content.count(b"\n") for content in slow.read] == [1, 1, 2, 3, 3, 8, 8, 8]
    # Recall of Naive_Merge on `twelve`, from the stored runs: each document is judged by the schema of the fold that holds it out.
    runs = [run for run in found.runs if (run.system, run.combination.dataset) == ("naive_merge", "twelve")]
    accepted = sum(validator.is_valid(validator.compile(run.schema), kept[position]) for run, fold in zip(runs, folds, strict=True) for position in fold)
    assert of(found, "naive_merge", "twelve")[0].metrics["recall"] == accepted / 12
    assert of(found, "naive_merge", "twelve")[0].metrics["runtime_s"] == pytest.approx(sum(run.seconds for run in runs) / 3)  # type: ignore[misc]
    # The stub accepts everything: full recall, no rejection. Its timeout on one fold of `four` leaves that dataset without metrics.
    two, four, last = of(found, "slow")
    assert (two.metrics["recall"], two.metrics["negative_rejection"], two.metrics["harmonic"], two.metrics["runtime_s"]) == (1.0, 0.0, 0.0, 0.5)
    assert four.outcome == "timeout" and four.metrics == dict.fromkeys(names, Missing("timeout", "timeout")) and four.detail.startswith("fold 1: ")
    assert four.details["fold_outcomes"] == ["schema", "timeout", "schema"] and last.outcome == "schema" and last.metrics["recall"] == 1.0
    # The known schema of `two` is in the corpus: its near-duplicate group is kept from the Corpus_Advisor. The others exclude every held-out schema.
    run = config.out / "runs" / found.runs[0].key
    assert tomllib.loads((run / "run-config.toml").read_text(encoding="utf-8"))["corpus"]["exclude_ids"] == ["order", "order-2"]
    other = next(run for run in found.runs if (run.system, run.combination.dataset) == ("inferrer", "four"))
    assert tomllib.loads((config.out / "runs" / other.key / "run-config.toml").read_text(encoding="utf-8"))["corpus"]["exclude_ids"] == ["odd", "order", "order-2", "point"]


def accepting() -> Stub:
    return Stub("any", lambda number, limit: Schema({}, {}, Translation("2020-12", False), Measurement(0.5, 9.0)))


def test_a_stored_result_is_reused_only_for_the_same_evaluation_data(tmp_path: Path) -> None:
    # The same output directory, and the configuration changed between two starts (35.9).
    first = accepting()
    before = Harness([first]).synthetic(configuration(tmp_path, training_sizes=[6], heldout_documents=20))
    same = accepting()
    again = Harness([same]).synthetic(configuration(tmp_path, training_sizes=[6], heldout_documents=20))
    assert len(first.read) == 3 and same.read == [] and [one.key for one in again.results] == [one.key for one in before.results]
    more = accepting()
    after = Harness([more]).synthetic(configuration(tmp_path, training_sizes=[6], heldout_documents=60))
    # More held-out documents: every run is made again, and no result of 20 documents is reported beside the count 60.
    assert len(more.read) == 3 and after.datasets["order"]["heldout_documents"] == 60 and not {one.key for one in after.results} & {one.key for one in before.results}  # noqa: PLR2004
    mutated = accepting()
    config = configuration(tmp_path, training_sizes=[6], heldout_documents=60)
    tables = tomllib.loads(config.to_toml())
    tables["resources"]["mutation.target"] = 1
    Harness([mutated]).synthetic(BenchConfig.from_tables(tables, tmp_path))
    assert len(mutated.read) == 3  # noqa: PLR2004


def test_the_folds_and_the_documents_of_a_real_dataset_are_part_of_the_resume_key(tmp_path: Path) -> None:
    (tmp_path / "person.json").write_text(json.dumps(PERSON), encoding="utf-8")
    (tmp_path / "twelve.jsonl").write_text(lines(*people(12)), encoding="utf-8")
    (tmp_path / "real.json").write_text(json.dumps({"datasets": [{"id": "twelve", "documents": "twelve.jsonl", "schema": "person.json"}]}), encoding="utf-8")
    first = accepting()
    two = Harness([first]).real(configuration(tmp_path, ("person.json",), real_datasets="real.json", folds=2))
    # Another number of folds with the same output directory: it ended in a ValueError, the verdicts of a stored
    # fold of six documents being read as those of a fold of four.
    second = accepting()
    three = Harness([second]).real(configuration(tmp_path, ("person.json",), real_datasets="real.json", folds=3))
    assert len(first.read) == 2 and len(second.read) == 3 and three.results[0].metrics["recall"] == 1.0  # noqa: PLR2004
    assert not {run.key for run in two.runs} & {run.key for run in three.runs}
    # An edited dataset: its folds are run again.
    (tmp_path / "twelve.jsonl").write_text(lines(*people(11), {"id": 99, "name": "edited"}), encoding="utf-8")
    third = accepting()
    Harness([third]).real(configuration(tmp_path, ("person.json",), real_datasets="real.json", folds=3))
    unchanged = accepting()
    Harness([unchanged]).real(configuration(tmp_path, ("person.json",), real_datasets="real.json", folds=3))
    assert len(third.read) >= 2 and unchanged.read == []  # noqa: PLR2004


def test_nothing_runs_when_the_model_bundle_was_trained_on_a_held_out_schema(tmp_path: Path) -> None:
    config = configuration(tmp_path, training_sizes=[3], heldout_documents=3)
    manifest = TrainingManifest({}, 0, {"id": "s", "seed": 0}, {"train": ["a", "order-2"], "val": ["b"]})
    (tmp_path / "bundle").rename(tmp_path / "old")
    (tmp_path / write_bundle(tmp_path, {}, [], manifest)).rename(tmp_path / "bundle")
    stub = Stub("stub", lambda number, limit: Schema({}, {}, Translation("2020-12", False)))
    for benchmark in (Harness([stub]).synthetic, Harness([stub]).real):
        with pytest.raises(LeakageError, match="order-2"):
            benchmark(config)
    assert stub.read == [] and not config.out.exists()


def test_the_systems_of_a_configuration(tmp_path: Path) -> None:
    config = configuration(tmp_path)
    found = adapters_of(config)
    assert [adapter.name for adapter in found] == ["inferrer", "naive_merge", "jsonoid", "recg"]
    inferrer, recg = found[0], found[3]
    assert isinstance(inferrer, InferrerAdapter) and (inferrer.configuration, inferrer.cross_check, inferrer.certify_max_documents) == ("default", False, 0)
    assert inferrer.config.seed == 5 and inferrer.config.model_bundle == str(tmp_path / "bundle") and inferrer.config.workers == 1
    # ReCG without an official command is the reimplementation, and says so; a system without an adapter is unavailable.
    assert isinstance(recg, RecgAdapter) and (recg.label, recg.available()) == ("ReCG (reimplementation)", AVAILABLE)
    absent = NotBuilt("recg")
    assert (absent.label, absent.available()) == ("ReCG", unavailable("no adapter is built for it"))
    assert isinstance(absent.run(tmp_path, tmp_path, 1.0), Failure) and absent.describe() == BaselineInfo("", (), {}, "")
    named = BenchConfig.from_tables({"run": {"systems": ["naive_merge"], "model_bundle": "bundles/default"}}, tmp_path)
    assert [adapter.name for adapter in adapters_of(named)] == ["naive_merge"]
    # Without a name of its own, the configuration of the Inferrer is identified by its settings.
    plain = InferrerAdapter(default_configuration(0, "bundles/default"))
    assert plain.configuration == InferrerAdapter(default_configuration(0, "bundles/default")).configuration != InferrerAdapter(default_configuration(1, "bundles/default")).configuration
    assert len(plain.configuration) == 16
