# HIL release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 3660 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:1e29f1ecbe89a79c3fb2adc86cb90f272abe68ffe09183e469e64b508c731afc

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.7 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 36599 of 36600 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x20000, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 0 at the end |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 3 below the bound with the justification recorded, 0 below without one, 4 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 3672 s (operating duration 3660 s) |
| compare arms (HW-12, ASM-19) | pass | 4836592 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (102 below 4 ticks, 234 below 8, 428 below 16); 43506 pended by software, the instant reached |
| release timing (R9.10) | pass | 823330 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 9107 cycles (142.3 µs) against J_rel 12500 cycles |
| Kernel events | pass | 1255 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 2: 66, deadline_miss of Task 2: 188, release_overlap of Task 2: 189, mit_violation of Task 2: 67, operating_end of Task none: 1, safe_state of Task none: 1; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 13 wraps in the run; the trace's last tick carries high word 13 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 1 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 1 actions recorded (1 held, 1 of them deferrals: vectors 0x28) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 21862 cycles (341.6 µs) over 153438286 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 6904 cycles (107.9 µs) over 155050327 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 203333 stimulus pulses answered (target counted 203333; 203982 rises and 203334 response edges in the capture); latency 100 to 12650 µs, median 2460 µs, 0 later than 15 ms; Δ_stamp observed 7048 cycles (110.1 µs) against the exported bound 8000 cycles; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 72.9 % of the run, the Kernel 61.3 % over 50500807 entries; runs per Task [368848, 122044, 647896, 107159, 204319, 147410, 36952] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 23534 cycles (0.368 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 22400 cycles (0.350 ms at 100000 samples/s; 368848 runs for 366000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:409 | 10_000_000 | 726 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:447 | 50_000_000 | 1947 | unreachable: the injected late Job's 38 ms by the time base; the 50,000,000-iteration guard is the PR-16 backstop |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:-` | apps/p1-demo/part1/src/lib.rs:205 | 4_000_000 | - | not observed |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:236 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:444 | 10_000_000 | 182 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 365999 | 9107 / 142.3 | 3919 | 2^12:255631 2^13:110353 2^14:15 |
| 2 | 182834 | 9107 / 142.3 | 3815 | 2^12:150985 2^13:31834 2^14:15 |
| 3 | 91499 | 9107 / 142.3 | 3957 | 2^12:71994 2^13:19495 2^14:10 |
| 5 | 146399 | 8482 / 132.5 | 4001 | 2^12:78313 2^13:68079 2^14:7 |
| 6 | 36599 | 8482 / 132.5 | 4265 | 2^12:6861 2^13:29731 2^14:7 |

Releases recorded: 823330; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 366000 | 10.033 | 0 | 0 | 0 |
| 1 | 121999 | 0.615 | 0 | 0 | 0 |
| 2 | 182835 | 54.731 | 0 | 0 | 0 |
| 3 | 91500 | 7.456 | 0 | 0 | 0 |
| 4 | 203333 | 12.655 | 203334 | 2281 | 2063 |
| 5 | 146400 | 11.600 | 0 | 0 | 0 |
| 6 | 36600 | 97.085 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 366000 | 23534 / 0.368 (min 11076, mean 12524) | 0 above the Budget; 2^14:361172 2^15:4828 |
| Task 1 entry | 121999 | 15242 / 0.238 (min 3725, mean 3845) | 0 above the Budget; 2^12:121046 2^13:945 2^14:8 |
| Task 2 entry | 182835 | 2935398 / 45.866 (min 786324, mean 792637) | 165 above the Budget; 2^15:182835 |
| Task 3 entry | 91500 | 203992 / 3.187 (min 187215, mean 196284) | 0 above the Budget; 2^15:91500 |
| Task 4 entry | 203333 | 17903 / 0.280 (min 3754, mean 3940) | 0 above the Budget; 2^12:202311 2^13:312 2^14:708 2^15:2 |
| Task 5 entry | 146400 | 20003 / 0.313 (min 7462, mean 7687) | 0 above the Budget; 2^13:144157 2^14:2225 2^15:18 |
| Task 6 entry | 36600 | 21941 / 0.343 (min 8830, mean 8959) | 0 above the Budget; 2^14:36576 2^15:24 |
| Task 0 on Resource 0 | 366000 | 12198 / 0.191 | |
| Task 0 on Resource 1 | 366000 | 8551 / 0.134 | |
| Task 2 on Resource 0 | 182835 | 775158 / 12.112 | |
| Task 2 on Resource 1 | 365670 | 4641 / 0.073 | |
| Task 5 on Resource 2 | 146400 | 9050 / 0.141 | |
| Task 6 on Resource 2 | 36600 | 6359 / 0.099 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 1148668 | 3286 / 51.34 | 3090 |
| timer | 793924 | 4381 / 68.45 | 3131 |
| intake | 203334 | 2457 / 38.39 | 2233 |
| lock | 1463505 | 521 / 8.14 | 502 |
| unlock | 1463505 | 1835 / 28.67 | 1570 |
| job_end | 1148667 | 2145 / 33.52 | 1806 |
| now | 148670117 | 298 / 4.66 | 296 |
| raise | 122000 | 2014 / 31.47 | 1890 |
| dma | 36608 | 792 / 12.38 | 586 |
| epilogue | 1148667 | 1351 / 21.11 | 840 |
| enforce | 165 | 3233 / 50.52 | 3158 |
| view | 1631670 | 335 / 5.23 | 298 |

Entries that interrupted an executing Job: Task 0: 37620, Task 1: 962, Task 2: 1006849, Task 3: 49418, Task 4: 2034, Task 5: 3236, Task 6: 956

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer), 9365 cycles; Task 1: 3 (dispatch, timer, intake), 9300 cycles; Task 2: 32 (dispatch, timer, intake), 98890 cycles; Task 3: 2 (timer), 5862 cycles; Task 4: 4 (dispatch, timer), 13034 cycles; Task 5: 3 (dispatch, timer), 10126 cycles; Task 6: 4 (dispatch, timer), 13307 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 3659940.000 ms, 3522 cycles
- Task 2 at 3659940.000 ms, 3522 cycles
- Task 0 at 3659950.000 ms, 3742 cycles
- Task 5 at 3659950.000 ms, 3742 cycles
- Task 0 at 3659960.000 ms, 3782 cycles
- Task 2 at 3659960.000 ms, 3782 cycles
- Task 3 at 3659960.000 ms, 3782 cycles
- Task 0 at 3659970.000 ms, 3446 cycles
- Task 5 at 3659975.000 ms, 4218 cycles
- Task 0 at 3659980.000 ms, 3530 cycles
- Task 2 at 3659980.000 ms, 3530 cycles
- Task 0 at 3659990.000 ms, 3790 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 153438286 of them, the longest 21862 cycles (341.6 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 149778601 |
| 1024 to 2047 (16.0 to 32.0 µs) | 1166321 |
| 2048 to 4095 (32.0 to 64.0 µs) | 810059 |
| 4096 to 8191 (64.0 to 128.0 µs) | 1181681 |
| 8192 to 16383 (128.0 to 256.0 µs) | 501276 |
| 16384 to 32767 (256.0 to 512.0 µs) | 348 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 1140053 | 21862 / 341.6 |
| timer | 678358 | 20864 / 326.0 |
| job_end | 151167548 | 6451 / 100.8 |
| epilogue | 452327 | 4423 / 69.1 |

The longest one's 6 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | job_end, an unwind follows, exception 37 pending | 0 | 2758 | 2758 / 43.1 | 0 / 0.0 |
| 2 | epilogue, exception 37 pending | 2963 | 4579 | 1616 / 25.2 | 205 / 3.2 |
| 3 | dispatch, started a Job, exception 22 pending | 4912 | 8625 | 3713 / 58.0 | 333 / 5.2 |
| 4 | intake, exception 24 pending | 8952 | 11758 | 2806 / 43.8 | 327 / 5.1 |
| 5 | timer, exception 36 pending | 12057 | 17796 | 5739 / 89.7 | 299 / 4.7 |
| 6 | dispatch, started a Job | 18095 | 21862 | 3767 / 58.9 | 299 / 4.7 |

Rust halves 20399 cycles (318.7 µs), between them 1463 cycles (22.9 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 155050327 of them, the longest 6904 cycles (107.9 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3898 / 60.9 |
| timer | 6904 / 107.9 |
| job_end | 2382 / 37.2 |
| epilogue | 4643 / 72.5 |

## The Kernel's events

1255 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 2: 66, deadline_miss of Task 2: 188, release_overlap of Task 2: 189, mit_violation of Task 2: 67, operating_end of Task none: 1, safe_state of Task none: 1; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 6662967 | 368848 | 0.350 |
| 1 | 571495 | 122044 | 0.210 |
| 2 | 228805429 | 647896 | 12.340 |
| 3 | 28008862 | 107159 | 3.180 |
| 4 | 945045 | 204319 | 0.180 |
| 5 | 1522353 | 147410 | 0.230 |
| 6 | 451528 | 36952 | 0.300 |
| none | 99027771 | 665658 | 7.230 |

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
blocked_releases=182949
filter=146400
filter_state_bits=1120403452
sampler=36600
dma_ok=36600
loop:part0:spin_ms:spin=0
loop:part0:sensor:hold=726
loop:part0:sensor:late=1947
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
     Finished in 8.34s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_timing.json, with docs/hil/kernel_timing_nrf52840_cycles.json, docs/hil/kernel_timing_nrf52840_cycles_fpu.json): exit 1. 

Not judged, as the configuration intends: [R28.4] the WCET of Task `part0.sensor` (3669248 cycles) exceeds its Budget (832000 cycles) (the injected overruns of the release-timing configuration, Verification_Plan 11.6; the schedulability claim is the plain and stress configurations' of 11.14).
