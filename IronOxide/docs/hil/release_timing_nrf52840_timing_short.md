# HIL release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:c249f60f38093a44851f283f3a6f1303faa6303db3b6767ebdbe2d5725f2f0cd

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.6 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 1799 of 1800 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x20000, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 0 at the end |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 3 below the bound with the justification recorded, 0 below without one, 4 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 192 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 238093 compares left to the hardware, the closest 5 ticks ahead of the counter captured after the write (0 below 4 ticks, 2 below 8, 9 below 16); 1951 pended by software, the instant reached |
| release timing (R9.10) | pass | 40487 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 8485 cycles (132.6 µs) against J_rel 12500 cycles |
| Kernel events | pass | 14 events mirrored (14 held, 0 of them the post-detach reboot's): overrun of Task 2: 2, deadline_miss of Task 0: 1, deadline_miss of Task 2: 4, release_overlap of Task 2: 4, mit_violation of Task 2: 2, debugger of Task none: 1; the trace froze at event 13 (deadline_miss of Task 0 at 41040.038 ms); the deliberate overload case: 1 deadline miss(es) of Task 0 (control) after the injected late Job of Task 2 (sensor), whose 12 ms Critical_Section then blocks control for nearly its 10 ms deadline; the trace and the mirror stop at the first, so the events after it are not judged by this step |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch; the ring is frozen at event 13 and holds the entries leading to it |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 0 actions recorded (0 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 18678 cycles (291.8 µs) over 7748423 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 6829 cycles (106.7 µs) over 7826836 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 9999 stimulus pulses answered (target counted 9999; 10653 rises and 10000 response edges in the capture); latency 100 to 12450 µs, median 2470 µs, 0 later than 15 ms; Δ_stamp observed 4196 cycles (65.6 µs) against the exported bound 8000 cycles; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 72.9 % of the run, the Kernel 60.9 % over 2544807 entries; runs per Task [18131, 6001, 31875, 5112, 10070, 7199, 1804] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 23581 cycles (0.368 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 22400 cycles (0.350 ms at 100000 samples/s; 18131 runs for 18000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:409 | 10_000_000 | 745 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:447 | 50_000_000 | 2007 | unreachable: the injected late Job's 38 ms by the time base; the 50,000,000-iteration guard is the PR-16 backstop |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:-` | apps/p1-demo/part1/src/lib.rs:205 | 4_000_000 | - | not observed |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:236 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:444 | 10_000_000 | 187 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 17999 | 8485 / 132.6 | 3892 | 2^12:13657 2^13:4341 2^14:1 |
| 2 | 8991 | 8485 / 132.6 | 3843 | 2^12:7256 2^13:1734 2^14:1 |
| 3 | 4499 | 8485 / 132.6 | 3991 | 2^12:3506 2^13:992 2^14:1 |
| 5 | 7199 | 7775 / 121.5 | 3994 | 2^12:3628 2^13:3571 |
| 6 | 1799 | 7775 / 121.5 | 4309 | 2^12:231 2^13:1568 |

Releases recorded: 40487; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 10.169 | 0 | 0 | 0 |
| 1 | 5999 | 0.570 | 0 | 0 | 0 |
| 2 | 8992 | 54.617 | 0 | 0 | 0 |
| 3 | 4500 | 7.159 | 0 | 0 | 0 |
| 4 | 9999 | 12.464 | 10000 | 2288 | 2064 |
| 5 | 7200 | 11.501 | 0 | 0 | 0 |
| 6 | 1800 | 57.030 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 23581 / 0.368 (min 10977, mean 12432) | 0 above the Budget; 2^14:17983 2^15:17 |
| Task 1 entry | 5999 | 7647 / 0.119 (min 3661, mean 3765) | 0 above the Budget; 2^12:5994 2^13:5 |
| Task 2 entry | 8992 | 2936282 / 45.879 (min 786122, mean 792152) | 8 above the Budget; 2^15:8992 |
| Task 3 entry | 4500 | 206379 / 3.225 (min 186702, mean 196519) | 0 above the Budget; 2^15:4500 |
| Task 4 entry | 9999 | 12917 / 0.202 (min 3691, mean 3904) | 0 above the Budget; 2^12:9924 2^13:3 2^14:72 |
| Task 5 entry | 7200 | 11814 / 0.185 (min 7346, mean 7561) | 0 above the Budget; 2^13:7152 2^14:48 |
| Task 6 entry | 1800 | 20976 / 0.328 (min 8682, mean 8813) | 0 above the Budget; 2^14:1798 2^15:2 |
| Task 0 on Resource 0 | 18000 | 8334 / 0.130 | |
| Task 0 on Resource 1 | 18000 | 4637 / 0.072 | |
| Task 2 on Resource 0 | 8992 | 774569 / 12.103 | |
| Task 2 on Resource 1 | 17984 | 4572 / 0.071 | |
| Task 5 on Resource 2 | 7200 | 4792 / 0.075 | |
| Task 6 on Resource 2 | 1800 | 4496 / 0.070 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 56490 | 3301 / 51.58 | 3070 |
| timer | 39087 | 4606 / 71.97 | 3143 |
| intake | 10000 | 2416 / 37.75 | 2197 |
| lock | 71976 | 510 / 7.97 | 488 |
| unlock | 71976 | 1846 / 28.84 | 1585 |
| job_end | 56490 | 2152 / 33.62 | 1821 |
| now | 7513010 | 290 / 4.53 | 288 |
| raise | 6000 | 2016 / 31.50 | 1914 |
| dma | 1808 | 804 / 12.56 | 560 |
| epilogue | 56490 | 1337 / 20.89 | 804 |
| enforce | 8 | 3118 / 48.72 | 3070 |
| view | 80063 | 329 / 5.14 | 292 |

Entries that interrupted an executing Job: Task 0: 1815, Task 1: 5, Task 2: 49584, Task 3: 2294, Task 4: 147, Task 5: 48, Task 6: 28

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 2 (timer, intake), 6564 cycles; Task 1: 1 (timer), 2953 cycles; Task 2: 32 (dispatch, timer, intake), 97856 cycles; Task 3: 4 (dispatch, timer, intake), 11411 cycles; Task 4: 2 (dispatch, timer), 7625 cycles; Task 5: 1 (timer), 3025 cycles; Task 6: 4 (dispatch, timer), 13271 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179940.000 ms, 3527 cycles
- Task 2 at 179940.000 ms, 3527 cycles
- Task 0 at 179950.000 ms, 4085 cycles
- Task 5 at 179950.000 ms, 4085 cycles
- Task 0 at 179960.000 ms, 3799 cycles
- Task 2 at 179960.000 ms, 3799 cycles
- Task 3 at 179960.000 ms, 3799 cycles
- Task 0 at 179970.000 ms, 3673 cycles
- Task 5 at 179975.000 ms, 4349 cycles
- Task 0 at 179980.000 ms, 3603 cycles
- Task 2 at 179980.000 ms, 3603 cycles
- Task 0 at 179990.000 ms, 3905 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 7748423 of them, the longest 18678 cycles (291.8 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 7568094 |
| 1024 to 2047 (16.0 to 32.0 µs) | 58760 |
| 2048 to 4095 (32.0 to 64.0 µs) | 42845 |
| 4096 to 8191 (64.0 to 128.0 µs) | 56468 |
| 8192 to 16383 (128.0 to 256.0 µs) | 22244 |
| 16384 to 32767 (256.0 to 512.0 µs) | 12 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 56169 | 18678 / 291.8 |
| timer | 33570 | 13295 / 207.7 |
| job_end | 7636268 | 6041 / 94.4 |
| epilogue | 22416 | 4340 / 67.8 |

The longest one's 5 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | job_end, an unwind follows, exception 40 pending | 0 | 2653 | 2653 / 41.5 | 0 / 0.0 |
| 2 | epilogue, exception 40 pending | 2847 | 4416 | 1569 / 24.5 | 194 / 3.0 |
| 3 | dispatch, started a Job, exception 24 pending | 4701 | 8465 | 3764 / 58.8 | 285 / 4.5 |
| 4 | timer, exception 36 pending | 8741 | 14622 | 5881 / 91.9 | 276 / 4.3 |
| 5 | dispatch, started a Job | 14915 | 18678 | 3763 / 58.8 | 293 / 4.6 |

Rust halves 17630 cycles (275.5 µs), between them 1048 cycles (16.4 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 7826836 of them, the longest 6829 cycles (106.7 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3880 / 60.6 |
| timer | 6829 / 106.7 |
| job_end | 2333 / 36.5 |
| epilogue | 4600 / 71.9 |

## The Kernel's events

14 events mirrored (14 held, 0 of them the post-detach reboot's): overrun of Task 2: 2, deadline_miss of Task 0: 1, deadline_miss of Task 2: 4, release_overlap of Task 2: 4, mit_violation of Task 2: 2, debugger of Task none: 1; the trace froze at event 13 (deadline_miss of Task 0 at 41040.038 ms)

| Seq | Instant (ms) | Kind | Task | Partition | Detail |
|---|---|---|---|---|---|
| 13 | 41040.038 | deadline_miss | 0 | 0 | 0x0 |

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 325262 | 18131 | 0.350 |
| 1 | 27349 | 6001 | 0.110 |
| 2 | 11244575 | 31875 | 12.290 |
| 3 | 1378163 | 5112 | 3.140 |
| 4 | 46242 | 10070 | 0.180 |
| 5 | 73439 | 7199 | 0.170 |
| 6 | 21748 | 1804 | 0.230 |
| none | 4880671 | 32912 | 7.180 |

## Commands

    probe-rs download --chip nRF52840_xxAA --probe 1366:1061:001050279833 --disable-progressbars /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/no-jump-tables/thumbv7em-none-eabihf/release/hil-stimulus
    probe-rs reset --chip nRF52840_xxAA --probe 1366:1061:001050279833
    sigrok-cli -d fx2lafw -c samplerate=100000 --time 272000 -O binary -o /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/release-timing/nrf52840_timing_short/run/capture.bin
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/release-timing/nrf52840_timing_short/thumbv7em-none-eabihf/release/p1-demo

## Target console

```

RSK-SAFE-STATE
control=18000
sensor=8992
log=4500
pulse=9999
echo=5999
blocked_releases=8995
filter=7200
filter_state_bits=1120403452
sampler=1800
dma_ok=1800
loop:part0:spin_ms:spin=0
loop:part0:sensor:hold=745
loop:part0:sensor:late=2007
loop:part1:spin_ms:spin=0
loop:part1:log:busy=187
loop:part2:filter:hold=0
loop:part2:spin_ms:spin=0
dma_end=1799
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
  at_ms=180000
  detail=0
  prs_lo=0
  prs_hi=0
event=18
  task=255
  at_ms=180000
  detail=0
  prs_lo=0
  prs_hi=0
expected_control=18000
expected_sensor=8992
expected_late_jobs=8
late_events_seen=30
overload_misses=0
RSK-OK
Firmware exited successfully
     Finished in 8.46s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_timing_short.json): exit 1. 

Not judged, as the configuration intends: [R28.4] the WCET of Task `part0.sensor` (3670353 cycles) exceeds its Budget (832000 cycles) (the injected overruns of the release-timing configuration, Verification_Plan 11.6; the schedulability claim is the plain and stress configurations' of 11.14).
