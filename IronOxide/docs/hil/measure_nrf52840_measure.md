# HIL release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:302cb997256d0206df819e4c902b0bfbc48a5c51238e5b256e6d4b7c40ac8572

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
| target run | pass | RSK-OK after 193 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 287935 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (7 below 4 ticks, 36 below 8, 55 below 16); 3829 pended by software, the instant reached |
| release timing (R9.10) | pass | 40495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 5848 cycles (91.4 µs) against J_rel 12500 cycles |
| Kernel events | pass | 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 0 actions recorded (0 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 18758 cycles (293.1 µs) over 3911528 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 5570 cycles (87.0 µs) over 3984566 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 9999 stimulus pulses answered (target counted 9999; 10748 rises and 10000 response edges in the capture); latency 100 to 4870 µs, median 110 µs, 0 later than 15 ms; Δ_stamp observed 4688 cycles (73.2 µs) against the exported bound 8000 cycles; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 39.8 % of the run, the Kernel 35.8 % over 1290251 entries; runs per Task [18037, 5999, 20999, 5123, 9998, 7248, 1821] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 31643 cycles (0.494 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 30720 cycles (0.480 ms at 100000 samples/s; 18037 runs for 18000 Jobs) |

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
| 0 | 17999 | 5848 / 91.4 | 3627 | 2^12:16210 2^13:1789 |
| 2 | 8999 | 4556 / 71.2 | 3239 | 2^12:8998 2^13:1 |
| 3 | 4499 | 4168 / 65.1 | 3598 | 2^12:4298 2^13:201 |
| 5 | 7199 | 4572 / 71.4 | 3631 | 2^12:6201 2^13:998 |
| 6 | 1799 | 4124 / 64.4 | 3905 | 2^12:1599 2^13:200 |

Releases recorded: 40495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 1.059 | 0 | 0 | 0 |
| 1 | 5999 | 0.277 | 0 | 0 | 0 |
| 2 | 8999 | 6.028 | 0 | 0 | 0 |
| 3 | 4500 | 4.890 | 0 | 0 | 0 |
| 4 | 9999 | 4.881 | 10000 | 2275 | 2051 |
| 5 | 7200 | 6.433 | 0 | 0 | 0 |
| 6 | 1800 | 11.055 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 31643 / 0.494 (min 18927, mean 21610) | 0 above the Budget; 2^15:18000 |
| Task 1 entry | 5999 | 7951 / 0.124 (min 3684, mean 3802) | 0 above the Budget; 2^12:5993 2^13:6 |
| Task 2 entry | 8999 | 346322 / 5.411 (min 338466, mean 340540) | 0 above the Budget; 2^15:8999 |
| Task 3 entry | 4500 | 225081 / 3.517 (min 205813, mean 215096) | 0 above the Budget; 2^15:4500 |
| Task 4 entry | 9999 | 7976 / 0.125 (min 3774, mean 3807) | 0 above the Budget; 2^12:9986 2^13:13 |
| Task 5 entry | 7200 | 25849 / 0.404 (min 10809, mean 14163) | 0 above the Budget; 2^14:5130 2^15:2070 |
| Task 6 entry | 1800 | 27299 / 0.427 (min 8962, mean 9114) | 0 above the Budget; 2^14:1794 2^15:6 |
| Task 0 on Resource 0 | 18000 | 8196 / 0.128 | |
| Task 0 on Resource 1 | 18000 | 7562 / 0.118 | |
| Task 2 on Resource 0 | 8999 | 329005 / 5.141 | |
| Task 2 on Resource 1 | 17998 | 4375 / 0.068 | |
| Task 5 on Resource 2 | 7200 | 4547 / 0.071 | |
| Task 6 on Resource 2 | 1800 | 6404 / 0.100 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 56497 | 3268 / 51.06 | 3044 |
| timer | 46220 | 3870 / 60.47 | 2972 |
| intake | 10000 | 2453 / 38.33 | 2226 |
| lock | 71997 | 517 / 8.08 | 515 |
| unlock | 71997 | 1850 / 28.91 | 1587 |
| job_end | 56497 | 2096 / 32.75 | 1754 |
| now | 3528276 | 303 / 4.73 | 300 |
| raise | 6000 | 2049 / 32.02 | 1935 |
| dma | 1860 | 809 / 12.64 | 627 |
| epilogue | 56497 | 1345 / 21.02 | 679 |
| view | 69186 | 335 / 5.23 | 302 |
| send | 44552 | 2284 / 35.69 | 2130 |
| recv | 90671 | 988 / 15.44 | 897 |

Entries that interrupted an executing Job: Task 0: 4047, Task 1: 6, Task 2: 28176, Task 3: 2492, Task 4: 7, Task 5: 137, Task 6: 43

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer, intake), 8120 cycles; Task 1: 1 (timer), 2940 cycles; Task 2: 4 (dispatch, timer), 11518 cycles; Task 3: 3 (dispatch, timer, intake), 8373 cycles; Task 4: 1 (timer), 2884 cycles; Task 5: 2 (dispatch, intake), 5606 cycles; Task 6: 2 (dispatch, timer), 6194 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179930.000 ms, 3756 cycles
- Task 0 at 179940.000 ms, 3184 cycles
- Task 2 at 179945.000 ms, 3184 cycles
- Task 0 at 179950.000 ms, 4368 cycles
- Task 5 at 179950.000 ms, 4368 cycles
- Task 0 at 179960.000 ms, 3452 cycles
- Task 3 at 179960.000 ms, 3452 cycles
- Task 2 at 179965.000 ms, 3184 cycles
- Task 0 at 179970.000 ms, 3932 cycles
- Task 5 at 179975.000 ms, 3180 cycles
- Task 0 at 179980.000 ms, 3184 cycles
- Task 0 at 179990.000 ms, 3116 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 3911528 of them, the longest 18758 cycles (293.1 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 3591763 |
| 1024 to 2047 (16.0 to 32.0 µs) | 148035 |
| 2048 to 4095 (32.0 to 64.0 µs) | 93636 |
| 4096 to 8191 (64.0 to 128.0 µs) | 70947 |
| 8192 to 16383 (128.0 to 256.0 µs) | 7088 |
| 16384 to 32767 (256.0 to 512.0 µs) | 59 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 56150 | 18758 / 293.1 |
| timer | 28428 | 12513 / 195.5 |
| job_end | 3793991 | 5663 / 88.5 |
| epilogue | 32959 | 4357 / 68.1 |

The longest one's 6 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | job_end, an unwind follows, exception 41 pending | 0 | 2544 | 2544 / 39.8 | 0 / 0.0 |
| 2 | epilogue, exception 24 pending | 2736 | 3489 | 753 / 11.8 | 192 / 3.0 |
| 3 | timer, exception 41 pending | 3814 | 7306 | 3492 / 54.6 | 325 / 5.1 |
| 4 | dispatch, started a Job, exception 22 pending | 7600 | 11211 | 3611 / 56.4 | 294 / 4.6 |
| 5 | intake, exception 40 pending | 11540 | 14614 | 3074 / 48.0 | 329 / 5.1 |
| 6 | dispatch, started a Job | 14915 | 18758 | 3843 / 60.0 | 301 / 4.7 |

Rust halves 17317 cycles (270.6 µs), between them 1441 cycles (22.5 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 3984566 of them, the longest 5570 cycles (87.0 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3844 / 60.1 |
| timer | 5570 / 87.0 |
| job_end | 2619 / 40.9 |
| epilogue | 4572 / 71.4 |

## The Kernel's events

3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 581054 | 18037 | 0.480 |
| 1 | 26835 | 5999 | 0.110 |
| 2 | 4842577 | 20999 | 5.310 |
| 3 | 1508086 | 5123 | 3.430 |
| 4 | 43036 | 9998 | 0.110 |
| 5 | 147291 | 7248 | 0.360 |
| 6 | 22623 | 1821 | 0.410 |
| none | 10825044 | 43802 | 9.410 |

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
     Finished in 8.77s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_measure.json, with docs/hil/kernel_timing_nrf52840_response.json): exit 1. Statement: MEASURED Kernel_Timing_Parameters (task 19.3; measurement-based with a margin, not a guaranteed bound, R34.6): measured WCET_Records of the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,plain-measure)` (sha256:302cb997256d0206df819e4c902b0bfbc48a5c51238e5b256e6d4b7c40ac8572) of the Build_Manifest, not the analysed Flight_Build; the Kernel_Timing_Parameters' binary sha256:6dfbad09b31e89c49e0855c2c8c68b7de09811fbcea86b93ae8bce1316cf5705 is the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,response)` of the Build_Manifest, not the analysed Flight_Build; delta_lock_in: 653 cycles (measured, rsk-hil release-timing record, 715 runs, max 522 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one lock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_lock_out: 2313 cycles (measured, rsk-hil release-timing record, 71997 runs, max 1850 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: one unlock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dispatch: 4085 cycles (measured, rsk-hil release-timing record, 56497 runs, max 3268 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: one dispatch entry: the Job selected, its view loaded, its frame built (the Rust half; the stub's cycles are Δ_entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_complete: 4302 cycles (measured, rsk-hil release-timing record, 56497 runs, max 3441 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: the Job-end SVC plus the unwind's epilogue (the Rust halves), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_timer: 5702 cycles (measured, rsk-hil release-timing record, 494 runs, max 4561 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one time-base entry: every due timed event served (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_stamp: 7553 cycles (measured, rsk-hil release-timing record, 10000 runs, max 6042 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: from the Release_Source edge, latched by the time base through PPI (GPIOTE IN[0] to TIMER0 CAPTURE[3]), to the intake handler's timestamp of the event: the masking of any Kernel entry in progress, the exception entry, and the handler's own read (1172 ticks at 16000000 per cycle group of 4; the Kernel's record, task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included/the parts (2026-12-06): the longest hold of the run, 5570 cycles over 3984566 holds, plus the clear path, 472 cycles, the largest lag of the 6605 edges that arrived with no hold in progress: 6042 cycles; the run's own largest lag: 4688 cycles; the record's value is the larger, the parts' sum); l_kernel: 6963 cycles (measured, rsk-hil release-timing record, 3984566 runs, max 5570 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: the longest hold of the run: the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler from its Rust half's beginning to its end with the unwind it runs before it returns (5570 cycles over 1 entries, closed by a timer entry; the longest single Rust half 3870; the longest run of entries back to back, each taken at an exception return and charged by the Analyzer as its own event's interference, 18758 cycles) (task 19.3, 11.13; a static cycle bound needs a timing model the loop-bound report of PR-16 does not give)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_detect: 5702 cycles (measured, rsk-hil release-timing record, 494 runs, max 4561 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: the time-base entry that serves a Budget or deadline event (the Rust half of a timer entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_enforce: 5702 cycles (measured, rsk-hil release-timing record, 4 runs, max 4561 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: an entry that recorded an Overrun and applied the Overrun_Response (the Rust half, whole), and the stale supervisor call of the Job it ended, the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_hm: 3204 cycles (measured, rsk-hil release-timing record, 3 runs, max 2563 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one fault entry applying the Partition's fault response (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_wake: 7553 cycles (measured, rsk-hil release-timing record, 5798 runs, max 6042 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: from a Release_Source edge that arrived with no Job executing (the processor in the idle activity's WFI), latched by the time base through PPI, to the intake handler's timestamp: the wake-up from sleep, with the exception entry and the handler's read of the time base after it (an upper bound of the wake-up alone)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included/the parts (2026-12-06): the longest hold of the run, 5570 cycles over 3984566 holds, plus the clear path, 472 cycles, the largest lag of the 6605 edges that arrived with no hold in progress: 6042 cycles; the run's own largest lag: 3924 cycles; the record's value is the larger, the parts' sum); j_rel: 7310 cycles (measured, rsk-hil release-timing record, 40495 runs, max 5848 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: the lag from a periodic nominal instant to the Release becoming effective, the Kernel's own record (R9.10)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_svc: 379 cycles (measured, rsk-hil release-timing record, 3528276 runs, max 303 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: the now SVC, the service with the least work (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dma_write: 1012 cycles (measured, rsk-hil release-timing record, 1860 runs, max 809 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: one EasyDMA request SVC, validation and the register writes (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_view: 419 cycles (measured, rsk-hil release-timing record, 69186 runs, max 335 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: one MPU view load inside a dispatch (its own cycles; inside Δ_dispatch, exported for review, R13.6), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_restart: 5702 cycles (measured, rsk-hil release-timing record, 3 runs, max 4561 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: an entry that restarted a Partition (the Rust half, whole), and the stale supervisor call of a Job it ended, the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_stop: 5563 cycles (measured, rsk-hil release-timing record, 1 runs, max 4450 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: an entry that stopped a Partition (the Rust half, whole), and the stale supervisor call of a Job it ended, the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_send: 2855 cycles (measured, rsk-hil release-timing record, 44552 runs, max 2284 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: one Endpoint send SVC: the checks, the slot, the word copy into the channel, and the arrival release when declared (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_recv: 1235 cycles (measured, rsk-hil release-timing record, 90671 runs, max 988 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: one Endpoint receive SVC: the checks, the oldest slot, and the word copy into the Partition (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included).

Result **FAIL** (utilization 104 %). | Task | Level | WCRT (ms) | Deadline (ms) | Observed max (ms) | Jobs | Verdict |
|---|---|---|---|---|---|---|
| `part0.control` | A | 0.000 | 10.000 | 1.059 | 18000 | not schedulable: no WCRT to hold |
| `part0.echo` | A | 0.000 | 20.000 | 0.277 | 5999 | not schedulable: no WCRT to hold |
| `part0.sensor` | A | 0.000 | 20.000 | 6.028 | 8999 | not schedulable: no WCRT to hold |
| `part1.log` | C | 0.000 | 40.000 | 4.890 | 4500 | not schedulable: no WCRT to hold |
| `part1.pulse` | C | 0.000 | 15.000 | 4.881 | 9999 | not schedulable: no WCRT to hold |
| `part2.filter` | B | 0.000 | 25.000 | 6.433 | 7200 | not schedulable: no WCRT to hold |
| `part2.sampler` | B | 0.000 | 100.000 | 11.055 | 1800 | not schedulable: no WCRT to hold |

The plain configuration's analysis is not a PASS: the schedulability claim under measured timing does not hold for this set.

Verdict: **FAIL**
