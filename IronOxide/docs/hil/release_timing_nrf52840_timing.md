# HIL release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 3660 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:b9bfb234aaf25e76b69b58d38117bf1005833613017c6091876b7eff50184900

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.7 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 36599 of 36600 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x20000, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 0 at the end |
| loop iterations (R34.9, R35.4) | pass | 8 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 3 below the bound with the justification recorded, 0 below without one, 4 never completed in this configuration, 1 not observed |
| target run | pass | RSK-OK after 3673 s (operating duration 3660 s) |
| compare arms (HW-12, ASM-19) | pass | 4920275 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (101 below 4 ticks, 263 below 8, 517 below 16); 206150 pended by software, the instant reached |
| release timing (R9.10) | pass | 823330 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 10373 cycles (162.1 µs) against J_rel 12500 cycles |
| Kernel events | pass | 54 events mirrored (54 held, 0 of them the post-detach reboot's): overrun of Task 2: 7, deadline_miss of Task 0: 1, deadline_miss of Task 2: 19, release_overlap of Task 2: 19, mit_violation of Task 2: 7, debugger of Task none: 1; the trace froze at event 53 (deadline_miss of Task 0 at 409780.024 ms); the deliberate overload case: 1 deadline miss(es) of Task 0 (control) after the injected late Job of Task 2 (sensor), whose 12 ms Critical_Section then blocks control for nearly its 10 ms deadline; the trace and the mirror stop at the first, so the events after it are not judged by this step |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 13 wraps in the run; the trace's last tick carries high word 1 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch; the ring is frozen at event 53 and holds the entries leading to it |
| dispatch deferrals (5.8a) | pass | 2 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 2 actions recorded (2 held, 2 of them deferrals: vectors 0x28) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 22272 cycles (348.0 µs) over 172370520 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 6890 cycles (107.7 µs) over 174175942 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 203333 stimulus pulses answered (target counted 203333; 204057 rises and 203334 response edges in the capture); latency 100 to 12670 µs, median 2490 µs, 0 later than 15 ms; Δ_stamp observed 6856 cycles (107.1 µs) against the exported bound 8000 cycles; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 72.9 % of the run, the Kernel 61.7 % over 48754765 entries; runs per Task [368779, 122058, 648170, 107409, 204252, 147392, 36934] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 24677 cycles (0.386 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 24320 cycles (0.380 ms at 100000 samples/s; 368779 runs for 366000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:405 | 10_000_000 | 819 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:443 | 50_000_000 | 2218 | unreachable: the injected late Job's 38 ms by the time base; the 50,000,000-iteration guard is the PR-16 backstop |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:216 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:424 | 10_000_000 | 206 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 365999 | 10373 / 162.1 | 3745 | 2^12:319231 2^13:46756 2^14:12 |
| 2 | 182834 | 10373 / 162.1 | 3713 | 2^12:162090 2^13:20732 2^14:12 |
| 3 | 91499 | 10373 / 162.1 | 3859 | 2^12:72067 2^13:19424 2^14:8 |
| 5 | 146399 | 8088 / 126.4 | 3830 | 2^12:109507 2^13:36892 |
| 6 | 36599 | 8088 / 126.4 | 4161 | 2^12:17839 2^13:18760 |

Releases recorded: 823330; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 366000 | 10.151 | 0 | 0 | 0 |
| 1 | 121999 | 0.642 | 0 | 0 | 0 |
| 2 | 182835 | 54.676 | 0 | 0 | 0 |
| 3 | 91500 | 7.399 | 0 | 0 | 0 |
| 4 | 203333 | 12.682 | 203334 | 2257 | 2015 |
| 5 | 146400 | 11.569 | 0 | 0 | 0 |
| 6 | 36600 | 97.129 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 366000 | 24677 / 0.386 (min 10477, mean 13401) | 0 above the Budget; 2^14:313009 2^15:52991 |
| Task 1 entry | 121999 | 18208 / 0.284 (min 3543, mean 3663) | 0 above the Budget; 2^12:121113 2^13:877 2^14:8 2^15:1 |
| Task 2 entry | 182835 | 2934974 / 45.859 (min 785249, mean 791083) | 165 above the Budget; 2^15:182835 |
| Task 3 entry | 91500 | 205698 / 3.214 (min 186910, mean 196298) | 0 above the Budget; 2^15:91500 |
| Task 4 entry | 203333 | 18912 / 0.295 (min 3567, mean 4016) | 0 above the Budget; 2^12:188155 2^13:14516 2^14:613 2^15:49 |
| Task 5 entry | 146400 | 20741 / 0.324 (min 7061, mean 7407) | 0 above the Budget; 2^13:140008 2^14:6380 2^15:12 |
| Task 6 entry | 36600 | 27992 / 0.437 (min 8293, mean 8518) | 0 above the Budget; 2^14:36576 2^15:24 |
| Task 0 on Resource 0 | 366000 | 8468 / 0.132 | |
| Task 0 on Resource 1 | 366000 | 8171 / 0.128 | |
| Task 2 on Resource 0 | 182835 | 777061 / 12.142 | |
| Task 2 on Resource 1 | 365670 | 6667 / 0.104 | |
| Task 5 on Resource 2 | 146400 | 10495 / 0.164 | |
| Task 6 on Resource 2 | 36600 | 5963 / 0.093 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 1148672 | 3177 / 49.64 | 2916 |
| timer | 1040251 | 4334 / 67.72 | 3024 |
| intake | 203334 | 2395 / 37.42 | 2156 |
| lock | 1463505 | 460 / 7.19 | 435 |
| unlock | 1463505 | 1818 / 28.41 | 1533 |
| job_end | 1148667 | 2133 / 33.33 | 1760 |
| now | 167549401 | 236 / 3.69 | 236 |
| raise | 122000 | 2000 / 31.25 | 1867 |
| dma | 36608 | 736 / 11.50 | 497 |
| epilogue | 1148667 | 1272 / 19.88 | 745 |
| enforce | 165 | 3150 / 49.22 | 3036 |
| view | 1632070 | 327 / 5.11 | 289 |

Entries that interrupted an executing Job: Task 0: 181753, Task 1: 905, Task 2: 1090192, Task 3: 49582, Task 4: 16175, Task 5: 7519, Task 6: 1844

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer), 8862 cycles; Task 1: 4 (dispatch, timer, intake), 12058 cycles; Task 2: 33 (dispatch, timer, intake), 97820 cycles; Task 3: 4 (dispatch, timer, intake), 11106 cycles; Task 4: 4 (dispatch, timer), 12425 cycles; Task 5: 4 (dispatch, timer, intake), 12435 cycles; Task 6: 6 (dispatch, timer), 18647 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 3659940.000 ms, 3416 cycles
- Task 2 at 3659940.000 ms, 3416 cycles
- Task 0 at 3659950.000 ms, 4056 cycles
- Task 5 at 3659950.000 ms, 4056 cycles
- Task 0 at 3659960.000 ms, 3680 cycles
- Task 2 at 3659960.000 ms, 3680 cycles
- Task 3 at 3659960.000 ms, 3680 cycles
- Task 0 at 3659970.000 ms, 3832 cycles
- Task 5 at 3659975.000 ms, 3468 cycles
- Task 0 at 3659980.000 ms, 3420 cycles
- Task 2 at 3659980.000 ms, 3420 cycles
- Task 0 at 3659990.000 ms, 3544 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 172370520 of them, the longest 22272 cycles (348.0 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 168641202 |
| 1024 to 2047 (16.0 to 32.0 µs) | 1241250 |
| 2048 to 4095 (32.0 to 64.0 µs) | 948499 |
| 4096 to 8191 (64.0 to 128.0 µs) | 1135190 |
| 8192 to 16383 (128.0 to 256.0 µs) | 404134 |
| 16384 to 32767 (256.0 to 512.0 µs) | 245 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 984485 | 22272 / 348.0 |
| timer | 919613 | 21728 / 339.5 |
| job_end | 170015849 | 5691 / 88.9 |
| epilogue | 450573 | 4254 / 66.5 |

The longest one's 6 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | job_end, an unwind follows, exception 41 pending | 0 | 2692 | 2692 / 42.1 | 0 / 0.0 |
| 2 | epilogue, exception 41 pending | 2886 | 4387 | 1501 / 23.5 | 194 / 3.0 |
| 3 | dispatch, started a Job, exception 24 pending | 4673 | 8225 | 3552 / 55.5 | 286 / 4.5 |
| 4 | timer, exception 24 pending | 8501 | 12069 | 3568 / 55.8 | 276 / 4.3 |
| 5 | timer, exception 36 pending | 12362 | 18393 | 6031 / 94.2 | 293 / 4.6 |
| 6 | dispatch, started a Job | 18686 | 22272 | 3586 / 56.0 | 293 / 4.6 |

Rust halves 20930 cycles (327.0 µs), between them 1342 cycles (21.0 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 174175942 of them, the longest 6890 cycles (107.7 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3734 / 58.3 |
| timer | 6890 / 107.7 |
| job_end | 2339 / 36.5 |
| epilogue | 4501 / 70.3 |

## The Kernel's events

54 events mirrored (54 held, 0 of them the post-detach reboot's): overrun of Task 2: 7, deadline_miss of Task 0: 1, deadline_miss of Task 2: 19, release_overlap of Task 2: 19, mit_violation of Task 2: 7, debugger of Task none: 1; the trace froze at event 53 (deadline_miss of Task 0 at 409780.024 ms)

| Seq | Instant (ms) | Kind | Task | Partition | Detail |
|---|---|---|---|---|---|
| 53 | 409780.024 | deadline_miss | 0 | 0 | 0x0 |

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 7209879 | 368779 | 0.380 |
| 1 | 545963 | 122058 | 0.190 |
| 2 | 228278724 | 648170 | 12.320 |
| 3 | 28013467 | 107409 | 3.140 |
| 4 | 985368 | 204252 | 0.190 |
| 5 | 1470411 | 147392 | 0.270 |
| 6 | 428124 | 36934 | 0.340 |
| none | 99063551 | 665258 | 7.220 |

## Commands

    probe-rs download --chip nRF52840_xxAA --probe 1366:1061:001050279833 --disable-progressbars /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/thumbv7em-none-eabihf/release/hil-stimulus
    probe-rs reset --chip nRF52840_xxAA --probe 1366:1061:001050279833
    sigrok-cli -d fx2lafw -c samplerate=100000 --time 3752000 -O binary -o /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/release-timing/nrf52840_timing/run/capture.bin
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/release-timing/nrf52840_timing/thumbv7em-none-eabihf/release/p1-demo

## Target console

```

RSK-SAFE-STATE
control=366000
sensor=182835
log=91500
pulse=203333
echo=121999
blocked_releases=182959
filter=146400
filter_state_bits=1120403452
sampler=36600
dma_ok=36600
loop:part0:spin_ms:spin=0
loop:part0:sensor:hold=819
loop:part0:sensor:late=2218
loop:part1:spin_ms:spin=0
loop:part1:log:busy=206
loop:part2:filter:hold=0
loop:part2:spin_ms:spin=0
dma_end=36599
dma_after_stop=0
spim0_enable=7
spim0_shorts=131072
spim0_rxd_maxcnt=64
spim0_txd_maxcnt=64
spim0_events_end=1
spim0_events_stopped=0
first_memmanage_cfsr=0
first_memmanage_mmfar=0
events=32
event=10
  task=255
  at_ms=3660000
  detail=0
  prs_lo=0
  prs_hi=0
event=18
  task=255
  at_ms=3660000
  detail=0
  prs_lo=0
  prs_hi=0
expected_control=366000
expected_sensor=182835
expected_late_jobs=165
late_events_seen=30
overload_misses=0
RSK-OK
Firmware exited successfully
     Finished in 8.88s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_timing.json, with docs/hil/kernel_timing_nrf52840_cycles.json, docs/hil/kernel_timing_nrf52840_cycles_fpu.json): exit 2. 

Not judged, as the configuration intends: [R28.4] the WCET of Task `part0.echo` (22760 cycles) exceeds its Budget (19200 cycles) (the injected overruns of the release-timing configuration, Verification_Plan 11.6; the schedulability claim is the plain and stress configurations' of 11.14).
