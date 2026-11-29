# HIL release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:f9cf8853e553452fef15bcc2c37f972e0534b16119a08624e47577b14600678a

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.1 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 1799 of 1800 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x20000, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 0 at the end |
| loop iterations (R34.9, R35.4) | pass | 8 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 3 below the bound with the justification recorded, 0 below without one, 4 never completed in this configuration, 1 not observed |
| target run | pass | RSK-OK after 192 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 242087 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (3 below 4 ticks, 3 below 8, 6 below 16); 9848 pended by software, the instant reached |
| release timing (R9.10) | pass | 40487 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 8845 cycles (138.2 µs) against J_rel 12500 cycles |
| Kernel events | pass | 57 events mirrored (57 held, 0 of them the post-detach reboot's): overrun of Task 2: 8, deadline_miss of Task 2: 19, release_overlap of Task 2: 19, mit_violation of Task 2: 8, operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 0 actions recorded (0 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 18483 cycles (288.8 µs) over 8477459 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 6706 cycles (104.8 µs) over 8565832 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 10000 stimulus pulses answered (target counted 10000; 10662 rises and 10001 response edges in the capture); latency 100 to 12670 µs, median 2400 µs, 0 later than 15 ms; Δ_stamp observed 3724 cycles (58.2 µs) against the exported bound 8000 cycles; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 73.0 % of the run, the Kernel 61.8 % over 2398020 entries; runs per Task [18125, 6001, 31730, 5267, 9999, 7202, 1805] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 21469 cycles (0.335 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 21120 cycles (0.330 ms at 100000 samples/s; 18125 runs for 18000 Jobs) |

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
| 0 | 17999 | 8845 / 138.2 | 3786 | 2^12:15778 2^13:2220 2^14:1 |
| 2 | 8991 | 8845 / 138.2 | 3736 | 2^12:7973 2^13:1017 2^14:1 |
| 3 | 4499 | 8845 / 138.2 | 3884 | 2^12:3587 2^13:911 2^14:1 |
| 5 | 7199 | 5497 / 85.9 | 3900 | 2^12:4860 2^13:2339 |
| 6 | 1799 | 5497 / 85.9 | 4189 | 2^12:796 2^13:1003 |

Releases recorded: 40487; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 10.033 | 0 | 0 | 0 |
| 1 | 5999 | 0.627 | 0 | 0 | 0 |
| 2 | 8992 | 54.554 | 0 | 0 | 0 |
| 3 | 4500 | 7.006 | 0 | 0 | 0 |
| 4 | 10000 | 12.680 | 10000 | 2253 | 2034 |
| 5 | 7200 | 11.530 | 0 | 0 | 0 |
| 6 | 1800 | 57.182 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 21469 / 0.335 (min 10677, mean 13502) | 0 above the Budget; 2^14:15940 2^15:2060 |
| Task 1 entry | 5999 | 16020 / 0.250 (min 3607, mean 3689) | 0 above the Budget; 2^12:5992 2^13:6 2^14:1 |
| Task 2 entry | 8992 | 2936682 / 45.886 (min 785609, mean 791242) | 8 above the Budget; 2^15:8992 |
| Task 3 entry | 4500 | 205922 / 3.218 (min 180755, mean 196521) | 0 above the Budget; 2^15:4500 |
| Task 4 entry | 10000 | 7743 / 0.121 (min 3623, mean 4028) | 0 above the Budget; 2^12:9297 2^13:703 |
| Task 5 entry | 7200 | 11409 / 0.178 (min 7165, mean 7462) | 0 above the Budget; 2^13:6933 2^14:267 |
| Task 6 entry | 1800 | 24232 / 0.379 (min 8413, mean 8549) | 0 above the Budget; 2^14:1798 2^15:2 |
| Task 0 on Resource 0 | 18000 | 8128 / 0.127 | |
| Task 0 on Resource 1 | 18000 | 4525 / 0.071 | |
| Task 2 on Resource 0 | 8992 | 774236 / 12.097 | |
| Task 2 on Resource 1 | 17984 | 4442 / 0.069 | |
| Task 5 on Resource 2 | 7200 | 4608 / 0.072 | |
| Task 6 on Resource 2 | 1800 | 4360 / 0.068 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 56492 | 3149 / 49.20 | 2961 |
| timer | 50976 | 4506 / 70.41 | 3070 |
| intake | 10000 | 2391 / 37.36 | 2176 |
| lock | 71976 | 460 / 7.19 | 458 |
| unlock | 71976 | 1830 / 28.59 | 1556 |
| job_end | 56491 | 2137 / 33.39 | 1779 |
| now | 8240114 | 236 / 3.69 | 236 |
| raise | 6000 | 1993 / 31.14 | 1882 |
| dma | 1808 | 738 / 11.53 | 518 |
| epilogue | 56491 | 1272 / 19.88 | 764 |
| enforce | 8 | 3054 / 47.72 | 2993 |
| view | 80001 | 327 / 5.11 | 289 |

Entries that interrupted an executing Job: Task 0: 8591, Task 1: 9, Task 2: 53457, Task 3: 2496, Task 4: 703, Task 5: 267, Task 6: 42

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 2 (timer), 5952 cycles; Task 1: 3 (dispatch, timer), 10321 cycles; Task 2: 32 (dispatch, timer, intake), 95762 cycles; Task 3: 4 (dispatch, timer, intake), 11408 cycles; Task 4: 1 (timer), 3014 cycles; Task 5: 1 (timer), 3066 cycles; Task 6: 5 (dispatch, timer), 15971 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179940.000 ms, 3476 cycles
- Task 2 at 179940.000 ms, 3476 cycles
- Task 0 at 179950.000 ms, 3700 cycles
- Task 5 at 179950.000 ms, 3700 cycles
- Task 0 at 179960.000 ms, 3744 cycles
- Task 2 at 179960.000 ms, 3744 cycles
- Task 3 at 179960.000 ms, 3744 cycles
- Task 0 at 179970.000 ms, 4052 cycles
- Task 5 at 179975.000 ms, 4220 cycles
- Task 0 at 179980.000 ms, 3472 cycles
- Task 2 at 179980.000 ms, 3472 cycles
- Task 0 at 179990.000 ms, 3380 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 8477459 of them, the longest 18483 cycles (288.8 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 8292663 |
| 1024 to 2047 (16.0 to 32.0 µs) | 61023 |
| 2048 to 4095 (32.0 to 64.0 µs) | 47035 |
| 4096 to 8191 (64.0 to 128.0 µs) | 49406 |
| 8192 to 16383 (128.0 to 256.0 µs) | 27331 |
| 16384 to 32767 (256.0 to 512.0 µs) | 1 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 48494 | 18483 / 288.8 |
| timer | 45129 | 14380 / 224.7 |
| job_end | 8361185 | 4818 / 75.3 |
| epilogue | 22651 | 4215 / 65.9 |

The longest one's 5 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | job_end, an unwind follows, exception 37 pending | 0 | 2629 | 2629 / 41.1 | 0 / 0.0 |
| 2 | epilogue, exception 37 pending | 2823 | 4350 | 1527 / 23.9 | 194 / 3.0 |
| 3 | dispatch, started a Job, exception 24 pending | 4636 | 8208 | 3572 / 55.8 | 286 / 4.5 |
| 4 | timer, exception 36 pending | 8484 | 14541 | 6057 / 94.6 | 276 / 4.3 |
| 5 | dispatch, started a Job | 14834 | 18483 | 3649 / 57.0 | 293 / 4.6 |

Rust halves 17434 cycles (272.4 µs), between them 1049 cycles (16.4 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 8565832 of them, the longest 6706 cycles (104.8 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3725 / 58.2 |
| timer | 6706 / 104.8 |
| job_end | 2300 / 35.9 |
| epilogue | 4510 / 70.5 |

## The Kernel's events

57 events mirrored (57 held, 0 of them the post-detach reboot's): overrun of Task 2: 8, deadline_miss of Task 2: 19, release_overlap of Task 2: 19, mit_violation of Task 2: 8, operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 356657 | 18125 | 0.330 |
| 1 | 26803 | 6001 | 0.170 |
| 2 | 11229748 | 31730 | 12.320 |
| 3 | 1379048 | 5267 | 3.180 |
| 4 | 47986 | 9999 | 0.110 |
| 5 | 72341 | 7202 | 0.170 |
| 6 | 20963 | 1805 | 0.280 |
| none | 4865515 | 32978 | 7.140 |

## Commands

    probe-rs download --chip nRF52840_xxAA --probe 1366:1061:001050279833 --disable-progressbars /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/thumbv7em-none-eabihf/release/hil-stimulus
    probe-rs reset --chip nRF52840_xxAA --probe 1366:1061:001050279833
    sigrok-cli -d fx2lafw -c samplerate=100000 --time 272000 -O binary -o /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/release-timing/nrf52840_timing_short/run/capture.bin
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/release-timing/nrf52840_timing_short/thumbv7em-none-eabihf/release/p1-demo

## Target console

```

RSK-SAFE-STATE
control=18000
sensor=8992
log=4500
pulse=10000
echo=5999
blocked_releases=8995
filter=7200
filter_state_bits=1120403452
sampler=1800
dma_ok=1800
loop:part0:spin_ms:spin=0
loop:part0:sensor:hold=819
loop:part0:sensor:late=2218
loop:part1:spin_ms:spin=0
loop:part1:log:busy=206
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
     Finished in 7.97s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_timing_short.json, with docs/hil/kernel_timing_nrf52840_cycles.json, docs/hil/kernel_timing_nrf52840_cycles_fpu.json): exit 2. 

Not judged, as the configuration intends: [R28.4] the WCET of Task `part0.echo` (20025 cycles) exceeds its Budget (19200 cycles) (the injected overruns of the release-timing configuration, Verification_Plan 11.6; the schedulability claim is the plain and stress configurations' of 11.14).
