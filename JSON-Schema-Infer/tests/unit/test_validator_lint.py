"""No validator library other than jsonschema-rs is imported under ``src/jsinfer/`` (Requirement 29.3, task 14.3)."""

from __future__ import annotations

import ast
from pathlib import Path

from tests.conftest import REPO_ROOT

SOURCE = REPO_ROOT / "src" / "jsinfer"
# Import names of libraries that decide whether an instance is valid against a schema, or compare schemas.
FORBIDDEN = frozenset(
    {"jsonschema", "fastjsonschema", "jsonsubschema", "jsonschema_specifications", "openapi_schema_validator", "pydantic", "cerberus",
     "voluptuous", "schema", "marshmallow", "valideer", "jschon", "json_spec", "hypothesis_jsonschema", "check_jsonschema", "pyjsonschema"}
)  # fmt: skip
ALLOWED = "jsonschema_rs"


def validator_imports(text: str) -> list[tuple[int, str]]:
    """Each import of a forbidden validator library in a module's source, with its line."""
    found = []
    for node in ast.walk(ast.parse(text)):
        names: list[str] = []
        if isinstance(node, ast.Import):
            names = [alias.name for alias in node.names]
        elif isinstance(node, ast.ImportFrom) and node.level == 0 and node.module:
            names = [node.module]
        elif isinstance(node, ast.Call) and getattr(node.func, "id", getattr(node.func, "attr", "")) in ("import_module", "__import__"):
            names = [arg.value for arg in node.args[:1] if isinstance(arg, ast.Constant) and isinstance(arg.value, str)]
        found += [(node.lineno, name) for name in names if name.split(".")[0] in FORBIDDEN]
    return found


def test_no_module_imports_another_validator_library() -> None:
    found = []
    for path in sorted(SOURCE.rglob("*.py")):
        found += [f"{path.relative_to(SOURCE).as_posix()}:{line}: imports {name}" for line, name in validator_imports(path.read_text(encoding="utf-8"))]
    assert not found, "only jsonschema-rs may produce verdicts (Requirement 29.3):\n" + "\n".join(found)


def test_jsonschema_rs_is_imported_by_the_validator_module_only() -> None:
    importers = []
    for path in sorted(SOURCE.rglob("*.py")):
        tree = ast.parse(path.read_text(encoding="utf-8"))
        names = [alias.name for node in ast.walk(tree) if isinstance(node, ast.Import) for alias in node.names]
        names += [node.module for node in ast.walk(tree) if isinstance(node, ast.ImportFrom) and node.module]
        if any(name.split(".")[0] == ALLOWED for name in names):
            importers.append(path.relative_to(SOURCE).as_posix())
    assert importers == ["io/validator.py"]


def test_the_lint_finds_each_form_of_import() -> None:
    source = (
        "import jsonschema\nfrom jsonschema import validate\nimport fastjsonschema as f\nfrom jsonsubschema.api import isSubschema\n"
        "import jsonschema_rs\nimport json\nimport importlib\nm = importlib.import_module('jsonschema.validators')\nn = __import__('fastjsonschema')\n"
        "from . import jsonschema\nimport jsonschemaless\n"
    )
    assert validator_imports(source) == [
        (1, "jsonschema"), (2, "jsonschema"), (3, "fastjsonschema"), (4, "jsonsubschema.api"), (8, "jsonschema.validators"), (9, "fastjsonschema"),
    ]  # fmt: skip
    assert validator_imports("import jsonschema_rs\nfrom jsonschema_rs import meta\n") == []
