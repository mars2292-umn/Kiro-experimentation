"""jsinfer: JSON Schema inference whose guarantees rest on a verified Kernel.

    result = jsinfer.infer(documents)               # parsed documents
    result = jsinfer.infer_files(["data.jsonl"])    # files and directories
    result.files()                                  # the bytes of each output file, by name

The public names are loaded when they are first used, so ``import jsinfer``
alone loads no part of the pipeline.
"""

from __future__ import annotations

from importlib import import_module
from typing import TYPE_CHECKING, Any, Final

if TYPE_CHECKING:
    from jsinfer.config.run_config import ConfigError, RunConfiguration
    from jsinfer.core.report import InferenceError, NoDocumentsError
    from jsinfer.io.emit import emit_schema
    from jsinfer.io.explain import explain, load_explanation
    from jsinfer.io.load import load_schema
    from jsinfer.kernel.certify import CertifyError, CertifyResult, certify
    from jsinfer.pipeline.infer import InferenceResult, infer, infer_files

__version__ = "0.1.0"

__all__ = [
    "CertifyError", "CertifyResult", "ConfigError", "InferenceError", "InferenceResult", "NoDocumentsError", "RunConfiguration", "certify",
    "emit_schema", "explain", "infer", "infer_files", "load_explanation", "load_schema",
]  # fmt: skip

_HOME: Final = {
    "CertifyError": "jsinfer.kernel.certify", "CertifyResult": "jsinfer.kernel.certify", "certify": "jsinfer.kernel.certify",
    "ConfigError": "jsinfer.config.run_config", "RunConfiguration": "jsinfer.config.run_config",
    "InferenceError": "jsinfer.core.report", "NoDocumentsError": "jsinfer.core.report",
    "emit_schema": "jsinfer.io.emit", "explain": "jsinfer.io.explain", "load_explanation": "jsinfer.io.explain", "load_schema": "jsinfer.io.load",
    "InferenceResult": "jsinfer.pipeline.infer", "infer": "jsinfer.pipeline.infer", "infer_files": "jsinfer.pipeline.infer",
}  # fmt: skip
"""The module of each public name."""


def __getattr__(name: str) -> Any:
    if name not in _HOME:
        raise AttributeError(f"module {__name__!r} has no attribute {name!r}")
    value = globals()[name] = getattr(import_module(_HOME[name]), name)
    return value


def __dir__() -> list[str]:
    return sorted([*globals(), *_HOME])
