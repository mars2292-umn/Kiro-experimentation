"""Static rules on the Kernel's source and on its compiled Python (task 7.2).

Requirement 36 criterion 1: the Kernel imports no module of the Inferrer and no
third-party package other than the Dafny runtime, and uses no binary
floating-point arithmetic. Criterion 10: its public surface is total, which
for `Api.dfy` means no entry point has a precondition.
"""

from __future__ import annotations

import ast
import io
import re
import sys
import tokenize
from pathlib import Path
from types import ModuleType

import pytest

from tests.conftest import REPO_ROOT

KERNEL = REPO_ROOT / "kernel"
GENERATED = REPO_ROOT / "src" / "jsinfer" / "kernel" / "_generated"
PACKAGE = "jsinfer.kernel._generated"
# The import names of the DafnyRuntimePython distribution.
DAFNY_RUNTIME = {"_dafny", "System_"}
KERNEL_MODULES = sorted(path.stem for path in KERNEL.glob("*.dfy"))


def generated_files() -> list[Path]:
    return sorted(GENERATED.glob("*.py"))


def imported_modules(tree: ast.AST) -> list[tuple[int, str]]:
    found = []
    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            found += [(node.lineno, alias.name) for alias in node.names]
        elif isinstance(node, ast.ImportFrom):
            found.append((node.lineno, "." * node.level + (node.module or "")))
    return found


def floating_point_uses(source: str) -> list[tuple[int, str]]:
    """Each use of a floating-point type, literal, or true division in Python source."""
    found = []
    for token in tokenize.generate_tokens(io.StringIO(source).readline):
        if token.type == tokenize.NAME and token.string in ("float", "complex"):
            found.append((token.start[0], token.string))
        elif token.type == tokenize.NUMBER and re.search(r"[.eEjJ]", token.string) and not token.string.startswith("0x"):
            found.append((token.start[0], token.string))
        elif token.type == tokenize.OP and token.string in ("/", "/="):
            found.append((token.start[0], token.string))
    return found


def test_there_is_generated_code_for_every_kernel_module() -> None:
    assert KERNEL_MODULES, "no Dafny source found"
    stems = {path.stem for path in generated_files()}
    assert set(KERNEL_MODULES) <= stems


@pytest.mark.parametrize("path", generated_files(), ids=lambda path: path.name)
def test_generated_code_imports_only_the_kernel_the_runtime_and_the_standard_library(path: Path) -> None:
    for line, name in imported_modules(ast.parse(path.read_text(encoding="utf-8"))):
        top = name.split(".")[0]
        if name == PACKAGE or name.startswith(PACKAGE + "."):
            continue
        assert top != "jsinfer", f"{path.name}:{line} imports the jsinfer module {name}"
        assert top in DAFNY_RUNTIME or top in sys.stdlib_module_names, (
            f"{path.name}:{line} imports {name}, which is neither the Dafny runtime nor the standard library"
        )


@pytest.mark.parametrize("path", generated_files(), ids=lambda path: path.name)
def test_generated_code_uses_no_floating_point(path: Path) -> None:
    assert floating_point_uses(path.read_text(encoding="utf-8")) == []


def test_the_floating_point_rule_finds_each_kind_of_use() -> None:
    source = "a = float(1)\nb = 1.5\nc = 1e3\nd = a / b\ne = 7 // 2\nf = 0x1e\ng = complex(1)\n"
    assert floating_point_uses(source) == [(1, "float"), (2, "1.5"), (3, "1e3"), (4, "/"), (7, "complex")]


@pytest.mark.parametrize("module", KERNEL_MODULES)
def test_kernel_source_imports_only_kernel_modules(module: str, verify: ModuleType) -> None:
    code = verify.dafny_code((KERNEL / f"{module}.dfy").read_text(encoding="utf-8"))
    assert "include" not in re.findall(r"\b\w+\b", code)
    for line in code.splitlines():
        match = re.match(r"\s*import\s+(?:opened\s+)?(?:\w+\s*=\s*)?([\w.]+)", line)
        if match:
            assert match.group(1) in KERNEL_MODULES, f"{module}.dfy imports {match.group(1)}"


@pytest.mark.parametrize("module", KERNEL_MODULES)
def test_kernel_source_uses_no_floating_point_type_and_no_extern(module: str, verify: ModuleType) -> None:
    code = verify.dafny_code((KERNEL / f"{module}.dfy").read_text(encoding="utf-8"))
    words = set(re.findall(r"\b\w+\b", code))
    assert words.isdisjoint({"fp32", "fp64", "float", "double", "extern"})


def test_the_public_surface_has_no_precondition_and_no_partial_statement(verify: ModuleType) -> None:
    """`Api.dfy`: every function is total, and there is no `expect` and no method."""
    code = verify.dafny_code((KERNEL / "Api.dfy").read_text(encoding="utf-8"))
    words = re.findall(r"\b\w+\b", code)
    assert "expect" not in words and "method" not in words
    # Declarations start at two spaces of indentation; a declaration runs to the next one.
    declarations = re.split(r"\n  (?=(?:ghost |opaque )*(?:function|predicate|lemma|const|datatype)\b)", code)
    functions = [d for d in declarations if re.match(r"(?:ghost |opaque )*(?:function|predicate)\b", d)]
    assert len(functions) >= 12
    for declaration in functions:
        head = declaration.split("{", 1)[0]
        assert "requires" not in re.findall(r"\b\w+\b", head), head.strip().splitlines()[0]
