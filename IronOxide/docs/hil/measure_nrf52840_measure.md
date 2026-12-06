# HIL release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:bc2e1c0ef92ede53ac30f7f1bef78cb838711b669f3ae038eef214af15551c05

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.5 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 1799 of 1800 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x20000, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 1 at the end |
| EasyDMA footprint (HW-15) at 8 Mbps | pass | the transfers of 100 ms wrote the 64-byte receive buffer and neither of the 8-byte guards below and above it; the buffer was read only after its transfer was taken back and the peripheral reported STOPPED |
| EasyDMA footprint (HW-15) at 1 Mbps | pass | the transfers of 100 ms wrote the 64-byte receive buffer and neither of the 8-byte guards below and above it; the buffer was read only after its transfer was taken back and the peripheral reported STOPPED |
| EasyDMA footprint (HW-15) at 125 kbps | pass | the transfers of 100 ms wrote the 64-byte receive buffer and neither of the 8-byte guards below and above it; the buffer was read only after its transfer was taken back and the peripheral reported STOPPED |
| EasyDMA footprint (HW-15) at 8 Mbps on SPIM1 | pass | the transfers of 100 ms wrote the 64-byte receive buffer and neither of the 8-byte guards below and above it; the buffer was read only after its transfer was taken back and the peripheral reported STOPPED |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 2 below the bound with the justification recorded, 0 below without one, 5 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 194 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 287699 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (11 below 4 ticks, 39 below 8, 105 below 16); 3912 pended by software, the instant reached |
| release timing (R9.10) | pass | 40495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 6237 cycles (97.5 µs) against J_rel 12500 cycles |
| Kernel events | pass | 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 0 actions recorded (0 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 15210 cycles (237.7 µs) over 3941605 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 5765 cycles (90.1 µs) over 4018555 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 9999 stimulus pulses answered (target counted 9999; 10749 rises and 10000 response edges in the capture); latency 100 to 5870 µs, median 110 µs, 0 later than 15 ms; Δ_stamp observed 3936 cycles (61.5 µs) against the exported bound 8000 cycles; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 39.8 % of the run, the Kernel 35.7 % over 1312927 entries; runs per Task [18035, 5999, 20996, 5500, 9998, 7315, 1799] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 32987 cycles (0.515 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 32000 cycles (0.500 ms at 100000 samples/s; 18035 runs for 18000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:409 | 10_000_000 | 304 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:447 | 50_000_000 | 0 | not run |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:-` | apps/p1-demo/part1/src/lib.rs:205 | 4_000_000 | - | not observed |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:236 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:444 | 10_000_000 | 185 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 17999 | 6237 / 97.5 | 3945 | 2^12:10526 2^13:7473 |
| 2 | 8999 | 5620 / 87.8 | 3427 | 2^12:8995 2^13:4 |
| 3 | 4499 | 5156 / 80.6 | 3769 | 2^12:3598 2^13:901 |
| 5 | 7199 | 4817 / 75.3 | 3914 | 2^12:4613 2^13:2586 |
| 6 | 1799 | 4304 / 67.2 | 4081 | 2^12:900 2^13:899 |

Releases recorded: 40495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 0.939 | 0 | 0 | 0 |
| 1 | 5999 | 0.270 | 0 | 0 | 0 |
| 2 | 8999 | 6.013 | 0 | 0 | 0 |
| 3 | 4500 | 4.574 | 0 | 0 | 0 |
| 4 | 9999 | 5.892 | 10000 | 2270 | 2058 |
| 5 | 7200 | 6.486 | 0 | 0 | 0 |
| 6 | 1800 | 4.955 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 32987 / 0.515 (min 18951, mean 21861) | 0 above the Budget; 2^15:18000 |
| Task 1 entry | 5999 | 7791 / 0.122 (min 3671, mean 3784) | 0 above the Budget; 2^12:5995 2^13:4 |
| Task 2 entry | 8999 | 346867 / 5.420 (min 338383, mean 340343) | 0 above the Budget; 2^15:8999 |
| Task 3 entry | 4500 | 222719 / 3.480 (min 205319, mean 214066) | 0 above the Budget; 2^15:4500 |
| Task 4 entry | 9999 | 7690 / 0.120 (min 3742, mean 3779) | 0 above the Budget; 2^12:9996 2^13:3 |
| Task 5 entry | 7200 | 25907 / 0.405 (min 10803, mean 14204) | 0 above the Budget; 2^14:5107 2^15:2093 |
| Task 6 entry | 1800 | 26884 / 0.420 (min 8944, mean 9112) | 0 above the Budget; 2^14:1794 2^15:6 |
| Task 0 on Resource 0 | 18000 | 8819 / 0.138 | |
| Task 0 on Resource 1 | 18000 | 8753 / 0.137 | |
| Task 2 on Resource 0 | 8999 | 328962 / 5.140 | |
| Task 2 on Resource 1 | 17998 | 4622 / 0.072 | |
| Task 5 on Resource 2 | 7200 | 6391 / 0.100 | |
| Task 6 on Resource 2 | 1800 | 4687 / 0.073 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 56497 | 3240 / 50.62 | 3057 |
| timer | 46067 | 4062 / 63.47 | 3167 |
| intake | 10000 | 2409 / 37.64 | 2204 |
| lock | 71997 | 538 / 8.41 | 536 |
| unlock | 71997 | 1882 / 29.41 | 1609 |
| job_end | 56497 | 2056 / 32.12 | 1769 |
| now | 3562418 | 302 / 4.72 | 299 |
| raise | 6000 | 1962 / 30.66 | 1915 |
| dma | 1860 | 805 / 12.58 | 623 |
| epilogue | 56497 | 1339 / 20.92 | 683 |
| view | 69608 | 329 / 5.14 | 297 |
| send | 44552 | 2283 / 35.67 | 2136 |
| recv | 90671 | 998 / 15.59 | 903 |

Entries that interrupted an executing Job: Task 0: 4778, Task 1: 3, Task 2: 27850, Task 3: 2742, Task 4: 2, Task 5: 233, Task 6: 37

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer), 9375 cycles; Task 1: 1 (timer), 3049 cycles; Task 2: 4 (dispatch, timer), 12478 cycles; Task 3: 2 (dispatch, intake), 5599 cycles; Task 4: 1 (timer), 3001 cycles; Task 5: 2 (dispatch, intake), 5543 cycles; Task 6: none

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179930.000 ms, 3989 cycles
- Task 0 at 179940.000 ms, 3436 cycles
- Task 2 at 179945.000 ms, 3360 cycles
- Task 0 at 179950.000 ms, 4621 cycles
- Task 5 at 179950.000 ms, 4621 cycles
- Task 0 at 179960.000 ms, 3624 cycles
- Task 3 at 179960.000 ms, 3624 cycles
- Task 2 at 179965.000 ms, 3360 cycles
- Task 0 at 179970.000 ms, 4325 cycles
- Task 5 at 179975.000 ms, 3444 cycles
- Task 0 at 179980.000 ms, 3360 cycles
- Task 0 at 179990.000 ms, 3308 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 3941605 of them, the longest 15210 cycles (237.7 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 3622134 |
| 1024 to 2047 (16.0 to 32.0 µs) | 146504 |
| 2048 to 4095 (32.0 to 64.0 µs) | 90977 |
| 4096 to 8191 (64.0 to 128.0 µs) | 70108 |
| 8192 to 16383 (128.0 to 256.0 µs) | 11882 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 56006 | 15210 / 237.7 |
| timer | 28006 | 14772 / 230.8 |
| job_end | 3823432 | 6667 / 104.2 |
| epilogue | 34161 | 4310 / 67.3 |

The longest one's 4 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | timer, exception 41 pending | 0 | 3999 | 3999 / 62.5 | 0 / 0.0 |
| 2 | dispatch, started a Job, exception 22 pending | 4290 | 7841 | 3551 / 55.5 | 291 / 4.5 |
| 3 | intake, exception 40 pending | 8121 | 11138 | 3017 / 47.1 | 280 / 4.4 |
| 4 | dispatch, started a Job | 11435 | 15210 | 3775 / 59.0 | 297 / 4.6 |

Rust halves 14342 cycles (224.1 µs), between them 868 cycles (13.6 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 4018555 of them, the longest 5765 cycles (90.1 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3811 / 59.5 |
| timer | 5765 / 90.1 |
| job_end | 2602 / 40.7 |
| epilogue | 4507 / 70.4 |

## The Kernel's events

3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 587832 | 18035 | 0.500 |
| 1 | 26270 | 5999 | 0.110 |
| 2 | 4839831 | 20996 | 5.330 |
| 3 | 1502817 | 5500 | 3.440 |
| 4 | 42448 | 9998 | 0.100 |
| 5 | 148119 | 7315 | 0.380 |
| 6 | 22416 | 1799 | 0.400 |
| none | 10826571 | 43379 | 9.290 |

## Commands

    probe-rs download --chip nRF52840_xxAA --probe 1366:1061:001050279833 --disable-progressbars /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/no-jump-tables/thumbv7em-none-eabihf/release/hil-stimulus
    probe-rs reset --chip nRF52840_xxAA --probe 1366:1061:001050279833
    sigrok-cli -d fx2lafw -c samplerate=100000 --time 272000 -O binary -o /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/measure/nrf52840_measure/run/capture.bin
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/measure/nrf52840_measure/thumbv7em-none-eabihf/release/p1-demo

## Target console

```

RSK-SAFE-STATE
control=18000
sensor=8999
log=4500
pulse=9999
echo=5999
blocked_releases=8999
filter=7200
filter_state_bits=1120403452
sampler=1800
dma_ok=1800
telemetry_rx=17997
telemetry_last=17996
telemetry_full=0
pingpong_reps=4500
pingpong_last=17994
pingpong_reqs=4500
pingpong_rejected=0
pingpong_peer=0
telemetry_peer=0
protocol_violations=0
relay_reqs=2250
relay_rounds=2250
report_reqs=1125
report_rounds=1125
triangle_fwd=3600
triangle_acks=3600
triangle_rounds=3600
loop:part0:spin_ms:spin=0
loop:part0:sensor:hold=304
loop:part0:sensor:late=0
loop:part1:spin_ms:spin=0
loop:part1:log:busy=185
loop:part2:filter:hold=0
loop:part2:spin_ms:spin=0
dma_end=1799
dma_after_stop=0
dma_footprint=1
dma_footprint_1m=1
dma_footprint_125k=1
dma_footprint_spim1=1
spim0_enable=7
spim0_shorts=131072
spim0_rxd_maxcnt=64
spim0_txd_maxcnt=64
spim0_events_end=1
spim0_events_stopped=1
first_memmanage_cfsr=0
first_memmanage_mmfar=0
events=3
event=23
  task=255
  at_ms=0
  detail=1
  prs_lo=0
  prs_hi=0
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
RSK-OK
Firmware exited successfully
     Finished in 8.77s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_measure.json, with docs/hil/kernel_timing_nrf52840_cycles.json, docs/hil/kernel_timing_nrf52840_cycles_fpu.json, docs/hil/kernel_timing_nrf52840_response.json): exit 1. Statement: MEASURED Kernel_Timing_Parameters (task 19.3; measurement-based with a margin, not a guaranteed bound, R34.6): measured WCET_Records of the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,plain-measure)` (sha256:bc2e1c0ef92ede53ac30f7f1bef78cb838711b669f3ae038eef214af15551c05) of the Build_Manifest, not the analysed Flight_Build; the Kernel_Timing_Parameters' binary sha256:6dfbad09b31e89c49e0855c2c8c68b7de09811fbcea86b93ae8bce1316cf5705 is the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,response)` of the Build_Manifest, not the analysed Flight_Build; delta_lock_in: 673 cycles (measured, rsk-hil release-timing record, 359985 runs, max 538 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: one lock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_lock_out: 2353 cycles (measured, rsk-hil release-timing record, 359985 runs, max 1882 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: one unlock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dispatch: 4110 cycles (measured, rsk-hil release-timing record, 282488 runs, max 3288 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: one dispatch entry: the Job selected, its view loaded, its frame built (the Rust half; the stub's cycles are Δ_entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_complete: 4343 cycles (measured, rsk-hil release-timing record, 282488 runs, max 3474 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: the Job-end SVC plus the unwind's epilogue (the Rust halves), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_timer: 5702 cycles (measured, rsk-hil release-timing record, 494 runs, max 4561 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one time-base entry: every due timed event served (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_stamp: 6215 cycles (measured, rsk-hil release-timing record, 49999 runs, max 4972 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: from the Release_Source edge, latched by the time base through PPI (GPIOTE IN[0] to TIMER0 CAPTURE[3]), to the intake handler's timestamp of the event: the masking of any Kernel entry in progress, the exception entry, and the handler's own read (1215 ticks at 16000000 per cycle group of 4; the Kernel's record, task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); l_kernel: 8234 cycles (measured, rsk-hil release-timing record, 40410 runs, max 6587 +25%, scenarios: nrf52840_cycles (2 s), conditions: the longest Kernel entry of the run (every entry masks preemption, DD-01): the largest Rust half of any kind plus the stub's measured 2898 cycles outside the charge points (Δ_entry) (task 19.3, 11.13; a static cycle bound needs a timing model the loop-bound report of PR-16 does not give)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_fp_save: 192 cycles (measured, rsk-hil release-timing record, 130 runs, max 153 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the extended frame's stacking at an exception entry with the context active: half of the floating-point context stacking per interrupting entry (306 cycles: filter's excess over control per entry, 3204, less Δ_entry of the plain cycle configuration, 2898, is 306; the FPU Task's 49 Jobs, 130 interrupting entries; task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_fp_restore: 192 cycles (measured, rsk-hil release-timing record, 130 runs, max 153 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the extended frame's unstacking at the return: half of the floating-point context stacking per interrupting entry (306 cycles: filter's excess over control per entry, 3204, less Δ_entry of the plain cycle configuration, 2898, is 306; the FPU Task's 49 Jobs, 130 interrupting entries; task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_detect: 5702 cycles (measured, rsk-hil release-timing record, 494 runs, max 4561 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: the time-base entry that serves a Budget or deadline event (the Rust half of a timer entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_enforce: 5702 cycles (measured, rsk-hil release-timing record, 4 runs, max 4561 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: an entry that recorded an Overrun and applied the Overrun_Response (the Rust half, whole), and the stale supervisor call of the Job it ended, the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_hm: 3204 cycles (measured, rsk-hil release-timing record, 3 runs, max 2563 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one fault entry applying the Partition's fault response (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_wake: 6215 cycles (measured, rsk-hil release-timing record, 29957 runs, max 4972 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: from a Release_Source edge that arrived with no Job executing (the processor in the idle activity's WFI), latched by the time base through PPI, to the intake handler's timestamp: the wake-up from sleep, with the exception entry and the handler's read of the time base after it (an upper bound of the wake-up alone)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); j_rel: 9612 cycles (measured, rsk-hil release-timing record, 202475 runs, max 7689 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: the lag from a periodic nominal instant to the Release becoming effective, the Kernel's own record (R9.10)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_svc: 378 cycles (measured, rsk-hil release-timing record, 17814222 runs, max 302 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: the now SVC, the service with the least work (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dma_write: 1007 cycles (measured, rsk-hil release-timing record, 9300 runs, max 805 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: one EasyDMA request SVC, validation and the register writes (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_view: 412 cycles (measured, rsk-hil release-timing record, 717 runs, max 329 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one MPU view load inside a dispatch (its own cycles; inside Δ_dispatch, exported for review, R13.6), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_restart: 5702 cycles (measured, rsk-hil release-timing record, 3 runs, max 4561 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: an entry that restarted a Partition (the Rust half, whole), and the stale supervisor call of a Job it ended, the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_stop: 5563 cycles (measured, rsk-hil release-timing record, 1 runs, max 4450 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: an entry that stopped a Partition (the Rust half, whole), and the stale supervisor call of a Job it ended, the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_entry: 3623 cycles (measured, rsk-hil release-timing record, 150 runs, max 2898 +25%, scenarios: nrf52840_cycles (2 s), conditions: the cycles a Kernel entry charges the Job it interrupts outside the charge points: log's excess over control (49 Jobs) spread over the 150 entries that interrupted log's Jobs (the cycle test, R18.1)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_send: 2854 cycles (measured, rsk-hil release-timing record, 222760 runs, max 2283 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: one Endpoint send SVC: the checks, the slot, the word copy into the channel, and the arrival release when declared (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_recv: 1248 cycles (measured, rsk-hil release-timing record, 453355 runs, max 998 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: one Endpoint receive SVC: the checks, the oldest slot, and the word copy into the Partition (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included).

Result **FAIL** (utilization 103 %). | Task | Level | WCRT (ms) | Deadline (ms) | Observed max (ms) | Jobs | Verdict |
|---|---|---|---|---|---|---|
| `part0.control` | A | 0.000 | 10.000 | 0.939 | 18000 | not schedulable: no WCRT to hold |
| `part0.echo` | A | 0.000 | 20.000 | 0.270 | 5999 | not schedulable: no WCRT to hold |
| `part0.sensor` | A | 0.000 | 20.000 | 6.013 | 8999 | not schedulable: no WCRT to hold |
| `part1.log` | C | 0.000 | 40.000 | 4.574 | 4500 | not schedulable: no WCRT to hold |
| `part1.pulse` | C | 0.000 | 15.000 | 5.892 | 9999 | not schedulable: no WCRT to hold |
| `part2.filter` | B | 0.000 | 25.000 | 6.486 | 7200 | not schedulable: no WCRT to hold |
| `part2.sampler` | B | 0.000 | 100.000 | 4.955 | 1800 | not schedulable: no WCRT to hold |

The plain configuration's analysis is not a PASS: the schedulability claim under measured timing does not hold for this set.

Verdict: **FAIL**
