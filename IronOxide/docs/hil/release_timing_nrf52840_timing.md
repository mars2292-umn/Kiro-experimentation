# HIL release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 3660 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:f5a53097e1407330f932a802c2d89c39d68fb90a5f14425d76be49bda20f7efd

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.7 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 36599 of 36600 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x20000, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 0 at the end |
| loop iterations (R34.9, R35.4) | pass | 8 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 3 below the bound with the justification recorded, 0 below without one, 4 never completed in this configuration, 1 not observed |
| target run | pass | RSK-OK after 3673 s (operating duration 3660 s) |
| compare arms (HW-12, ASM-19) | pass | 4920319 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (178 below 4 ticks, 421 below 8, 665 below 16); 205557 pended by software, the instant reached |
| release timing (R9.10) | pass | 823330 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 9228 cycles (144.2 µs) against J_rel 12500 cycles |
| Kernel events | pass | 22 events mirrored (22 held, 0 of them the post-detach reboot's): overrun of Task 2: 3, deadline_miss of Task 0: 1, deadline_miss of Task 2: 7, release_overlap of Task 2: 7, mit_violation of Task 2: 3, debugger of Task none: 1; the trace froze at event 21 (deadline_miss of Task 0 at 327780.045 ms); the deliberate overload case: 1 deadline miss(es) of Task 0 (control) after the injected late Job of Task 2 (sensor), whose 12 ms Critical_Section then blocks control for nearly its 10 ms deadline; the trace and the mirror stop at the first, so the events after it are not judged by this step |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 13 wraps in the run; the trace's last tick carries high word 1 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch; the ring is frozen at event 21 and holds the entries leading to it |
| dispatch deferrals (5.8a) | pass | 2 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 2 actions recorded (2 held, 2 of them deferrals: vectors 0x24, 0x28) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 21828 cycles (341.1 µs) over 172360844 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 6953 cycles (108.6 µs) over 174179816 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 203333 stimulus pulses answered (target counted 203333; 204055 rises and 203334 response edges in the capture); latency 100 to 13000 µs, median 2500 µs, 0 later than 15 ms; Δ_stamp observed 6956 cycles (108.7 µs) against the exported bound 8000 cycles; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 73.0 % of the run, the Kernel 60.5 % over 53317682 entries; runs per Task [369242, 122045, 648181, 107256, 204265, 147388, 36948] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 24653 cycles (0.385 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 24320 cycles (0.380 ms at 100000 samples/s; 369242 runs for 366000 Jobs) |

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
| 0 | 365999 | 9228 / 144.2 | 3744 | 2^12:320536 2^13:45445 2^14:18 |
| 2 | 182834 | 9061 / 141.6 | 3712 | 2^12:162123 2^13:20694 2^14:17 |
| 3 | 91499 | 9061 / 141.6 | 3858 | 2^12:72048 2^13:19440 2^14:11 |
| 5 | 146399 | 7984 / 124.8 | 3846 | 2^12:113408 2^13:32991 |
| 6 | 36599 | 7984 / 124.8 | 4161 | 2^12:17881 2^13:18718 |

Releases recorded: 823330; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 366000 | 10.166 | 0 | 0 | 0 |
| 1 | 121999 | 0.668 | 0 | 0 | 0 |
| 2 | 182835 | 54.684 | 0 | 0 | 0 |
| 3 | 91500 | 7.405 | 0 | 0 | 0 |
| 4 | 203333 | 13.020 | 203334 | 2261 | 2014 |
| 5 | 146400 | 11.583 | 0 | 0 | 0 |
| 6 | 36600 | 97.148 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 366000 | 24653 / 0.385 (min 10549, mean 13469) | 0 above the Budget; 2^14:312940 2^15:53060 |
| Task 1 entry | 121999 | 19324 / 0.302 (min 3555, mean 3672) | 1 above the Budget; 2^12:121082 2^13:907 2^14:9 2^15:1 |
| Task 2 entry | 182835 | 2934442 / 45.851 (min 785361, mean 791201) | 165 above the Budget; 2^15:182835 |
| Task 3 entry | 91500 | 202930 / 3.171 (min 190518, mean 196319) | 0 above the Budget; 2^15:91500 |
| Task 4 entry | 203333 | 18884 / 0.295 (min 3575, mean 4028) | 0 above the Budget; 2^12:188017 2^13:14645 2^14:623 2^15:48 |
| Task 5 entry | 146400 | 19714 / 0.308 (min 7105, mean 7453) | 0 above the Budget; 2^13:139909 2^14:6470 2^15:21 |
| Task 6 entry | 36600 | 28092 / 0.439 (min 8325, mean 8547) | 0 above the Budget; 2^14:36572 2^15:28 |
| Task 0 on Resource 0 | 366000 | 8380 / 0.131 | |
| Task 0 on Resource 1 | 366000 | 8129 / 0.127 | |
| Task 2 on Resource 0 | 182835 | 776197 / 12.128 | |
| Task 2 on Resource 1 | 365670 | 6788 / 0.106 | |
| Task 5 on Resource 2 | 146400 | 12285 / 0.192 | |
| Task 6 on Resource 2 | 36600 | 5929 / 0.093 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 1148674 | 3243 / 50.67 | 2915 |
| timer | 1039702 | 4334 / 67.72 | 3023 |
| intake | 203334 | 2399 / 37.48 | 2155 |
| lock | 1463505 | 468 / 7.31 | 442 |
| unlock | 1463505 | 1807 / 28.23 | 1533 |
| job_end | 1148667 | 2142 / 33.47 | 1768 |
| now | 167553822 | 229 / 3.58 | 228 |
| raise | 122000 | 1985 / 31.02 | 1854 |
| dma | 36608 | 723 / 11.30 | 480 |
| epilogue | 1148667 | 1273 / 19.89 | 744 |
| enforce | 165 | 3126 / 48.84 | 3034 |
| view | 1631956 | 327 / 5.11 | 289 |

Entries that interrupted an executing Job: Task 0: 181565, Task 1: 938, Task 2: 1089750, Task 3: 49459, Task 4: 16324, Task 5: 7616, Task 6: 1826

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer), 8614 cycles; Task 1: 4 (dispatch, timer, intake), 12654 cycles; Task 2: 33 (dispatch, timer, intake), 98020 cycles; Task 3: 2 (dispatch, intake), 5402 cycles; Task 4: 4 (dispatch, timer), 12425 cycles; Task 5: 3 (dispatch, timer), 10159 cycles; Task 6: 6 (dispatch, timer), 18763 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 3659940.000 ms, 3424 cycles
- Task 2 at 3659940.000 ms, 3424 cycles
- Task 0 at 3659950.000 ms, 3592 cycles
- Task 5 at 3659950.000 ms, 3592 cycles
- Task 0 at 3659960.000 ms, 3760 cycles
- Task 2 at 3659960.000 ms, 3760 cycles
- Task 3 at 3659960.000 ms, 3760 cycles
- Task 0 at 3659970.000 ms, 3396 cycles
- Task 5 at 3659975.000 ms, 3564 cycles
- Task 0 at 3659980.000 ms, 3496 cycles
- Task 2 at 3659980.000 ms, 3496 cycles
- Task 0 at 3659990.000 ms, 3460 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 172360844 of them, the longest 21828 cycles (341.1 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 168631696 |
| 1024 to 2047 (16.0 to 32.0 µs) | 1243866 |
| 2048 to 4095 (32.0 to 64.0 µs) | 937434 |
| 4096 to 8191 (64.0 to 128.0 µs) | 1142020 |
| 8192 to 16383 (128.0 to 256.0 µs) | 405610 |
| 16384 to 32767 (256.0 to 512.0 µs) | 218 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 984286 | 21828 / 341.1 |
| timer | 918672 | 17768 / 277.6 |
| job_end | 170007523 | 6462 / 101.0 |
| epilogue | 450363 | 7807 / 122.0 |

The longest one's 6 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | job_end, an unwind follows, exception 37 pending | 0 | 2707 | 2707 / 42.3 | 0 / 0.0 |
| 2 | epilogue, exception 37 pending | 2904 | 4403 | 1499 / 23.4 | 197 / 3.1 |
| 3 | dispatch, started a Job, exception 24 pending | 4689 | 8253 | 3564 / 55.7 | 286 / 4.5 |
| 4 | timer, exception 22 pending | 8529 | 14712 | 6183 / 96.6 | 276 / 4.3 |
| 5 | intake, exception 36 pending | 15005 | 17912 | 2907 / 45.4 | 293 / 4.6 |
| 6 | dispatch, started a Job | 18205 | 21828 | 3623 / 56.6 | 293 / 4.6 |

Rust halves 20483 cycles (320.0 µs), between them 1345 cycles (21.0 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 174179816 of them, the longest 6953 cycles (108.6 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3845 / 60.1 |
| timer | 6953 / 108.6 |
| job_end | 2290 / 35.8 |
| epilogue | 4491 / 70.2 |

## The Kernel's events

22 events mirrored (22 held, 0 of them the post-detach reboot's): overrun of Task 2: 3, deadline_miss of Task 0: 1, deadline_miss of Task 2: 7, release_overlap of Task 2: 7, mit_violation of Task 2: 3, debugger of Task none: 1; the trace froze at event 21 (deadline_miss of Task 0 at 327780.045 ms)

| Seq | Instant (ms) | Kind | Task | Partition | Detail |
|---|---|---|---|---|---|
| 21 | 327780.045 | deadline_miss | 0 | 0 | 0x0 |

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 7258217 | 369242 | 0.380 |
| 1 | 550466 | 122045 | 0.220 |
| 2 | 228316218 | 648181 | 12.320 |
| 3 | 28017382 | 107256 | 3.140 |
| 4 | 993677 | 204265 | 0.190 |
| 5 | 1483721 | 147388 | 0.260 |
| 6 | 430587 | 36948 | 0.330 |
| none | 98946207 | 665374 | 7.210 |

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
blocked_releases=182960
filter=146400
filter_state_bits=1120403452
sampler=36600
dma_ok=36600
loop:part0:spin_ms:spin=0
loop:part0:sensor:hold=819
loop:part0:sensor:late=2218
loop:part1:spin_ms:spin=0
loop:part1:log:busy=206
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
     Finished in 8.82s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_timing.json, with docs/hil/kernel_timing_nrf52840_cycles.json, docs/hil/kernel_timing_nrf52840_cycles_fpu.json): exit 2. 

Not judged, as the configuration intends: [R28.4] the WCET of Task `part0.echo` (24155 cycles) exceeds its Budget (19200 cycles) (the injected overruns of the release-timing configuration, Verification_Plan 11.6; the schedulability claim is the plain and stress configurations' of 11.14).
