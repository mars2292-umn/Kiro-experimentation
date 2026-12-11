"""The ``type`` Baseline_Rule on the scalars of a view (Requirements 13.1 and 13.2).

The rule lists exactly the JSON types of the non-flagged scalar values:
``null``, ``boolean``, ``string``, and for the numbers ``integer`` when
every one has a zero fractional part by Number_Value (``1.0`` and ``1e3``
included, which the ObservationStore already holds as integers) and
``number`` otherwise, never both. It runs in every run, has no registry
entry, and its record names ``baseline:type``.
"""

from __future__ import annotations

from typing import Final

import numpy as np

from jsinfer.core.jsonvalue import JType, type_names
from jsinfer.core.provenance import ProvenanceRecord, Support
from jsinfer.core.views import View

SCALAR_TYPES: Final = (JType.NULL, JType.BOOLEAN, JType.INTEGER, JType.NUMBER, JType.STRING)


def scalars_of(view: View) -> View:
    """The scalar rows of a view: every row that is not an array or an object."""
    return view.subset(view.array("jtype") < int(JType.ARRAY))


def type_constraint(view: View) -> tuple[list[str], ProvenanceRecord] | None:
    """The ``type`` list of the scalars in the view with its record, or ``None`` when the view holds no scalar."""
    kinds = view.array("jtype")
    counts = np.bincount(kinds, minlength=len(JType))
    observed = [kind for kind in SCALAR_TYPES if counts[kind]]
    if not observed:
        return None
    n = int(sum(counts[kind] for kind in SCALAR_TYPES))
    return type_names(observed), ProvenanceRecord.baseline("type", Support(n, n))
