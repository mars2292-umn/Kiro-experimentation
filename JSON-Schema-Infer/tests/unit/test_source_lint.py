"""The static source rules (Requirement 27 criterion 14, task 10.5).

Three rules are checked on the AST of every module under ``src/jsinfer/``
except the compiled Kernel (``kernel/_generated/``, compiler output whose
determinism follows from the Dafny functions being pure):

``set-iteration``
    No iteration over a ``set`` or ``frozenset`` expression that is not
    wrapped in ``sorted``: a ``for`` loop, a comprehension, a starred
    argument, or a call of ``list``, ``tuple``, ``enumerate``, ``iter``,
    ``zip``, ``map``, ``filter``, ``reversed`` or ``str.join``. An expression
    is known to be a set when it is a set display or comprehension, a call of
    ``set`` or ``frozenset``, a set operator or set method applied to one, or
    a name, parameter or attribute that the same module assigns such an
    expression or annotates as a set.
``hash``
    No call of the builtin ``hash()``.
``clock-or-entropy``
    No use of ``time``, ``datetime.now``, ``datetime.utcnow``,
    ``date.today``, ``os.urandom``, ``secrets``, ``uuid.uuid1``,
    ``uuid.uuid4``, or the module-level functions of ``random`` and
    ``numpy.random``, outside the four allow-listed modules. A generator is
    constructed (``numpy.random.default_rng``) only in
    ``core/determinism.py``; every other module takes its random numbers from
    ``core.determinism.rng``.

The rule is syntactic: it cannot see that a value returned by a call is a
set. Code that receives a set from elsewhere iterates it through ``sorted``
or the ordering helpers of ``core.determinism``.
"""

from __future__ import annotations

import ast
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

import pytest

from tests.conftest import REPO_ROOT

SOURCE = REPO_ROOT / "src" / "jsinfer"

SET_ITERATION = "set-iteration"
HASH = "hash"
CLOCK = "clock-or-entropy"

# Compiler output: not scanned.
EXCLUDED_DIRECTORY = ("kernel", "_generated")
# Modules that may read the clock or system entropy (27.12 and 21.7 exempt what they do with it).
CLOCK_ALLOWED = frozenset({"core/workers.py", "pipeline/infer.py", "bench/measure.py", "learn/bundle.py"})
# The one module that may construct a random generator.
GENERATOR_ALLOWED = frozenset({"core/determinism.py"})

_ITERATING_CALLS = frozenset({"list", "tuple", "enumerate", "iter", "zip", "map", "filter", "reversed"})
_SET_METHODS = frozenset({"union", "intersection", "difference", "symmetric_difference", "copy"})
_SET_TYPES = frozenset({"set", "frozenset", "Set", "FrozenSet", "AbstractSet", "MutableSet"})
# What `numpy.random` offers that is a type, not a draw from the global generator.
_NUMPY_RANDOM_TYPES = frozenset({"Generator", "BitGenerator", "SeedSequence", "PCG64", "PCG64DXSM", "Philox", "SFC64", "MT19937"})
_FORBIDDEN_MODULES = frozenset({"time", "secrets", "random"})
_FORBIDDEN_NAMES = frozenset(
    {
        "datetime.datetime.now", "datetime.datetime.utcnow", "datetime.datetime.today", "datetime.date.today",
        "os.urandom", "uuid.uuid1", "uuid.uuid4",
    }
)  # fmt: skip


@dataclass(frozen=True)
class Violation:
    file: str
    line: int
    rule: str
    detail: str

    def __str__(self) -> str:
        return f"{self.file}:{self.line}: [{self.rule}] {self.detail}"


def _is_set_annotation(node: ast.expr | None) -> bool:
    if node is None:
        return False
    if isinstance(node, ast.Constant) and isinstance(node.value, str):
        try:
            return _is_set_annotation(ast.parse(node.value, mode="eval").body)
        except SyntaxError:
            return False
    if isinstance(node, ast.Subscript):
        return _is_set_annotation(node.value)
    if isinstance(node, ast.BinOp) and isinstance(node.op, ast.BitOr):  # `set[str] | None`
        return _is_set_annotation(node.left) or _is_set_annotation(node.right)
    if isinstance(node, ast.Attribute):
        return node.attr in _SET_TYPES
    return isinstance(node, ast.Name) and node.id in _SET_TYPES


class _Linter(ast.NodeVisitor):
    def __init__(self, file: str, tree: ast.Module) -> None:
        self.file = file
        self.found: list[Violation] = []
        self.imports: dict[str, str] = {}  # local name -> qualified name
        self.set_names: set[str] = set()  # names and `self.x` attributes bound to a set somewhere in the module
        self.set_attributes: set[str] = set()  # attribute names a class of the module annotates as a set
        self._collect(tree)

    # --- what is a set ---------------------------------------------------------------------

    def _collect(self, tree: ast.Module) -> None:
        for node in ast.walk(tree):
            if isinstance(node, ast.Import):
                for alias in node.names:
                    self.imports[alias.asname or alias.name.split(".")[0]] = alias.name if alias.asname else alias.name.split(".")[0]
            elif isinstance(node, ast.ImportFrom) and node.module and node.level == 0:
                for alias in node.names:
                    self.imports[alias.asname or alias.name] = f"{node.module}.{alias.name}"
            elif isinstance(node, ast.arg) and _is_set_annotation(node.annotation):
                self.set_names.add(node.arg)
            elif isinstance(node, ast.AnnAssign) and _is_set_annotation(node.annotation):
                self._bind(node.target)
            elif isinstance(node, ast.ClassDef):
                for statement in node.body:
                    if isinstance(statement, ast.AnnAssign) and isinstance(statement.target, ast.Name):
                        if _is_set_annotation(statement.annotation):
                            self.set_attributes.add(statement.target.id)
        # Names assigned a set expression; repeated until nothing is added, so `b = a | c` follows `a = set()`.
        changed = True
        while changed:
            before = len(self.set_names)
            for node in ast.walk(tree):
                if isinstance(node, ast.Assign) and self.is_set(node.value):
                    for target in node.targets:
                        self._bind(target)
                elif isinstance(node, ast.AnnAssign | ast.NamedExpr) and node.value is not None and self.is_set(node.value):
                    self._bind(node.target)
                elif isinstance(node, ast.AugAssign) and self.is_set(node.value) and not isinstance(node.op, ast.Add):
                    self._bind(node.target)
            changed = len(self.set_names) != before

    def _key(self, node: ast.expr) -> str | None:
        if isinstance(node, ast.Name):
            return node.id
        if isinstance(node, ast.Attribute) and isinstance(node.value, ast.Name) and node.value.id in ("self", "cls"):
            return f"self.{node.attr}"
        return None

    def _bind(self, target: ast.expr) -> None:
        key = self._key(target)
        if key is not None:
            self.set_names.add(key)

    def is_set(self, node: ast.expr) -> bool:
        if isinstance(node, ast.Set | ast.SetComp):
            return True
        if isinstance(node, ast.Call):
            if isinstance(node.func, ast.Name) and node.func.id in ("set", "frozenset"):
                return True
            return isinstance(node.func, ast.Attribute) and node.func.attr in _SET_METHODS and self.is_set(node.func.value)
        if isinstance(node, ast.BinOp) and isinstance(node.op, ast.BitOr | ast.BitAnd | ast.Sub | ast.BitXor):
            return self.is_set(node.left) or self.is_set(node.right)
        if isinstance(node, ast.IfExp):
            return self.is_set(node.body) or self.is_set(node.orelse)
        if isinstance(node, ast.NamedExpr):
            return self.is_set(node.value)
        if isinstance(node, ast.Attribute) and node.attr in self.set_attributes:
            return True
        return self._key(node) in self.set_names

    # --- reporting -------------------------------------------------------------------------

    def _report(self, node: ast.AST, rule: str, detail: str) -> None:
        self.found.append(Violation(self.file, getattr(node, "lineno", 0), rule, detail))

    def _iterated(self, node: ast.expr, how: str) -> None:
        if self.is_set(node):
            self._report(node, SET_ITERATION, f"{how} iterates over a set; wrap it in sorted(...)")

    def _qualified(self, node: ast.expr) -> str | None:
        if isinstance(node, ast.Name):
            return self.imports.get(node.id)
        if isinstance(node, ast.Attribute):
            base = self._qualified(node.value)
            return None if base is None else f"{base}.{node.attr}"
        return None

    def _forbidden(self, name: str) -> str | None:
        """Why the qualified name reads the clock or system entropy, or None."""
        if name.split(".")[0] in _FORBIDDEN_MODULES:
            return f"{name} (the module `{name.split('.')[0]}`)"
        if name in _FORBIDDEN_NAMES:
            return name
        if name.startswith("numpy.random.") and name.count(".") == 2:
            member = name.rsplit(".", 1)[1]
            if member == "default_rng":
                return None if self.file in GENERATOR_ALLOWED else f"{name} (generators come from core.determinism.rng)"
            if member not in _NUMPY_RANDOM_TYPES:
                return f"{name} (a draw from numpy's global generator)"
        return None

    def _clock(self, node: ast.AST, name: str | None) -> None:
        if name is None or self.file in CLOCK_ALLOWED:
            return
        reason = self._forbidden(name)
        if reason is not None:
            self._report(node, CLOCK, f"use of {reason}")

    # --- visits ----------------------------------------------------------------------------

    def visit_For(self, node: ast.For) -> None:
        self._iterated(node.iter, "a for loop")
        self.generic_visit(node)

    visit_AsyncFor = visit_For  # type: ignore[assignment]

    def visit_comprehension(self, node: ast.comprehension) -> None:
        self._iterated(node.iter, "a comprehension")
        self.generic_visit(node)

    def visit_Starred(self, node: ast.Starred) -> None:
        if isinstance(node.ctx, ast.Load):
            self._iterated(node.value, "a starred expression")
        self.generic_visit(node)

    def visit_Call(self, node: ast.Call) -> None:
        if isinstance(node.func, ast.Name):
            if node.func.id == "hash" and "hash" not in self.imports:
                self._report(node, HASH, "call of the builtin hash(); use core.determinism.key_hash or digest")
            if node.func.id in _ITERATING_CALLS:
                for argument in node.args:
                    self._iterated(argument, f"{node.func.id}()")
        elif isinstance(node.func, ast.Attribute) and node.func.attr == "join" and len(node.args) == 1:
            self._iterated(node.args[0], "join()")
        self.generic_visit(node)

    def visit_Import(self, node: ast.Import) -> None:
        for alias in node.names:
            self._clock(node, alias.name)

    def visit_ImportFrom(self, node: ast.ImportFrom) -> None:
        if node.module and node.level == 0:
            for alias in node.names:
                self._clock(node, f"{node.module}.{alias.name}")

    def visit_Attribute(self, node: ast.Attribute) -> None:
        name = self._qualified(node)
        if name is not None and self._forbidden(name) is not None:
            self._clock(node, name)
            return  # the chain below it is the same use
        self.generic_visit(node)

    def visit_Name(self, node: ast.Name) -> None:
        if isinstance(node.ctx, ast.Load):
            self._clock(node, self.imports.get(node.id) if "." in self.imports.get(node.id, "") else None)


def lint_source(text: str, file: str) -> list[Violation]:
    """The violations in one module. ``file`` is its POSIX path relative to ``src/jsinfer/``."""
    tree = ast.parse(text, filename=file)
    linter = _Linter(file, tree)
    linter.visit(tree)
    return sorted(set(linter.found), key=lambda found: (found.line, found.rule, found.detail))


def lint_tree(root: Path) -> list[Violation]:
    """The violations in every module under ``root``, the compiled Kernel left out."""
    found: list[Violation] = []
    for path in sorted(root.rglob("*.py")):
        relative = path.relative_to(root)
        excluded = any(relative.parts[i : i + 2] == EXCLUDED_DIRECTORY for i in range(len(relative.parts) - 1))
        if not excluded:
            found += lint_source(path.read_text(encoding="utf-8"), relative.as_posix())
    return found


# ---------------------------------------------------------------------------
# The rules, on the source
# ---------------------------------------------------------------------------


def test_the_source_does_not_iterate_a_set_call_hash_or_read_the_clock_or_entropy() -> None:
    found = lint_tree(SOURCE)
    assert not found, "static source rules (Requirement 27.14):\n" + "\n".join(str(violation) for violation in found)


def test_the_scan_covers_the_source_and_leaves_out_the_compiled_kernel() -> None:
    scanned = [path.relative_to(SOURCE).as_posix() for path in sorted(SOURCE.rglob("*.py"))]
    assert "kernel/adapter.py" in scanned and "core/determinism.py" in scanned
    assert any(name.startswith("kernel/_generated/") for name in scanned)
    # The compiled Kernel iterates sets (a Dafny `set` compiles to one); it is not reported.
    assert all(not violation.file.startswith("kernel/_generated/") for violation in lint_tree(SOURCE))


# ---------------------------------------------------------------------------
# The lint itself
# ---------------------------------------------------------------------------


def rules(text: str, file: str = "structure/example.py") -> list[tuple[int, str]]:
    return [(violation.line, violation.rule) for violation in lint_source(text, file)]


SET_REPORTED = {
    "for over a display": "for x in {1, 2}:\n    pass\n",
    "for over set()": "for x in set(items):\n    pass\n",
    "for over frozenset()": "for x in frozenset(items):\n    pass\n",
    "for over a named set": "seen = set()\nfor x in seen:\n    pass\n",
    "for over a union": "a = set()\nfor x in a | other:\n    pass\n",
    "for over a derived name": "a = set()\nb = a - c\nfor x in b:\n    pass\n",
    "for over a method result": "a = set()\nfor x in a.union(c):\n    pass\n",
    "list comprehension": "out = [x for x in {1, 2}]\n",
    "set comprehension": "a = set()\nout = {x + 1 for x in a}\n",
    "dict comprehension": "a = frozenset()\nout = {x: 1 for x in a}\n",
    "generator": "a = set()\nout = sum(x for x in a)\n",
    "list()": "a = set()\nout = list(a)\n",
    "tuple()": "out = tuple({1, 2})\n",
    "enumerate()": "a = set()\nout = enumerate(a)\n",
    "join": "a = set()\nout = ', '.join(a)\n",
    "starred": "a = set()\nout = f(*a)\n",
    "zip()": "a = set()\nout = zip(a, a)\n",
    "an annotated parameter": "def f(names: set[str]) -> None:\n    for name in names:\n        pass\n",
    "an optional parameter": "def f(names: frozenset[str] | None) -> None:\n    return list(names)\n",
    "an annotated variable": "names: set[str] = load()\nout = [n for n in names]\n",
    "an attribute of self": "class C:\n    def __init__(self):\n        self.seen = set()\n    def all(self):\n        return list(self.seen)\n",
    "a field of a class": "class C:\n    names: frozenset[str]\ndef f(c: C):\n    return [n for n in c.names]\n",
    "a conditional": "a = set()\nfor x in (a if flag else {1}):\n    pass\n",
    "an augmented set": "a = load()\na |= {1}\nfor x in a:\n    pass\n",
}

SET_ALLOWED = {
    "sorted in a for": "a = set()\nfor x in sorted(a):\n    pass\n",
    "sorted in a comprehension": "a = set()\nout = [x for x in sorted(a | b)]\n",
    "sorted in list()": "out = list(sorted({1, 2}))\n",
    "sorted in join": "a = set()\nout = ', '.join(sorted(a))\n",
    "sorted with a key": "a = set()\nfor x in sorted(a, key=len):\n    pass\n",
    "membership, size and order-free reductions": "a = set()\nok = 1 in a and len(a) > 0\nlow = min(a)\nall_ = all(a)\n",
    "a list": "a = []\nfor x in a:\n    pass\nout = list(a)\n",
    "a dict": "a = {}\nfor x in a:\n    pass\nfor k, v in a.items():\n    pass\n",
    "a dict display": "for x in {'k': 1}:\n    pass\n",
    "set algebra without iteration": "a = set()\nb = a | {1}\nc = a <= b\n",
    "building a set from a list": "out = {x for x in items}\nmore = set(items)\n",
}


@pytest.mark.parametrize("name", SET_REPORTED)
def test_an_iterated_set_is_reported(name: str) -> None:
    found = rules(SET_REPORTED[name])
    assert found and {rule for _, rule in found} == {SET_ITERATION}, found


@pytest.mark.parametrize("name", SET_ALLOWED)
def test_a_sorted_set_and_other_collections_are_not_reported(name: str) -> None:
    assert rules(SET_ALLOWED[name]) == []


def test_hash_is_reported_and_other_hashes_are_not() -> None:
    assert rules("x = hash(key)\n") == [(1, HASH)]
    assert rules("def f(k):\n    return {hash(k): 1}\n") == [(2, HASH)]
    assert rules("import hashlib\nx = hashlib.sha256(b'').hexdigest()\ny = key_hash(k)\nz = obj.hash(k)\n") == []


CLOCK_REPORTED = {
    "import time": ("import time\n", [1]),
    "time.time()": ("import time\nstart = time.time()\n", [1, 2]),
    "from time import": ("from time import perf_counter\nstart = perf_counter()\n", [1, 2]),
    "datetime.now": ("import datetime\nnow = datetime.datetime.now()\n", [2]),
    "from datetime, now": ("from datetime import datetime\nnow = datetime.now()\n", [2]),
    "utcnow": ("from datetime import datetime as dt\nnow = dt.utcnow()\n", [2]),
    "date.today": ("import datetime\nday = datetime.date.today()\n", [2]),
    "os.urandom": ("import os\nsalt = os.urandom(8)\n", [2]),
    "from os import urandom": ("from os import urandom\n", [1]),
    "secrets": ("import secrets\ntoken = secrets.token_hex(8)\n", [1, 2]),
    "uuid4": ("import uuid\nname = uuid.uuid4()\n", [2]),
    "from uuid import uuid1": ("from uuid import uuid1\n", [1]),
    "import random": ("import random\nx = random.random()\n", [1, 2]),
    "from random import": ("from random import shuffle\n", [1]),
    "numpy.random function": ("import numpy as np\nx = np.random.rand(3)\n", [2]),
    "numpy.random.seed": ("import numpy\nnumpy.random.seed(0)\n", [2]),
    "numpy.random via from": ("from numpy import random as npr\nx = npr.choice(3)\n", [2]),
    "from numpy.random import": ("from numpy.random import shuffle\n", [1]),
    "default_rng outside determinism": ("import numpy as np\ngen = np.random.default_rng()\n", [2]),
}

CLOCK_ALLOWED_SOURCES = {
    "the stopwatch": "from jsinfer.core.workers import stopwatch\nwith stopwatch() as elapsed:\n    pass\n",
    "the seeded stream": "from jsinfer.core.determinism import rng\nstream = rng(0, 'purpose')\nx = stream.choice(5)\n",
    "generator types": "import numpy as np\ndef f(stream: np.random.Generator) -> None:\n    np.random.SeedSequence(1)\n",
    "datetime without the clock": "import datetime\nwhen = datetime.datetime(2026, 1, 1)\nstep = datetime.timedelta(1)\n",
    "uuid5 and os.path": "import os\nimport uuid\nname = uuid.uuid5(uuid.NAMESPACE_URL, 'x')\nhere = os.path.join('a', 'b')\n",
    "a name that only looks like one": "runtime = 3\ndef random_name():\n    return timeline.now\n",
}


@pytest.mark.parametrize("name", CLOCK_REPORTED)
def test_a_clock_or_entropy_use_is_reported(name: str) -> None:
    text, lines = CLOCK_REPORTED[name]
    assert rules(text) == [(line, CLOCK) for line in lines]


@pytest.mark.parametrize("name", CLOCK_ALLOWED_SOURCES)
def test_seeded_and_clock_free_code_is_not_reported(name: str) -> None:
    assert rules(CLOCK_ALLOWED_SOURCES[name]) == []


@pytest.mark.parametrize("module", sorted(CLOCK_ALLOWED))
def test_a_clock_call_in_an_allow_listed_module_is_not_reported_and_elsewhere_is(module: str) -> None:
    text = "import time\nimport uuid\nstarted = time.perf_counter()\nname = uuid.uuid4()\n"
    assert rules(text, module) == []
    assert rules(text, "core/sampling.py") == [(1, CLOCK), (3, CLOCK), (4, CLOCK)]
    assert rules(text, "x/" + module) == [(1, CLOCK), (3, CLOCK), (4, CLOCK)]
    # The other two rules hold in an allow-listed module too.
    assert rules("x = hash(1)\nfor y in {1}:\n    pass\n", module) == [(1, HASH), (2, SET_ITERATION)]


def test_the_allow_list_is_the_four_modules_and_a_missing_one_is_not_an_error() -> None:
    assert sorted(CLOCK_ALLOWED) == ["bench/measure.py", "core/workers.py", "learn/bundle.py", "pipeline/infer.py"]
    # Some of the four are written by later tasks; the scan does not look for them.
    missing = [module for module in sorted(CLOCK_ALLOWED) if not (SOURCE / module).exists()]
    assert lint_tree(SOURCE) == [] and len(missing) <= len(CLOCK_ALLOWED)


def test_a_generator_is_constructed_only_in_the_determinism_module() -> None:
    text = "import numpy as np\ngen = np.random.default_rng(np.random.SeedSequence(0))\n"
    assert rules(text, "core/determinism.py") == []
    assert rules(text, "values/numbers.py") == [(2, CLOCK)]
    assert "default_rng" in (SOURCE / "core" / "determinism.py").read_text(encoding="utf-8")


def test_a_message_names_the_file_the_line_and_the_rule() -> None:
    (violation,) = lint_source("a = 1\nfor x in {1, 2}:\n    pass\n", "structure/merge.py")
    assert str(violation) == "structure/merge.py:2: [set-iteration] a for loop iterates over a set; wrap it in sorted(...)"
    (violation,) = lint_source("\n\nx = hash(1)\n", "deps/mine.py")
    assert str(violation).startswith("deps/mine.py:3: [hash] ")
    (violation,) = lint_source("import secrets\n", "io/emit.py")
    assert str(violation).startswith("io/emit.py:1: [clock-or-entropy] ")


def test_a_tree_is_scanned_except_the_compiled_kernel(tmp_path: Path) -> None:
    bad = "for x in {1, 2}:\n    pass\n"
    for name in ("a.py", "pkg/b.py", "kernel/adapter.py", "kernel/_generated/Json.py", "kernel/_generated/deep/x.py", "other/_generated/c.py"):
        (tmp_path / name).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / name).write_text(bad, encoding="utf-8")
    assert [violation.file for violation in lint_tree(tmp_path)] == ["a.py", "kernel/adapter.py", "other/_generated/c.py", "pkg/b.py"]


# ---------------------------------------------------------------------------
# What the check of a Certificate may use (Requirement 38.2)
# ---------------------------------------------------------------------------

CERTIFY = "jsinfer.kernel.certify"
INFERRING = ("structure", "values", "deps", "decide", "mdl", "learn", "pipeline", "corpus", "robust", "bench")
CERTIFY_USES = {
    "jsinfer.config", "jsinfer.config.run_config", "jsinfer.core.determinism", "jsinfer.core.report", "jsinfer.core.schema_model",
    "jsinfer.core.workers", "jsinfer.io.ingest", "jsinfer.io.load", "jsinfer.io.validator", "jsinfer.kernel", "jsinfer.kernel.stamp",
}  # fmt: skip
"""The modules ``kernel/certify.py`` imports itself. ``io.load`` gives it a constant, ``determinism`` the JSON encoder."""


def imports_of(text: str) -> list[tuple[str, tuple[str, ...]]]:
    """The jsinfer modules a module imports, at any depth, with the names taken; what only a type checker reads is left out."""
    found: list[tuple[str, tuple[str, ...]]] = []
    todo: list[ast.AST] = [ast.parse(text)]
    while todo:
        node = todo.pop()
        if isinstance(node, ast.If) and isinstance(node.test, ast.Name) and node.test.id == "TYPE_CHECKING":
            todo += node.orelse
            continue
        if isinstance(node, ast.Import):
            found += [(alias.name, ()) for alias in node.names]
        elif isinstance(node, ast.ImportFrom):
            found.append((node.module or "", tuple(alias.name for alias in node.names)))
        todo += ast.iter_child_nodes(node)
    return sorted((name, names) for name, names in found if name.split(".")[0] == "jsinfer")


def module_file(root: Path, name: str) -> Path | None:
    path = root.joinpath(*name.split(".")[1:])
    return next((file for file in (path.with_suffix(".py"), path / "__init__.py") if file.is_file()), None)


def reached(root: Path, start: str) -> dict[str, str]:
    """Every jsinfer module ``start`` imports, directly or not, with a module that imports it."""
    found, todo = {start: ""}, [start]
    while todo:
        module = todo.pop()
        for name, names in imports_of(module_file(root, module).read_text(encoding="utf-8")):  # type: ignore[union-attr]
            for wanted in (name, *(f"{name}.{member}" for member in names)):
                if wanted != "jsinfer" and wanted not in found and module_file(root, wanted) is not None:
                    found[wanted] = module
                    todo.append(wanted)
    return found


def inferring(modules: dict[str, str]) -> list[str]:
    return sorted(f"{module} (imported by {by})" for module, by in modules.items() if module.split(".")[1] in INFERRING)


def test_the_check_of_a_certificate_imports_nothing_that_infers() -> None:
    modules = reached(SOURCE, CERTIFY)
    assert {"jsinfer.kernel.adapter", "jsinfer.io.emit", "jsinfer.core.schema_model"} <= set(modules)  # the walk follows imports
    assert inferring(modules) == []
    assert {name for name, _ in imports_of((SOURCE / "kernel/certify.py").read_text(encoding="utf-8"))} == CERTIFY_USES
    script = f"import sys, {CERTIFY}; print(*sorted(name for name in sys.modules if name.split('.')[0] == 'jsinfer'))"
    loaded = subprocess.run([sys.executable, "-c", script], capture_output=True, text=True, check=True, timeout=120).stdout.split()
    assert CERTIFY in loaded and inferring(dict.fromkeys(loaded[1:], "")) == []


def test_the_import_rule_finds_an_import_at_any_depth(tmp_path: Path) -> None:
    for name, text in {
        "kernel/certify.py": "from jsinfer.io import ingest\nif TYPE_CHECKING:\n    import jsinfer.pipeline.infer\n", "kernel/__init__.py": "",
        "io/__init__.py": "", "io/ingest.py": "def f():\n    from jsinfer.mdl.codes import bits\n", "mdl/codes.py": "", "pipeline/infer.py": "",
    }.items():  # fmt: skip
        (tmp_path / name).parent.mkdir(exist_ok=True)
        (tmp_path / name).write_text(text, encoding="utf-8")
    assert inferring(reached(tmp_path, CERTIFY)) == ["jsinfer.mdl.codes (imported by jsinfer.io.ingest)"]
