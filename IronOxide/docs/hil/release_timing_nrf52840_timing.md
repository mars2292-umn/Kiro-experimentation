# HIL release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 3660 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:479bbb728cd9014991d38f19b3ec849d8f22826d68ce2b3ab78ba9dbffc1bc8d

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.5 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 36599 of 36600 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x20000, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 0 at the end |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 3 below the bound with the justification recorded, 0 below without one, 4 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 3672 s (operating duration 3660 s) |
| compare arms (HW-12, ASM-19) | pass | 4835219 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (70 below 4 ticks, 175 below 8, 343 below 16); 44789 pended by software, the instant reached |
| release timing (R9.10) | pass | 823330 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 9469 cycles (148.0 µs) against J_rel 12500 cycles |
| Kernel events | pass | 1247 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 2: 67, deadline_miss of Task 2: 187, release_overlap of Task 2: 188, mit_violation of Task 2: 68, operating_end of Task none: 1, safe_state of Task none: 1; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 13 wraps in the run; the trace's last tick carries high word 13 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 1 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 1 actions recorded (1 held, 1 of them deferrals: vectors 0x24) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 23469 cycles (366.7 µs) over 157480222 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 7120 cycles (111.2 µs) over 159080339 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 203333 stimulus pulses answered (target counted 203333; 203997 rises and 203334 response edges in the capture); latency 100 to 12690 µs, median 2460 µs, 0 later than 15 ms; Δ_stamp observed 7224 cycles (112.9 µs) against the exported bound 8000 cycles; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 72.9 % of the run, the Kernel 61.0 % over 51694776 entries; runs per Task [368886, 122041, 647828, 106944, 204311, 147445, 36962] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 23061 cycles (0.360 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 22400 cycles (0.350 ms at 100000 samples/s; 368886 runs for 366000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:409 | 10_000_000 | 745 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:447 | 50_000_000 | 2005 | unreachable: the injected late Job's 38 ms by the time base; the 50,000,000-iteration guard is the PR-16 backstop |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:-` | apps/p1-demo/part1/src/lib.rs:205 | 4_000_000 | - | not observed |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:236 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:444 | 10_000_000 | 187 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 365999 | 9469 / 148.0 | 3946 | 2^12:256982 2^13:109003 2^14:14 |
| 2 | 182834 | 8721 / 136.3 | 3875 | 2^12:144044 2^13:38778 2^14:12 |
| 3 | 91499 | 8721 / 136.3 | 4022 | 2^12:71958 2^13:19532 2^14:9 |
| 5 | 146399 | 8493 / 132.7 | 4039 | 2^12:69953 2^13:76438 2^14:8 |
| 6 | 36599 | 8493 / 132.7 | 4336 | 2^12:1 2^13:36591 2^14:7 |

Releases recorded: 823330; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 366000 | 10.010 | 0 | 0 | 0 |
| 1 | 121999 | 0.645 | 0 | 0 | 0 |
| 2 | 182835 | 54.725 | 0 | 0 | 0 |
| 3 | 91500 | 7.396 | 0 | 0 | 0 |
| 4 | 203333 | 12.722 | 203334 | 2328 | 2090 |
| 5 | 146400 | 11.585 | 0 | 0 | 0 |
| 6 | 36600 | 97.127 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 366000 | 23061 / 0.360 (min 11135, mean 12569) | 0 above the Budget; 2^14:361439 2^15:4561 |
| Task 1 entry | 121999 | 12879 / 0.201 (min 3701, mean 3829) | 0 above the Budget; 2^12:121111 2^13:882 2^14:6 |
| Task 2 entry | 182835 | 2932490 / 45.820 (min 786210, mean 792367) | 165 above the Budget; 2^15:182835 |
| Task 3 entry | 91500 | 206887 / 3.233 (min 186475, mean 196305) | 0 above the Budget; 2^15:91500 |
| Task 4 entry | 203333 | 17551 / 0.274 (min 3731, mean 3933) | 0 above the Budget; 2^12:202095 2^13:529 2^14:708 2^15:1 |
| Task 5 entry | 146400 | 20012 / 0.313 (min 7450, mean 7688) | 0 above the Budget; 2^13:144111 2^14:2271 2^15:18 |
| Task 6 entry | 36600 | 25908 / 0.405 (min 8814, mean 8938) | 0 above the Budget; 2^14:36571 2^15:29 |
| Task 0 on Resource 0 | 366000 | 8782 / 0.137 | |
| Task 0 on Resource 1 | 366000 | 4820 / 0.075 | |
| Task 2 on Resource 0 | 182835 | 777775 / 12.153 | |
| Task 2 on Resource 1 | 365670 | 7145 / 0.112 | |
| Task 5 on Resource 2 | 146400 | 9614 / 0.150 | |
| Task 6 on Resource 2 | 36600 | 15157 / 0.237 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 1148669 | 3329 / 52.02 | 3110 |
| timer | 793834 | 4470 / 69.84 | 3183 |
| intake | 203334 | 2456 / 38.38 | 2222 |
| lock | 1463505 | 526 / 8.22 | 509 |
| unlock | 1463505 | 1878 / 29.34 | 1607 |
| job_end | 1148667 | 2203 / 34.42 | 1844 |
| now | 152700218 | 290 / 4.53 | 288 |
| raise | 122000 | 2067 / 32.30 | 1940 |
| dma | 36608 | 804 / 12.56 | 581 |
| epilogue | 1148667 | 1338 / 20.91 | 826 |
| enforce | 165 | 3382 / 52.84 | 3212 |
| view | 1631407 | 329 / 5.14 | 292 |

Entries that interrupted an executing Job: Task 0: 37120, Task 1: 894, Task 2: 1006519, Task 3: 49178, Task 4: 2262, Task 5: 3310, Task 6: 992

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer), 9047 cycles; Task 1: 2 (dispatch, timer), 7529 cycles; Task 2: 32 (dispatch, timer, intake), 100312 cycles; Task 3: 4 (dispatch, timer, intake), 11833 cycles; Task 4: 4 (dispatch, timer), 12850 cycles; Task 5: 3 (dispatch, timer), 10230 cycles; Task 6: 5 (dispatch, timer), 16606 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 3659940.000 ms, 3583 cycles
- Task 2 at 3659940.000 ms, 3583 cycles
- Task 0 at 3659950.000 ms, 4721 cycles
- Task 5 at 3659950.000 ms, 4721 cycles
- Task 0 at 3659960.000 ms, 3851 cycles
- Task 2 at 3659960.000 ms, 3851 cycles
- Task 3 at 3659960.000 ms, 3851 cycles
- Task 0 at 3659970.000 ms, 3797 cycles
- Task 5 at 3659975.000 ms, 3717 cycles
- Task 0 at 3659980.000 ms, 3587 cycles
- Task 2 at 3659980.000 ms, 3587 cycles
- Task 0 at 3659990.000 ms, 3753 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 157480222 of them, the longest 23469 cycles (366.7 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 153820333 |
| 1024 to 2047 (16.0 to 32.0 µs) | 1134354 |
| 2048 to 4095 (32.0 to 64.0 µs) | 823326 |
| 4096 to 8191 (64.0 to 128.0 µs) | 1195493 |
| 8192 to 16383 (128.0 to 256.0 µs) | 506326 |
| 16384 to 32767 (256.0 to 512.0 µs) | 390 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 1140093 | 23469 / 366.7 |
| timer | 676724 | 22675 / 354.3 |
| job_end | 155211239 | 6812 / 106.4 |
| epilogue | 452166 | 8362 / 130.7 |

The longest one's 6 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | job_end, an unwind follows, exception 37 pending | 0 | 2704 | 2704 / 42.2 | 0 / 0.0 |
| 2 | epilogue, exception 24 pending | 2898 | 4438 | 1540 / 24.1 | 194 / 3.0 |
| 3 | timer, exception 37 pending | 4723 | 8610 | 3887 / 60.7 | 285 / 4.5 |
| 4 | dispatch, started a Job, exception 24 pending | 8903 | 12656 | 3753 / 58.6 | 293 / 4.6 |
| 5 | timer, exception 36 pending | 12932 | 19375 | 6443 / 100.7 | 276 / 4.3 |
| 6 | dispatch, started a Job | 19668 | 23469 | 3801 / 59.4 | 293 / 4.6 |

Rust halves 22128 cycles (345.8 µs), between them 1341 cycles (21.0 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 159080339 of them, the longest 7120 cycles (111.2 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3957 / 61.8 |
| timer | 7120 / 111.2 |
| job_end | 2387 / 37.3 |
| epilogue | 4665 / 72.9 |

## The Kernel's events

1247 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 2: 67, deadline_miss of Task 2: 187, release_overlap of Task 2: 188, mit_violation of Task 2: 68, operating_end of Task none: 1, safe_state of Task none: 1; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 6681584 | 368886 | 0.350 |
| 1 | 567146 | 122041 | 0.170 |
| 2 | 228744704 | 647828 | 12.340 |
| 3 | 28011617 | 106944 | 3.200 |
| 4 | 941059 | 204311 | 0.190 |
| 5 | 1523271 | 147445 | 0.230 |
| 6 | 450446 | 36962 | 0.300 |
| none | 99076146 | 665922 | 7.230 |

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
blocked_releases=182947
filter=146400
filter_state_bits=1120403452
sampler=36600
dma_ok=36600
loop:part0:spin_ms:spin=0
loop:part0:sensor:hold=745
loop:part0:sensor:late=2005
loop:part1:spin_ms:spin=0
loop:part1:log:busy=187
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
     Finished in 8.45s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_timing.json): exit 1. 

Not judged, as the configuration intends: [R28.4] the WCET of Task `part0.sensor` (3665613 cycles) exceeds its Budget (832000 cycles) (the injected overruns of the release-timing configuration, Verification_Plan 11.6; the schedulability claim is the plain and stress configurations' of 11.14).
