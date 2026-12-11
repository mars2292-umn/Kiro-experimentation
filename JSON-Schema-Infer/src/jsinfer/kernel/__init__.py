"""The Kernel as the rest of jsinfer sees it.

The Dafny source lives in ``kernel/`` at the repository root. Its compiled
Python is ``_generated/`` here. Those files are committed and NEVER EDITED BY
HAND: they are the output of the pinned Dafny compiler on ``kernel/*.dfy``,

    dafny translate py --unicode-char:true \\
        --python-module-name jsinfer.kernel._generated -o <tmp>/kernel kernel/*.dfy

copied from ``<tmp>/kernel-py/``. The module name makes the files import each
other inside this package, so nothing in them is changed after translation,
and ``_generated`` has no ``__init__.py`` of its own. Their only third-party
import is the Dafny runtime (``_dafny`` and ``System_``, from the
``DafnyRuntimePython`` distribution).

``adapter`` is the only module that imports ``_generated``; everything else
reaches the Kernel through it.
"""
