# HIL release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:5f6cd2d898a32dd5b6fc31829a46ae2ee32fe8b7a17afbd4f22bd1b9defae3da

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.5 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 1799 of 1800 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x20000, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 0 at the end |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 3 below the bound with the justification recorded, 0 below without one, 4 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 192 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 237818 compares left to the hardware, the closest 3 ticks ahead of the counter captured after the write (1 below 4 ticks, 8 below 8, 13 below 16); 2225 pended by software, the instant reached |
| release timing (R9.10) | pass | 40487 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 7892 cycles (123.3 µs) against J_rel 12500 cycles |
| Kernel events | pass | 40 events mirrored (40 held, 0 of them the post-detach reboot's): overrun of Task 2: 6, deadline_miss of Task 0: 1, deadline_miss of Task 2: 13, release_overlap of Task 2: 13, mit_violation of Task 2: 6, debugger of Task none: 1; the trace froze at event 39 (deadline_miss of Task 0 at 123040.024 ms); the deliberate overload case: 1 deadline miss(es) of Task 0 (control) after the injected late Job of Task 2 (sensor), whose 12 ms Critical_Section then blocks control for nearly its 10 ms deadline; the trace and the mirror stop at the first, so the events after it are not judged by this step |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch; the ring is frozen at event 39 and holds the entries leading to it |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 0 actions recorded (0 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 18562 cycles (290.0 µs) over 7774968 spans, closed by a timer entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 6903 cycles (107.9 µs) over 7854192 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 9999 stimulus pulses answered (target counted 9999; 10663 rises and 10001 response edges in the capture); latency 100 to 12450 µs, median 2470 µs, 0 later than 15 ms; Δ_stamp observed 4804 cycles (75.1 µs) against the exported bound 8000 cycles; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 72.9 % of the run, the Kernel 61.3 % over 2465889 entries; runs per Task [18154, 5999, 32014, 5462, 9998, 7254, 1827] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 18901 cycles (0.295 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 17920 cycles (0.280 ms at 100000 samples/s; 18154 runs for 18000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:409 | 10_000_000 | 748 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:447 | 50_000_000 | 2035 | unreachable: the injected late Job's 38 ms by the time base; the 50,000,000-iteration guard is the PR-16 backstop |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:-` | apps/p1-demo/part1/src/lib.rs:205 | 4_000_000 | - | not observed |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:236 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:444 | 10_000_000 | 188 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 17999 | 7476 / 116.8 | 3921 | 2^12:12652 2^13:5347 |
| 2 | 8991 | 7476 / 116.8 | 3838 | 2^12:7240 2^13:1751 |
| 3 | 4499 | 7349 / 114.8 | 3981 | 2^12:3587 2^13:912 |
| 5 | 7199 | 7892 / 123.3 | 4003 | 2^12:3493 2^13:3706 |
| 6 | 1799 | 5721 / 89.4 | 4295 | 2^12:63 2^13:1736 |

Releases recorded: 40487; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 10.248 | 0 | 0 | 0 |
| 1 | 5999 | 0.570 | 0 | 0 | 0 |
| 2 | 8992 | 54.606 | 0 | 0 | 0 |
| 3 | 4500 | 7.129 | 0 | 0 | 0 |
| 4 | 9999 | 12.463 | 10000 | 2271 | 2069 |
| 5 | 7200 | 11.523 | 0 | 0 | 0 |
| 6 | 1800 | 57.272 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 18901 / 0.295 (min 10866, mean 12325) | 0 above the Budget; 2^14:17982 2^15:18 |
| Task 1 entry | 5999 | 7740 / 0.121 (min 3668, mean 3788) | 0 above the Budget; 2^12:5997 2^13:2 |
| Task 2 entry | 8992 | 2943010 / 45.985 (min 786144, mean 792242) | 8 above the Budget; 2^15:8992 |
| Task 3 entry | 4500 | 203253 / 3.176 (min 187166, mean 196317) | 0 above the Budget; 2^15:4500 |
| Task 4 entry | 9999 | 8113 / 0.127 (min 3705, mean 3885) | 0 above the Budget; 2^12:9987 2^13:12 |
| Task 5 entry | 7200 | 13294 / 0.208 (min 7325, mean 7592) | 0 above the Budget; 2^13:7140 2^14:60 |
| Task 6 entry | 1800 | 21253 / 0.332 (min 8649, mean 8859) | 0 above the Budget; 2^14:1798 2^15:2 |
| Task 0 on Resource 0 | 18000 | 4496 / 0.070 | |
| Task 0 on Resource 1 | 18000 | 7212 / 0.113 | |
| Task 2 on Resource 0 | 8992 | 774544 / 12.102 | |
| Task 2 on Resource 1 | 17984 | 4650 / 0.073 | |
| Task 5 on Resource 2 | 7200 | 6364 / 0.099 | |
| Task 6 on Resource 2 | 1800 | 6223 / 0.097 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 56490 | 3307 / 51.67 | 3103 |
| timer | 39086 | 4676 / 73.06 | 3150 |
| intake | 10000 | 2408 / 37.62 | 2210 |
| lock | 71976 | 513 / 8.02 | 503 |
| unlock | 71976 | 1847 / 28.86 | 1570 |
| job_end | 56490 | 2142 / 33.47 | 1811 |
| now | 7540367 | 286 / 4.47 | 286 |
| raise | 6000 | 2015 / 31.48 | 1901 |
| dma | 1808 | 790 / 12.34 | 562 |
| epilogue | 56490 | 1338 / 20.91 | 826 |
| enforce | 8 | 3172 / 49.56 | 3082 |
| view | 80555 | 333 / 5.20 | 295 |

Entries that interrupted an executing Job: Task 0: 1421, Task 1: 2, Task 2: 49739, Task 3: 2625, Task 4: 11, Task 5: 114, Task 6: 51

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 2 (timer), 5930 cycles; Task 1: 1 (timer), 3075 cycles; Task 2: 29 (dispatch, timer, intake), 90164 cycles; Task 3: 2 (dispatch, intake), 5617 cycles; Task 4: 1 (timer), 3079 cycles; Task 5: 2 (dispatch, intake), 5624 cycles; Task 6: 4 (dispatch, timer), 13465 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179940.000 ms, 3534 cycles
- Task 2 at 179940.000 ms, 3534 cycles
- Task 0 at 179950.000 ms, 3840 cycles
- Task 5 at 179950.000 ms, 3840 cycles
- Task 0 at 179960.000 ms, 3798 cycles
- Task 2 at 179960.000 ms, 3798 cycles
- Task 3 at 179960.000 ms, 3798 cycles
- Task 0 at 179970.000 ms, 3520 cycles
- Task 5 at 179975.000 ms, 4024 cycles
- Task 0 at 179980.000 ms, 3538 cycles
- Task 2 at 179980.000 ms, 3538 cycles
- Task 0 at 179990.000 ms, 3780 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 7774968 of them, the longest 18562 cycles (290.0 µs), closed by a timer entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 7594548 |
| 1024 to 2047 (16.0 to 32.0 µs) | 58462 |
| 2048 to 4095 (32.0 to 64.0 µs) | 40905 |
| 4096 to 8191 (64.0 to 128.0 µs) | 56518 |
| 8192 to 16383 (128.0 to 256.0 µs) | 24534 |
| 16384 to 32767 (256.0 to 512.0 µs) | 1 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 56169 | 16309 / 254.8 |
| timer | 33205 | 18562 / 290.0 |
| job_end | 7663179 | 5581 / 87.2 |
| epilogue | 22415 | 4389 / 68.6 |

The longest one's 6 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | job_end, an unwind follows, exception 41 pending | 0 | 2537 | 2537 / 39.6 | 0 / 0.0 |
| 2 | epilogue, exception 41 pending | 2726 | 3473 | 747 / 11.7 | 189 / 3.0 |
| 3 | dispatch, started a Job, exception 22 pending | 3754 | 7323 | 3569 / 55.8 | 281 / 4.4 |
| 4 | intake, exception 40 pending | 7606 | 10624 | 3018 / 47.2 | 283 / 4.4 |
| 5 | dispatch, started a Job, exception 24 pending | 10924 | 14737 | 3813 / 59.6 | 300 / 4.7 |
| 6 | timer | 15020 | 18562 | 3542 / 55.3 | 283 / 4.4 |

Rust halves 17226 cycles (269.2 µs), between them 1336 cycles (20.9 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 7854192 of them, the longest 6903 cycles (107.9 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3901 / 61.0 |
| timer | 6903 / 107.9 |
| job_end | 2338 / 36.5 |
| epilogue | 4605 / 72.0 |

## The Kernel's events

40 events mirrored (40 held, 0 of them the post-detach reboot's): overrun of Task 2: 6, deadline_miss of Task 0: 1, deadline_miss of Task 2: 13, release_overlap of Task 2: 13, mit_violation of Task 2: 6, debugger of Task none: 1; the trace froze at event 39 (deadline_miss of Task 0 at 123040.024 ms)

| Seq | Instant (ms) | Kind | Task | Partition | Detail |
|---|---|---|---|---|---|
| 39 | 123040.024 | deadline_miss | 0 | 0 | 0x0 |

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 321481 | 18154 | 0.280 |
| 1 | 27413 | 5999 | 0.110 |
| 2 | 11246148 | 32014 | 12.310 |
| 3 | 1378299 | 5462 | 3.140 |
| 4 | 44934 | 9998 | 0.120 |
| 5 | 73531 | 7254 | 0.180 |
| 6 | 21872 | 1827 | 0.300 |
| none | 4882989 | 32419 | 7.190 |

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
loop:part0:sensor:hold=748
loop:part0:sensor:late=2035
loop:part1:spin_ms:spin=0
loop:part1:log:busy=188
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
     Finished in 8.42s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_timing_short.json): exit 2. 

Not judged, as the configuration intends: [R28.4] the WCET of Task `part0.sensor` (3678763 cycles) exceeds its Budget (832000 cycles) (the injected overruns of the release-timing configuration, Verification_Plan 11.6; the schedulability claim is the plain and stress configurations' of 11.14).
