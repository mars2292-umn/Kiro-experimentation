# HIL release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 3660 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:9d2dd390be980b7c0717edec7ef1eb10434c2a0d75b5b0cc4ff9024c77a04fdd

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.8 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 36599 of 36600 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x20000, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 0 at the end |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 3 below the bound with the justification recorded, 0 below without one, 4 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 3673 s (operating duration 3660 s) |
| compare arms (HW-12, ASM-19) | pass | 4836143 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (83 below 4 ticks, 167 below 8, 331 below 16); 43937 pended by software, the instant reached |
| release timing (R9.10) | pass | 823330 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 9401 cycles (146.9 µs) against J_rel 12500 cycles |
| Kernel events | pass | 1014 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 2: 69, deadline_miss of Task 0: 1, deadline_miss of Task 2: 186, release_overlap of Task 2: 187, mit_violation of Task 2: 69; the trace froze at event 1013 (deadline_miss of Task 0 at 3054280.042 ms); the deliberate overload case: 1 deadline miss(es) of Task 0 (control) after the injected late Job of Task 2 (sensor), whose 12 ms Critical_Section then blocks control for nearly its 10 ms deadline; the trace and the mirror stop at the first, so the events after it are not judged by this step |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 13 wraps in the run; the trace's last tick carries high word 11 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch; the ring is frozen at event 1013 and holds the entries leading to it |
| dispatch deferrals (5.8a) | pass | 1 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 1 actions recorded (1 held, 1 of them deferrals: vectors 0x28) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 22811 cycles (356.4 µs) over 158109415 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 6988 cycles (109.2 µs) over 159717727 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 203333 stimulus pulses answered (target counted 203333; 204035 rises and 203335 response edges in the capture); latency 100 to 12700 µs, median 2440 µs, 0 later than 15 ms; Δ_stamp observed 7112 cycles (111.1 µs) against the exported bound 8000 cycles; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 72.9 % of the run, the Kernel 61.4 % over 50157048 entries; runs per Task [368868, 122057, 647703, 106810, 204261, 147448, 36994] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 22817 cycles (0.357 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 21760 cycles (0.340 ms at 100000 samples/s; 368868 runs for 366000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:409 | 10_000_000 | 748 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:447 | 50_000_000 | 2017 | unreachable: the injected late Job's 38 ms by the time base; the 50,000,000-iteration guard is the PR-16 backstop |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:-` | apps/p1-demo/part1/src/lib.rs:205 | 4_000_000 | - | not observed |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:236 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:444 | 10_000_000 | 188 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 365999 | 9401 / 146.9 | 3941 | 2^12:252575 2^13:113406 2^14:18 |
| 2 | 182834 | 9401 / 146.9 | 3863 | 2^12:145041 2^13:37775 2^14:18 |
| 3 | 91499 | 9401 / 146.9 | 4004 | 2^12:72041 2^13:19444 2^14:14 |
| 5 | 146399 | 8520 / 133.1 | 4017 | 2^12:70985 2^13:75407 2^14:7 |
| 6 | 36599 | 8520 / 133.1 | 4313 | 2^12:866 2^13:35726 2^14:7 |

Releases recorded: 823330; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 366000 | 10.177 | 0 | 0 | 0 |
| 1 | 121999 | 0.614 | 0 | 0 | 0 |
| 2 | 182835 | 54.867 | 0 | 0 | 0 |
| 3 | 91500 | 7.446 | 0 | 0 | 0 |
| 4 | 203333 | 12.712 | 203334 | 2295 | 2067 |
| 5 | 146400 | 11.595 | 0 | 0 | 0 |
| 6 | 36600 | 97.154 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 366000 | 22817 / 0.357 (min 10866, mean 12433) | 0 above the Budget; 2^14:361243 2^15:4757 |
| Task 1 entry | 121999 | 12229 / 0.191 (min 3668, mean 3821) | 0 above the Budget; 2^12:121130 2^13:861 2^14:8 |
| Task 2 entry | 182835 | 2935979 / 45.875 (min 785912, mean 792278) | 165 above the Budget; 2^15:182835 |
| Task 3 entry | 91500 | 206945 / 3.234 (min 186721, mean 196591) | 0 above the Budget; 2^15:91500 |
| Task 4 entry | 203333 | 15930 / 0.249 (min 3697, mean 3921) | 0 above the Budget; 2^12:202152 2^13:504 2^14:677 |
| Task 5 entry | 146400 | 21623 / 0.338 (min 7325, mean 7631) | 0 above the Budget; 2^13:144233 2^14:2149 2^15:18 |
| Task 6 entry | 36600 | 27010 / 0.422 (min 8641, mean 8883) | 0 above the Budget; 2^14:36572 2^15:28 |
| Task 0 on Resource 0 | 366000 | 8724 / 0.136 | |
| Task 0 on Resource 1 | 366000 | 4777 / 0.075 | |
| Task 2 on Resource 0 | 182835 | 777781 / 12.153 | |
| Task 2 on Resource 1 | 365670 | 7546 / 0.118 | |
| Task 5 on Resource 2 | 146400 | 8748 / 0.137 | |
| Task 6 on Resource 2 | 36600 | 11215 / 0.175 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 1148669 | 3331 / 52.05 | 3110 |
| timer | 793906 | 4412 / 68.94 | 3160 |
| intake | 203334 | 2432 / 38.00 | 2208 |
| lock | 1463505 | 536 / 8.38 | 507 |
| unlock | 1463505 | 1843 / 28.80 | 1572 |
| job_end | 1148667 | 2158 / 33.72 | 1812 |
| now | 153337534 | 286 / 4.47 | 286 |
| raise | 122000 | 2018 / 31.53 | 1898 |
| dma | 36608 | 790 / 12.34 | 566 |
| epilogue | 1148667 | 1339 / 20.92 | 825 |
| enforce | 165 | 3264 / 51.00 | 3183 |
| view | 1631154 | 333 / 5.20 | 295 |

Entries that interrupted an executing Job: Task 0: 37349, Task 1: 877, Task 2: 1006222, Task 3: 49112, Task 4: 2153, Task 5: 3191, Task 6: 1046

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer), 8973 cycles; Task 1: 2 (dispatch, timer), 7193 cycles; Task 2: 32 (dispatch, timer, intake), 100104 cycles; Task 3: 3 (dispatch, timer, intake), 8468 cycles; Task 4: 3 (dispatch, timer), 9980 cycles; Task 5: 4 (dispatch, timer, intake), 12822 cycles; Task 6: 6 (dispatch, timer, intake), 18858 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 3659940.000 ms, 3534 cycles
- Task 2 at 3659940.000 ms, 3534 cycles
- Task 0 at 3659950.000 ms, 4164 cycles
- Task 5 at 3659950.000 ms, 4164 cycles
- Task 0 at 3659960.000 ms, 3798 cycles
- Task 2 at 3659960.000 ms, 3798 cycles
- Task 3 at 3659960.000 ms, 3798 cycles
- Task 0 at 3659970.000 ms, 3748 cycles
- Task 5 at 3659975.000 ms, 4348 cycles
- Task 0 at 3659980.000 ms, 3538 cycles
- Task 2 at 3659980.000 ms, 3538 cycles
- Task 0 at 3659990.000 ms, 3768 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 158109415 of them, the longest 22811 cycles (356.4 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 154448735 |
| 1024 to 2047 (16.0 to 32.0 µs) | 1190055 |
| 2048 to 4095 (32.0 to 64.0 µs) | 792563 |
| 4096 to 8191 (64.0 to 128.0 µs) | 1171720 |
| 8192 to 16383 (128.0 to 256.0 µs) | 505953 |
| 16384 to 32767 (256.0 to 512.0 µs) | 389 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 1140181 | 22811 / 356.4 |
| timer | 678178 | 16500 / 257.8 |
| job_end | 155839051 | 6773 / 105.8 |
| epilogue | 452005 | 8114 / 126.8 |

The longest one's 6 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | job_end, an unwind follows, exception 22 pending | 0 | 2696 | 2696 / 42.1 | 0 / 0.0 |
| 2 | epilogue, exception 22 pending | 2890 | 4435 | 1545 / 24.1 | 194 / 3.0 |
| 3 | intake, exception 40 pending | 4723 | 7682 | 2959 / 46.2 | 288 / 4.5 |
| 4 | dispatch, started a Job, exception 24 pending | 7982 | 11812 | 3830 / 59.8 | 300 / 4.7 |
| 5 | timer, exception 36 pending | 12095 | 18620 | 6525 / 102.0 | 283 / 4.4 |
| 6 | dispatch, started a Job | 18920 | 22811 | 3891 / 60.8 | 300 / 4.7 |

Rust halves 21446 cycles (335.1 µs), between them 1365 cycles (21.3 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 159717727 of them, the longest 6988 cycles (109.2 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3953 / 61.8 |
| timer | 6988 / 109.2 |
| job_end | 2374 / 37.1 |
| epilogue | 4627 / 72.3 |

## The Kernel's events

1014 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 2: 69, deadline_miss of Task 0: 1, deadline_miss of Task 2: 186, release_overlap of Task 2: 187, mit_violation of Task 2: 69; the trace froze at event 1013 (deadline_miss of Task 0 at 3054280.042 ms)

| Seq | Instant (ms) | Kind | Task | Partition | Detail |
|---|---|---|---|---|---|
| 1013 | 3054280.042 | deadline_miss | 0 | 0 | 0x0 |

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 6595044 | 368868 | 0.340 |
| 1 | 561412 | 122057 | 0.170 |
| 2 | 228697740 | 647703 | 12.330 |
| 3 | 28045882 | 106810 | 3.200 |
| 4 | 929781 | 204261 | 0.180 |
| 5 | 1502827 | 147448 | 0.230 |
| 6 | 445082 | 36994 | 0.290 |
| none | 99218212 | 666174 | 7.240 |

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
blocked_releases=182945
filter=146400
filter_state_bits=1120403452
sampler=36600
dma_ok=36600
loop:part0:spin_ms:spin=0
loop:part0:sensor:hold=748
loop:part0:sensor:late=2017
loop:part1:spin_ms:spin=0
loop:part1:log:busy=188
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
     Finished in 8.78s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_timing.json): exit 2. 

Not judged, as the configuration intends: [R28.4] the WCET of Task `part0.sensor` (3669974 cycles) exceeds its Budget (832000 cycles) (the injected overruns of the release-timing configuration, Verification_Plan 11.6; the schedulability claim is the plain and stress configurations' of 11.14).
