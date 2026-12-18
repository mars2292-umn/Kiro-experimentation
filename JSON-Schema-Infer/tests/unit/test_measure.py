"""The measured child-process runner (task 38.1)."""

from __future__ import annotations

import os
import sys
import threading
import time
from pathlib import Path

import psutil
import pytest

from jsinfer.bench import measure
from jsinfer.bench.measure import Measured, group_members, run_measured


def python(code: str) -> list[str]:
    return [sys.executable, "-c", code]


def gone(pid: int) -> bool:
    try:
        return psutil.Process(pid).status() == psutil.STATUS_ZOMBIE
    except psutil.NoSuchProcess:
        return True


def test_a_normal_exit_returns_the_output_and_the_time() -> None:
    found = run_measured(python("import sys, time; time.sleep(0.2); print('out'); print('err', file=sys.stderr)"), 30)
    assert isinstance(found, Measured) and found.status == 0 and not found.timed_out
    assert found.stdout == b"out\n" and found.stderr == b"err\n"
    assert 0.2 <= found.seconds < 10 and found.peak_rss_mb > 1


def test_a_non_zero_exit_keeps_the_status_and_the_error_output() -> None:
    found = run_measured(python("import sys; sys.stderr.write('it broke'); sys.exit(3)"), 30)
    assert (found.status, found.stdout, found.stderr, found.timed_out) == (3, b"", b"it broke", False)
    killed = run_measured(python("import os, signal; os.kill(os.getpid(), signal.SIGTERM)"), 30)
    assert killed.status == -15 and not killed.timed_out


def test_the_child_gets_the_directory_and_the_environment_and_no_input(tmp_path: Path) -> None:
    code = "import os, sys; print(os.getcwd()); print(os.environ.get('JSINFER_TEST')); print(repr(sys.stdin.read())); print(os.getsid(0) == os.getpid())"
    found = run_measured(python(code), 30, cwd=tmp_path, env={**os.environ, "JSINFER_TEST": "yes"})
    directory, variable, read, leads = found.stdout.decode().splitlines()
    assert Path(directory).resolve() == tmp_path.resolve() and (variable, read, leads) == ("yes", "''", "True")


GRANDCHILD = """
import subprocess, sys, time
child = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(120)"])
open(sys.argv[1], "w").write(str(child.pid))
print("started", flush=True)
time.sleep(float(sys.argv[2]))
"""


def test_a_run_past_the_limit_is_ended_with_everything_it_started(tmp_path: Path) -> None:
    note = tmp_path / "pid"
    begun = time.perf_counter()
    found = run_measured([*python(GRANDCHILD), str(note), "120"], 1.5)
    assert found.timed_out and found.status is None and found.stdout == b"started\n"
    assert 1.5 <= found.seconds < 10 and time.perf_counter() - begun < 30
    assert gone(int(note.read_text()))  # the grandchild is gone when the call returns


def test_what_a_run_that_returned_left_behind_is_ended_too(tmp_path: Path) -> None:
    note = tmp_path / "pid"
    found = run_measured([*python(GRANDCHILD), str(note), "0"], 30)
    assert found.status == 0 and not found.timed_out and found.seconds < 10
    assert gone(int(note.read_text()))


def test_the_group_of_an_ended_run_has_no_member(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    seen: list[int] = []
    end = measure._end_group
    monkeypatch.setattr(measure, "_end_group", lambda pgid: (seen.append(pgid), end(pgid))[1])
    run_measured([*python(GRANDCHILD), str(tmp_path / "pid"), "120"], 1.0)
    assert len(seen) == 1 and group_members(seen[0]) == [] and os.getpid() in group_members(os.getpgid(0))


def test_the_call_waits_until_the_group_is_empty(monkeypatch: pytest.MonkeyPatch) -> None:
    answers = [[11, 12], [12], []]
    asked: list[int] = []
    monkeypatch.setattr(measure, "group_members", lambda pgid: (asked.append(pgid), answers[len(asked) - 1])[1])
    monkeypatch.setattr(measure.os, "killpg", lambda pgid, sent: None)
    measure._end_group(4321)
    assert asked == [4321, 4321, 4321]


def test_processes_that_will_not_go_fail_the_call(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(measure, "group_members", lambda pgid: [77])
    monkeypatch.setattr(measure.os, "killpg", lambda pgid, sent: None)
    monkeypatch.setattr(measure, "KILL_WAIT_S", 0.05)
    with pytest.raises(RuntimeError, match=r"the processes \[77\] of an ended run are still running"):
        measure._end_group(4321)


def test_the_peak_memory_is_that_of_the_child_and_its_descendants() -> None:
    allocate = "import time; held = bytearray(150 * 1024 * 1024); held[::4096] = b'x' * len(held[::4096]); time.sleep(0.5)"
    alone = run_measured(python(allocate), 60)
    assert alone.status == 0 and 150 < alone.peak_rss_mb < 600
    below = run_measured(python(f"import subprocess, sys; subprocess.run([sys.executable, '-c', {allocate!r}], check=True)"), 60)
    assert below.status == 0 and below.peak_rss_mb > 150  # the memory of a grandchild is counted
    two = f"import subprocess, sys; subprocess.run([sys.executable, '-c', {allocate!r}], check=True)"
    deeper = run_measured(python(f"import subprocess, sys; subprocess.run([sys.executable, '-c', {two!r}], check=True)"), 60)
    assert deeper.status == 0 and deeper.peak_rss_mb > 150  # and that of a descendant further down
    assert run_measured(python("import time; time.sleep(0.3)"), 60).peak_rss_mb < 100


def test_runs_are_made_one_at_a_time() -> None:
    spans: list[tuple[float, float]] = []

    def one() -> None:
        begun = time.perf_counter()
        found = run_measured(python("import time; time.sleep(0.4)"), 30)
        spans.append((begun, found.seconds))

    threads = [threading.Thread(target=one) for _ in range(2)]
    begun = time.perf_counter()
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()
    assert time.perf_counter() - begun >= 0.8  # the second waited for the first
    assert all(0.4 <= seconds < 5 for _, seconds in spans)


def test_a_call_from_within_a_run_is_refused(monkeypatch: pytest.MonkeyPatch) -> None:
    inner: list[BaseException] = []
    run = measure._run

    def nested(*arguments: object) -> Measured:
        try:
            run_measured(python("pass"), 5)
        except RuntimeError as error:
            inner.append(error)
        return run(*arguments)  # type: ignore[arg-type]

    monkeypatch.setattr(measure, "_run", nested)
    assert run_measured(python("pass"), 30).status == 0
    assert len(inner) == 1 and "one at a time" in str(inner[0])
    monkeypatch.undo()
    assert run_measured(python("pass"), 30).status == 0  # the lock was given back


def test_a_command_that_cannot_be_started_raises_and_gives_the_lock_back(tmp_path: Path) -> None:
    with pytest.raises(OSError):
        run_measured([str(tmp_path / "no-such-program")], 5)
    assert run_measured(python("pass"), 30).status == 0
