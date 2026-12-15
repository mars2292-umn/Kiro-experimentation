"""Worker pool helpers: fixed chunks, ordered results, one thread per unit, stage errors (task 10.2)."""

from __future__ import annotations

import math
import os
import pickle

import numpy  # noqa: F401  (loads the shared library the stand-in pool below attaches to)
import pytest
from threadpoolctl import LibController, register, threadpool_info

from jsinfer.core.workers import StageError, chunks, run_chunks, single_threaded, stopwatch

WORKER_COUNTS = [1, 2, 4]


class _StandInPool(LibController):
    """A thread pool threadpoolctl can see on every platform.

    numpy's BLAS is not always one threadpoolctl controls (Accelerate on
    macOS is not), and then a test of the limit would pass with nothing to
    limit. This controller attaches to numpy's extension module, which is
    always loaded, and keeps its "thread count" in a class attribute. It is
    registered when this module is imported, which in a worker process
    happens while the unit's function is unpickled, before the unit runs.
    """

    user_api = "stand-in"
    internal_api = "stand-in"
    filename_prefixes = ("_multiarray_umath",)
    threads = 8

    def get_num_threads(self) -> int:
        return _StandInPool.threads

    def set_num_threads(self, num_threads: int) -> None:
        _StandInPool.threads = num_threads

    def get_version(self) -> None:
        return None

    def set_additional_attributes(self) -> None:
        pass


register(_StandInPool)


def _stand_in_threads() -> int:
    counts = [pool["num_threads"] for pool in threadpool_info() if pool["user_api"] == "stand-in"]
    assert len(counts) == 1, "the stand-in pool is not visible to threadpoolctl"
    return counts[0]


# Unit functions are module-level so that loky can send them to a worker.


def _float_sum(unit: range) -> float:
    return math.fsum(0.1 * i for i in unit)


def _count_multiples_of_three(unit: range) -> int:
    return sum(1 for i in unit if i % 3 == 0)


def _first_index(unit: range) -> int:
    return unit.start


def _pid(unit: range) -> int:
    return os.getpid()


def _threads_and_pool_sizes(unit: range) -> tuple[int, list[int]]:
    return _stand_in_threads(), [pool["num_threads"] for pool in threadpool_info()]


def _fail_without_a_message(unit: range) -> int:
    raise KeyError


def _fail_on_chunk_from_128(unit: range) -> int:
    if unit.start == 128:
        raise ValueError("unit starting at 128 is bad")
    return len(unit)


# chunks


def test_chunks_cover_every_index_once_in_order() -> None:
    units = chunks(1000, 64)
    assert [i for unit in units for i in unit] == list(range(1000))


def test_chunks_have_the_fixed_size_except_a_shorter_last_one() -> None:
    units = chunks(1000, 64)
    assert [len(unit) for unit in units] == [64] * 15 + [40]


def test_chunks_of_an_exact_multiple_have_no_short_tail() -> None:
    assert chunks(6, 3) == [range(0, 3), range(3, 6)]


def test_chunks_of_nothing_is_empty() -> None:
    assert chunks(0, 64) == []


def test_a_chunk_size_larger_than_the_data_gives_one_chunk() -> None:
    assert chunks(5, 64) == [range(0, 5)]


@pytest.mark.parametrize("chunk_size", [0, -1, 2.0, True])
def test_chunks_reject_a_chunk_size_that_is_not_a_positive_integer(chunk_size: object) -> None:
    with pytest.raises(ValueError, match="chunk_size"):
        chunks(10, chunk_size)  # type: ignore[arg-type]


@pytest.mark.parametrize("n_items", [-1, 1.5, True])
def test_chunks_reject_an_item_count_that_is_not_a_non_negative_integer(n_items: object) -> None:
    with pytest.raises(ValueError, match="n_items"):
        chunks(n_items, 4)  # type: ignore[arg-type]


# run_chunks: same results whatever the worker count


def test_results_are_identical_for_worker_counts_1_2_and_4() -> None:
    units = chunks(1000, 64)
    expected = [_float_sum(unit) for unit in units]
    for workers in WORKER_COUNTS:
        results = run_chunks(_float_sum, units, workers, "Flatten")
        # Bit-for-bit: == on floats would also accept 0.0 for -0.0.
        assert [r.hex() for r in results] == [e.hex() for e in expected], workers


def test_exact_reductions_are_identical_for_worker_counts_1_2_and_4() -> None:
    units = chunks(1000, 64)
    totals = set()
    counts = set()
    for workers in WORKER_COUNTS:
        totals.add(math.fsum(run_chunks(_float_sum, units, workers, "Flatten")).hex())
        counts.add(sum(run_chunks(_count_multiples_of_three, units, workers, "Flatten")))
    assert len(totals) == 1
    assert counts == {334}


@pytest.mark.parametrize("workers", WORKER_COUNTS)
def test_results_come_back_in_submission_order(workers: int) -> None:
    units = chunks(200, 7)
    assert run_chunks(_first_index, units, workers, "Flatten") == [unit.start for unit in units]


@pytest.mark.parametrize("workers", WORKER_COUNTS)
def test_units_given_as_a_generator_are_all_run(workers: int) -> None:
    units = chunks(20, 5)
    assert run_chunks(_first_index, (unit for unit in units), workers, "Flatten") == [0, 5, 10, 15]


@pytest.mark.parametrize("workers", WORKER_COUNTS)
def test_no_units_gives_no_results(workers: int) -> None:
    assert run_chunks(_first_index, [], workers, "Flatten") == []


# run_chunks: where the units run


def test_one_worker_runs_every_unit_in_the_calling_process() -> None:
    assert set(run_chunks(_pid, chunks(40, 5), 1, "Flatten")) == {os.getpid()}


@pytest.mark.parametrize("workers", [2, 4])
def test_several_workers_use_at_most_that_many_other_processes(workers: int) -> None:
    pids = set(run_chunks(_pid, chunks(160, 5), workers, "Flatten"))
    assert os.getpid() not in pids
    assert 1 <= len(pids) <= workers


@pytest.mark.parametrize("workers", [0, -1, 1.0, True])
def test_a_worker_count_that_is_not_a_positive_integer_is_rejected(workers: object) -> None:
    with pytest.raises(ValueError, match="workers"):
        run_chunks(_first_index, chunks(4, 2), workers, "Flatten")  # type: ignore[arg-type]


# single_threaded


def test_single_threaded_limits_the_pool_inside_the_block_and_restores_it_after() -> None:
    before = _stand_in_threads()
    assert before > 1
    with single_threaded():
        assert _stand_in_threads() == 1
    assert _stand_in_threads() == before


def test_single_threaded_restores_the_pool_when_the_block_raises() -> None:
    before = _stand_in_threads()
    with pytest.raises(KeyError):
        with single_threaded():
            raise KeyError("x")
    assert _stand_in_threads() == before


@pytest.mark.parametrize("workers", WORKER_COUNTS)
def test_every_unit_sees_one_thread_whatever_the_worker_count(workers: int) -> None:
    before = _stand_in_threads()
    results = run_chunks(_threads_and_pool_sizes, chunks(40, 5), workers, "Flatten")
    assert len(results) == 8
    for stand_in, every_pool in results:
        assert stand_in == 1
        assert every_pool and all(size == 1 for size in every_pool)
    # The calling process gets its pools back, also when it ran the units itself.
    assert _stand_in_threads() == before


# errors


@pytest.mark.parametrize("workers", WORKER_COUNTS)
def test_a_failing_unit_surfaces_with_its_stage_name(workers: int) -> None:
    with pytest.raises(StageError) as raised:
        run_chunks(_fail_on_chunk_from_128, chunks(1000, 64), workers, "Flatten")
    error = raised.value
    assert error.stage == "Flatten"
    assert str(error) == "Flatten: ValueError: unit starting at 128 is bad"
    assert isinstance(error.__cause__, ValueError)
    assert error.cause is error.__cause__


def test_the_stage_name_in_the_error_is_the_one_the_caller_passed() -> None:
    with pytest.raises(StageError) as raised:
        run_chunks(_fail_on_chunk_from_128, chunks(1000, 64), 1, "Soundness")
    assert raised.value.stage == "Soundness"


@pytest.mark.parametrize("workers", [1, 2])
def test_an_error_without_a_message_is_reported_by_stage_and_type_only(workers: int) -> None:
    with pytest.raises(StageError) as raised:
        run_chunks(_fail_without_a_message, chunks(4, 2), workers, "Flatten")
    assert str(raised.value) == "Flatten: KeyError"
    assert isinstance(raised.value.cause, KeyError)


def test_a_bad_worker_count_is_not_reported_as_a_stage_failure() -> None:
    with pytest.raises(ValueError) as raised:
        run_chunks(_first_index, chunks(4, 2), 0, "Flatten")
    assert not isinstance(raised.value, StageError)


def test_a_failure_leaves_the_calling_process_pools_as_they_were() -> None:
    before = _stand_in_threads()
    with pytest.raises(StageError):
        run_chunks(_fail_on_chunk_from_128, chunks(1000, 64), 1, "Flatten")
    assert _stand_in_threads() == before


def test_a_stage_error_survives_pickling_with_its_stage_and_cause() -> None:
    error = pickle.loads(pickle.dumps(StageError("Flatten", ValueError("bad"))))
    assert error.stage == "Flatten"
    assert str(error) == "Flatten: ValueError: bad"


def test_a_stopwatch_runs_during_its_block_and_stands_still_after_it() -> None:
    with stopwatch() as watch:
        first = watch.seconds
        second = watch.seconds
    assert 0 <= first <= second <= watch.seconds == watch.seconds
    with pytest.raises(KeyError), stopwatch() as failed:
        raise KeyError
    assert failed.seconds == failed.seconds >= 0
