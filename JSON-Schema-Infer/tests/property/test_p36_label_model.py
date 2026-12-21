"""Property 36: the label model and the statistics of the Labeling_Functions are well-formed (Requirements 23.3, 23.5).

A vote matrix is drawn: any shape, abstentions, rows in which every function abstains, functions that never vote.
The posteriors of the Dawid–Skene model fitted on it are probabilities that sum to 1 at every row with a vote, and
there is none at a row without one, which gives no weak example either. Coverage, conflict rate and measured accuracy
are compared with their definitions, computed here row by row.
"""

from __future__ import annotations

from typing import Any

import numpy as np
from hypothesis import event, given
from hypothesis import strategies as st

from jsinfer.learn.features import feature_spec
from jsinfer.learn.label_model import ABSTAIN, DawidSkene
from jsinfer.learn.labeling_functions import LabelingFunction
from jsinfer.learn.trainer import labeling_statistics, weak_labels
from tests.strategies import vote_matrices

KIND = "tuple_or_list"
NAMES = feature_spec()["entries"][KIND]["features"]
MOST = min(5, len(NAMES))


def stubs(count: int) -> list[LabelingFunction]:
    """Functions that vote what the feature of their column holds."""
    return [LabelingFunction(f"stub{at}", KIND, "a stub", (), lambda read, cuts, name=NAMES[at]: int(read(name))) for at in range(count)]


def share(count: int, of: int) -> float | None:
    return count / of if of else None


@st.composite
def cases(draw: st.DrawFn) -> dict[str, Any]:
    votes = draw(vote_matrices(max_functions=MOST))
    columns = len(votes[0]) if votes else draw(st.integers(1, MOST))
    val = draw(vote_matrices(functions=columns))
    return {
        "votes": votes, "columns": columns, "val": val, "targets": [draw(st.integers(0, 1)) for _ in val],
        "max_iter": draw(st.integers(1, 30)), "tol": draw(st.sampled_from([1e-9, 1e-6, 1e-2])),
    }  # fmt: skip


# Feature: json-schema-inference, Property 36: Label model and LF statistics are well-formed
@given(case=cases())
def test_label_model_and_lf_statistics_are_well_formed(case: dict[str, Any]) -> None:
    votes, columns, val, targets = case["votes"], case["columns"], case["val"], case["targets"]
    matrix = np.array(votes, dtype=np.int64).reshape(len(votes), columns)
    silent = [row for row, held in enumerate(votes) if all(vote == ABSTAIN for vote in held)]
    event(f"rows without a vote: {min(len(silent), 2)}")

    # The posteriors: probabilities that sum to 1, and none where every function abstains.
    model = DawidSkene(case["max_iter"], case["tol"]).fit(matrix, 2)
    posteriors = model.predict_proba(matrix)
    assert posteriors.shape == (len(votes), 2) and 1 <= model.n_iter <= case["max_iter"]
    for row, held in enumerate(posteriors.tolist()):
        if row in silent:
            assert all(np.isnan(value) for value in held)
        else:
            assert all(0.0 <= value <= 1.0 for value in held) and abs(sum(held) - 1.0) <= 1e-9  # noqa: PLR2004
    assert all(0.0 <= accuracy <= 1.0 for accuracy in model.accuracies().tolist()) and len(model.accuracies()) == columns
    assert DawidSkene(case["max_iter"], case["tol"]).fit(matrix, 2) == model  # nothing in the fit is drawn

    # The weak examples: of rows with a label and one most probable class, at its probability.
    functions = stubs(columns)
    features = np.zeros((len(votes), len(NAMES)), dtype=np.float64)
    features[:, :columns] = matrix
    labeled = weak_labels(KIND, features, functions, {}, case["max_iter"], case["tol"])
    assert labeled.votes.tolist() == matrix.tolist() and labeled.model == model
    expected = [row for row, held in enumerate(posteriors.tolist()) if row not in silent and held[0] != held[1]]
    assert labeled.rows.tolist() == expected and not set(labeled.rows.tolist()) & set(silent)
    assert labeled.targets.tolist() == [int(posteriors[row][1] > posteriors[row][0]) for row in expected]
    assert labeled.weights.tolist() == [max(posteriors[row].tolist()) for row in expected]
    event("weak examples" if expected else "no weak example")

    # The statistics, against their definitions.
    found = labeling_statistics(functions, matrix if votes else None, model.accuracies().tolist() if votes else None, np.array(val).reshape(len(val), columns), np.array(targets))
    assert [entry["id"] for entry in found] == [function.id for function in functions]
    for column, entry in enumerate(found):
        voted = [held for held in votes if held[column] != ABSTAIN]
        differing = [held for held in voted if any(other not in (ABSTAIN, held[column]) for at, other in enumerate(held) if at != column)]
        checked = [(held[column], target) for held, target in zip(val, targets, strict=True) if held[column] != ABSTAIN]
        assert entry["coverage"] == share(len(voted), len(votes))
        assert entry["conflict"] == share(len(differing), len(voted))
        assert entry["measured_acc"] == share(sum(1 for vote, target in checked if vote == target), len(checked))
        assert entry["est_acc"] == (model.accuracies().tolist()[column] if votes else None)
        assert all(entry[name] is None or 0.0 <= entry[name] <= 1.0 for name in ("coverage", "conflict", "est_acc", "measured_acc"))
