# HIL release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:b8e10aa04790676d4b7ad4b067475a3546efa4de832213b7570c0ea682a223a5

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.6 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 1799 of 1800 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x20000, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 1 at the end |
| EasyDMA footprint (HW-15) at 8 Mbps | pass | the transfers of 100 ms wrote the 64-byte receive buffer and neither of the 8-byte guards below and above it; the buffer was read only after its transfer was taken back and the peripheral reported STOPPED |
| EasyDMA footprint (HW-15) at 1 Mbps | pass | the transfers of 100 ms wrote the 64-byte receive buffer and neither of the 8-byte guards below and above it; the buffer was read only after its transfer was taken back and the peripheral reported STOPPED |
| EasyDMA footprint (HW-15) at 125 kbps | pass | the transfers of 100 ms wrote the 64-byte receive buffer and neither of the 8-byte guards below and above it; the buffer was read only after its transfer was taken back and the peripheral reported STOPPED |
| EasyDMA footprint (HW-15) at 8 Mbps on SPIM1 | pass | the transfers of 100 ms wrote the 64-byte receive buffer and neither of the 8-byte guards below and above it; the buffer was read only after its transfer was taken back and the peripheral reported STOPPED |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 2 below the bound with the justification recorded, 0 below without one, 5 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 194 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 288114 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (16 below 4 ticks, 48 below 8, 55 below 16); 3653 pended by software, the instant reached |
| release timing (R9.10) | pass | 40495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 5924 cycles (92.6 µs) against J_rel 12500 cycles |
| Kernel events | pass | 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 0 actions recorded (0 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 15030 cycles (234.8 µs) over 3910583 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 5570 cycles (87.0 µs) over 3984643 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 9999 stimulus pulses answered (target counted 9999; 10752 rises and 10000 response edges in the capture); latency 100 to 4760 µs, median 110 µs, 0 later than 15 ms; Δ_stamp observed 4772 cycles (74.6 µs) against the exported bound 8000 cycles; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 39.8 % of the run, the Kernel 35.8 % over 1290375 entries; runs per Task [18026, 5999, 20995, 5149, 9998, 7260, 1835] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 30612 cycles (0.478 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 30080 cycles (0.470 ms at 100000 samples/s; 18026 runs for 18000 Jobs) |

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
| 0 | 17999 | 5924 / 92.6 | 3670 | 2^12:15431 2^13:2568 |
| 2 | 8999 | 5596 / 87.4 | 3239 | 2^12:8996 2^13:3 |
| 3 | 4499 | 5924 / 92.6 | 3599 | 2^12:4299 2^13:200 |
| 5 | 7199 | 4576 / 71.5 | 3658 | 2^12:6005 2^13:1194 |
| 6 | 1799 | 4124 / 64.4 | 3906 | 2^12:1600 2^13:199 |

Releases recorded: 40495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 0.943 | 0 | 0 | 0 |
| 1 | 5999 | 0.270 | 0 | 0 | 0 |
| 2 | 8999 | 6.051 | 0 | 0 | 0 |
| 3 | 4500 | 4.583 | 0 | 0 | 0 |
| 4 | 9999 | 4.773 | 9999 | 2287 | 2051 |
| 5 | 7200 | 6.490 | 0 | 0 | 0 |
| 6 | 1800 | 4.968 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 30612 / 0.478 (min 18927, mean 21561) | 0 above the Budget; 2^15:18000 |
| Task 1 entry | 5999 | 7735 / 0.121 (min 3692, mean 3803) | 0 above the Budget; 2^12:5996 2^13:3 |
| Task 2 entry | 8999 | 348271 / 5.442 (min 338438, mean 340552) | 0 above the Budget; 2^15:8999 |
| Task 3 entry | 4500 | 222509 / 3.477 (min 205781, mean 215109) | 0 above the Budget; 2^15:4500 |
| Task 4 entry | 9999 | 7522 / 0.118 (min 3774, mean 3806) | 0 above the Budget; 2^12:9990 2^13:9 |
| Task 5 entry | 7200 | 29609 / 0.463 (min 10809, mean 14188) | 0 above the Budget; 2^14:5118 2^15:2082 |
| Task 6 entry | 1800 | 27614 / 0.431 (min 8962, mean 9164) | 0 above the Budget; 2^14:1794 2^15:6 |
| Task 0 on Resource 0 | 18000 | 4508 / 0.070 | |
| Task 0 on Resource 1 | 18000 | 3897 / 0.061 | |
| Task 2 on Resource 0 | 8999 | 329213 / 5.144 | |
| Task 2 on Resource 1 | 17998 | 4415 / 0.069 | |
| Task 5 on Resource 2 | 7200 | 6439 / 0.101 | |
| Task 6 on Resource 2 | 1800 | 6404 / 0.100 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 56497 | 3280 / 51.25 | 3044 |
| timer | 46224 | 3870 / 60.47 | 2975 |
| intake | 9999 | 2465 / 38.52 | 2226 |
| lock | 71997 | 517 / 8.08 | 515 |
| unlock | 71997 | 1850 / 28.91 | 1587 |
| job_end | 56497 | 2011 / 31.42 | 1751 |
| now | 3528350 | 303 / 4.73 | 300 |
| raise | 6000 | 1945 / 30.39 | 1901 |
| dma | 1860 | 809 / 12.64 | 627 |
| epilogue | 56497 | 1345 / 21.02 | 680 |
| view | 69237 | 335 / 5.23 | 303 |
| send | 44552 | 2284 / 35.69 | 2129 |
| recv | 90671 | 988 / 15.44 | 897 |

Entries that interrupted an executing Job: Task 0: 3863, Task 1: 2, Task 2: 28181, Task 3: 2522, Task 4: 6, Task 5: 191, Task 6: 74

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 2 (timer, intake), 4996 cycles; Task 1: 1 (timer), 2880 cycles; Task 2: 6 (dispatch, timer, intake), 17264 cycles; Task 3: 2 (dispatch, intake), 5541 cycles; Task 4: 1 (timer), 2808 cycles; Task 5: 3 (dispatch, timer, intake), 8454 cycles; Task 6: none

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179930.000 ms, 3676 cycles
- Task 0 at 179940.000 ms, 3188 cycles
- Task 2 at 179945.000 ms, 3264 cycles
- Task 0 at 179950.000 ms, 3800 cycles
- Task 5 at 179950.000 ms, 3800 cycles
- Task 0 at 179960.000 ms, 3460 cycles
- Task 3 at 179960.000 ms, 3460 cycles
- Task 2 at 179965.000 ms, 3176 cycles
- Task 0 at 179970.000 ms, 3344 cycles
- Task 5 at 179975.000 ms, 3188 cycles
- Task 0 at 179980.000 ms, 3272 cycles
- Task 0 at 179990.000 ms, 3144 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 3910583 of them, the longest 15030 cycles (234.8 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 3591321 |
| 1024 to 2047 (16.0 to 32.0 µs) | 147156 |
| 2048 to 4095 (32.0 to 64.0 µs) | 93020 |
| 4096 to 8191 (64.0 to 128.0 µs) | 71445 |
| 8192 to 16383 (128.0 to 256.0 µs) | 7641 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 56143 | 15030 / 234.8 |
| timer | 28719 | 11881 / 185.6 |
| job_end | 3792893 | 4362 / 68.2 |
| epilogue | 32828 | 4331 / 67.7 |

The longest one's 5 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | job_end, an unwind follows, exception 41 pending | 0 | 2544 | 2544 / 39.8 | 0 / 0.0 |
| 2 | epilogue, exception 41 pending | 2736 | 3514 | 778 / 12.2 | 192 / 3.0 |
| 3 | dispatch, started a Job, exception 22 pending | 3839 | 7459 | 3620 / 56.6 | 325 / 5.1 |
| 4 | intake, exception 40 pending | 7788 | 10874 | 3086 / 48.2 | 329 / 5.1 |
| 5 | dispatch, started a Job | 11175 | 15030 | 3855 / 60.2 | 301 / 4.7 |

Rust halves 13883 cycles (216.9 µs), between them 1147 cycles (17.9 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 3984643 of them, the longest 5570 cycles (87.0 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3856 / 60.2 |
| timer | 5570 / 87.0 |
| job_end | 2616 / 40.9 |
| epilogue | 4489 / 70.1 |

## The Kernel's events

3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 579714 | 18026 | 0.470 |
| 1 | 26522 | 5999 | 0.110 |
| 2 | 4842238 | 20995 | 5.320 |
| 3 | 1508320 | 5149 | 3.450 |
| 4 | 43047 | 9998 | 0.100 |
| 5 | 147683 | 7260 | 0.360 |
| 6 | 22780 | 1835 | 0.420 |
| none | 10825993 | 43751 | 9.410 |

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
     Finished in 9.03s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_measure.json, with docs/hil/kernel_timing_nrf52840_cycles.json, docs/hil/kernel_timing_nrf52840_cycles_fpu.json): exit 0. Statement: MEASURED Kernel_Timing_Parameters (task 19.3; measurement-based with a margin, not a guaranteed bound, R34.6): measured WCET_Records of the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,plain-measure)` (sha256:b8e10aa04790676d4b7ad4b067475a3546efa4de832213b7570c0ea682a223a5) of the Build_Manifest, not the analysed Flight_Build; the Kernel_Timing_Parameters' binary sha256:e43bb2f9f2032be3c0c689f1b47deff65abf529b0869bb9056300f11b69fcc25 is the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,cycles-fpu)` of the Build_Manifest, not the analysed Flight_Build; delta_lock_in: 640 cycles (measured, rsk-hil release-timing record, 317 runs, max 512 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one lock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_lock_out: 2303 cycles (measured, rsk-hil release-timing record, 317 runs, max 1842 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one unlock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dispatch: 4028 cycles (measured, rsk-hil release-timing record, 450 runs, max 3222 +25%, scenarios: nrf52840_cycles (2 s), conditions: one dispatch entry: the Job selected, its view loaded, its frame built (the Rust half; the stub's cycles are Δ_entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_complete: 4285 cycles (measured, rsk-hil release-timing record, 450 runs, max 3428 +25%, scenarios: nrf52840_cycles (2 s), conditions: the Job-end SVC plus the unwind's epilogue (the Rust halves), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_timer: 4655 cycles (measured, rsk-hil release-timing record, 386 runs, max 3724 +25%, scenarios: nrf52840_cycles (2 s), conditions: one time-base entry: every due timed event served (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_stamp: 6917 cycles (measured, rsk-hil release-timing record, 9999 runs, max 6014 +15%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: from the Release_Source edge, latched by the time base through PPI (GPIOTE IN[0] to TIMER0 CAPTURE[3]), to the intake handler's timestamp of the event: the masking of any Kernel entry in progress, the exception entry, and the handler's own read (1193 ticks at 16000000 per cycle group of 4; the Kernel's record, task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included/the parts (2026-12-06): the longest hold of the run, 5570 cycles over 3984643 holds, plus the clear path, 444 cycles, the largest lag of the 6584 edges that arrived with no hold in progress: 6014 cycles; the run's own largest lag: 4772 cycles; the record's value is the larger, the parts' sum); l_kernel: 8800 cycles (measured, rsk-hil release-timing record, 39962 runs, max 7040 +25%, scenarios: nrf52840_cycles (2 s), conditions: the longest Kernel entry of the run (every entry masks preemption, DD-01): the largest Rust half of any kind plus the stub's measured 3316 cycles outside the charge points (Δ_entry) (task 19.3, 11.13; a static cycle bound needs a timing model the loop-bound report of PR-16 does not give)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_fp_save: 149 cycles (measured, rsk-hil release-timing record, 100 runs, max 119 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the extended frame's stacking at an exception entry with the context active: half of the floating-point context stacking per interrupting entry (238 cycles: filter's excess over control per entry, 3554, less Δ_entry of the plain cycle configuration, 3316, is 238; the FPU Task's 49 Jobs, 100 interrupting entries; task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_fp_restore: 149 cycles (measured, rsk-hil release-timing record, 100 runs, max 119 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the extended frame's unstacking at the return: half of the floating-point context stacking per interrupting entry (238 cycles: filter's excess over control per entry, 3554, less Δ_entry of the plain cycle configuration, 3316, is 238; the FPU Task's 49 Jobs, 100 interrupting entries; task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_detect: 4655 cycles (measured, rsk-hil release-timing record, 386 runs, max 3724 +25%, scenarios: nrf52840_cycles (2 s), conditions: the time-base entry that serves a Budget or deadline event (the Rust half of a timer entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_wake: 6917 cycles (measured, rsk-hil release-timing record, 5718 runs, max 6014 +15%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: from a Release_Source edge that arrived with no Job executing (the processor in the idle activity's WFI), latched by the time base through PPI, to the intake handler's timestamp: the wake-up from sleep, with the exception entry and the handler's read of the time base after it (an upper bound of the wake-up alone)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included/the parts (2026-12-06): the longest hold of the run, 5570 cycles over 3984643 holds, plus the clear path, 444 cycles, the largest lag of the 6584 edges that arrived with no hold in progress: 6014 cycles; the run's own largest lag: 3980 cycles; the record's value is the larger, the parts' sum); j_rel: 6813 cycles (measured, rsk-hil release-timing record, 40495 runs, max 5924 +15%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: the lag from a periodic nominal instant to the Release becoming effective, the Kernel's own record (R9.10)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_svc: 363 cycles (measured, rsk-hil release-timing record, 36812 runs, max 290 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the now SVC, the service with the least work (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dma_write: 977 cycles (measured, rsk-hil release-timing record, 1 runs, max 781 +25%, scenarios: nrf52840_cycles (2 s), conditions: one EasyDMA request SVC, validation and the register writes (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_view: 419 cycles (measured, rsk-hil release-timing record, 567 runs, max 335 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one MPU view load inside a dispatch (its own cycles; inside Δ_dispatch, exported for review, R13.6), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_entry: 4145 cycles (measured, rsk-hil release-timing record, 118 runs, max 3316 +25%, scenarios: nrf52840_cycles (2 s), conditions: the cycles a Kernel entry charges the Job it interrupts outside the charge points: log's excess over control (49 Jobs) spread over the 118 entries that interrupted log's Jobs (the cycle test, R18.1)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_send: 2627 cycles (measured, rsk-hil release-timing record, 44552 runs, max 2284 +15%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: one Endpoint send SVC: the checks, the slot, the word copy into the channel, and the arrival release when declared (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_recv: 1137 cycles (measured, rsk-hil release-timing record, 90671 runs, max 988 +15%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: one Endpoint receive SVC: the checks, the oldest slot, and the word copy into the Partition (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included).

Result **PASS** (utilization 94 %). | Task | Level | WCRT (ms) | Deadline (ms) | Observed max (ms) | Jobs | Verdict |
|---|---|---|---|---|---|---|
| `part0.control` | A | 8.844 | 10.000 | 0.943 | 18000 | within |
| `part0.echo` | A | 9.913 | 20.000 | 0.270 | 5999 | within |
| `part0.sensor` | A | 13.132 | 20.000 | 6.051 | 8999 | within |
| `part1.log` | C | 38.921 | 40.000 | 4.583 | 4500 | within |
| `part1.pulse` | C | 14.151 | 15.000 | 4.773 | 9999 | within |
| `part2.filter` | B | 17.050 | 25.000 | 6.490 | 7200 | within |
| `part2.sampler` | B | 39.807 | 100.000 | 4.968 | 1800 | within |

Verdict: **pass**
