# HIL release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:8608b6433060c831734128d8437f1baa38c540015f44bf2a7a6fa67616283b40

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
| compare arms (HW-12, ASM-19) | pass | 287211 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (13 below 4 ticks, 25 below 8, 73 below 16); 4213 pended by software, the instant reached |
| release timing (R9.10) | pass | 40495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 6518 cycles (101.8 µs) against J_rel 12500 cycles |
| Kernel events | pass | 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 0 actions recorded (0 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 15335 cycles (239.6 µs) over 3935286 spans, closed by a timer entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 5742 cycles (89.7 µs) over 4008005 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 9999 stimulus pulses answered (target counted 9999; 10750 rises and 10001 response edges in the capture); latency 100 to 5550 µs, median 110 µs, 0 later than 15 ms; Δ_stamp observed 3600 cycles (56.2 µs) against the exported bound 8000 cycles; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 39.8 % of the run, the Kernel 35.8 % over 1310972 entries; runs per Task [18035, 6001, 20998, 5499, 9998, 7208, 1801] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 31259 cycles (0.488 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 30720 cycles (0.480 ms at 100000 samples/s; 18035 runs for 18000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:409 | 10_000_000 | 303 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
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
| 0 | 17999 | 6518 / 101.8 | 3866 | 2^12:11920 2^13:6079 |
| 2 | 8999 | 5888 / 92.0 | 3433 | 2^12:8995 2^13:4 |
| 3 | 4499 | 5400 / 84.4 | 3766 | 2^12:3599 2^13:900 |
| 5 | 7199 | 4834 / 75.5 | 3851 | 2^12:5359 2^13:1840 |
| 6 | 1799 | 4304 / 67.2 | 4087 | 2^12:900 2^13:899 |

Releases recorded: 40495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 0.947 | 0 | 0 | 0 |
| 1 | 5999 | 0.273 | 0 | 0 | 0 |
| 2 | 8999 | 6.022 | 0 | 0 | 0 |
| 3 | 4500 | 4.587 | 0 | 0 | 0 |
| 4 | 9999 | 5.571 | 10000 | 2305 | 2086 |
| 5 | 7200 | 6.439 | 0 | 0 | 0 |
| 6 | 1800 | 4.971 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 31259 / 0.488 (min 19070, mean 21676) | 0 above the Budget; 2^15:18000 |
| Task 1 entry | 5999 | 7865 / 0.123 (min 3686, mean 3807) | 0 above the Budget; 2^12:5994 2^13:5 |
| Task 2 entry | 8999 | 347359 / 5.427 (min 338623, mean 340578) | 0 above the Budget; 2^15:8999 |
| Task 3 entry | 4500 | 220571 / 3.446 (min 205604, mean 214532) | 0 above the Budget; 2^15:4500 |
| Task 4 entry | 9999 | 7551 / 0.118 (min 3763, mean 3801) | 0 above the Budget; 2^12:9992 2^13:7 |
| Task 5 entry | 7200 | 26003 / 0.406 (min 10867, mean 14261) | 0 above the Budget; 2^14:5147 2^15:2053 |
| Task 6 entry | 1800 | 27454 / 0.429 (min 9006, mean 9090) | 0 above the Budget; 2^14:1794 2^15:6 |
| Task 0 on Resource 0 | 18000 | 8812 / 0.138 | |
| Task 0 on Resource 1 | 18000 | 8566 / 0.134 | |
| Task 2 on Resource 0 | 8999 | 326565 / 5.103 | |
| Task 2 on Resource 1 | 17998 | 4735 / 0.074 | |
| Task 5 on Resource 2 | 7200 | 6502 / 0.102 | |
| Task 6 on Resource 2 | 1800 | 680 / 0.011 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 56497 | 3304 / 51.62 | 3103 |
| timer | 45880 | 4056 / 63.38 | 3157 |
| intake | 10000 | 2483 / 38.80 | 2264 |
| lock | 71997 | 539 / 8.42 | 536 |
| unlock | 71997 | 1865 / 29.14 | 1616 |
| job_end | 56497 | 2050 / 32.03 | 1777 |
| now | 3552055 | 299 / 4.67 | 298 |
| raise | 6000 | 1978 / 30.91 | 1931 |
| dma | 1860 | 802 / 12.53 | 626 |
| epilogue | 56497 | 1353 / 21.14 | 687 |
| view | 69501 | 338 / 5.28 | 304 |
| send | 44552 | 2301 / 35.95 | 2156 |
| recv | 90671 | 1008 / 15.75 | 912 |

Entries that interrupted an executing Job: Task 0: 3381, Task 1: 4, Task 2: 28073, Task 3: 3024, Task 4: 7, Task 5: 116, Task 6: 3

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 2 (timer), 5954 cycles; Task 1: 1 (timer), 3077 cycles; Task 2: 4 (dispatch, timer), 12572 cycles; Task 3: 1 (timer), 2917 cycles; Task 4: 1 (timer), 2877 cycles; Task 5: 2 (dispatch, intake), 5631 cycles; Task 6: none

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179930.000 ms, 4214 cycles
- Task 0 at 179940.000 ms, 3360 cycles
- Task 2 at 179945.000 ms, 3364 cycles
- Task 0 at 179950.000 ms, 3834 cycles
- Task 5 at 179950.000 ms, 3834 cycles
- Task 0 at 179960.000 ms, 3628 cycles
- Task 3 at 179960.000 ms, 3628 cycles
- Task 2 at 179965.000 ms, 3364 cycles
- Task 0 at 179970.000 ms, 4390 cycles
- Task 5 at 179975.000 ms, 3364 cycles
- Task 0 at 179980.000 ms, 3360 cycles
- Task 0 at 179990.000 ms, 3284 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 3935286 of them, the longest 15335 cycles (239.6 µs), closed by a timer entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 3615654 |
| 1024 to 2047 (16.0 to 32.0 µs) | 144352 |
| 2048 to 4095 (32.0 to 64.0 µs) | 97427 |
| 4096 to 8191 (64.0 to 128.0 µs) | 65976 |
| 8192 to 16383 (128.0 to 256.0 µs) | 11877 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 56250 | 15158 / 236.8 |
| timer | 27616 | 15335 / 239.6 |
| job_end | 3817821 | 6092 / 95.2 |
| epilogue | 33599 | 8250 / 128.9 |

The longest one's 5 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | job_end, an unwind follows, exception 41 pending | 0 | 2470 | 2470 / 38.6 | 0 / 0.0 |
| 2 | epilogue, exception 24 pending | 2659 | 3419 | 760 / 11.9 | 189 / 3.0 |
| 3 | timer, exception 41 pending | 3701 | 7293 | 3592 / 56.1 | 282 / 4.4 |
| 4 | dispatch, started a Job, exception 24 pending | 7587 | 11279 | 3692 / 57.7 | 294 / 4.6 |
| 5 | timer | 11562 | 15335 | 3773 / 59.0 | 283 / 4.4 |

Rust halves 14287 cycles (223.2 µs), between them 1048 cycles (16.4 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 4008005 of them, the longest 5742 cycles (89.7 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3884 / 60.7 |
| timer | 5742 / 89.7 |
| job_end | 2621 / 41.0 |
| epilogue | 4516 / 70.6 |

## The Kernel's events

3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 582086 | 18035 | 0.480 |
| 1 | 26380 | 6001 | 0.110 |
| 2 | 4843845 | 20998 | 5.280 |
| 3 | 1506108 | 5499 | 3.430 |
| 4 | 42641 | 9998 | 0.110 |
| 5 | 148055 | 7208 | 0.370 |
| 6 | 22322 | 1801 | 0.410 |
| none | 10824872 | 43485 | 9.310 |

## Commands

    probe-rs download --chip nRF52840_xxAA --probe 1366:1061:001050279833 --disable-progressbars /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/target/xtask-hil/no-jump-tables/thumbv7em-none-eabihf/release/hil-stimulus
    probe-rs reset --chip nRF52840_xxAA --probe 1366:1061:001050279833
    sigrok-cli -d fx2lafw -c samplerate=100000 --time 272000 -O binary -o /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/target/xtask-hil/measure/nrf52840_measure/run/capture.bin
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/target/xtask-hil/measure/nrf52840_measure/thumbv7em-none-eabihf/release/p1-demo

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
loop:part0:sensor:hold=303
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
     Finished in 8.74s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

Not judged: no Build_Manifest of the job (run `cargo xtask verify` first)
