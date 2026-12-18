"""One system run in a child process, measured (Requirements 34.3, 34.7, 35.7).

``run_measured`` starts a command in a session of its own, waits for it, and
returns what it printed, its exit status, the wall-clock seconds from the
start until it returned, and the peak resident memory of the process and
everything it started.

- The seconds are those between the start of the child and its return, on
  the monotonic clock. This module is the only one under ``bench/`` that
  reads the clock.
- The memory is sampled: every ``SAMPLE_INTERVAL_S`` a thread sums the
  resident set sizes of the child and its descendants and keeps the
  greatest sum. A peak between two samples is not seen, and a child that
  ends before the first sample has a peak of 0.
- A run that takes longer than ``timeout_s`` is ended with its whole process
  group, and so is whatever a run that returned left behind, so that no
  process of one run is still at work during the next. The call returns
  only when no process of the group is left.
- Runs are made one at a time: a second thread waits for the first, and a
  call made from within a run is refused.

The child reads nothing from standard input. Its output goes to temporary
files, so a process it leaves behind cannot keep the call waiting on a pipe.
"""

from __future__ import annotations

import contextlib
import os
import signal
import subprocess
import tempfile
import threading
import time
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from typing import Final

import psutil

SAMPLE_INTERVAL_S: Final = 0.02
"""How often the resident memory of the process tree is read."""
KILL_WAIT_S: Final = 10.0
"""How long the processes of an ended run are given to disappear before the call fails."""
_MEGABYTE: Final = 1024 * 1024

_lock = threading.Lock()
_owner: int | None = None  # the thread that holds the lock


@dataclass(frozen=True)
class Measured:
    """What one child process did."""

    status: int | None
    """The exit status; negative for the signal that ended the process, and ``None`` for a run that was timed out."""
    stdout: bytes
    stderr: bytes
    seconds: float
    """Wall-clock time from the start until the process returned, or until the limit for a timeout."""
    peak_rss_mb: float
    timed_out: bool = False


class _Sampler(threading.Thread):
    """Keeps the greatest summed resident set size of a process and its descendants."""

    def __init__(self, pid: int) -> None:
        super().__init__(name="jsinfer-rss-sampler", daemon=True)
        self.peak = 0
        self._pid = pid
        self._done = threading.Event()

    def sample(self) -> None:
        total = 0
        try:
            root = psutil.Process(self._pid)
            members = [root, *root.children(recursive=True)]
        except psutil.Error:
            return
        for process in members:
            with contextlib.suppress(psutil.Error):
                total += process.memory_info().rss
        self.peak = max(self.peak, total)

    def run(self) -> None:
        while True:
            self.sample()
            if self._done.wait(SAMPLE_INTERVAL_S):
                return

    def stop(self) -> None:
        self._done.set()
        self.join()


def group_members(pgid: int) -> list[int]:
    """The processes of a process group that are still running; one that has ended and waits to be reaped is none."""
    found = []
    for process in psutil.process_iter():
        try:
            if os.getpgid(process.pid) == pgid and process.status() != psutil.STATUS_ZOMBIE:
                found.append(process.pid)
        except (psutil.Error, ProcessLookupError, PermissionError):
            continue
    return sorted(found)


def _end_group(pgid: int) -> None:
    """Kill every process of the group and return when none is left. ``RuntimeError`` when some will not go."""
    waited = 0.0
    while True:
        with contextlib.suppress(ProcessLookupError, PermissionError):
            os.killpg(pgid, signal.SIGKILL)
        left = group_members(pgid)
        if not left:
            return
        if waited >= KILL_WAIT_S:
            raise RuntimeError(f"the processes {left} of an ended run are still running")
        time.sleep(0.01)
        waited += 0.01


def run_measured(
    argv: Sequence[str], timeout_s: float, cwd: str | os.PathLike[str] | None = None, env: Mapping[str, str] | None = None
) -> Measured:
    """Run one command to its end or to the limit, and measure it. ``RuntimeError`` for a call from within a run."""
    global _owner  # noqa: PLW0603 - the one holder of the module's lock
    if _owner == threading.get_ident():
        raise RuntimeError("run_measured was called from within a measured run; runs are made one at a time")
    with _lock:
        _owner = threading.get_ident()
        try:
            return _run(list(argv), float(timeout_s), cwd, env)
        finally:
            _owner = None


def _run(argv: list[str], timeout_s: float, cwd: str | os.PathLike[str] | None, env: Mapping[str, str] | None) -> Measured:
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        started = time.perf_counter()
        child = subprocess.Popen(  # noqa: S603 - the caller's command, no shell
            argv, stdin=subprocess.DEVNULL, stdout=out, stderr=err, cwd=cwd, env=None if env is None else dict(env), start_new_session=True
        )
        sampler = _Sampler(child.pid)
        sampler.start()
        timed_out = False
        try:
            try:
                child.wait(timeout_s)
            except subprocess.TimeoutExpired:
                timed_out = True
            seconds = time.perf_counter() - started
        finally:
            # A session leader's process group has its id. Whatever is left of the run goes, also when the wait was broken off.
            sampler.stop()
            _end_group(child.pid)
            child.wait()
        out.seek(0)
        err.seek(0)
        return Measured(None if timed_out else child.returncode, out.read(), err.read(), seconds, sampler.peak / _MEGABYTE, timed_out)
