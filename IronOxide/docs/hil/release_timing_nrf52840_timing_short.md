# HIL release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:67738d148d8aabc2f22813ac538587b327c2c20ed5b5fa15c7abc7efc82df185

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.7 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 1799 of 1800 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x20000, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 0 at the end |
| loop iterations (R34.9, R35.4) | pass | 8 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 3 below the bound with the justification recorded, 0 below without one, 4 never completed in this configuration, 1 not observed |
| target run | pass | RSK-OK after 192 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 242401 compares left to the hardware, the closest 4 ticks ahead of the counter captured after the write (0 below 4 ticks, 12 below 8, 29 below 16); 9837 pended by software, the instant reached |
| release timing (R9.10) | pass | 40487 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 6917 cycles (108.1 µs) against J_rel 12500 cycles |
| Kernel events | pass | 42 events mirrored (42 held, 0 of them the post-detach reboot's): overrun of Task 2: 6, deadline_miss of Task 0: 1, deadline_miss of Task 2: 14, release_overlap of Task 2: 14, mit_violation of Task 2: 6, debugger of Task none: 1; the trace froze at event 41 (deadline_miss of Task 0 at 123040.027 ms); the deliberate overload case: 1 deadline miss(es) of Task 0 (control) after the injected late Job of Task 2 (sensor), whose 12 ms Critical_Section then blocks control for nearly its 10 ms deadline; the trace and the mirror stop at the first, so the events after it are not judged by this step |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch; the ring is frozen at event 41 and holds the entries leading to it |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 0 actions recorded (0 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 16311 cycles (254.9 µs) over 8478940 spans, closed by a timer entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 6779 cycles (105.9 µs) over 8567650 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 9999 stimulus pulses answered (target counted 9999; 10673 rises and 10000 response edges in the capture); latency 100 to 12680 µs, median 2400 µs, 0 later than 15 ms; Δ_stamp observed 3876 cycles (60.6 µs) against the exported bound 8000 cycles; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 73.0 % of the run, the Kernel 60.5 % over 2622592 entries; runs per Task [18144, 6001, 31976, 5045, 9999, 7199, 1804] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 24869 cycles (0.389 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 24320 cycles (0.380 ms at 100000 samples/s; 18144 runs for 18000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:405 | 10_000_000 | 819 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:443 | 50_000_000 | 2234 | unreachable: the injected late Job's 38 ms by the time base; the 50,000,000-iteration guard is the PR-16 backstop |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:216 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:424 | 10_000_000 | 206 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 17999 | 6917 / 108.1 | 3782 | 2^12:14973 2^13:3026 |
| 2 | 8991 | 6917 / 108.1 | 3724 | 2^12:7963 2^13:1028 |
| 3 | 4499 | 6917 / 108.1 | 3871 | 2^12:3565 2^13:934 |
| 5 | 7199 | 5772 / 90.2 | 3846 | 2^12:5066 2^13:2133 |
| 6 | 1799 | 5772 / 90.2 | 4176 | 2^12:822 2^13:977 |

Releases recorded: 40487; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 10.272 | 0 | 0 | 0 |
| 1 | 5999 | 0.621 | 0 | 0 | 0 |
| 2 | 8992 | 54.616 | 0 | 0 | 0 |
| 3 | 4500 | 7.020 | 0 | 0 | 0 |
| 4 | 9999 | 12.684 | 10000 | 2253 | 2021 |
| 5 | 7200 | 11.526 | 0 | 0 | 0 |
| 6 | 1800 | 57.354 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 24869 / 0.389 (min 10549, mean 13619) | 0 above the Budget; 2^14:15627 2^15:2373 |
| Task 1 entry | 5999 | 7707 / 0.120 (min 3567, mean 3678) | 0 above the Budget; 2^12:5996 2^13:3 |
| Task 2 entry | 8992 | 2939773 / 45.934 (min 785361, mean 791357) | 8 above the Budget; 2^15:8992 |
| Task 3 entry | 4500 | 202162 / 3.159 (min 186620, mean 196606) | 0 above the Budget; 2^15:4500 |
| Task 4 entry | 9999 | 7883 / 0.123 (min 3579, mean 3970) | 0 above the Budget; 2^12:9429 2^13:570 |
| Task 5 entry | 7200 | 14913 / 0.233 (min 7105, mean 7463) | 0 above the Budget; 2^13:6946 2^14:254 |
| Task 6 entry | 1800 | 24116 / 0.377 (min 8325, mean 8527) | 0 above the Budget; 2^14:1798 2^15:2 |
| Task 0 on Resource 0 | 18000 | 8098 / 0.127 | |
| Task 0 on Resource 1 | 18000 | 4551 / 0.071 | |
| Task 2 on Resource 0 | 8992 | 774185 / 12.097 | |
| Task 2 on Resource 1 | 17984 | 4602 / 0.072 | |
| Task 5 on Resource 2 | 7200 | 4326 / 0.068 | |
| Task 6 on Resource 2 | 1800 | 4526 / 0.071 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 56491 | 3149 / 49.20 | 2945 |
| timer | 51281 | 4582 / 71.59 | 3053 |
| intake | 10000 | 2391 / 37.36 | 2163 |
| lock | 71976 | 468 / 7.31 | 457 |
| unlock | 71976 | 1821 / 28.45 | 1546 |
| job_end | 56490 | 2114 / 33.03 | 1780 |
| now | 8241629 | 229 / 3.58 | 228 |
| raise | 6000 | 1954 / 30.53 | 1864 |
| dma | 1808 | 723 / 11.30 | 495 |
| epilogue | 56490 | 1273 / 19.89 | 756 |
| enforce | 8 | 3058 / 47.78 | 2979 |
| view | 80027 | 327 / 5.11 | 289 |

Entries that interrupted an executing Job: Task 0: 9131, Task 1: 3, Task 2: 53819, Task 3: 2195, Task 4: 570, Task 5: 255, Task 6: 33

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer), 8738 cycles; Task 1: 1 (timer), 3106 cycles; Task 2: 34 (dispatch, timer, intake), 99396 cycles; Task 3: 3 (dispatch, timer, intake), 8466 cycles; Task 4: 1 (timer), 3014 cycles; Task 5: 2 (timer), 5712 cycles; Task 6: 5 (dispatch, timer), 15891 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179940.000 ms, 3416 cycles
- Task 2 at 179940.000 ms, 3416 cycles
- Task 0 at 179950.000 ms, 4032 cycles
- Task 5 at 179950.000 ms, 4032 cycles
- Task 0 at 179960.000 ms, 3688 cycles
- Task 2 at 179960.000 ms, 3688 cycles
- Task 3 at 179960.000 ms, 3688 cycles
- Task 0 at 179970.000 ms, 3988 cycles
- Task 5 at 179975.000 ms, 3436 cycles
- Task 0 at 179980.000 ms, 3420 cycles
- Task 2 at 179980.000 ms, 3420 cycles
- Task 0 at 179990.000 ms, 3412 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 8478940 of them, the longest 16311 cycles (254.9 µs), closed by a timer entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 8294035 |
| 1024 to 2047 (16.0 to 32.0 µs) | 61767 |
| 2048 to 4095 (32.0 to 64.0 µs) | 46372 |
| 4096 to 8191 (64.0 to 128.0 µs) | 51781 |
| 8192 to 16383 (128.0 to 256.0 µs) | 24985 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 48565 | 16248 / 253.9 |
| timer | 45392 | 16311 / 254.9 |
| job_end | 8362563 | 5896 / 92.1 |
| epilogue | 22420 | 4228 / 66.1 |

The longest one's 4 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | unlock, exception 36 pending | 0 | 2173 | 2173 / 34.0 | 0 / 0.0 |
| 2 | dispatch, started a Job, exception 24 pending | 2430 | 5999 | 3569 / 55.8 | 257 / 4.0 |
| 3 | timer, exception 24 pending | 6275 | 9849 | 3574 / 55.8 | 276 / 4.3 |
| 4 | timer | 10142 | 16311 | 6169 / 96.4 | 293 / 4.6 |

Rust halves 15485 cycles (242.0 µs), between them 826 cycles (12.9 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 8567650 of them, the longest 6779 cycles (105.9 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3711 / 58.0 |
| timer | 6779 / 105.9 |
| job_end | 2277 / 35.6 |
| epilogue | 4478 / 70.0 |

## The Kernel's events

42 events mirrored (42 held, 0 of them the post-detach reboot's): overrun of Task 2: 6, deadline_miss of Task 0: 1, deadline_miss of Task 2: 14, release_overlap of Task 2: 14, mit_violation of Task 2: 6, debugger of Task none: 1; the trace froze at event 41 (deadline_miss of Task 0 at 123040.027 ms)

| Seq | Instant (ms) | Kind | Task | Partition | Detail |
|---|---|---|---|---|---|
| 41 | 123040.027 | deadline_miss | 0 | 0 | 0x0 |

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 360615 | 18144 | 0.380 |
| 1 | 26949 | 6001 | 0.110 |
| 2 | 11230869 | 31976 | 12.300 |
| 3 | 1378297 | 5045 | 3.130 |
| 4 | 47365 | 9999 | 0.110 |
| 5 | 72610 | 7199 | 0.220 |
| 6 | 20990 | 1804 | 0.340 |
| none | 4859062 | 32947 | 7.150 |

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
blocked_releases=8996
filter=7200
filter_state_bits=1120403452
sampler=1800
dma_ok=1800
loop:part0:spin_ms:spin=0
loop:part0:sensor:hold=819
loop:part0:sensor:late=2234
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
     Finished in 9.01s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_timing_short.json, with docs/hil/kernel_timing_nrf52840_cycles.json, docs/hil/kernel_timing_nrf52840_cycles_fpu.json): exit 2. 

Not judged, as the configuration intends: [R28.4] the WCET of Task `part0.sensor` (3674717 cycles) exceeds its Budget (832000 cycles) (the injected overruns of the release-timing configuration, Verification_Plan 11.6; the schedulability claim is the plain and stress configurations' of 11.14).
