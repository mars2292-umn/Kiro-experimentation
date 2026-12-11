"""The command line of jsinfer.

``python -m jsinfer <command>`` and the ``jsinfer`` script both run ``main``.
Exit status: 0 when the command succeeded, 2 when it could not start (a bad
argument, a Model_Bundle that cannot be loaded).

No command reads standard input.
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Sequence

from jsinfer.config import registry
from jsinfer.config.run_config import DEFAULT_BUNDLE, ConfigError

EXIT_OK, EXIT_USAGE = 0, 2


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


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(prog="jsinfer", description="Infer a JSON Schema from a collection of JSON documents.")
    commands = parser.add_subparsers(dest="command", required=True, metavar="COMMAND")
    commands.add_parser("list-techniques", help="list every registered Technique with what it serves and requires")
    thresholds = commands.add_parser("list-thresholds", help="list every Learned_Threshold with its value in a Model_Bundle")
    thresholds.add_argument("--bundle", default=DEFAULT_BUNDLE, metavar="ID", help=f"the Model_Bundle (default: {DEFAULT_BUNDLE})")
    return parser


def main(argv: Sequence[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    try:
        if args.command == "list-techniques":
            lines = technique_lines()
        else:
            lines = threshold_lines(args.bundle)
    except ConfigError as error:
        print(f"jsinfer: {error}", file=sys.stderr)
        return EXIT_USAGE
    for line in lines:
        print(line)
    if not lines:
        print(f"jsinfer: nothing to list for {args.command}", file=sys.stderr)
    return EXIT_OK
