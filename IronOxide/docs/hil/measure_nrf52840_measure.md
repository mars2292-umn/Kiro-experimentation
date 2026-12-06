# HIL release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:d411fc16a6d8e80e6b4a38b37ace98bbe8d913ff285b2ad4c2964950e91b12e7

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
| compare arms (HW-12, ASM-19) | pass | 286690 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (20 below 4 ticks, 31 below 8, 127 below 16); 5025 pended by software, the instant reached |
| release timing (R9.10) | pass | 40495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 8075 cycles (126.2 µs) against J_rel 12500 cycles |
| Kernel events | pass | 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 0 actions recorded (0 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 16829 cycles (263.0 µs) over 4047054 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 5961 cycles (93.1 µs) over 4121402 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 9999 stimulus pulses answered (target counted 9999; 10772 rises and 10001 response edges in the capture); latency 100 to 5310 µs, median 110 µs, 0 later than 15 ms; Δ_stamp observed 6084 cycles (95.1 µs) against the exported bound 8000 cycles; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 39.7 % of the run, the Kernel 35.7 % over 1294951 entries; runs per Task [18040, 5999, 20995, 5403, 10135, 7202, 1800] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 30209 cycles (0.472 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 28800 cycles (0.450 ms at 100000 samples/s; 18040 runs for 18000 Jobs): the agent exceeds the trace beyond quantization, within a tenth |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:409 | 10_000_000 | 313 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:447 | 50_000_000 | 0 | not run |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:-` | apps/p1-demo/part1/src/lib.rs:205 | 4_000_000 | - | not observed |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:236 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:444 | 10_000_000 | 190 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 17999 | 8075 / 126.2 | 3759 | 2^12:16082 2^13:1917 |
| 2 | 8999 | 6067 / 94.8 | 3383 | 2^12:8926 2^13:73 |
| 3 | 4499 | 8075 / 126.2 | 3792 | 2^12:3468 2^13:1031 |
| 5 | 7199 | 8075 / 126.2 | 3795 | 2^12:5734 2^13:1465 |
| 6 | 1799 | 8075 / 126.2 | 4103 | 2^12:864 2^13:935 |

Releases recorded: 40495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 0.937 | 0 | 0 | 0 |
| 1 | 5999 | 0.273 | 0 | 0 | 0 |
| 2 | 8999 | 6.055 | 0 | 0 | 0 |
| 3 | 4500 | 4.561 | 0 | 0 | 0 |
| 4 | 9999 | 5.330 | 10000 | 2249 | 2041 |
| 5 | 7200 | 6.479 | 0 | 0 | 0 |
| 6 | 1800 | 4.935 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 30209 / 0.472 (min 18605, mean 20905) | 0 above the Budget; 2^15:18000 |
| Task 1 entry | 5999 | 7921 / 0.124 (min 3649, mean 3856) | 0 above the Budget; 2^12:5852 2^13:147 |
| Task 2 entry | 8999 | 349002 / 5.453 (min 338248, mean 340747) | 0 above the Budget; 2^15:8999 |
| Task 3 entry | 4500 | 221589 / 3.462 (min 205149, mean 214216) | 0 above the Budget; 2^15:4500 |
| Task 4 entry | 9999 | 12322 / 0.193 (min 3727, mean 3859) | 0 above the Budget; 2^12:9861 2^13:1 2^14:137 |
| Task 5 entry | 7200 | 24198 / 0.378 (min 10622, mean 14022) | 0 above the Budget; 2^14:5111 2^15:2089 |
| Task 6 entry | 1800 | 26292 / 0.411 (min 8808, mean 8950) | 0 above the Budget; 2^14:1794 2^15:6 |
| Task 0 on Resource 0 | 18000 | 4653 / 0.073 | |
| Task 0 on Resource 1 | 18000 | 4495 / 0.070 | |
| Task 2 on Resource 0 | 8999 | 326371 / 5.100 | |
| Task 2 on Resource 1 | 17998 | 4664 / 0.073 | |
| Task 5 on Resource 2 | 7200 | 4737 / 0.074 | |
| Task 6 on Resource 2 | 1800 | 4601 / 0.072 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 56497 | 3250 / 50.78 | 3058 |
| timer | 46171 | 4118 / 64.34 | 3094 |
| intake | 10000 | 2383 / 37.23 | 2186 |
| lock | 71997 | 515 / 8.05 | 512 |
| unlock | 71997 | 1829 / 28.58 | 1577 |
| job_end | 56497 | 2071 / 32.36 | 1742 |
| now | 3665161 | 288 / 4.50 | 286 |
| raise | 6000 | 1934 / 30.22 | 1886 |
| dma | 1860 | 776 / 12.12 | 601 |
| epilogue | 56497 | 1343 / 20.98 | 682 |
| view | 69535 | 333 / 5.20 | 300 |
| send | 44552 | 2262 / 35.34 | 2118 |
| recv | 90671 | 975 / 15.23 | 880 |

Entries that interrupted an executing Job: Task 0: 2107, Task 1: 147, Task 2: 28975, Task 3: 3007, Task 4: 275, Task 5: 238, Task 6: 28

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 2 (timer), 5670 cycles; Task 1: 1 (timer), 3095 cycles; Task 2: 5 (dispatch, timer), 15295 cycles; Task 3: 3 (dispatch, timer, intake), 8474 cycles; Task 4: 2 (dispatch, timer), 7298 cycles; Task 5: 1 (timer), 3083 cycles; Task 6: none

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179930.000 ms, 3779 cycles
- Task 0 at 179940.000 ms, 3315 cycles
- Task 2 at 179945.000 ms, 3375 cycles
- Task 0 at 179950.000 ms, 4355 cycles
- Task 5 at 179950.000 ms, 4355 cycles
- Task 0 at 179960.000 ms, 3583 cycles
- Task 3 at 179960.000 ms, 3583 cycles
- Task 2 at 179965.000 ms, 3299 cycles
- Task 0 at 179970.000 ms, 3791 cycles
- Task 5 at 179975.000 ms, 3311 cycles
- Task 0 at 179980.000 ms, 3379 cycles
- Task 0 at 179990.000 ms, 3263 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 4047054 of them, the longest 16829 cycles (263.0 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 3728488 |
| 1024 to 2047 (16.0 to 32.0 µs) | 149289 |
| 2048 to 4095 (32.0 to 64.0 µs) | 91845 |
| 4096 to 8191 (64.0 to 128.0 µs) | 65307 |
| 8192 to 16383 (128.0 to 256.0 µs) | 12113 |
| 16384 to 32767 (256.0 to 512.0 µs) | 12 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 55829 | 16829 / 263.0 |
| timer | 27621 | 12477 / 195.0 |
| job_end | 3931044 | 5035 / 78.7 |
| epilogue | 32560 | 4309 / 67.3 |

The longest one's 4 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | intake, exception 40 pending | 0 | 2651 | 2651 / 41.4 | 0 / 0.0 |
| 2 | dispatch, started a Job, exception 24 pending | 2939 | 6481 | 3542 / 55.3 | 288 / 4.5 |
| 3 | timer, exception 36 pending | 6765 | 12722 | 5957 / 93.1 | 284 / 4.4 |
| 4 | dispatch, started a Job | 13023 | 16829 | 3806 / 59.5 | 301 / 4.7 |

Rust halves 15956 cycles (249.3 µs), between them 873 cycles (13.6 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 4121402 of them, the longest 5961 cycles (93.1 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3823 / 59.7 |
| timer | 5961 / 93.1 |
| job_end | 2578 / 40.3 |
| epilogue | 4518 / 70.6 |

## The Kernel's events

3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 559914 | 18040 | 0.450 |
| 1 | 26785 | 5999 | 0.110 |
| 2 | 4845212 | 20995 | 5.280 |
| 3 | 1503254 | 5403 | 3.430 |
| 4 | 44165 | 10135 | 0.170 |
| 5 | 145271 | 7202 | 0.370 |
| 6 | 21935 | 1800 | 0.390 |
| none | 10849771 | 43453 | 9.410 |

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
loop:part0:sensor:hold=313
loop:part0:sensor:late=0
loop:part1:spin_ms:spin=0
loop:part1:log:busy=190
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
     Finished in 8.60s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_measure.json, with docs/hil/kernel_timing_nrf52840_cycles.json, docs/hil/kernel_timing_nrf52840_cycles_fpu.json, docs/hil/kernel_timing_nrf52840_response.json): exit 1. Statement: MEASURED Kernel_Timing_Parameters (task 19.3; measurement-based with a margin, not a guaranteed bound, R34.6): measured WCET_Records of the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,plain-measure)` (sha256:d411fc16a6d8e80e6b4a38b37ace98bbe8d913ff285b2ad4c2964950e91b12e7) of the Build_Manifest, not the analysed Flight_Build; the Kernel_Timing_Parameters' binary sha256:2a6054257166a67ee92b672fd884b78be41d578f69fe8f1ade8e0881ca61c396 is the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,response)` of the Build_Manifest, not the analysed Flight_Build; delta_lock_in: 648 cycles (measured, rsk-hil release-timing record, 715 runs, max 518 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one lock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_lock_out: 2304 cycles (measured, rsk-hil release-timing record, 714 runs, max 1843 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one unlock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dispatch: 4095 cycles (measured, rsk-hil release-timing record, 555 runs, max 3276 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one dispatch entry: the Job selected, its view loaded, its frame built (the Rust half; the stub's cycles are Δ_entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_complete: 4317 cycles (measured, rsk-hil release-timing record, 550 runs, max 3453 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: the Job-end SVC plus the unwind's epilogue (the Rust halves), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_timer: 5867 cycles (measured, rsk-hil release-timing record, 495 runs, max 4693 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one time-base entry: every due timed event served (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_stamp: 7605 cycles (measured, rsk-hil release-timing record, 10000 runs, max 6084 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: from the Release_Source edge, latched by the time base through PPI (GPIOTE IN[0] to TIMER0 CAPTURE[3]), to the intake handler's timestamp of the event: the masking of any Kernel entry in progress, the exception entry, and the handler's own read (1521 ticks at 16000000 per cycle group of 4; the Kernel's record, task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); l_kernel: 8219 cycles (measured, rsk-hil release-timing record, 40590 runs, max 6575 +25%, scenarios: nrf52840_cycles (2 s), conditions: the longest Kernel entry of the run (every entry masks preemption, DD-01): the largest Rust half of any kind plus the stub's measured 2893 cycles outside the charge points (Δ_entry) (task 19.3, 11.13; a static cycle bound needs a timing model the loop-bound report of PR-16 does not give)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_fp_save: 112 cycles (measured, rsk-hil release-timing record, 125 runs, max 89 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the extended frame's stacking at an exception entry with the context active: half of the floating-point context stacking per interrupting entry (178 cycles: filter's excess over control per entry, 3071, less Δ_entry of the plain cycle configuration, 2893, is 178; the FPU Task's 49 Jobs, 125 interrupting entries; task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_fp_restore: 112 cycles (measured, rsk-hil release-timing record, 125 runs, max 89 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the extended frame's unstacking at the return: half of the floating-point context stacking per interrupting entry (178 cycles: filter's excess over control per entry, 3071, less Δ_entry of the plain cycle configuration, 2893, is 178; the FPU Task's 49 Jobs, 125 interrupting entries; task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_detect: 5867 cycles (measured, rsk-hil release-timing record, 495 runs, max 4693 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: the time-base entry that serves a Budget or deadline event (the Rust half of a timer entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_enforce: 5867 cycles (measured, rsk-hil release-timing record, 4 runs, max 4693 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: an entry that recorded an Overrun and applied the Overrun_Response (the Rust half, whole), and the stale supervisor call of the Job it ended, the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_hm: 3269 cycles (measured, rsk-hil release-timing record, 3 runs, max 2615 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one fault entry applying the Partition's fault response (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_wake: 7605 cycles (measured, rsk-hil release-timing record, 6097 runs, max 6084 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: from a Release_Source edge that arrived with no Job executing (the processor in the idle activity's WFI), latched by the time base through PPI, to the intake handler's timestamp: the wake-up from sleep, with the exception entry and the handler's read of the time base after it (an upper bound of the wake-up alone)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); j_rel: 10094 cycles (measured, rsk-hil release-timing record, 40495 runs, max 8075 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: the lag from a periodic nominal instant to the Release becoming effective, the Kernel's own record (R9.10)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_svc: 367 cycles (measured, rsk-hil release-timing record, 43737 runs, max 293 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: the now SVC, the service with the least work (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dma_write: 1002 cycles (measured, rsk-hil release-timing record, 2 runs, max 801 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one EasyDMA request SVC, validation and the register writes (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_view: 417 cycles (measured, rsk-hil release-timing record, 702 runs, max 333 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one MPU view load inside a dispatch (its own cycles; inside Δ_dispatch, exported for review, R13.6), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_restart: 5867 cycles (measured, rsk-hil release-timing record, 3 runs, max 4693 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: an entry that restarted a Partition (the Rust half, whole), and the stale supervisor call of a Job it ended, the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_stop: 5560 cycles (measured, rsk-hil release-timing record, 1 runs, max 4448 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: an entry that stopped a Partition (the Rust half, whole), and the stale supervisor call of a Job it ended, the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_entry: 3617 cycles (measured, rsk-hil release-timing record, 151 runs, max 2893 +25%, scenarios: nrf52840_cycles (2 s), conditions: the cycles a Kernel entry charges the Job it interrupts outside the charge points: log's excess over control (49 Jobs) spread over the 151 entries that interrupted log's Jobs (the cycle test, R18.1)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_send: 2845 cycles (measured, rsk-hil release-timing record, 277 runs, max 2276 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one Endpoint send SVC: the checks, the slot, the word copy into the channel, and the arrival release when declared (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_recv: 1233 cycles (measured, rsk-hil release-timing record, 369 runs, max 986 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one Endpoint receive SVC: the checks, the oldest slot, and the word copy into the Partition (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included).

Result **FAIL** (utilization 104 %). | Task | Level | WCRT (ms) | Deadline (ms) | Observed max (ms) | Jobs | Verdict |
|---|---|---|---|---|---|---|
| `part0.control` | A | 0.000 | 10.000 | 0.937 | 18000 | not schedulable: no WCRT to hold |
| `part0.echo` | A | 0.000 | 20.000 | 0.273 | 5999 | not schedulable: no WCRT to hold |
| `part0.sensor` | A | 0.000 | 20.000 | 6.055 | 8999 | not schedulable: no WCRT to hold |
| `part1.log` | C | 0.000 | 40.000 | 4.561 | 4500 | not schedulable: no WCRT to hold |
| `part1.pulse` | C | 0.000 | 15.000 | 5.330 | 9999 | not schedulable: no WCRT to hold |
| `part2.filter` | B | 0.000 | 25.000 | 6.479 | 7200 | not schedulable: no WCRT to hold |
| `part2.sampler` | B | 0.000 | 100.000 | 4.935 | 1800 | not schedulable: no WCRT to hold |

The plain configuration's analysis is not a PASS: the schedulability claim under measured timing does not hold for this set.

Verdict: **FAIL**
