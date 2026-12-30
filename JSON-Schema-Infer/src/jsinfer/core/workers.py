"""Worker pool helpers: fixed work units, ordered parallel runs, one thread per unit.

Stages that do independent per-chunk or per-Path work run it through this
module, so that the worker count changes how fast a run is and nothing else
(Requirements 27.5 and 29.4):

Work units
    ``chunks`` cuts ``n_items`` items into ranges of ``chunk_size``. The cut
    depends on the data and on the chunk-size Resource_Parameter only; the
    worker count is not an argument.

Ordered runs
    ``run_chunks`` runs one function over the units in at most ``workers``
    joblib (loky) processes and returns the results in the order the units
    were given, whichever unit finished first. With one worker the units run
    in the calling process. Callers reduce the results only with exact
    operations (integer counts, or ``math.fsum`` over the floats themselves),
    so a reduction over the ordered results is the same for every worker
    count.

One thread per unit
    Every unit runs under ``single_threaded``, with one worker too, so a unit
    sees one OpenMP and BLAS thread whatever the worker count. The limit
    reaches the pools of libraries already loaded when the unit starts, which
    is why the modules that define units import numpy and scikit-learn at
    import time and not inside the unit. It is process-wide while it holds,
    so it is not safe when several host threads run inference at once.

Errors
    An error raised by a unit, in a worker or in the calling process, is
    re-raised in the parent as a ``StageError`` that names the stage and
    keeps the original error as its cause.

Standard input
    ``reserved_stdin`` keeps a closed descriptor 0 occupied while a run has
    worker processes, so that no pipe of the pool lands on it.

Time
    ``stopwatch`` is the one way a module outside the allow-list of the
    static source rules learns how long something took.
"""

from __future__ import annotations

import os
import pickle
import threading
import time
from collections.abc import Callable, Iterable, Iterator
from contextlib import contextmanager
from typing import TypeVar

from joblib import Parallel, delayed
from threadpoolctl import threadpool_limits

from jsinfer.core.stdin import STDIN, occupy_stdin

U = TypeVar("U")
R = TypeVar("R")


class StageError(RuntimeError):
    """A unit of a stage failed; ``stage`` names the stage and ``__cause__`` is the unit's error."""

    def __init__(self, stage: str, cause: BaseException) -> None:
        super().__init__(stage, cause)
        self.stage = stage
        self.cause = cause

    def __str__(self) -> str:
        name = type(self.cause).__name__
        detail = str(self.cause)
        # An error raised without a message would leave a dangling ": ".
        return f"{self.stage}: {name}: {detail}" if detail else f"{self.stage}: {name}"


def _positive_int(name: str, value: int) -> None:
    # bool is an int to isinstance; True would otherwise pass as 1.
    if isinstance(value, bool) or not isinstance(value, int) or value < 1:
        raise ValueError(f"{name} must be an integer >= 1, got {value!r}")


def chunks(n_items: int, chunk_size: int) -> list[range]:
    """Cut the indices ``0..n_items-1`` into consecutive ranges of ``chunk_size``; the last may be shorter."""
    if isinstance(n_items, bool) or not isinstance(n_items, int) or n_items < 0:
        raise ValueError(f"n_items must be an integer >= 0, got {n_items!r}")
    _positive_int("chunk_size", chunk_size)
    return [
        range(start, min(start + chunk_size, n_items))
        for start in range(0, n_items, chunk_size)
    ]


class Stopwatch:
    """The wall-clock seconds since a ``stopwatch`` block was entered; fixed when the block ends."""

    def __init__(self) -> None:
        self._start = time.perf_counter()
        self._end: float | None = None

    @property
    def seconds(self) -> float:
        return (time.perf_counter() if self._end is None else self._end) - self._start

    def stop(self) -> None:
        self._end = time.perf_counter()


@contextmanager
def stopwatch() -> Iterator[Stopwatch]:
    """Time a block: ``with stopwatch() as watch: ...`` and then ``watch.seconds``, also when the block raised."""
    watch = Stopwatch()
    try:
        yield watch
    finally:
        watch.stop()


class _Reservation:
    """The state the concurrent users of ``reserved_stdin`` share."""

    def __init__(self) -> None:
        self.lock = threading.Lock()
        self.users = 0
        self.held: tuple[int, int] | None = None  # the file opened on descriptor 0, while this module holds it


_RESERVATION = _Reservation()


def _file_on_stdin() -> tuple[int, int] | None:
    try:
        found = os.fstat(STDIN)
    except OSError:
        return None
    return found.st_dev, found.st_ino


@contextmanager
def reserved_stdin() -> Iterator[None]:
    """Hold ``os.devnull`` on descriptor 0 for the block if the program runs without one (POSIX only).

    Otherwise the next pipe the process opens takes descriptor 0, and a worker process that inherits it dies when
    its interpreter starts. Concurrent blocks share one reservation, which the last of them closes. A descriptor 0
    the program opened is left alone, also one it opened in the meantime.
    """
    if os.name != "posix":
        yield
        return
    state = _RESERVATION
    with state.lock:
        state.users += 1
        if occupy_stdin():
            state.held = _file_on_stdin()
    try:
        yield
    finally:
        with state.lock:
            state.users -= 1
            if state.users == 0 and state.held is not None:
                if _file_on_stdin() == state.held:
                    os.close(STDIN)
                state.held = None


@contextmanager
def single_threaded() -> Iterator[None]:
    """Limit every OpenMP and BLAS pool threadpoolctl controls to one thread for the block."""
    with threadpool_limits(limits=1):
        yield


def _run_unit(fn: Callable[[U], R], unit: U) -> R:
    """Run one unit under the one-thread limit; module-level so a worker can unpickle it."""
    with single_threaded():
        return fn(unit)


class UnitError(RuntimeError):
    """A unit's error that cannot be sent back from its worker process as it is: its type name and its message."""

    def __init__(self, name: str, message: str) -> None:
        super().__init__(name, message)
        self.name, self.message = name, message

    def __str__(self) -> str:
        return f"{self.name}: {self.message}" if self.message else self.name


def _run_remote(fn: Callable[[U], R], unit: U) -> R:
    """``_run_unit`` in a worker process. An error that does not survive pickling would break the pool and hide
    itself behind the pool's own error, so it is raised as a ``UnitError`` that names it."""
    try:
        return _run_unit(fn, unit)
    except Exception as error:
        try:
            pickle.loads(pickle.dumps(error))  # noqa: S301 - the bytes were made on the line itself
        except Exception:  # noqa: BLE001 - whatever stops the round trip
            raise UnitError(type(error).__name__, str(error)) from None
        raise


def run_chunks(fn: Callable[[U], R], units: Iterable[U], workers: int, stage: str) -> list[R]:
    """Apply ``fn`` to each unit in at most ``workers`` processes; results come back in unit order.

    With ``workers == 1`` the units run in the calling process. ``fn`` and the
    units must be picklable otherwise. A unit's error is re-raised as a
    ``StageError`` naming ``stage``.
    """
    _positive_int("workers", workers)
    work = list(units)
    try:
        if workers == 1:
            return [_run_unit(fn, unit) for unit in work]
        # joblib returns a list in submission order, not completion order.
        return list(
            Parallel(n_jobs=workers, backend="loky")(delayed(_run_remote)(fn, unit) for unit in work)
        )
    except Exception as exc:
        raise StageError(stage, exc) from exc
