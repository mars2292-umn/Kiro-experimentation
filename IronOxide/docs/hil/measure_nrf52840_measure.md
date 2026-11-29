# HIL release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:d18ccdf5a392fdba7bb2f3ac8123d8a26010ddb8681263a000b41949f4f8b876

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.7 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 1799 of 1800 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x20000, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 1 at the end |
| EasyDMA footprint (HW-15) at 8 Mbps | pass | the transfers of 100 ms wrote the 64-byte receive buffer and neither of the 8-byte guards below and above it; the buffer was read only after its transfer was taken back and the peripheral reported STOPPED |
| EasyDMA footprint (HW-15) at 1 Mbps | pass | the transfers of 100 ms wrote the 64-byte receive buffer and neither of the 8-byte guards below and above it; the buffer was read only after its transfer was taken back and the peripheral reported STOPPED |
| EasyDMA footprint (HW-15) at 125 kbps | pass | the transfers of 100 ms wrote the 64-byte receive buffer and neither of the 8-byte guards below and above it; the buffer was read only after its transfer was taken back and the peripheral reported STOPPED |
| EasyDMA footprint (HW-15) at 8 Mbps on SPIM1 | pass | the transfers of 100 ms wrote the 64-byte receive buffer and neither of the 8-byte guards below and above it; the buffer was read only after its transfer was taken back and the peripheral reported STOPPED |
| loop iterations (R34.9, R35.4) | pass | 8 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 2 below the bound with the justification recorded, 0 below without one, 5 never completed in this configuration, 1 not observed |
| target run | pass | RSK-OK after 195 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 288667 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (55 below 4 ticks, 73 below 8, 116 below 16); 6315 pended by software, the instant reached |
| release timing (R9.10) | pass | 40495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 7412 cycles (115.8 µs) against J_rel 12500 cycles |
| Kernel events | pass | 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 0 actions recorded (0 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 15674 cycles (244.9 µs) over 4307877 spans, closed by a timer entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 5790 cycles (90.5 µs) over 4383808 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 9999 stimulus pulses answered (target counted 9999; 10842 rises and 10000 response edges in the capture); latency 100 to 5960 µs, median 110 µs, 0 later than 15 ms; Δ_stamp observed 4880 cycles (76.2 µs) against the exported bound 8000 cycles; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 39.6 % of the run, the Kernel 35.7 % over 1248871 entries; runs per Task [18036, 6000, 20998, 5503, 10028, 7385, 1809] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 31606 cycles (0.494 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 30720 cycles (0.480 ms at 100000 samples/s; 18036 runs for 18000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:405 | 10_000_000 | 335 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:443 | 50_000_000 | 0 | not run |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:216 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:424 | 10_000_000 | 204 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 17999 | 6980 / 109.1 | 3673 | 2^12:14962 2^13:3037 |
| 2 | 8999 | 7412 / 115.8 | 3357 | 2^12:8889 2^13:110 |
| 3 | 4499 | 6980 / 109.1 | 3679 | 2^12:3864 2^13:635 |
| 5 | 7199 | 7412 / 115.8 | 3710 | 2^12:6118 2^13:1081 |
| 6 | 1799 | 6980 / 109.1 | 3982 | 2^12:1191 2^13:608 |

Releases recorded: 40495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 1.038 | 0 | 0 | 0 |
| 1 | 5999 | 0.254 | 0 | 0 | 0 |
| 2 | 8999 | 5.969 | 0 | 0 | 0 |
| 3 | 4500 | 4.641 | 0 | 0 | 0 |
| 4 | 9999 | 5.978 | 10000 | 2212 | 2006 |
| 5 | 7200 | 6.473 | 0 | 0 | 0 |
| 6 | 1800 | 11.003 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 31606 / 0.494 (min 18014, mean 20845) | 0 above the Budget; 2^15:18000 |
| Task 1 entry | 5999 | 7292 / 0.114 (min 3519, mean 3627) | 0 above the Budget; 2^12:5996 2^13:3 |
| Task 2 entry | 8999 | 344232 / 5.379 (min 337405, mean 339202) | 0 above the Budget; 2^15:8999 |
| Task 3 entry | 4500 | 221274 / 3.457 (min 204502, mean 213016) | 0 above the Budget; 2^15:4500 |
| Task 4 entry | 9999 | 14513 / 0.227 (min 3595, mean 4032) | 0 above the Budget; 2^12:8990 2^13:979 2^14:30 |
| Task 5 entry | 7200 | 28600 / 0.447 (min 10273, mean 14030) | 0 above the Budget; 2^14:5058 2^15:2142 |
| Task 6 entry | 1800 | 31853 / 0.498 (min 8520, mean 11860) | 0 above the Budget; 2^14:1785 2^15:15 |
| Task 0 on Resource 0 | 18000 | 8554 / 0.134 | |
| Task 0 on Resource 1 | 18000 | 8368 / 0.131 | |
| Task 2 on Resource 0 | 8999 | 327446 / 5.116 | |
| Task 2 on Resource 1 | 17998 | 4409 / 0.069 | |
| Task 5 on Resource 2 | 7200 | 6058 / 0.095 | |
| Task 6 on Resource 2 | 1800 | 5978 / 0.093 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 56497 | 3104 / 48.50 | 2904 |
| timer | 49438 | 4069 / 63.58 | 3062 |
| intake | 10000 | 2340 / 36.56 | 2147 |
| lock | 71997 | 471 / 7.36 | 469 |
| unlock | 71997 | 1795 / 28.05 | 1539 |
| job_end | 56497 | 1908 / 29.81 | 1646 |
| now | 3924305 | 237 / 3.70 | 236 |
| raise | 6000 | 1907 / 29.80 | 1864 |
| dma | 1855 | 729 / 11.39 | 541 |
| epilogue | 56497 | 1266 / 19.78 | 619 |
| view | 69719 | 327 / 5.11 | 294 |
| send | 44552 | 2214 / 34.59 | 2063 |
| recv | 90671 | 932 / 14.56 | 834 |

Entries that interrupted an executing Job: Task 0: 4577, Task 1: 3, Task 2: 27849, Task 3: 2743, Task 4: 1069, Task 5: 1177, Task 6: 1566

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer), 9087 cycles; Task 1: 1 (timer), 2845 cycles; Task 2: 6 (dispatch, timer, intake), 17399 cycles; Task 3: 2 (dispatch, intake), 5396 cycles; Task 4: 3 (dispatch, timer), 9526 cycles; Task 5: 3 (dispatch, timer, intake), 8333 cycles; Task 6: 4 (dispatch, timer), 12174 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179930.000 ms, 4032 cycles
- Task 0 at 179940.000 ms, 3260 cycles
- Task 2 at 179945.000 ms, 3268 cycles
- Task 0 at 179950.000 ms, 4680 cycles
- Task 5 at 179950.000 ms, 4680 cycles
- Task 0 at 179960.000 ms, 3524 cycles
- Task 3 at 179960.000 ms, 3524 cycles
- Task 2 at 179965.000 ms, 3268 cycles
- Task 0 at 179970.000 ms, 3512 cycles
- Task 5 at 179975.000 ms, 3264 cycles
- Task 0 at 179980.000 ms, 3260 cycles
- Task 0 at 179990.000 ms, 3188 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 4307877 of them, the longest 15674 cycles (244.9 µs), closed by a timer entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 3988556 |
| 1024 to 2047 (16.0 to 32.0 µs) | 148410 |
| 2048 to 4095 (32.0 to 64.0 µs) | 100960 |
| 4096 to 8191 (64.0 to 128.0 µs) | 63523 |
| 8192 to 16383 (128.0 to 256.0 µs) | 6428 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 53504 | 15099 / 235.9 |
| timer | 30146 | 15674 / 244.9 |
| job_end | 4190290 | 6311 / 98.6 |
| epilogue | 33937 | 4111 / 64.2 |

The longest one's 4 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | timer, exception 36 pending | 0 | 4406 | 4406 / 68.8 | 0 / 0.0 |
| 2 | dispatch, started a Job, exception 24 pending | 4695 | 8052 | 3357 / 52.5 | 289 / 4.5 |
| 3 | timer, exception 24 pending | 8330 | 11863 | 3533 / 55.2 | 278 / 4.3 |
| 4 | timer | 12158 | 15674 | 3516 / 54.9 | 295 / 4.6 |

Rust halves 14812 cycles (231.4 µs), between them 862 cycles (13.5 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 4383808 of them, the longest 5790 cycles (90.5 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3659 / 57.2 |
| timer | 5790 / 90.5 |
| job_end | 2529 / 39.5 |
| epilogue | 4275 / 66.8 |

## The Kernel's events

3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 558843 | 18036 | 0.480 |
| 1 | 24682 | 6000 | 0.100 |
| 2 | 4822226 | 20998 | 5.280 |
| 3 | 1495231 | 5503 | 3.420 |
| 4 | 46321 | 10028 | 0.140 |
| 5 | 146295 | 7385 | 0.420 |
| 6 | 30332 | 1809 | 0.420 |
| none | 10872374 | 43268 | 9.280 |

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
loop:part0:sensor:hold=335
loop:part0:sensor:late=0
loop:part1:spin_ms:spin=0
loop:part1:log:busy=204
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
     Finished in 9.23s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_measure.json, with docs/hil/kernel_timing_nrf52840_cycles.json, docs/hil/kernel_timing_nrf52840_cycles_fpu.json): exit 2. 

Not judged: the Analyzer rejected the inputs: [R28.4] the WCET of Task `part2.sampler` (39817 cycles) exceeds its Budget (38400 cycles)
