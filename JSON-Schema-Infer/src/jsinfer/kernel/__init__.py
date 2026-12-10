"""The Kernel as the rest of jsinfer sees it.

The Dafny source lives in ``kernel/`` at the repository root. Its compiled
Python goes to ``_generated/`` here and is never edited by hand; the adapter
is the only module that converts values to and from it.
"""
