# HIL release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 3660 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:1e29f1ecbe89a79c3fb2adc86cb90f272abe68ffe09183e469e64b508c731afc

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.5 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 36599 of 36600 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x20000, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 0 at the end |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 3 below the bound with the justification recorded, 0 below without one, 4 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 3672 s (operating duration 3660 s) |
| compare arms (HW-12, ASM-19) | pass | 4836660 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (59 below 4 ticks, 159 below 8, 341 below 16); 43646 pended by software, the instant reached |
| release timing (R9.10) | pass | 823330 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 8871 cycles (138.6 µs) against J_rel 12500 cycles |
| Kernel events | pass | 98 events mirrored (98 held, 0 of them the post-detach reboot's): overrun of Task 2: 13, deadline_miss of Task 0: 1, deadline_miss of Task 2: 35, release_overlap of Task 2: 35, mit_violation of Task 2: 13, debugger of Task none: 1; the trace froze at event 97 (deadline_miss of Task 0 at 532780.013 ms); the deliberate overload case: 1 deadline miss(es) of Task 0 (control) after the injected late Job of Task 2 (sensor), whose 12 ms Critical_Section then blocks control for nearly its 10 ms deadline; the trace and the mirror stop at the first, so the events after it are not judged by this step |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 13 wraps in the run; the trace's last tick carries high word 1 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch; the ring is frozen at event 97 and holds the entries leading to it |
| dispatch deferrals (5.8a) | pass | 1 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 1 actions recorded (1 held, 1 of them deferrals: vectors 0x28) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 19629 cycles (306.7 µs) over 153460178 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 6941 cycles (108.5 µs) over 155071697 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 203333 stimulus pulses answered (target counted 203333; 203960 rises and 203334 response edges in the capture); latency 100 to 12630 µs, median 2450 µs, 0 later than 15 ms; Δ_stamp observed 6968 cycles (108.9 µs) against the exported bound 8000 cycles; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 72.9 % of the run, the Kernel 61.3 % over 50505808 entries; runs per Task [368800, 122048, 647908, 106897, 204160, 147448, 36951] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 22010 cycles (0.344 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 21120 cycles (0.330 ms at 100000 samples/s; 368800 runs for 366000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:409 | 10_000_000 | 726 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:447 | 50_000_000 | 1951 | unreachable: the injected late Job's 38 ms by the time base; the 50,000,000-iteration guard is the PR-16 backstop |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:-` | apps/p1-demo/part1/src/lib.rs:205 | 4_000_000 | - | not observed |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:236 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:444 | 10_000_000 | 182 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 365999 | 8871 / 138.6 | 3867 | 2^12:278577 2^13:87406 2^14:16 |
| 2 | 182834 | 8871 / 138.6 | 3773 | 2^12:158113 2^13:24706 2^14:15 |
| 3 | 91499 | 8871 / 138.6 | 3914 | 2^12:72037 2^13:19453 2^14:9 |
| 5 | 146399 | 8334 / 130.2 | 3974 | 2^12:84248 2^13:62147 2^14:4 |
| 6 | 36599 | 8334 / 130.2 | 4224 | 2^12:13923 2^13:22672 2^14:4 |

Releases recorded: 823330; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 366000 | 10.136 | 0 | 0 | 0 |
| 1 | 121999 | 0.565 | 0 | 0 | 0 |
| 2 | 182835 | 54.680 | 0 | 0 | 0 |
| 3 | 91500 | 7.465 | 0 | 0 | 0 |
| 4 | 203333 | 12.646 | 203334 | 2281 | 2043 |
| 5 | 146400 | 11.571 | 0 | 0 | 0 |
| 6 | 36600 | 96.999 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 366000 | 22010 / 0.344 (min 10932, mean 12389) | 0 above the Budget; 2^14:361480 2^15:4520 |
| Task 1 entry | 121999 | 12514 / 0.196 (min 3677, mean 3800) | 0 above the Budget; 2^12:121118 2^13:875 2^14:6 |
| Task 2 entry | 182835 | 2934166 / 45.846 (min 786048, mean 792404) | 165 above the Budget; 2^15:182835 |
| Task 3 entry | 91500 | 203587 / 3.181 (min 187127, mean 196270) | 0 above the Budget; 2^15:91500 |
| Task 4 entry | 203333 | 15654 / 0.245 (min 3698, mean 3896) | 0 above the Budget; 2^12:202117 2^13:525 2^14:691 |
| Task 5 entry | 146400 | 22075 / 0.345 (min 7362, mean 7598) | 0 above the Budget; 2^13:144227 2^14:2159 2^15:14 |
| Task 6 entry | 36600 | 25741 / 0.402 (min 8694, mean 8848) | 0 above the Budget; 2^14:36577 2^15:23 |
| Task 0 on Resource 0 | 366000 | 8647 / 0.135 | |
| Task 0 on Resource 1 | 366000 | 4739 / 0.074 | |
| Task 2 on Resource 0 | 182835 | 777127 / 12.143 | |
| Task 2 on Resource 1 | 365670 | 8150 / 0.127 | |
| Task 5 on Resource 2 | 146400 | 15118 / 0.236 | |
| Task 6 on Resource 2 | 36600 | 12820 / 0.200 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 1148670 | 3313 / 51.77 | 3047 |
| timer | 794132 | 4325 / 67.58 | 3089 |
| intake | 203334 | 2457 / 38.39 | 2212 |
| lock | 1463505 | 505 / 7.89 | 481 |
| unlock | 1463505 | 1831 / 28.61 | 1549 |
| job_end | 1148667 | 2133 / 33.33 | 1785 |
| now | 148691277 | 298 / 4.66 | 296 |
| raise | 122000 | 2014 / 31.47 | 1873 |
| dma | 36608 | 792 / 12.38 | 562 |
| epilogue | 1148667 | 1351 / 21.11 | 818 |
| enforce | 165 | 3229 / 50.45 | 3113 |
| view | 1631273 | 335 / 5.23 | 298 |

Entries that interrupted an executing Job: Task 0: 37673, Task 1: 887, Task 2: 1006622, Task 3: 49159, Task 4: 2088, Task 5: 3195, Task 6: 983

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 2 (timer), 6082 cycles; Task 1: 2 (dispatch, timer), 7306 cycles; Task 2: 32 (dispatch, timer, intake), 97204 cycles; Task 3: 4 (dispatch, timer, intake), 11577 cycles; Task 4: 3 (dispatch, timer), 9701 cycles; Task 5: 4 (dispatch, timer, intake), 12886 cycles; Task 6: 5 (dispatch, timer), 16450 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 3659940.000 ms, 3482 cycles
- Task 2 at 3659940.000 ms, 3482 cycles
- Task 0 at 3659950.000 ms, 4086 cycles
- Task 5 at 3659950.000 ms, 4086 cycles
- Task 0 at 3659960.000 ms, 3810 cycles
- Task 2 at 3659960.000 ms, 3810 cycles
- Task 3 at 3659960.000 ms, 3810 cycles
- Task 0 at 3659970.000 ms, 3910 cycles
- Task 5 at 3659975.000 ms, 3830 cycles
- Task 0 at 3659980.000 ms, 3482 cycles
- Task 2 at 3659980.000 ms, 3482 cycles
- Task 0 at 3659990.000 ms, 3370 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 153460178 of them, the longest 19629 cycles (306.7 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 149799495 |
| 1024 to 2047 (16.0 to 32.0 µs) | 1233332 |
| 2048 to 4095 (32.0 to 64.0 µs) | 820102 |
| 4096 to 8191 (64.0 to 128.0 µs) | 1113028 |
| 8192 to 16383 (128.0 to 256.0 µs) | 493942 |
| 16384 to 32767 (256.0 to 512.0 µs) | 279 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 1140277 | 19629 / 306.7 |
| timer | 678447 | 16094 / 251.5 |
| job_end | 151189433 | 6608 / 103.2 |
| epilogue | 452021 | 6875 / 107.4 |

The longest one's 5 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | timer, exception 22 pending | 0 | 3203 | 3203 / 50.0 | 0 / 0.0 |
| 2 | intake, exception 40 pending | 3494 | 6162 | 2668 / 41.7 | 291 / 4.5 |
| 3 | dispatch, started a Job, exception 24 pending | 6453 | 9944 | 3491 / 54.5 | 291 / 4.5 |
| 4 | timer, exception 36 pending | 10271 | 15571 | 5300 / 82.8 | 327 / 5.1 |
| 5 | dispatch, started a Job | 15870 | 19629 | 3759 / 58.7 | 299 / 4.7 |

Rust halves 18421 cycles (287.8 µs), between them 1208 cycles (18.9 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 155071697 of them, the longest 6941 cycles (108.5 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3944 / 61.6 |
| timer | 6941 / 108.5 |
| job_end | 2343 / 36.6 |
| epilogue | 4642 / 72.5 |

## The Kernel's events

98 events mirrored (98 held, 0 of them the post-detach reboot's): overrun of Task 2: 13, deadline_miss of Task 0: 1, deadline_miss of Task 2: 35, release_overlap of Task 2: 35, mit_violation of Task 2: 13, debugger of Task none: 1; the trace froze at event 97 (deadline_miss of Task 0 at 532780.013 ms)

| Seq | Instant (ms) | Kind | Task | Partition | Detail |
|---|---|---|---|---|---|
| 97 | 532780.013 | deadline_miss | 0 | 0 | 0x0 |

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 6597275 | 368800 | 0.330 |
| 1 | 567624 | 122048 | 0.170 |
| 2 | 228713758 | 647908 | 12.330 |
| 3 | 28007548 | 106897 | 3.160 |
| 4 | 936898 | 204160 | 0.180 |
| 5 | 1506999 | 147448 | 0.230 |
| 6 | 446319 | 36951 | 0.300 |
| none | 99218833 | 666055 | 7.240 |

## Commands

    probe-rs download --chip nRF52840_xxAA --probe 1366:1061:001050279833 --disable-progressbars /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/no-jump-tables/thumbv7em-none-eabihf/release/hil-stimulus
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
loop:part0:sensor:hold=726
loop:part0:sensor:late=1951
loop:part1:spin_ms:spin=0
loop:part1:log:busy=182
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
     Finished in 8.30s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_timing.json, with docs/hil/kernel_timing_nrf52840_response.json): exit 1. 

Not judged, as the configuration intends: [R28.4] the WCET of Task `part0.sensor` (3667708 cycles) exceeds its Budget (832000 cycles) (the injected overruns of the release-timing configuration, Verification_Plan 11.6; the schedulability claim is the plain and stress configurations' of 11.14).
