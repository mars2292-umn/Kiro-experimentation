# HIL release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 3660 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:5a1f0fecad50ee20318048ce2b01543cb871e00096e30e40f494d4fb6686bcb6

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.4 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 36599 of 36600 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x20000, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 0 at the end |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 3 below the bound with the justification recorded, 0 below without one, 4 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 3673 s (operating duration 3660 s) |
| compare arms (HW-12, ASM-19) | pass | 4835881 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (123 below 4 ticks, 238 below 8, 440 below 16); 44319 pended by software, the instant reached |
| release timing (R9.10) | pass | 823330 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 8866 cycles (138.5 µs) against J_rel 12500 cycles |
| Kernel events | pass | 1219 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 2: 69, deadline_miss of Task 2: 185, release_overlap of Task 2: 186, mit_violation of Task 2: 70, operating_end of Task none: 1, safe_state of Task none: 1; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 13 wraps in the run; the trace's last tick carries high word 13 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 0 actions recorded (0 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 23047 cycles (360.1 µs) over 156397101 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 6980 cycles (109.1 µs) over 157993399 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 203333 stimulus pulses answered (target counted 203333; 204035 rises and 203334 response edges in the capture); latency 100 to 12640 µs, median 2450 µs, 0 later than 15 ms; Δ_stamp observed 7052 cycles (110.2 µs) against the exported bound 8000 cycles; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 72.9 % of the run, the Kernel 61.0 % over 51324774 entries; runs per Task [368821, 122054, 647730, 107473, 203993, 147466, 36985] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 22392 cycles (0.350 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 21120 cycles (0.330 ms at 100000 samples/s; 368821 runs for 366000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:405 | 10_000_000 | 740 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:443 | 50_000_000 | 1988 | unreachable: the injected late Job's 38 ms by the time base; the 50,000,000-iteration guard is the PR-16 backstop |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:-` | apps/p1-demo/part1/src/lib.rs:205 | 4_000_000 | - | not observed |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:236 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:444 | 10_000_000 | 186 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 365999 | 8866 / 138.5 | 3883 | 2^12:270476 2^13:95512 2^14:11 |
| 2 | 182834 | 8866 / 138.5 | 3823 | 2^12:149267 2^13:33556 2^14:11 |
| 3 | 91499 | 8474 / 132.4 | 3962 | 2^12:72140 2^13:19356 2^14:3 |
| 5 | 146399 | 8162 / 127.5 | 3943 | 2^12:85615 2^13:60784 |
| 6 | 36599 | 8162 / 127.5 | 4262 | 2^12:4856 2^13:31743 |

Releases recorded: 823330; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 366000 | 9.970 | 0 | 0 | 0 |
| 1 | 121999 | 0.309 | 0 | 0 | 0 |
| 2 | 182835 | 54.696 | 0 | 0 | 0 |
| 3 | 91500 | 7.400 | 0 | 0 | 0 |
| 4 | 203333 | 12.641 | 203334 | 2309 | 2072 |
| 5 | 146400 | 11.576 | 0 | 0 | 0 |
| 6 | 36600 | 96.994 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 366000 | 22392 / 0.350 (min 11034, mean 12475) | 0 above the Budget; 2^14:361400 2^15:4600 |
| Task 1 entry | 121999 | 7884 / 0.123 (min 3684, mean 3802) | 0 above the Budget; 2^12:121001 2^13:998 |
| Task 2 entry | 182835 | 2936538 / 45.883 (min 786106, mean 792202) | 165 above the Budget; 2^15:182835 |
| Task 3 entry | 91500 | 206858 / 3.232 (min 186698, mean 196676) | 0 above the Budget; 2^15:91500 |
| Task 4 entry | 203333 | 15619 / 0.244 (min 3710, mean 3891) | 0 above the Budget; 2^12:202286 2^13:516 2^14:531 |
| Task 5 entry | 146400 | 21004 / 0.328 (min 7418, mean 7638) | 0 above the Budget; 2^13:144252 2^14:2122 2^15:26 |
| Task 6 entry | 36600 | 26685 / 0.417 (min 8770, mean 8903) | 0 above the Budget; 2^14:36572 2^15:28 |
| Task 0 on Resource 0 | 366000 | 8632 / 0.135 | |
| Task 0 on Resource 1 | 366000 | 8193 / 0.128 | |
| Task 2 on Resource 0 | 182835 | 774662 / 12.104 | |
| Task 2 on Resource 1 | 365670 | 8230 / 0.129 | |
| Task 5 on Resource 2 | 146400 | 12847 / 0.201 | |
| Task 6 on Resource 2 | 36600 | 16184 / 0.253 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 1148672 | 3193 / 49.89 | 2998 |
| timer | 794026 | 4403 / 68.80 | 3151 |
| intake | 203334 | 2441 / 38.14 | 2206 |
| lock | 1463505 | 535 / 8.36 | 514 |
| unlock | 1463505 | 1864 / 29.12 | 1588 |
| job_end | 1148667 | 2167 / 33.86 | 1824 |
| now | 151613083 | 293 / 4.58 | 289 |
| raise | 122000 | 2037 / 31.83 | 1913 |
| dma | 36608 | 792 / 12.38 | 575 |
| epilogue | 1148667 | 1336 / 20.88 | 830 |
| enforce | 165 | 3335 / 52.11 | 3150 |
| view | 1631554 | 329 / 5.14 | 292 |

Entries that interrupted an executing Job: Task 0: 36747, Task 1: 998, Task 2: 1006263, Task 3: 49769, Task 4: 1755, Task 5: 3190, Task 6: 1051

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer, intake), 8398 cycles; Task 1: 1 (timer), 3084 cycles; Task 2: 33 (dispatch, timer, intake), 100936 cycles; Task 3: 4 (dispatch, timer, intake), 11540 cycles; Task 4: 3 (dispatch, timer), 9806 cycles; Task 5: 4 (dispatch, timer, intake), 12386 cycles; Task 6: 6 (dispatch, timer, intake), 18558 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 3659940.000 ms, 3540 cycles
- Task 2 at 3659940.000 ms, 3540 cycles
- Task 0 at 3659950.000 ms, 4030 cycles
- Task 5 at 3659950.000 ms, 4030 cycles
- Task 0 at 3659960.000 ms, 3804 cycles
- Task 2 at 3659960.000 ms, 3804 cycles
- Task 3 at 3659960.000 ms, 3804 cycles
- Task 0 at 3659970.000 ms, 3486 cycles
- Task 5 at 3659975.000 ms, 3710 cycles
- Task 0 at 3659980.000 ms, 3548 cycles
- Task 2 at 3659980.000 ms, 3548 cycles
- Task 0 at 3659990.000 ms, 4034 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 156397101 of them, the longest 23047 cycles (360.1 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 152736316 |
| 1024 to 2047 (16.0 to 32.0 µs) | 1183190 |
| 2048 to 4095 (32.0 to 64.0 µs) | 892008 |
| 4096 to 8191 (64.0 to 128.0 µs) | 1088832 |
| 8192 to 16383 (128.0 to 256.0 µs) | 496510 |
| 16384 to 32767 (256.0 to 512.0 µs) | 245 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 1140475 | 23047 / 360.1 |
| timer | 679507 | 15948 / 249.2 |
| job_end | 154124540 | 5835 / 91.2 |
| epilogue | 452579 | 7061 / 110.3 |

The longest one's 6 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | job_end, an unwind follows, exception 41 pending | 0 | 2679 | 2679 / 41.9 | 0 / 0.0 |
| 2 | epilogue, exception 41 pending | 2877 | 4472 | 1595 / 24.9 | 198 / 3.1 |
| 3 | dispatch, started a Job, exception 24 pending | 4754 | 8410 | 3656 / 57.1 | 282 / 4.4 |
| 4 | timer, exception 24 pending | 8686 | 14929 | 6243 / 97.5 | 276 / 4.3 |
| 5 | timer, exception 36 pending | 15222 | 19083 | 3861 / 60.3 | 293 / 4.6 |
| 6 | dispatch, started a Job | 19376 | 23047 | 3671 / 57.4 | 293 / 4.6 |

Rust halves 21705 cycles (339.1 µs), between them 1342 cycles (21.0 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 157993399 of them, the longest 6980 cycles (109.1 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3794 / 59.3 |
| timer | 6980 / 109.1 |
| job_end | 2359 / 36.9 |
| epilogue | 4584 / 71.6 |

## The Kernel's events

1219 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 2: 69, deadline_miss of Task 2: 185, release_overlap of Task 2: 186, mit_violation of Task 2: 70, operating_end of Task none: 1, safe_state of Task none: 1; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 6621354 | 368821 | 0.330 |
| 1 | 559312 | 122054 | 0.120 |
| 2 | 228664017 | 647730 | 12.340 |
| 3 | 28063243 | 107473 | 3.200 |
| 4 | 920567 | 203993 | 0.180 |
| 5 | 1506672 | 147466 | 0.240 |
| 6 | 447110 | 36985 | 0.290 |
| none | 99213485 | 665774 | 7.240 |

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
blocked_releases=182939
filter=146400
filter_state_bits=1120403452
sampler=36600
dma_ok=36600
loop:part0:spin_ms:spin=0
loop:part0:sensor:hold=740
loop:part0:sensor:late=1988
loop:part1:spin_ms:spin=0
loop:part1:log:busy=186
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
     Finished in 8.77s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_timing.json): exit 2. 

Not judged, as the configuration intends: [R28.4] the WCET of Task `part0.sensor` (3670673 cycles) exceeds its Budget (832000 cycles) (the injected overruns of the release-timing configuration, Verification_Plan 11.6; the schedulability claim is the plain and stress configurations' of 11.14).
