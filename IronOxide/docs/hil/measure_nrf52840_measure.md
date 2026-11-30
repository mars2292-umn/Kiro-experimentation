# HIL release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:9d63eed7186974db7493ddc38be172ba9fa73049d1d2600f628cab7548db4342

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.6 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 1799 of 1800 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x20000, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 1 at the end |
| EasyDMA footprint (HW-15) at 8 Mbps | pass | the transfers of 100 ms wrote the 64-byte receive buffer and neither of the 8-byte guards below and above it; the buffer was read only after its transfer was taken back and the peripheral reported STOPPED |
| EasyDMA footprint (HW-15) at 1 Mbps | pass | the transfers of 100 ms wrote the 64-byte receive buffer and neither of the 8-byte guards below and above it; the buffer was read only after its transfer was taken back and the peripheral reported STOPPED |
| EasyDMA footprint (HW-15) at 125 kbps | pass | the transfers of 100 ms wrote the 64-byte receive buffer and neither of the 8-byte guards below and above it; the buffer was read only after its transfer was taken back and the peripheral reported STOPPED |
| EasyDMA footprint (HW-15) at 8 Mbps on SPIM1 | pass | the transfers of 100 ms wrote the 64-byte receive buffer and neither of the 8-byte guards below and above it; the buffer was read only after its transfer was taken back and the peripheral reported STOPPED |
| loop iterations (R34.9, R35.4) | pass | 8 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 2 below the bound with the justification recorded, 0 below without one, 5 never completed in this configuration, 1 not observed |
| target run | pass | RSK-OK after 195 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 288503 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (7 below 4 ticks, 22 below 8, 73 below 16); 6425 pended by software, the instant reached |
| release timing (R9.10) | pass | 40495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 7759 cycles (121.2 µs) against J_rel 12500 cycles |
| Kernel events | pass | 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 0 actions recorded (0 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 16340 cycles (255.3 µs) over 4264965 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 5858 cycles (91.5 µs) over 4338807 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 9999 stimulus pulses answered (target counted 9999; 10832 rises and 10001 response edges in the capture); latency 100 to 5130 µs, median 110 µs, 0 later than 15 ms; Δ_stamp observed 5928 cycles (92.6 µs) against the exported bound 8000 cycles; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 39.6 % of the run, the Kernel 35.4 % over 1303291 entries; runs per Task [18042, 6004, 20999, 5247, 10138, 7200, 1802] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 29553 cycles (0.462 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 28800 cycles (0.450 ms at 100000 samples/s; 18042 runs for 18000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:405 | 10_000_000 | 331 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:443 | 50_000_000 | 0 | not run |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:216 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:424 | 10_000_000 | 201 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 17999 | 7759 / 121.2 | 3665 | 2^12:16115 2^13:1884 |
| 2 | 8999 | 5975 / 93.4 | 3340 | 2^12:8926 2^13:73 |
| 3 | 4499 | 7759 / 121.2 | 3727 | 2^12:4188 2^13:311 |
| 5 | 7199 | 7759 / 121.2 | 3685 | 2^12:6906 2^13:293 |
| 6 | 1799 | 7759 / 121.2 | 4030 | 2^12:1581 2^13:218 |

Releases recorded: 40495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 1.037 | 0 | 0 | 0 |
| 1 | 5999 | 0.260 | 0 | 0 | 0 |
| 2 | 8999 | 6.025 | 0 | 0 | 0 |
| 3 | 4500 | 4.638 | 0 | 0 | 0 |
| 4 | 9999 | 5.141 | 10000 | 2208 | 2002 |
| 5 | 7200 | 6.486 | 0 | 0 | 0 |
| 6 | 1800 | 11.009 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 29553 / 0.462 (min 18063, mean 20469) | 0 above the Budget; 2^15:18000 |
| Task 1 entry | 5999 | 7497 / 0.117 (min 3555, mean 3659) | 0 above the Budget; 2^12:5996 2^13:3 |
| Task 2 entry | 8999 | 347996 / 5.437 (min 337589, mean 339666) | 0 above the Budget; 2^15:8999 |
| Task 3 entry | 4500 | 220993 / 3.453 (min 204921, mean 213579) | 0 above the Budget; 2^15:4500 |
| Task 4 entry | 9999 | 15894 / 0.248 (min 3629, mean 4201) | 0 above the Budget; 2^12:8822 2^13:1038 2^14:139 |
| Task 5 entry | 7200 | 23561 / 0.368 (min 10337, mean 14130) | 0 above the Budget; 2^14:4997 2^15:2203 |
| Task 6 entry | 1800 | 32049 / 0.501 (min 8582, mean 11104) | 0 above the Budget; 2^14:1785 2^15:15 |
| Task 0 on Resource 0 | 18000 | 4530 / 0.071 | |
| Task 0 on Resource 1 | 18000 | 4400 / 0.069 | |
| Task 2 on Resource 0 | 8999 | 327492 / 5.117 | |
| Task 2 on Resource 1 | 17998 | 4609 / 0.072 | |
| Task 5 on Resource 2 | 7200 | 4686 / 0.073 | |
| Task 6 on Resource 2 | 1800 | 8429 / 0.132 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 56497 | 3101 / 48.45 | 2905 |
| timer | 49384 | 4041 / 63.14 | 3051 |
| intake | 10000 | 2346 / 36.66 | 2150 |
| lock | 71997 | 455 / 7.11 | 453 |
| unlock | 71997 | 1797 / 28.08 | 1531 |
| job_end | 56497 | 1922 / 30.03 | 1653 |
| now | 3879358 | 237 / 3.70 | 235 |
| raise | 6000 | 1910 / 29.84 | 1862 |
| dma | 1855 | 731 / 11.42 | 543 |
| epilogue | 56497 | 1275 / 19.92 | 622 |
| view | 69381 | 327 / 5.11 | 294 |
| send | 44552 | 2194 / 34.28 | 2047 |
| recv | 90671 | 932 / 14.56 | 833 |

Entries that interrupted an executing Job: Task 0: 2770, Task 1: 3, Task 2: 28632, Task 3: 2718, Task 4: 1455, Task 5: 1124, Task 6: 1172

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 2 (timer), 5610 cycles; Task 1: 1 (timer), 2949 cycles; Task 2: 6 (dispatch, timer, intake), 17275 cycles; Task 3: 3 (dispatch, timer, intake), 8460 cycles; Task 4: 3 (dispatch, timer), 10159 cycles; Task 5: 1 (timer), 3073 cycles; Task 6: 4 (dispatch, timer), 12176 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179930.000 ms, 4147 cycles
- Task 0 at 179940.000 ms, 3267 cycles
- Task 2 at 179945.000 ms, 3267 cycles
- Task 0 at 179950.000 ms, 3871 cycles
- Task 5 at 179950.000 ms, 3871 cycles
- Task 0 at 179960.000 ms, 3515 cycles
- Task 3 at 179960.000 ms, 3515 cycles
- Task 2 at 179965.000 ms, 3267 cycles
- Task 0 at 179970.000 ms, 3723 cycles
- Task 5 at 179975.000 ms, 3267 cycles
- Task 0 at 179980.000 ms, 3267 cycles
- Task 0 at 179990.000 ms, 3195 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 4264965 of them, the longest 16340 cycles (255.3 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 3945724 |
| 1024 to 2047 (16.0 to 32.0 µs) | 150671 |
| 2048 to 4095 (32.0 to 64.0 µs) | 100507 |
| 4096 to 8191 (64.0 to 128.0 µs) | 61564 |
| 8192 to 16383 (128.0 to 256.0 µs) | 6499 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 53489 | 16340 / 255.3 |
| timer | 31199 | 14580 / 227.8 |
| job_end | 4147671 | 4505 / 70.4 |
| epilogue | 32606 | 4109 / 64.2 |

The longest one's 4 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | intake, exception 40 pending | 0 | 2625 | 2625 / 41.0 | 0 / 0.0 |
| 2 | dispatch, started a Job, exception 24 pending | 2913 | 6303 | 3390 / 53.0 | 288 / 4.5 |
| 3 | timer, exception 36 pending | 6581 | 12439 | 5858 / 91.5 | 278 / 4.3 |
| 4 | dispatch, started a Job | 12734 | 16340 | 3606 / 56.3 | 295 / 4.6 |

Rust halves 15479 cycles (241.9 µs), between them 861 cycles (13.5 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 4338807 of them, the longest 5858 cycles (91.5 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3658 / 57.2 |
| timer | 5858 / 91.5 |
| job_end | 2510 / 39.2 |
| epilogue | 4300 / 67.2 |

## The Kernel's events

3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 548030 | 18042 | 0.450 |
| 1 | 24891 | 6004 | 0.110 |
| 2 | 4828820 | 20999 | 5.290 |
| 3 | 1497673 | 5247 | 3.420 |
| 4 | 49667 | 10138 | 0.170 |
| 5 | 146272 | 7200 | 0.360 |
| 6 | 28084 | 1802 | 0.420 |
| none | 10872960 | 43606 | 9.440 |

## Commands

    probe-rs download --chip nRF52840_xxAA --probe 1366:1061:001050279833 --disable-progressbars /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/thumbv7em-none-eabihf/release/hil-stimulus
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
loop:part0:sensor:hold=331
loop:part0:sensor:late=0
loop:part1:spin_ms:spin=0
loop:part1:log:busy=201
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
     Finished in 9.11s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_measure.json, with docs/hil/kernel_timing_nrf52840_cycles.json, docs/hil/kernel_timing_nrf52840_cycles_fpu.json): exit 0. Statement: MEASURED Kernel_Timing_Parameters (task 19.3; measurement-based with a margin, not a guaranteed bound, R34.6): measured WCET_Records of the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,plain-measure)` (sha256:9d63eed7186974db7493ddc38be172ba9fa73049d1d2600f628cab7548db4342) of the Build_Manifest, not the analysed Flight_Build; the Kernel_Timing_Parameters' binary sha256:5879d040865e60a049c2eb5caf52dedb0dd24c598f3149372417000d242f8c54 is the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,cycles-fpu)` of the Build_Manifest, not the analysed Flight_Build; delta_lock_in: 572 cycles (measured, rsk-hil release-timing record, 317 runs, max 457 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one lock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_lock_out: 2247 cycles (measured, rsk-hil release-timing record, 71997 runs, max 1797 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: one unlock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dispatch: 3877 cycles (measured, rsk-hil release-timing record, 56497 runs, max 3101 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: one dispatch entry: the Job selected, its view loaded, its frame built (the Rust half; the stub's cycles are Δ_entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_complete: 4037 cycles (measured, rsk-hil release-timing record, 580 runs, max 3229 +25%, scenarios: nrf52840_cycles (2 s), conditions: the Job-end SVC plus the unwind's epilogue (the Rust halves), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_timer: 5052 cycles (measured, rsk-hil release-timing record, 49384 runs, max 4041 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: one time-base entry: every due timed event served (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_stamp: 7410 cycles (measured, rsk-hil release-timing record, 10000 runs, max 5928 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: from the Release_Source edge, latched by the time base through PPI (GPIOTE IN[0] to TIMER0 CAPTURE[3]), to the intake handler's timestamp of the event: the masking of any Kernel entry in progress, the exception entry, and the handler's own read (1482 ticks at 16000000 per cycle group of 4; the Kernel's record, task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); l_kernel: 7323 cycles (measured, rsk-hil release-timing record, 4338807 runs, max 5858 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: the longest hold of the run: the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler from its Rust half's beginning to its end with the unwind it runs before it returns (5858 cycles over 1 entries, closed by a timer entry; the longest single Rust half 4041; the longest run of entries back to back, each taken at an exception return and charged by the Analyzer as its own event's interference, 16340 cycles) (task 19.3, 11.13; a static cycle bound needs a timing model the loop-bound report of PR-16 does not give)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_fp_save: 63 cycles (measured, rsk-hil release-timing record, 136 runs, max 50 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the extended frame's stacking at an exception entry with the context active: half of the floating-point context stacking per interrupting entry (100 cycles: filter's excess over control per entry, 2215, less Δ_entry of the plain cycle configuration, 2187, is 28, below the method's resolution of 100 cycles, which is recorded instead; the FPU Task's 49 Jobs, 136 interrupting entries; task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_fp_restore: 63 cycles (measured, rsk-hil release-timing record, 136 runs, max 50 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the extended frame's unstacking at the return: half of the floating-point context stacking per interrupting entry (100 cycles: filter's excess over control per entry, 2215, less Δ_entry of the plain cycle configuration, 2187, is 28, below the method's resolution of 100 cycles, which is recorded instead; the FPU Task's 49 Jobs, 136 interrupting entries; task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_detect: 5052 cycles (measured, rsk-hil release-timing record, 49384 runs, max 4041 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: the time-base entry that serves a Budget or deadline event (the Rust half of a timer entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_wake: 7410 cycles (measured, rsk-hil release-timing record, 5981 runs, max 5928 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: from a Release_Source edge that arrived with no Job executing (the processor in the idle activity's WFI), latched by the time base through PPI, to the intake handler's timestamp: the wake-up from sleep, with the exception entry and the handler's read of the time base after it (an upper bound of the wake-up alone)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); j_rel: 9699 cycles (measured, rsk-hil release-timing record, 40495 runs, max 7759 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: the lag from a periodic nominal instant to the Release becoming effective, the Kernel's own record (R9.10)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_svc: 297 cycles (measured, rsk-hil release-timing record, 3879358 runs, max 237 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: the now SVC, the service with the least work (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dma_write: 930 cycles (measured, rsk-hil release-timing record, 1 runs, max 744 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one EasyDMA request SVC, validation and the register writes (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_view: 409 cycles (measured, rsk-hil release-timing record, 730 runs, max 327 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one MPU view load inside a dispatch (its own cycles; inside Δ_dispatch, exported for review, R13.6), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_entry: 2734 cycles (measured, rsk-hil release-timing record, 157 runs, max 2187 +25%, scenarios: nrf52840_cycles (2 s), conditions: the cycles a Kernel entry charges the Job it interrupts outside the charge points: log's excess over control (49 Jobs) spread over the 157 entries that interrupted log's Jobs (the cycle test, R18.1)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_send: 2743 cycles (measured, rsk-hil release-timing record, 44552 runs, max 2194 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: one Endpoint send SVC: the checks, the slot, the word copy into the channel, and the arrival release when declared (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_recv: 1165 cycles (measured, rsk-hil release-timing record, 90671 runs, max 932 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: one Endpoint receive SVC: the checks, the oldest slot, and the word copy into the Partition (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included).

Result **PASS** (utilization 96 %). | Task | Level | WCRT (ms) | Deadline (ms) | Observed max (ms) | Jobs | Verdict |
|---|---|---|---|---|---|---|
| `part0.control` | A | 9.179 | 10.000 | 1.037 | 18000 | within |
| `part0.echo` | A | 12.037 | 20.000 | 0.260 | 5999 | within |
| `part0.sensor` | A | 13.374 | 20.000 | 6.025 | 8999 | within |
| `part1.log` | C | 39.709 | 40.000 | 4.638 | 4500 | within |
| `part1.pulse` | C | 14.520 | 15.000 | 5.141 | 9999 | within |
| `part2.filter` | B | 17.634 | 25.000 | 6.486 | 7200 | within |
| `part2.sampler` | B | 79.183 | 100.000 | 11.009 | 1800 | within |

Verdict: **pass**
