# HIL release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:b8e10aa04790676d4b7ad4b067475a3546efa4de832213b7570c0ea682a223a5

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
| compare arms (HW-12, ASM-19) | pass | 288318 compares left to the hardware, the closest 5 ticks ahead of the counter captured after the write (0 below 4 ticks, 7 below 8, 98 below 16); 3454 pended by software, the instant reached |
| release timing (R9.10) | pass | 40495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 6800 cycles (106.2 µs) against J_rel 12500 cycles |
| Kernel events | pass | 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 0 actions recorded (0 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 18368 cycles (287.0 µs) over 3910357 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 5570 cycles (87.0 µs) over 3984611 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 9999 stimulus pulses answered (target counted 9999; 10758 rises and 10000 response edges in the capture); latency 100 to 4430 µs, median 110 µs, 0 later than 15 ms; Δ_stamp observed 4972 cycles (77.7 µs) against the exported bound 8000 cycles; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 39.8 % of the run, the Kernel 35.8 % over 1290353 entries; runs per Task [18045, 5999, 20998, 5248, 9998, 7292, 1800] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 30480 cycles (0.476 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 29440 cycles (0.460 ms at 100000 samples/s; 18045 runs for 18000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:409 | 10_000_000 | 301 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:447 | 50_000_000 | 0 | not run |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:-` | apps/p1-demo/part1/src/lib.rs:205 | 4_000_000 | - | not observed |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:236 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:444 | 10_000_000 | 183 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 17999 | 5716 / 89.3 | 3667 | 2^12:15506 2^13:2493 |
| 2 | 8999 | 6800 / 106.2 | 3262 | 2^12:8908 2^13:91 |
| 3 | 4499 | 5716 / 89.3 | 3599 | 2^12:4297 2^13:202 |
| 5 | 7199 | 6800 / 106.2 | 3668 | 2^12:5982 2^13:1217 |
| 6 | 1799 | 4124 / 64.4 | 3906 | 2^12:1599 2^13:200 |

Releases recorded: 40495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 0.939 | 0 | 0 | 0 |
| 1 | 5999 | 0.321 | 0 | 0 | 0 |
| 2 | 8999 | 6.070 | 0 | 0 | 0 |
| 3 | 4500 | 4.579 | 0 | 0 | 0 |
| 4 | 9999 | 4.453 | 10000 | 2287 | 2053 |
| 5 | 7200 | 6.538 | 0 | 0 | 0 |
| 6 | 1800 | 4.964 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 30480 / 0.476 (min 18927, mean 21280) | 0 above the Budget; 2^15:18000 |
| Task 1 entry | 5999 | 7451 / 0.116 (min 3684, mean 3942) | 0 above the Budget; 2^12:5722 2^13:277 |
| Task 2 entry | 8999 | 348731 / 5.449 (min 338466, mean 340817) | 0 above the Budget; 2^15:8999 |
| Task 3 entry | 4500 | 226369 / 3.537 (min 205829, mean 215284) | 0 above the Budget; 2^15:4500 |
| Task 4 entry | 9999 | 7573 / 0.118 (min 3774, mean 3807) | 0 above the Budget; 2^12:9991 2^13:8 |
| Task 5 entry | 7200 | 26125 / 0.408 (min 10809, mean 14183) | 0 above the Budget; 2^14:5111 2^15:2089 |
| Task 6 entry | 1800 | 27466 / 0.429 (min 8962, mean 9055) | 0 above the Budget; 2^14:1794 2^15:6 |
| Task 0 on Resource 0 | 18000 | 8156 / 0.127 | |
| Task 0 on Resource 1 | 18000 | 4382 / 0.068 | |
| Task 2 on Resource 0 | 8999 | 326017 / 5.094 | |
| Task 2 on Resource 1 | 17998 | 4502 / 0.070 | |
| Task 5 on Resource 2 | 7200 | 6503 / 0.102 | |
| Task 6 on Resource 2 | 1800 | 679 / 0.011 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 56497 | 3280 / 51.25 | 3044 |
| timer | 46228 | 3870 / 60.47 | 2969 |
| intake | 10000 | 2465 / 38.52 | 2228 |
| lock | 71997 | 517 / 8.08 | 515 |
| unlock | 71997 | 1846 / 28.84 | 1589 |
| job_end | 56497 | 2096 / 32.75 | 1754 |
| now | 3528313 | 303 / 4.73 | 300 |
| raise | 6000 | 2049 / 32.02 | 1927 |
| dma | 1860 | 809 / 12.64 | 627 |
| epilogue | 56497 | 1345 / 21.02 | 681 |
| view | 69334 | 335 / 5.23 | 303 |
| send | 44552 | 2280 / 35.62 | 2131 |
| recv | 90671 | 988 / 15.44 | 897 |

Entries that interrupted an executing Job: Task 0: 2308, Task 1: 277, Task 2: 28876, Task 3: 2768, Task 4: 4, Task 5: 194, Task 6: 2

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 2 (timer), 5432 cycles; Task 1: 1 (timer), 2752 cycles; Task 2: 6 (dispatch, timer, intake), 17640 cycles; Task 3: 3 (dispatch, timer, intake), 8422 cycles; Task 4: 1 (timer), 2768 cycles; Task 5: 2 (dispatch, intake), 5626 cycles; Task 6: none

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179930.000 ms, 4008 cycles
- Task 0 at 179940.000 ms, 3184 cycles
- Task 2 at 179945.000 ms, 3176 cycles
- Task 0 at 179950.000 ms, 3632 cycles
- Task 5 at 179950.000 ms, 3632 cycles
- Task 0 at 179960.000 ms, 3452 cycles
- Task 3 at 179960.000 ms, 3452 cycles
- Task 2 at 179965.000 ms, 3184 cycles
- Task 0 at 179970.000 ms, 4080 cycles
- Task 5 at 179975.000 ms, 3180 cycles
- Task 0 at 179980.000 ms, 3184 cycles
- Task 0 at 179990.000 ms, 3224 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 3910357 of them, the longest 18368 cycles (287.0 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 3591212 |
| 1024 to 2047 (16.0 to 32.0 µs) | 147561 |
| 2048 to 4095 (32.0 to 64.0 µs) | 93113 |
| 4096 to 8191 (64.0 to 128.0 µs) | 70948 |
| 8192 to 16383 (128.0 to 256.0 µs) | 7522 |
| 16384 to 32767 (256.0 to 512.0 µs) | 1 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 56003 | 18368 / 287.0 |
| timer | 28246 | 12122 / 189.4 |
| job_end | 3793712 | 2612 / 40.8 |
| epilogue | 32396 | 4343 / 67.9 |

The longest one's 6 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | job_end, an unwind follows, exception 24 pending | 0 | 2491 | 2491 / 38.9 | 0 / 0.0 |
| 2 | epilogue, exception 24 pending | 2683 | 3435 | 752 / 11.8 | 192 / 3.0 |
| 3 | timer, exception 39 pending | 3760 | 7124 | 3364 / 52.6 | 325 / 5.1 |
| 4 | dispatch, started a Job, exception 22 pending | 7418 | 10949 | 3531 / 55.2 | 294 / 4.6 |
| 5 | intake, exception 40 pending | 11278 | 14312 | 3034 / 47.4 | 329 / 5.1 |
| 6 | dispatch, started a Job | 14613 | 18368 | 3755 / 58.7 | 301 / 4.7 |

Rust halves 16927 cycles (264.5 µs), between them 1441 cycles (22.5 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 3984611 of them, the longest 5570 cycles (87.0 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3856 / 60.2 |
| timer | 5570 / 87.0 |
| job_end | 2612 / 40.8 |
| epilogue | 4572 / 71.4 |

## The Kernel's events

3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 571924 | 18045 | 0.460 |
| 1 | 28047 | 5999 | 0.100 |
| 2 | 4846094 | 20998 | 5.270 |
| 3 | 1510127 | 5248 | 3.460 |
| 4 | 42986 | 9998 | 0.110 |
| 5 | 147756 | 7292 | 0.340 |
| 6 | 22289 | 1800 | 0.410 |
| none | 10827076 | 43652 | 9.360 |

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
loop:part0:sensor:hold=301
loop:part0:sensor:late=0
loop:part1:spin_ms:spin=0
loop:part1:log:busy=183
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
     Finished in 8.64s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_measure.json, with docs/hil/kernel_timing_nrf52840_cycles.json, docs/hil/kernel_timing_nrf52840_cycles_fpu.json): exit 0. Statement: MEASURED Kernel_Timing_Parameters (task 19.3; measurement-based with a margin, not a guaranteed bound, R34.6): measured WCET_Records of the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,plain-measure)` (sha256:b8e10aa04790676d4b7ad4b067475a3546efa4de832213b7570c0ea682a223a5) of the Build_Manifest, not the analysed Flight_Build; the Kernel_Timing_Parameters' binary sha256:e43bb2f9f2032be3c0c689f1b47deff65abf529b0869bb9056300f11b69fcc25 is the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,cycles-fpu)` of the Build_Manifest, not the analysed Flight_Build; delta_lock_in: 640 cycles (measured, rsk-hil release-timing record, 634 runs, max 512 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one lock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_lock_out: 2303 cycles (measured, rsk-hil release-timing record, 634 runs, max 1842 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one unlock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dispatch: 4028 cycles (measured, rsk-hil release-timing record, 898 runs, max 3222 +25%, scenarios: nrf52840_cycles (2 s), conditions: one dispatch entry: the Job selected, its view loaded, its frame built (the Rust half; the stub's cycles are Δ_entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_complete: 4285 cycles (measured, rsk-hil release-timing record, 898 runs, max 3428 +25%, scenarios: nrf52840_cycles (2 s), conditions: the Job-end SVC plus the unwind's epilogue (the Rust halves), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_timer: 4655 cycles (measured, rsk-hil release-timing record, 770 runs, max 3724 +25%, scenarios: nrf52840_cycles (2 s), conditions: one time-base entry: every due timed event served (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_stamp: 6981 cycles (measured, rsk-hil release-timing record, 19999 runs, max 6070 +15%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: from the Release_Source edge, latched by the time base through PPI (GPIOTE IN[0] to TIMER0 CAPTURE[3]), to the intake handler's timestamp of the event: the masking of any Kernel entry in progress, the exception entry, and the handler's own read (1193 ticks at 16000000 per cycle group of 4; the Kernel's record, task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included/the parts (2026-12-06): the longest hold of the run, 5570 cycles over 3984643 holds, plus the clear path, 444 cycles, the largest lag of the 6584 edges that arrived with no hold in progress: 6014 cycles; the run's own largest lag: 4772 cycles; the record's value is the larger, the parts' sum); l_kernel: 8818 cycles (measured, rsk-hil release-timing record, 79912 runs, max 7054 +25%, scenarios: nrf52840_cycles (2 s), conditions: the longest Kernel entry of the run (every entry masks preemption, DD-01): the largest Rust half of any kind plus the stub's measured 3316 cycles outside the charge points (Δ_entry) (task 19.3, 11.13; a static cycle bound needs a timing model the loop-bound report of PR-16 does not give)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_fp_save: 149 cycles (measured, rsk-hil release-timing record, 198 runs, max 119 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the extended frame's stacking at an exception entry with the context active: half of the floating-point context stacking per interrupting entry (238 cycles: filter's excess over control per entry, 3554, less Δ_entry of the plain cycle configuration, 3316, is 238; the FPU Task's 49 Jobs, 100 interrupting entries; task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_fp_restore: 149 cycles (measured, rsk-hil release-timing record, 198 runs, max 119 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the extended frame's unstacking at the return: half of the floating-point context stacking per interrupting entry (238 cycles: filter's excess over control per entry, 3554, less Δ_entry of the plain cycle configuration, 3316, is 238; the FPU Task's 49 Jobs, 100 interrupting entries; task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_detect: 4655 cycles (measured, rsk-hil release-timing record, 770 runs, max 3724 +25%, scenarios: nrf52840_cycles (2 s), conditions: the time-base entry that serves a Budget or deadline event (the Rust half of a timer entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_wake: 6981 cycles (measured, rsk-hil release-timing record, 11724 runs, max 6070 +15%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: from a Release_Source edge that arrived with no Job executing (the processor in the idle activity's WFI), latched by the time base through PPI, to the intake handler's timestamp: the wake-up from sleep, with the exception entry and the handler's read of the time base after it (an upper bound of the wake-up alone)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included/the parts (2026-12-06): the longest hold of the run, 5570 cycles over 3984643 holds, plus the clear path, 444 cycles, the largest lag of the 6584 edges that arrived with no hold in progress: 6014 cycles; the run's own largest lag: 3980 cycles; the record's value is the larger, the parts' sum); j_rel: 7820 cycles (measured, rsk-hil release-timing record, 80990 runs, max 6800 +15%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: the lag from a periodic nominal instant to the Release becoming effective, the Kernel's own record (R9.10)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_svc: 363 cycles (measured, rsk-hil release-timing record, 73624 runs, max 290 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the now SVC, the service with the least work (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dma_write: 977 cycles (measured, rsk-hil release-timing record, 2 runs, max 781 +25%, scenarios: nrf52840_cycles (2 s), conditions: one EasyDMA request SVC, validation and the register writes (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_view: 419 cycles (measured, rsk-hil release-timing record, 1132 runs, max 335 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one MPU view load inside a dispatch (its own cycles; inside Δ_dispatch, exported for review, R13.6), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_entry: 4163 cycles (measured, rsk-hil release-timing record, 236 runs, max 3330 +25%, scenarios: nrf52840_cycles (2 s), conditions: the cycles a Kernel entry charges the Job it interrupts outside the charge points: log's excess over control (49 Jobs) spread over the 118 entries that interrupted log's Jobs (the cycle test, R18.1)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_send: 2627 cycles (measured, rsk-hil release-timing record, 89104 runs, max 2284 +15%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: one Endpoint send SVC: the checks, the slot, the word copy into the channel, and the arrival release when declared (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_recv: 1137 cycles (measured, rsk-hil release-timing record, 181342 runs, max 988 +15%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: one Endpoint receive SVC: the checks, the oldest slot, and the word copy into the Partition (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included).

Result **PASS** (utilization 94 %). | Task | Level | WCRT (ms) | Deadline (ms) | Observed max (ms) | Jobs | Verdict |
|---|---|---|---|---|---|---|
| `part0.control` | A | 8.861 | 10.000 | 0.939 | 18000 | within |
| `part0.echo` | A | 9.933 | 20.000 | 0.321 | 5999 | within |
| `part0.sensor` | A | 13.154 | 20.000 | 6.070 | 8999 | within |
| `part1.log` | C | 38.962 | 40.000 | 4.579 | 4500 | within |
| `part1.pulse` | C | 14.175 | 15.000 | 4.453 | 9999 | within |
| `part2.filter` | B | 17.078 | 25.000 | 6.538 | 7200 | within |
| `part2.sampler` | B | 39.849 | 100.000 | 4.964 | 1800 | within |

Verdict: **pass**
