"""The command line of jsinfer.

``python -m jsinfer <command>`` and the ``jsinfer`` script both run ``main``.

Exit status, the same for every command:
    0  the command succeeded
    1  a stage of the run failed, or the outputs could not be written
    2  the command could not start: a bad argument or configuration, a
       rejected input path, a Model_Bundle that cannot be loaded, an unusable
       ``--out``, and every failure of ``explain``
    3  no valid document was found
    4  a Certificate does not check

What ``infer`` leaves in ``--out``
    A successful run replaces its output files. A failed run replaces
    ``report.json`` alone, with the report as far as it got; files of an
    earlier run stay. With status 2 nothing is written and no directory made.

What ``train`` leaves in ``--out``
    A successful run adds a Model_Bundle, the directory named in the last line it prints; those of earlier runs
    stay. A failed run leaves no Model_Bundle. A schema that may not be trained on is a failed run (status 1).

What ``split`` leaves
    The Schema_Split file the configuration names, replaced if it exists, and with checkouts configured the corpus
    manifest. When no Schema_Split can be made, because the proportions are not valid or a split would have no
    schema, the status is 1 and no Schema_Split is written.

What ``bench`` leaves in the configured output directory
    The stored result of every run, and in a directory named as the study the results files (CSV and JSON) and the
    summary tables (Markdown and LaTeX), each replaced if it exists. A Model_Bundle that may have been trained on
    what the benchmark measures ends the command with status 1 before any system runs, and nothing is written.

No command reads standard input.
"""

from __future__ import annotations

import argparse
import os
import shutil
import sys
import tempfile
import tomllib
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import TYPE_CHECKING, Any, Final

from jsinfer.config import registry
from jsinfer.config.run_config import DEFAULT_BUNDLE, FLAG, TECHNIQUES_PREFIX, ConfigError, Problem, RunConfiguration, flag_problems, load_config_file
from jsinfer.core.stdin import occupy_stdin

if TYPE_CHECKING:
    from jsinfer.core.report import InferenceReport

EXIT_OK, EXIT_FAILED, EXIT_USAGE, EXIT_NO_DOCUMENTS, EXIT_CERTIFICATE = 0, 1, 2, 3, 4

VERBATIM: Final = ("model_bundle", "input.ordering_key")
"""The settings ``--set`` takes as they are written: their values are strings."""
SWITCHES: Final = {"on": True, "off": False}


def technique_lines() -> list[str]:
    """One line per registered Technique, in id order (Requirement 28.10)."""
    lines = []
    for described in sorted(registry.describe(), key=lambda entry: entry.id):
        served = "; ".join(f"{point.kind} (rank {point.rank}, fallback: {point.fallback_doc})" for point in described.served)
        needs = ", ".join(described.prerequisites) or "none"
        state = "on" if described.default_enabled else "off"
        lines.append(f"{described.id}\tdefault={state}\tserves: {served or 'no Decision_Point'}\trequires: {needs}")
    return lines


def threshold_lines(bundle_identifier: str) -> list[str]:
    """One line per registered Learned_Threshold with its value in the bundle (Requirement 20.2)."""
    from jsinfer.config.thresholds import list_thresholds
    from jsinfer.learn.bundle import ModelBundle

    bundle = ModelBundle.open(bundle_identifier)
    lines = []
    for listed in list_thresholds(bundle):
        value = f"value={listed.value}" if listed.value is not None else f"no valid value ({listed.state})"
        lines.append(f"{listed.name}\ttechnique={listed.technique}\tdecision_point={listed.decision_point}\t{value}\tbundle={bundle.bundle_id}")
    return lines


# ---------------------------------------------------------------------------
# The settings of `infer`
# ---------------------------------------------------------------------------


def _toml_value(text: str) -> Any:
    """The text read as one TOML value, or the text itself when it is not one. A type check then names it."""
    try:
        alone = tomllib.loads(f"value = {text}")
        tomllib.loads(f"value = [{text}]")  # refuses a comment after the value, and a second setting after it
    except (ValueError, RecursionError):
        return text
    return alone["value"] if list(alone) == ["value"] else text


def read_flags(given: Sequence[tuple[str, str]]) -> tuple[dict[str, Any], list[Problem]]:
    """The settings the ``--set`` and ``--technique`` flags give, the last one of a setting winning, and the malformed flags."""
    flags: dict[str, Any] = {}
    problems: list[Problem] = []
    for option, text in given:
        name, separator, value = text.partition("=")
        if not name or not separator:
            form = "KEY=VALUE" if option == "--set" else "ID=on or ID=off"
            problems.append(Problem((), (), f"{option} {text}: is not of the form {form}"))
        elif option == "--set":
            flags[name] = value if name in VERBATIM else _toml_value(value)
        elif value not in SWITCHES and name in registry.TECHNIQUES:
            problems.append(Problem((TECHNIQUES_PREFIX + name,), (FLAG,), f"is {value!r}, not on or off"))
        else:  # an unregistered id is reported as that, whatever its switch
            flags[TECHNIQUES_PREFIX + name] = SWITCHES.get(value, False)
    return flags, problems


def _out_problems(out: str, inputs: Sequence[str]) -> list[Problem]:
    """Why the output directory cannot be used. It need not exist."""

    def problem(what: str) -> list[Problem]:
        return [Problem((), (), f"--out {out}: {what}")]

    if not out:
        return problem("is empty")
    directory = Path(out)
    nearest = directory
    while not os.path.lexists(nearest) and nearest != nearest.parent:
        nearest = nearest.parent
    if not nearest.is_dir():
        return problem("is not a directory" if nearest == directory else f"{nearest} is not a directory")
    if not os.access(nearest, os.W_OK | os.X_OK):
        return problem(f"the directory {nearest} cannot be written")
    for name in OUTPUT_FILES:
        for given in inputs:
            if (directory / name).is_file() and Path(given).is_file() and os.path.samefile(directory / name, given):
                return problem(f"the run would replace its input {given}")
    return []


def configuration(args: argparse.Namespace) -> RunConfiguration:
    """The Run_Configuration of an ``infer`` command. One ``ConfigError`` lists every problem; nothing was read but the configuration file."""
    flags, problems = read_flags(args.settings)
    config: RunConfiguration | None = None
    try:
        file = load_config_file(args.config) if args.config is not None else {}
    except ConfigError as error:
        problems += [*error.problems, *flag_problems(flags)]
    else:
        try:
            config = RunConfiguration.resolve(flags, file)
        except ConfigError as error:
            problems += error.problems
    problems += _out_problems(args.out, args.inputs)
    if problems or config is None:
        raise ConfigError(problems)
    return config


# ---------------------------------------------------------------------------
# The outputs of `infer`
# ---------------------------------------------------------------------------

REPORT_FILE: Final = "report.json"
OUTPUT_FILES: Final = ("schema.json", "explanation.json", REPORT_FILE, "effective-config.toml", "certificate.json")
"""The files a run with one schema writes, as ``InferenceResult.files()`` names them."""


def write_files(directory: Path, files: Mapping[str, bytes]) -> None:
    """Write the files into the directory, replacing those of the same names: all of them, or none when an ``OSError`` is raised.

    They are written into a temporary directory beside their places and renamed. If a rename fails, the ones
    before it are undone.
    """
    directory.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".jsinfer-", dir=directory, ignore_cleanup_errors=True) as held:
        new, old = Path(held) / "new", Path(held) / "old"
        new.mkdir()
        old.mkdir()
        for name, content in files.items():
            (new / name).write_bytes(content)
            if (directory / name).is_file():
                shutil.copy2(directory / name, old / name)
        replaced: list[str] = []
        try:
            for name in files:
                os.replace(new / name, directory / name)
                replaced.append(name)
        except OSError:
            for name in replaced:
                if (old / name).exists():
                    os.replace(old / name, directory / name)
                else:
                    (directory / name).unlink()
            raise


def _why(error: OSError) -> str:
    """The cause, with the name of the file and not where it is: a report does not name the output directory."""
    path = error.filename2 or error.filename
    where = f"{os.path.basename(path)}: " if isinstance(path, str) else ""
    return where + (error.strerror or type(error).__name__)


def _complain(message: object) -> None:
    print(f"jsinfer: {message}", file=sys.stderr)


def _write_partial(directory: Path, report: InferenceReport) -> None:
    try:
        write_files(directory, {REPORT_FILE: report.to_bytes()})
    except OSError as error:
        _complain(f"the partial report cannot be written to {directory}: {_why(error)}")


def run_infer(args: argparse.Namespace) -> int:
    config = configuration(args)
    from jsinfer.core.report import InferenceError, NoDocumentsError
    from jsinfer.pipeline.infer import infer_files, unwritten

    out = Path(args.out)
    try:
        result = infer_files(args.inputs, config)
    except InferenceError as error:
        _complain(error)
        _write_partial(out, error.partial_report)
        return EXIT_NO_DOCUMENTS if isinstance(error, NoDocumentsError) else EXIT_FAILED
    try:
        write_files(out, result.files())
    except OSError as error:
        _complain(f"the outputs cannot be written to {out}: {_why(error)}")
        _write_partial(out, unwritten(result.report, _why(error)))
        return EXIT_FAILED
    return EXIT_OK


# ---------------------------------------------------------------------------
# The other commands
# ---------------------------------------------------------------------------


def _print(text: str) -> None:
    """Write to standard output; a character its encoding lacks is written as an escape."""
    try:
        sys.stdout.write(text)
    except UnicodeEncodeError:
        encoding = sys.stdout.encoding
        sys.stdout.write(text.encode(encoding, "backslashreplace").decode(encoding))


def run_explain(args: argparse.Namespace) -> int:
    from jsinfer.io.explain import ExplainError, explain

    try:
        text = explain(Path(args.schema), Path(args.explanation), args.pointer)
    except ExplainError as error:
        _complain(error)
        return EXIT_USAGE
    _print(text)
    return EXIT_OK


CERTIFY_SETTINGS: Final = {"workers": "workers", "certify.max_rejections": "max_rejections"}
"""The settings ``certify`` takes, with the argument each gives."""


def run_certify(args: argparse.Namespace) -> int:
    flags, problems = read_flags(args.settings)
    problems += [Problem((name,), (FLAG,), f"is not a setting of certify; those are {', '.join(CERTIFY_SETTINGS)}")
                 for name in sorted(flags) if name not in CERTIFY_SETTINGS]  # fmt: skip
    problems += flag_problems({name: value for name, value in flags.items() if name in CERTIFY_SETTINGS})
    if problems:
        raise ConfigError(problems)
    from jsinfer.core.workers import StageError
    from jsinfer.kernel.certify import CertifyError, CertifyResult, certify

    def note(result: CertifyResult) -> None:
        if not result.verified:
            _complain("the Kernel in use is not the last verified build")

    try:
        given = {CERTIFY_SETTINGS[name]: value for name, value in flags.items()}
        result = certify(Path(args.certificate), args.inputs, args.out, cross_check=args.cross_check, **given)
    except CertifyError as error:
        _complain(error)
        note(error.result)
        return EXIT_CERTIFICATE
    except StageError as error:
        _complain(error)
        return EXIT_FAILED
    _print(f"documents checked: {result.documents}\nflagged documents, not checked: {result.flagged}\nschemas checked: {result.schemas}\n"
           + (f"verdict differences: {result.verdict_differences}\n" if result.verdict_differences is not None else "")
           + f"runtime: {result.seconds:.3f} s\ndocuments per second: {result.documents_per_second:.1f}\n")  # fmt: skip
    note(result)
    return EXIT_OK


def run_train(args: argparse.Namespace) -> int:
    from jsinfer.learn.trainer import Trainer, TrainingConfig, TrainingError, TrainingState, run_counts

    problems: list[Problem] = []
    config: TrainingConfig | None = None
    try:
        config = TrainingConfig.load(args.config)
    except ConfigError as error:
        problems += error.problems
    problems += _out_problems(args.out, [])
    if problems or config is None:
        raise ConfigError(problems)

    final: list[TrainingState] = []

    def tell(stage: str, seconds: float, state: TrainingState) -> None:
        """A line as soon as a stage is done: a run can take hours."""
        _print(f"{stage}: {seconds:.1f} s\n")
        sys.stdout.flush()
        final[:] = [state]

    try:
        identifier = Trainer().run(config, args.out, tell)
    except TrainingError as error:
        _complain(error)
        return EXIT_FAILED
    (state,) = final
    lines = [f"{name}: {count}" for name, count in run_counts(state).items()]
    for omission in sorted(state.omissions, key=lambda one: one.artifact):
        counts = "" if omission.class_counts is None else f" ({', '.join(f'{name}: {count}' for name, count in omission.class_counts.items())})"
        lines.append(f"omitted {omission.artifact}: {omission.reason}{counts}")
    _print("".join(f"{line}\n" for line in [*lines, f"Model_Bundle: {identifier}"]))
    return EXIT_OK


def run_split(args: argparse.Namespace) -> int:
    from jsinfer.bench.corpus_loader import CorpusError, load_corpus
    from jsinfer.bench.real import RealManifestError, load_real_datasets
    from jsinfer.bench.runner import CHECKOUTS, BenchConfig
    from jsinfer.bench.splits import SPLITS, CorpusManifest, SplitError, SplitFileError, build_split
    from jsinfer.config.resources import defaults

    config = BenchConfig.load(args.config)
    checkouts = {name: config.checkout(name) for name in CHECKOUTS}
    try:
        if any(checkout is not None for checkout in checkouts.values()):
            corpus = load_corpus(config.corpus_manifest, **checkouts)
        else:
            corpus = CorpusManifest.load(config.corpus_manifest)
        real = load_real_datasets(config.real_datasets, corpus)
        outside = [path.read_bytes() for path in real.outside()]
        parameters = {**defaults(), **config.resources}
        split = build_split(config.schema_split, corpus, parameters, config.seed, real.corpus_ids(), outside, config.workers)
    except SplitError as error:
        _complain(error)
        return EXIT_FAILED
    except (CorpusError, SplitFileError, RealManifestError) as error:
        _complain(error)
        return EXIT_USAGE
    lines = [f"{name}: {len(split.ids(name))} schemas" for name in SPLITS]
    _print("".join(f"{line}\n" for line in [*lines, f"Schema_Split: {config.schema_split}"]))
    return EXIT_OK


BENCH_STUDIES: Final = ("synthetic", "real", "ablation", "robustness", "calibration")


def run_bench(args: argparse.Namespace) -> int:
    from jsinfer.bench import reporting, studies
    from jsinfer.bench.harness import Harness
    from jsinfer.bench.leakage import LeakageError
    from jsinfer.bench.real import RealManifestError
    from jsinfer.bench.runner import BenchConfig
    from jsinfer.bench.splits import SplitFileError
    from jsinfer.config.resources import BOOTSTRAP_RESAMPLES, defaults

    config = BenchConfig.load(args.config)
    resamples = int({**defaults(), **config.resources}[BOOTSTRAP_RESAMPLES])
    harness = Harness()
    report: Any = None
    study_files: tuple[Any, Any] | None = None
    try:
        if args.study == "robustness":
            robust = harness.robustness(config)
            study_files = (studies.robustness_sheets(robust), studies.robustness_tables(robust))
        elif args.study == "calibration":
            calibrated = harness.calibration(config)
            study_files = (studies.calibration_sheets(calibrated), studies.calibration_tables(calibrated))
        elif args.study == "ablation":
            study = harness.ablation(config)
            report = reporting.build_report(config.seed, resamples, study.synthetic, study.real, study.configurations)
        elif args.study == "real":
            report = reporting.build_report(config.seed, resamples, real=harness.real(config))
        else:
            report = reporting.build_report(config.seed, resamples, synthetic=harness.synthetic(config))
    except LeakageError as error:
        _complain(f"the benchmark was not run:\n{error}")
        return EXIT_FAILED
    except (SplitFileError, RealManifestError, NotImplementedError) as error:
        _complain(error)
        return EXIT_USAGE
    try:
        if study_files is not None:
            written = reporting.write_study(config.out / args.study, *study_files)
        else:
            written = reporting.write_report(config.out / args.study, report)
    except OSError as error:
        _complain(f"the results could not be written: {_why(error)}")
        return EXIT_FAILED
    _print("".join(f"{path}\n" for path in written))
    return EXIT_OK


def _list(lines: list[str], command: str) -> int:
    _print("".join(line + "\n" for line in lines))
    if not lines:
        _complain(f"nothing to list for {command}")
    return EXIT_OK


# ---------------------------------------------------------------------------
# The dispatcher
# ---------------------------------------------------------------------------


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(prog="jsinfer", description="Infer a JSON Schema from a collection of JSON documents.")
    commands = parser.add_subparsers(dest="command", required=True, metavar="COMMAND")

    infer = commands.add_parser("infer", allow_abbrev=False, help="infer a schema from files and directories of JSON documents")
    infer.add_argument("inputs", nargs="+", metavar="INPUT", help="a .json, .jsonl or .ndjson file, or a directory of them; before the options")
    infer.add_argument("-c", "--config", metavar="FILE", help="a configuration file (TOML)")
    infer.add_argument("--set", dest="settings", action="append", default=[], type=lambda text: ("--set", text), metavar="KEY=VALUE",
                       help="give a setting a value, written as in TOML; it wins over the configuration file")  # fmt: skip
    infer.add_argument("--technique", dest="settings", action="append", default=[], type=lambda text: ("--technique", text), metavar="ID=on|off",
                       help="turn a Technique on or off (see list-techniques)")  # fmt: skip
    infer.add_argument("--out", default=".", metavar="DIR", help="the directory of the output files, replaced if they exist (default: the current one)")
    infer.set_defaults(run=run_infer)

    explain = commands.add_parser("explain", help="print how one Constraint of an emitted schema was derived")
    explain.add_argument("schema", metavar="SCHEMA", help="the schema file of a run")
    explain.add_argument("explanation", metavar="EXPLANATION", help="the explanation file of the same run")
    explain.add_argument("pointer", metavar="POINTER", help="the JSON Pointer of the Constraint in the schema, such as /properties/id/type")
    explain.set_defaults(run=run_explain)

    certify = commands.add_parser("certify", allow_abbrev=False, help="check the Certificate of a run with the verified Kernel")
    certify.add_argument("certificate", metavar="CERTIFICATE", help="the certificate file of the run")
    certify.add_argument("--input", dest="inputs", nargs="+", action="extend", required=True, metavar="PATH", help="the inputs of the run, as given to it")
    certify.add_argument("--out", required=True, metavar="DIR", help="the directory that holds the schema file of the run")
    certify.add_argument("--cross-check", action="store_true", help="also ask the Validator about every document, and fail on a verdict that differs from the Kernel's")
    certify.add_argument("--set", dest="settings", action="append", default=[], type=lambda text: ("--set", text), metavar="KEY=VALUE",
                         help="workers=N or certify.max_rejections=N")  # fmt: skip
    certify.set_defaults(run=run_certify)

    train = commands.add_parser("train", allow_abbrev=False, help="train a Model_Bundle from the schemas of a Schema_Split")
    train.add_argument("-c", "--config", required=True, metavar="FILE", help="the training configuration (TOML)")
    train.add_argument("--out", required=True, metavar="DIR", help="the directory the Model_Bundle is written into, as a directory of its own")
    train.set_defaults(run=run_train)

    split = commands.add_parser("split", allow_abbrev=False, help="make the Schema_Split of the corpus a benchmark configuration names")
    split.add_argument("-c", "--config", required=True, metavar="FILE", help="the benchmark configuration (TOML)")
    split.set_defaults(run=run_split)

    bench = commands.add_parser("bench", allow_abbrev=False, help="run a benchmark and write its results files and summary tables")
    bench.add_argument("study", choices=BENCH_STUDIES, metavar="STUDY", help=f"one of {', '.join(BENCH_STUDIES)}")
    bench.add_argument("-c", "--config", required=True, metavar="FILE", help="the benchmark configuration (TOML)")
    bench.set_defaults(run=run_bench)

    techniques = commands.add_parser("list-techniques", help="list every registered Technique with what it serves and requires")
    techniques.set_defaults(run=lambda args: _list(technique_lines(), args.command))
    thresholds = commands.add_parser("list-thresholds", help="list every Learned_Threshold with its value in a Model_Bundle")
    thresholds.add_argument("--bundle", default=DEFAULT_BUNDLE, metavar="ID", help=f"the Model_Bundle (default: {DEFAULT_BUNDLE})")
    thresholds.set_defaults(run=lambda args: _list(threshold_lines(args.bundle), args.command))
    return parser


def main(argv: Sequence[str] | None = None) -> int:
    occupy_stdin()
    args = build_parser().parse_args(argv)
    try:
        return args.run(args)
    except ConfigError as error:
        _complain(error)
        return EXIT_USAGE
