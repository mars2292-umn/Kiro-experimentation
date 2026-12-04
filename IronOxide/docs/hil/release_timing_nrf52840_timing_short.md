# HIL release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:16164305681c8956d2122e8a6cd08a2ff186b6743f2988d5dcb4149dd3ccb1ec

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.1 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 1799 of 1800 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x20000, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 0 at the end |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 3 below the bound with the justification recorded, 0 below without one, 4 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 192 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 237527 compares left to the hardware, the closest 2 ticks ahead of the counter captured after the write (2 below 4 ticks, 8 below 8, 24 below 16); 2369 pended by software, the instant reached |
| release timing (R9.10) | pass | 40487 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 7986 cycles (124.8 µs) against J_rel 12500 cycles |
| Kernel events | pass | 42 events mirrored (42 held, 0 of them the post-detach reboot's): overrun of Task 2: 6, deadline_miss of Task 0: 1, deadline_miss of Task 2: 14, release_overlap of Task 2: 14, mit_violation of Task 2: 6, debugger of Task none: 1; the trace froze at event 41 (deadline_miss of Task 0 at 123040.024 ms); the deliberate overload case: 1 deadline miss(es) of Task 0 (control) after the injected late Job of Task 2 (sensor), whose 12 ms Critical_Section then blocks control for nearly its 10 ms deadline; the trace and the mirror stop at the first, so the events after it are not judged by this step |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch; the ring is frozen at event 41 and holds the entries leading to it |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 0 actions recorded (0 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 16495 cycles (257.7 µs) over 7690507 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 6821 cycles (106.6 µs) over 7769446 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 9999 stimulus pulses answered (target counted 9999; 10659 rises and 10000 response edges in the capture); latency 100 to 12240 µs, median 2380 µs, 0 later than 15 ms; Δ_stamp observed 4564 cycles (71.3 µs) against the exported bound 8000 cycles; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 72.9 % of the run, the Kernel 61.0 % over 2523147 entries; runs per Task [18140, 6000, 31692, 5502, 9998, 7272, 1833] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 19688 cycles (0.308 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 19200 cycles (0.300 ms at 100000 samples/s; 18140 runs for 18000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:405 | 10_000_000 | 740 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:443 | 50_000_000 | 2001 | unreachable: the injected late Job's 38 ms by the time base; the 50,000,000-iteration guard is the PR-16 backstop |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:-` | apps/p1-demo/part1/src/lib.rs:205 | 4_000_000 | - | not observed |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:236 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:444 | 10_000_000 | 186 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 17999 | 7986 / 124.8 | 3882 | 2^12:13375 2^13:4624 |
| 2 | 8991 | 7986 / 124.8 | 3804 | 2^12:7539 2^13:1452 |
| 3 | 4499 | 7986 / 124.8 | 3946 | 2^12:3548 2^13:951 |
| 5 | 7199 | 7288 / 113.9 | 3977 | 2^12:4010 2^13:3189 |
| 6 | 1799 | 7288 / 113.9 | 4250 | 2^12:433 2^13:1366 |

Releases recorded: 40487; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 10.153 | 0 | 0 | 0 |
| 1 | 5999 | 0.565 | 0 | 0 | 0 |
| 2 | 8992 | 54.611 | 0 | 0 | 0 |
| 3 | 4500 | 7.035 | 0 | 0 | 0 |
| 4 | 9999 | 12.266 | 10000 | 2281 | 2067 |
| 5 | 7200 | 11.514 | 0 | 0 | 0 |
| 6 | 1800 | 57.113 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 19688 / 0.308 (min 10902, mean 12527) | 0 above the Budget; 2^14:17614 2^15:386 |
| Task 1 entry | 5999 | 7448 / 0.116 (min 3640, mean 3758) | 0 above the Budget; 2^12:5997 2^13:2 |
| Task 2 entry | 8992 | 2939305 / 45.927 (min 786022, mean 792016) | 8 above the Budget; 2^15:8992 |
| Task 3 entry | 4500 | 201559 / 3.149 (min 186952, mean 196196) | 0 above the Budget; 2^15:4500 |
| Task 4 entry | 9999 | 7910 / 0.124 (min 3666, mean 3848) | 0 above the Budget; 2^12:9983 2^13:16 |
| Task 5 entry | 7200 | 13219 / 0.207 (min 7318, mean 7648) | 0 above the Budget; 2^13:7025 2^14:175 |
| Task 6 entry | 1800 | 20886 / 0.326 (min 8638, mean 8879) | 0 above the Budget; 2^14:1798 2^15:2 |
| Task 0 on Resource 0 | 18000 | 8512 / 0.133 | |
| Task 0 on Resource 1 | 18000 | 4685 / 0.073 | |
| Task 2 on Resource 0 | 8992 | 774147 / 12.096 | |
| Task 2 on Resource 1 | 17984 | 4584 / 0.072 | |
| Task 5 on Resource 2 | 7200 | 6225 / 0.097 | |
| Task 6 on Resource 2 | 1800 | 6106 / 0.095 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 56490 | 3177 / 49.64 | 2982 |
| timer | 38939 | 4623 / 72.23 | 3136 |
| intake | 10000 | 2413 / 37.70 | 2200 |
| lock | 71976 | 516 / 8.06 | 506 |
| unlock | 71976 | 1860 / 29.06 | 1581 |
| job_end | 56490 | 2137 / 33.39 | 1815 |
| now | 7455768 | 291 / 4.55 | 289 |
| raise | 6000 | 1981 / 30.95 | 1895 |
| dma | 1808 | 792 / 12.38 | 566 |
| epilogue | 56490 | 1336 / 20.88 | 822 |
| enforce | 8 | 3087 / 48.23 | 3039 |
| view | 80302 | 329 / 5.14 | 292 |

Entries that interrupted an executing Job: Task 0: 2265, Task 1: 2, Task 2: 49177, Task 3: 2617, Task 4: 16, Task 5: 249, Task 6: 66

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 2 (timer), 6324 cycles; Task 1: 1 (timer), 2904 cycles; Task 2: 33 (dispatch, timer, intake), 98094 cycles; Task 3: 1 (timer), 2956 cycles; Task 4: 1 (timer), 3052 cycles; Task 5: 2 (dispatch, intake), 5496 cycles; Task 6: 4 (dispatch, timer), 13022 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179940.000 ms, 3496 cycles
- Task 2 at 179940.000 ms, 3496 cycles
- Task 0 at 179950.000 ms, 4210 cycles
- Task 5 at 179950.000 ms, 4210 cycles
- Task 0 at 179960.000 ms, 3748 cycles
- Task 2 at 179960.000 ms, 3748 cycles
- Task 3 at 179960.000 ms, 3748 cycles
- Task 0 at 179970.000 ms, 3506 cycles
- Task 5 at 179975.000 ms, 3494 cycles
- Task 0 at 179980.000 ms, 3496 cycles
- Task 2 at 179980.000 ms, 3496 cycles
- Task 0 at 179990.000 ms, 3990 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 7690507 of them, the longest 16495 cycles (257.7 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 7510799 |
| 1024 to 2047 (16.0 to 32.0 µs) | 58210 |
| 2048 to 4095 (32.0 to 64.0 µs) | 43707 |
| 4096 to 8191 (64.0 to 128.0 µs) | 56986 |
| 8192 to 16383 (128.0 to 256.0 µs) | 20804 |
| 16384 to 32767 (256.0 to 512.0 µs) | 1 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 56184 | 16495 / 257.7 |
| timer | 32969 | 16024 / 250.4 |
| job_end | 7578840 | 2301 / 36.0 |
| epilogue | 22514 | 7061 / 110.3 |

The longest one's 5 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | job_end, an unwind follows, exception 56 pending | 0 | 2343 | 2343 / 36.6 | 0 / 0.0 |
| 2 | epilogue, exception 56 pending | 2536 | 3304 | 768 / 12.0 | 193 / 3.0 |
| 3 | dispatch, started a Job, exception 24 pending | 3580 | 6987 | 3407 / 53.2 | 276 / 4.3 |
| 4 | timer, exception 36 pending | 7263 | 12554 | 5291 / 82.7 | 276 / 4.3 |
| 5 | dispatch, started a Job | 12847 | 16495 | 3648 / 57.0 | 293 / 4.6 |

Rust halves 15457 cycles (241.5 µs), between them 1038 cycles (16.2 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 7769446 of them, the longest 6821 cycles (106.6 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3764 / 58.8 |
| timer | 6821 / 106.6 |
| job_end | 2314 / 36.2 |
| epilogue | 4544 / 71.0 |

## The Kernel's events

42 events mirrored (42 held, 0 of them the post-detach reboot's): overrun of Task 2: 6, deadline_miss of Task 0: 1, deadline_miss of Task 2: 14, release_overlap of Task 2: 14, mit_violation of Task 2: 6, debugger of Task none: 1; the trace froze at event 41 (deadline_miss of Task 0 at 123040.024 ms)

| Seq | Instant (ms) | Kind | Task | Partition | Detail |
|---|---|---|---|---|---|
| 41 | 123040.024 | deadline_miss | 0 | 0 | 0x0 |

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 327424 | 18140 | 0.300 |
| 1 | 27078 | 6000 | 0.100 |
| 2 | 11240466 | 31692 | 12.270 |
| 3 | 1377761 | 5502 | 3.140 |
| 4 | 44412 | 9998 | 0.110 |
| 5 | 74423 | 7272 | 0.180 |
| 6 | 22016 | 1833 | 0.300 |
| none | 4883247 | 32672 | 7.190 |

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
pulse=9999
echo=5999
blocked_releases=8995
filter=7200
filter_state_bits=1120403452
sampler=1800
dma_ok=1800
loop:part0:spin_ms:spin=0
loop:part0:sensor:hold=740
loop:part0:sensor:late=2001
loop:part1:spin_ms:spin=0
loop:part1:log:busy=186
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
overload_miss_at_ms=123040
overload_held_release_at_ms=123040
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
late_events_seen=28
overload_misses=1
RSK-OK
Firmware exited successfully
     Finished in 8.52s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_timing_short.json): exit 2. 

Not judged, as the configuration intends: [R28.4] the WCET of Task `part0.sensor` (3674132 cycles) exceeds its Budget (832000 cycles) (the injected overruns of the release-timing configuration, Verification_Plan 11.6; the schedulability claim is the plain and stress configurations' of 11.14).
