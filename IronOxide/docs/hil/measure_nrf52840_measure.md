# HIL release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:ed880110c76bebfaaa0e7ac4a4931f8c3f16c51e408e329507b08505d6cd0de1

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.5 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 1799 of 1800 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x20000, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 1 at the end |
| EasyDMA footprint (HW-15) at 8 Mbps | pass | the transfers of 100 ms wrote the 64-byte receive buffer and neither of the 8-byte guards below and above it; the buffer was read only after its transfer was taken back and the peripheral reported STOPPED |
| EasyDMA footprint (HW-15) at 1 Mbps | pass | the transfers of 100 ms wrote the 64-byte receive buffer and neither of the 8-byte guards below and above it; the buffer was read only after its transfer was taken back and the peripheral reported STOPPED |
| EasyDMA footprint (HW-15) at 125 kbps | pass | the transfers of 100 ms wrote the 64-byte receive buffer and neither of the 8-byte guards below and above it; the buffer was read only after its transfer was taken back and the peripheral reported STOPPED |
| EasyDMA footprint (HW-15) at 8 Mbps on SPIM1 | pass | the transfers of 100 ms wrote the 64-byte receive buffer and neither of the 8-byte guards below and above it; the buffer was read only after its transfer was taken back and the peripheral reported STOPPED |
| loop iterations (R34.9, R35.4) | pass | 8 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 2 below the bound with the justification recorded, 0 below without one, 5 never completed in this configuration, 1 not observed |
| target run | pass | RSK-OK after 193 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 289188 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (21 below 4 ticks, 24 below 8, 78 below 16); 4560 pended by software, the instant reached |
| release timing (R9.10) | pass | 40495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 6383 cycles (99.7 µs) against J_rel 12500 cycles |
| Kernel events | pass | 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 0 actions recorded (0 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 17953 cycles (280.5 µs) over 4266367 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 5692 cycles (88.9 µs) over 4337885 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 9999 stimulus pulses answered (target counted 9999; 10748 rises and 10000 response edges in the capture); latency 100 to 4740 µs, median 110 µs, 0 later than 15 ms; Δ_stamp observed 4544 cycles (71.0 µs) against the exported bound 8000 cycles; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 39.6 % of the run, the Kernel 35.4 % over 1303067 entries; runs per Task [18048, 6000, 20998, 5172, 9999, 7271, 1843] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 30389 cycles (0.475 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 29440 cycles (0.460 ms at 100000 samples/s; 18048 runs for 18000 Jobs) |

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
| 0 | 17999 | 6383 / 99.7 | 3648 | 2^12:15868 2^13:2131 |
| 2 | 8999 | 6115 / 95.5 | 3343 | 2^12:8996 2^13:3 |
| 3 | 4499 | 5727 / 89.5 | 3689 | 2^12:3598 2^13:901 |
| 5 | 7199 | 4215 / 65.9 | 3691 | 2^12:6100 2^13:1099 |
| 6 | 1799 | 4215 / 65.9 | 4004 | 2^12:900 2^13:899 |

Releases recorded: 40495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 0.924 | 0 | 0 | 0 |
| 1 | 5999 | 0.262 | 0 | 0 | 0 |
| 2 | 8999 | 5.991 | 0 | 0 | 0 |
| 3 | 4500 | 4.528 | 0 | 0 | 0 |
| 4 | 9999 | 4.756 | 10000 | 2248 | 2011 |
| 5 | 7200 | 6.486 | 0 | 0 | 0 |
| 6 | 1800 | 4.950 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 30389 / 0.475 (min 18143, mean 20745) | 0 above the Budget; 2^15:18000 |
| Task 1 entry | 5999 | 7633 / 0.119 (min 3559, mean 3671) | 0 above the Budget; 2^12:5996 2^13:3 |
| Task 2 entry | 8999 | 344733 / 5.386 (min 337669, mean 339507) | 0 above the Budget; 2^15:8999 |
| Task 3 entry | 4500 | 221021 / 3.453 (min 204973, mean 213793) | 0 above the Budget; 2^15:4500 |
| Task 4 entry | 9999 | 7593 / 0.119 (min 3637, mean 3808) | 0 above the Budget; 2^12:9634 2^13:365 |
| Task 5 entry | 7200 | 26537 / 0.415 (min 10357, mean 14058) | 0 above the Budget; 2^14:5069 2^15:2131 |
| Task 6 entry | 1800 | 28894 / 0.451 (min 8602, mean 10413) | 0 above the Budget; 2^14:1762 2^15:38 |
| Task 0 on Resource 0 | 18000 | 4486 / 0.070 | |
| Task 0 on Resource 1 | 18000 | 4584 / 0.072 | |
| Task 2 on Resource 0 | 8999 | 326132 / 5.096 | |
| Task 2 on Resource 1 | 17998 | 4497 / 0.070 | |
| Task 5 on Resource 2 | 7200 | 6155 / 0.096 | |
| Task 6 on Resource 2 | 1800 | 6023 / 0.094 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 56497 | 3137 / 49.02 | 2916 |
| timer | 48204 | 3957 / 61.83 | 3070 |
| intake | 10000 | 2386 / 37.28 | 2158 |
| lock | 71997 | 455 / 7.11 | 453 |
| unlock | 71997 | 1805 / 28.20 | 1543 |
| job_end | 56497 | 1938 / 30.28 | 1661 |
| now | 3879616 | 237 / 3.70 | 235 |
| raise | 6000 | 1914 / 29.91 | 1870 |
| dma | 1855 | 731 / 11.42 | 543 |
| epilogue | 56497 | 1275 / 19.92 | 620 |
| view | 69279 | 327 / 5.11 | 294 |
| send | 44552 | 2211 / 34.55 | 2064 |
| recv | 90671 | 934 / 14.59 | 837 |

Entries that interrupted an executing Job: Task 0: 3808, Task 1: 3, Task 2: 28165, Task 3: 2562, Task 4: 365, Task 5: 1014, Task 6: 859

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 2 (timer), 5774 cycles; Task 1: 1 (timer), 2961 cycles; Task 2: 5 (dispatch, timer, intake), 14130 cycles; Task 3: 3 (dispatch, timer, intake), 8500 cycles; Task 4: 1 (timer), 3033 cycles; Task 5: 2 (timer), 5758 cycles; Task 6: 1 (timer), 2961 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179930.000 ms, 4231 cycles
- Task 0 at 179940.000 ms, 3283 cycles
- Task 2 at 179945.000 ms, 3283 cycles
- Task 0 at 179950.000 ms, 3995 cycles
- Task 5 at 179950.000 ms, 3995 cycles
- Task 0 at 179960.000 ms, 3543 cycles
- Task 3 at 179960.000 ms, 3543 cycles
- Task 2 at 179965.000 ms, 3283 cycles
- Task 0 at 179970.000 ms, 3647 cycles
- Task 5 at 179975.000 ms, 3287 cycles
- Task 0 at 179980.000 ms, 3283 cycles
- Task 0 at 179990.000 ms, 3211 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 4266367 of them, the longest 17953 cycles (280.5 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 3946645 |
| 1024 to 2047 (16.0 to 32.0 µs) | 149679 |
| 2048 to 4095 (32.0 to 64.0 µs) | 101896 |
| 4096 to 8191 (64.0 to 128.0 µs) | 61599 |
| 8192 to 16383 (128.0 to 256.0 µs) | 6535 |
| 16384 to 32767 (256.0 to 512.0 µs) | 13 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 54658 | 17953 / 280.5 |
| timer | 30601 | 13697 / 214.0 |
| job_end | 4148188 | 4449 / 69.5 |
| epilogue | 32920 | 4150 / 64.8 |

The longest one's 6 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | job_end, an unwind follows, exception 56 pending | 0 | 2387 | 2387 / 37.3 | 0 / 0.0 |
| 2 | epilogue, exception 56 pending | 2578 | 3289 | 711 / 11.1 | 191 / 3.0 |
| 3 | dispatch, started a Job, exception 24 pending | 3576 | 6959 | 3383 / 52.9 | 287 / 4.5 |
| 4 | timer, exception 22 pending | 7237 | 10830 | 3593 / 56.1 | 278 / 4.3 |
| 5 | intake, exception 40 pending | 11125 | 14044 | 2919 / 45.6 | 295 / 4.6 |
| 6 | dispatch, started a Job | 14339 | 17953 | 3614 / 56.5 | 295 / 4.6 |

Rust halves 16607 cycles (259.5 µs), between them 1346 cycles (21.0 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 4337885 of them, the longest 5692 cycles (88.9 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3694 / 57.7 |
| timer | 5692 / 88.9 |
| job_end | 2527 / 39.5 |
| epilogue | 4305 / 67.3 |

## The Kernel's events

3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 555803 | 18048 | 0.460 |
| 1 | 24982 | 6000 | 0.110 |
| 2 | 4826705 | 20998 | 5.310 |
| 3 | 1498823 | 5172 | 3.420 |
| 4 | 42550 | 9999 | 0.110 |
| 5 | 145842 | 7271 | 0.390 |
| 6 | 26320 | 1843 | 0.430 |
| none | 10875332 | 43707 | 9.440 |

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
     Finished in 8.54s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_measure.json, with docs/hil/kernel_timing_nrf52840_cycles.json, docs/hil/kernel_timing_nrf52840_cycles_fpu.json): exit 0. Statement: MEASURED Kernel_Timing_Parameters (task 19.3; measurement-based with a margin, not a guaranteed bound, R34.6): measured WCET_Records of the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,plain-measure)` (sha256:ed880110c76bebfaaa0e7ac4a4931f8c3f16c51e408e329507b08505d6cd0de1) of the Build_Manifest, not the analysed Flight_Build; the Kernel_Timing_Parameters' binary sha256:5879d040865e60a049c2eb5caf52dedb0dd24c598f3149372417000d242f8c54 is the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,cycles-fpu)` of the Build_Manifest, not the analysed Flight_Build; delta_lock_in: 572 cycles (measured, rsk-hil release-timing record, 317 runs, max 457 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one lock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_lock_out: 2257 cycles (measured, rsk-hil release-timing record, 71997 runs, max 1805 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: one unlock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dispatch: 3922 cycles (measured, rsk-hil release-timing record, 56497 runs, max 3137 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: one dispatch entry: the Job selected, its view loaded, its frame built (the Rust half; the stub's cycles are Δ_entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_complete: 4037 cycles (measured, rsk-hil release-timing record, 580 runs, max 3229 +25%, scenarios: nrf52840_cycles (2 s), conditions: the Job-end SVC plus the unwind's epilogue (the Rust halves), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_timer: 4947 cycles (measured, rsk-hil release-timing record, 48204 runs, max 3957 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: one time-base entry: every due timed event served (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_stamp: 5680 cycles (measured, rsk-hil release-timing record, 10000 runs, max 4544 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: from the Release_Source edge, latched by the time base through PPI (GPIOTE IN[0] to TIMER0 CAPTURE[3]), to the intake handler's timestamp of the event: the masking of any Kernel entry in progress, the exception entry, and the handler's own read (1136 ticks at 16000000 per cycle group of 4; the Kernel's record, task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); l_kernel: 7175 cycles (measured, rsk-hil release-timing record, 43834 runs, max 5740 +25%, scenarios: nrf52840_cycles (2 s), conditions: the longest Kernel entry of the run (every entry masks preemption, DD-01): the largest Rust half of any kind plus the stub's measured 2187 cycles outside the charge points (Δ_entry) (task 19.3, 11.13; a static cycle bound needs a timing model the loop-bound report of PR-16 does not give)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_fp_save: 63 cycles (measured, rsk-hil release-timing record, 136 runs, max 50 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the extended frame's stacking at an exception entry with the context active: half of the floating-point context stacking per interrupting entry (100 cycles: filter's excess over control per entry, 2215, less Δ_entry of the plain cycle configuration, 2187, is 28, below the method's resolution of 100 cycles, which is recorded instead; the FPU Task's 49 Jobs, 136 interrupting entries; task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_fp_restore: 63 cycles (measured, rsk-hil release-timing record, 136 runs, max 50 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the extended frame's unstacking at the return: half of the floating-point context stacking per interrupting entry (100 cycles: filter's excess over control per entry, 2215, less Δ_entry of the plain cycle configuration, 2187, is 28, below the method's resolution of 100 cycles, which is recorded instead; the FPU Task's 49 Jobs, 136 interrupting entries; task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_detect: 4947 cycles (measured, rsk-hil release-timing record, 48204 runs, max 3957 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: the time-base entry that serves a Budget or deadline event (the Rust half of a timer entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_wake: 4570 cycles (measured, rsk-hil release-timing record, 5736 runs, max 3656 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: from a Release_Source edge that arrived with no Job executing (the processor in the idle activity's WFI), latched by the time base through PPI, to the intake handler's timestamp: the wake-up from sleep, with the exception entry and the handler's read of the time base after it (an upper bound of the wake-up alone)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); j_rel: 7979 cycles (measured, rsk-hil release-timing record, 40495 runs, max 6383 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: the lag from a periodic nominal instant to the Release becoming effective, the Kernel's own record (R9.10)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_svc: 297 cycles (measured, rsk-hil release-timing record, 3879616 runs, max 237 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: the now SVC, the service with the least work (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dma_write: 930 cycles (measured, rsk-hil release-timing record, 1 runs, max 744 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one EasyDMA request SVC, validation and the register writes (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_view: 409 cycles (measured, rsk-hil release-timing record, 730 runs, max 327 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one MPU view load inside a dispatch (its own cycles; inside Δ_dispatch, exported for review, R13.6), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_entry: 2734 cycles (measured, rsk-hil release-timing record, 157 runs, max 2187 +25%, scenarios: nrf52840_cycles (2 s), conditions: the cycles a Kernel entry charges the Job it interrupts outside the charge points: log's excess over control (49 Jobs) spread over the 157 entries that interrupted log's Jobs (the cycle test, R18.1)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_send: 2764 cycles (measured, rsk-hil release-timing record, 44552 runs, max 2211 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: one Endpoint send SVC: the checks, the slot, the word copy into the channel, and the arrival release when declared (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_recv: 1168 cycles (measured, rsk-hil release-timing record, 90671 runs, max 934 +25%, scenarios: nrf52840_measure (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (1799 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, conditions: one Endpoint receive SVC: the checks, the oldest slot, and the word copy into the Partition (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included).

Result **PASS** (utilization 94 %). | Task | Level | WCRT (ms) | Deadline (ms) | Observed max (ms) | Jobs | Verdict |
|---|---|---|---|---|---|---|
| `part0.control` | A | 9.181 | 10.000 | 0.924 | 18000 | within |
| `part0.echo` | A | 11.726 | 20.000 | 0.262 | 5999 | within |
| `part0.sensor` | A | 13.038 | 20.000 | 5.991 | 8999 | within |
| `part1.log` | C | 39.053 | 40.000 | 4.528 | 4500 | within |
| `part1.pulse` | C | 14.109 | 15.000 | 4.756 | 9999 | within |
| `part2.filter` | B | 17.111 | 25.000 | 6.486 | 7200 | within |
| `part2.sampler` | B | 39.734 | 100.000 | 4.950 | 1800 | within |

Verdict: **pass**
