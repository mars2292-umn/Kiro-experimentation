# HIL coverage run (task 19.2, R34.4) over the release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:89cf8611ecd67b8bfb79d483ed3dae3bd8807b2c006480dabcb26aa0df683308

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.4 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 1799 of 1800 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x20000, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 0 at the end |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 2 below the bound with the justification recorded, 0 below without one, 5 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 204 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 240309 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (6 below 4 ticks, 8 below 8, 22 below 16); 6277 pended by software, the instant reached |
| release timing (R9.10) | pass | 40495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 141988 cycles (2218.6 µs) against J_rel 12500 cycles |
| Kernel events | pass | 4 events mirrored (4 held, 1 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 0 actions recorded (0 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 101545 cycles (1586.6 µs) over 872830 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 25277 cycles (395.0 µs) over 960684 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 9999 stimulus pulses answered (target counted 9999; 11345 rises and 10000 response edges in the capture); latency 560 to 9540 µs, median 1110 µs, 0 later than 15 ms; Δ_stamp observed 24396 cycles (381.2 µs) against the exported bound 8000 cycles EXCEEDED; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 59.9 % of the run, the Kernel 60.1 % over 967592 entries; runs per Task [18766, 6249, 20995, 13862, 9999, 7500, 1906] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 119010 cycles (1.860 ms, cycle-counter read cost 28 cycles) against the trace pin's longest run 116480 cycles (1.820 ms at 100000 samples/s; 18766 runs for 18000 Jobs): the agent exceeds the trace beyond quantization, within a tenth |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:405 | 10_000_000 | 57 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:443 | 50_000_000 | 0 | not run |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:-` | apps/p1-demo/part1/src/lib.rs:205 | 4_000_000 | - | not observed |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:236 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:444 | 10_000_000 | 37 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 17999 | 39883 / 623.2 | 20045 | 2^15:17999 |
| 2 | 8999 | 141988 / 2218.6 | 20018 | 2^15:8999 |
| 3 | 4499 | 33707 / 526.7 | 19390 | 2^15:4499 |
| 5 | 7199 | 52955 / 827.4 | 20550 | 2^15:7199 |
| 6 | 1799 | 33975 / 530.9 | 20467 | 2^15:1799 |

Releases recorded: 40495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 8.458 | 0 | 0 | 0 |
| 1 | 5999 | 1.724 | 0 | 0 | 0 |
| 2 | 8999 | 11.456 | 0 | 0 | 0 |
| 3 | 4500 | 23.197 | 0 | 0 | 0 |
| 4 | 9999 | 9.607 | 9999 | 13640 | 12770 |
| 5 | 7200 | 17.391 | 0 | 0 | 0 |
| 6 | 1800 | 25.095 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 28 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 119010 / 1.860 (min 55514, mean 66510) | 0 above the Budget; 2^15:18000 |
| Task 1 entry | 5999 | 59652 / 0.932 (min 17452, mean 18778) | 0 above the Budget; 2^15:5999 |
| Task 2 entry | 8999 | 475004 / 7.422 (min 412560, mean 428157) | 0 above the Budget; 2^15:8999 |
| Task 3 entry | 4500 | 302219 / 4.722 (min 72044, mean 220245) | 0 above the Budget; 2^15:4500 |
| Task 4 entry | 9999 | 39426 / 0.616 (min 17786, mean 18250) | 0 above the Budget; 2^15:9999 |
| Task 5 entry | 7200 | 87281 / 1.364 (min 36743, mean 38690) | 0 above the Budget; 2^15:7200 |
| Task 6 entry | 1800 | 125772 / 1.965 (min 43743, mean 46867) | 0 above the Budget; 2^15:1800 |
| Task 0 on Resource 0 | 18000 | 44832 / 0.701 | |
| Task 0 on Resource 1 | 18000 | 44779 / 0.700 | |
| Task 2 on Resource 0 | 8999 | 369448 / 5.773 | |
| Task 2 on Resource 1 | 17998 | 60809 / 0.950 | |
| Task 5 on Resource 2 | 7200 | 32810 / 0.513 | |
| Task 6 on Resource 2 | 1800 | 23904 / 0.373 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 56497 | 16102 / 251.59 | 14794 |
| timer | 45595 | 20227 / 316.05 | 16553 |
| intake | 9999 | 14129 / 220.77 | 13238 |
| lock | 71997 | 2626 / 41.03 | 2624 |
| unlock | 71997 | 10297 / 160.89 | 9110 |
| job_end | 56497 | 11455 / 178.98 | 10259 |
| now | 640295 | 1734 / 27.09 | 1732 |
| raise | 6000 | 11439 / 178.73 | 11024 |
| dma | 1808 | 4434 / 69.28 | 3422 |
| epilogue | 56497 | 6124 / 95.69 | 4089 |
| view | 78260 | 1795 / 28.05 | 1567 |

Entries that interrupted an executing Job: Task 0: 4490, Task 1: 250, Task 2: 30227, Task 3: 15729, Task 4: 22, Task 5: 681, Task 6: 319

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer), 48274 cycles; Task 1: 2 (timer), 32516 cycles; Task 2: 6 (dispatch, timer, intake), 95021 cycles; Task 3: 6 (dispatch, timer), 94661 cycles; Task 4: 1 (timer), 16306 cycles; Task 5: 3 (dispatch, timer, intake), 45039 cycles; Task 6: 5 (dispatch, timer, intake), 75602 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179930.000 ms, 19027 cycles
- Task 0 at 179940.000 ms, 17787 cycles
- Task 2 at 179945.000 ms, 17879 cycles
- Task 0 at 179950.000 ms, 20255 cycles
- Task 5 at 179950.000 ms, 20255 cycles
- Task 0 at 179960.000 ms, 18567 cycles
- Task 3 at 179960.000 ms, 18567 cycles
- Task 2 at 179965.000 ms, 30151 cycles
- Task 0 at 179970.000 ms, 18803 cycles
- Task 5 at 179975.000 ms, 17747 cycles
- Task 0 at 179980.000 ms, 17447 cycles
- Task 0 at 179990.000 ms, 17427 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 872830 of them, the longest 101545 cycles (1586.6 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 2048 to 4095 (32.0 to 64.0 µs) | 623185 |
| 4096 to 8191 (64.0 to 128.0 µs) | 72268 |
| 8192 to 16383 (128.0 to 256.0 µs) | 66301 |
| 16384 to 32767 (256.0 to 512.0 µs) | 59263 |
| 32768 to 65535 (512.0 to 1024.0 µs) | 51563 |
| 65536 to 131071 (1024.0 to 2048.0 µs) | 250 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 55294 | 101545 / 1586.6 |
| timer | 27500 | 86195 / 1346.8 |
| job_end | 761341 | 23140 / 361.6 |
| epilogue | 28695 | 21781 / 340.3 |

The longest one's 6 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | job_end, an unwind follows, exception 24 pending | 0 | 13755 | 13755 / 214.9 | 0 / 0.0 |
| 2 | epilogue, exception 24 pending | 14768 | 22078 | 7310 / 114.2 | 1013 / 15.8 |
| 3 | timer, exception 41 pending | 23173 | 43287 | 20114 / 314.3 | 1095 / 17.1 |
| 4 | dispatch, started a Job, exception 22 pending | 44420 | 63005 | 18585 / 290.4 | 1133 / 17.7 |
| 5 | intake, exception 40 pending | 64121 | 81701 | 17580 / 274.7 | 1116 / 17.4 |
| 6 | dispatch, started a Job | 82834 | 101545 | 18711 / 292.4 | 1133 / 17.7 |

Rust halves 96055 cycles (1500.9 µs), between them 5490 cycles (85.8 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 960684 of them, the longest 25277 cycles (395.0 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 19664 / 307.2 |
| timer | 25277 / 395.0 |
| job_end | 12749 / 199.2 |
| epilogue | 22923 / 358.2 |

## The Kernel's events

4 events mirrored (4 held, 1 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 1791973 | 18766 | 1.820 |
| 1 | 150012 | 6249 | 0.900 |
| 2 | 6304579 | 20995 | 6.730 |
| 3 | 1772259 | 13862 | 3.960 |
| 4 | 234084 | 9999 | 0.580 |
| 5 | 404596 | 7500 | 1.230 |
| 6 | 124257 | 1906 | 1.520 |
| none | 7214582 | 34729 | 7.020 |

## Commands

    probe-rs download --chip nRF52840_xxAA --probe 1366:1061:001050279833 --disable-progressbars /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/thumbv7em-none-eabihf/release/hil-stimulus
    probe-rs reset --chip nRF52840_xxAA --probe 1366:1061:001050279833
    sigrok-cli -d fx2lafw -c samplerate=100000 --time 272000 -O binary -o /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/coverage/nrf52840_coverage/run/capture.bin
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/coverage/nrf52840_coverage/thumbv7em-none-eabihf/release/p1-demo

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
loop:part0:spin_ms:spin=0
loop:part0:sensor:hold=57
loop:part0:sensor:late=0
loop:part1:spin_ms:spin=0
loop:part1:log:busy=37
loop:part2:filter:hold=0
loop:part2:spin_ms:spin=0
dma_end=1799
dma_after_stop=0
spim0_enable=7
spim0_shorts=131072
spim0_rxd_maxcnt=64
spim0_txd_maxcnt=64
spim0_events_end=1
spim0_events_stopped=0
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
     Finished in 20.85s
```

## Branch coverage of the measurement inputs (R34.4)

branch coverage of the measurement inputs against the 50 % threshold (R34.4): part0.control 100 % (4 of 4 branch outcomes), part0.echo 100 % (0 of 0 branch outcomes), part0.sensor 83 % (5 of 6 branch outcomes), part1.log 92 % (13 of 14 branch outcomes), part1.pulse 100 % (6 of 6 branch outcomes), part2.filter 50 % (7 of 14 branch outcomes), part2.sampler 50 % (8 of 16 branch outcomes); 0 below

| Item | Functions | Branch outcomes | Covered | Percent | Verdict |
|---|---|---|---|---|---|
| `part0.control` | 6 | 4 | 4 | 100 % | pass |
| `part0.control#cs:state` | 6 | 4 | 4 | 100 % | pass |
| `part0.control#cs:in_cs` | 6 | 4 | 4 | 100 % | pass |
| `part0.echo` | 4 | 0 | 0 | 100 % | pass |
| `part0.sensor` | 8 | 6 | 5 | 83 % | pass |
| `part0.sensor#cs:state` | 8 | 6 | 5 | 83 % | pass |
| `part0.sensor#cs:in_cs` | 8 | 6 | 5 | 83 % | pass |
| `part1.log` | 7 | 14 | 13 | 92 % | pass |
| `part1.pulse` | 6 | 6 | 6 | 100 % | pass |
| `part2.filter` | 16 | 14 | 7 | 50 % | pass |
| `part2.filter#cs:stats` | 16 | 14 | 7 | 50 % | pass |
| `part2.sampler` | 16 | 16 | 8 | 50 % | pass |
| `part2.sampler#cs:stats` | 16 | 16 | 8 | 50 % | pass |

| Function | Branch outcomes | Covered | Uncovered (line:col outcome) |
|---|---|---|---|
| `Reset` | 20 | 14 | 134:35 true, 134:57 false, 138:26 false, 148:35 true, 148:57 false, 153:26 false |
| `__rustc::rust_begin_unwind` | 2 | 0 | 259:8 true, 259:8 false |
| `_<rsk_kernel::arch::cm4::unsafe_module::FlashRead$u20$as$u20$rsk_kernel::arch::cm4::svc_abi::SiteRead>::halfword` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::boot_shell` | 4 | 1 | 507:8 true, 507:14 true, 507:14 false |
| `rsk_kernel::arch::cm4::hard_fault` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::mem_manage` | 6 | 0 | 1346:12 true, 1346:12 false, 1348:41 true, 1348:41 false, 1353:44 true, 1353:44 false |
| `rsk_kernel::arch::cm4::pins_enter` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::safe_state` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::span_close` | 10 | 10 |  |
| `rsk_kernel::arch::cm4::fault_shell` | 2 | 0 | 1321:8 true, 1321:8 false |
| `rsk_kernel::arch::cm4::last_resort` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::panic_shell` | 2 | 0 | 360:8 true, 360:8 false |
| `rsk_kernel::arch::cm4::reset_shell` | 2 | 1 | 563:8 false |
| `rsk_kernel::arch::cm4::start_shell` | 2 | 0 | 757:8 true, 757:8 false |
| `rsk_kernel::arch::cm4::usage_fault` | 2 | 0 | 1383:24 true, 1383:24 false |
| `rsk_kernel::arch::cm4::usage_fault::{closure}` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::consumed_now` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry_record` | 6 | 3 | 673:8 true, 677:8 true, 681:8 true |
| `rsk_kernel::arch::cm4::pins_running` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::pushed_kinds` | 8 | 5 | 648:18 true, 653:22 false, 655:12 false |
| `rsk_kernel::arch::cm4::releases_due` | 4 | 3 | 890:33 false |
| `rsk_kernel::arch::cm4::trace_expect` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::mirror_events` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::arch_state` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::fault_push` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hold_enter` | 2 | 2 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hold_reset` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::span_enter` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::span_reset` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::svc_number` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::stats_entry` | 4 | 3 | 694:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::stats_reset` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::stats_stamp` | 14 | 10 | 531:8 true, 531:37 true, 535:8 true, 540:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::events_reset` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::faults_reset` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::record_enter` | 4 | 3 | 1050:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::stats_intake` | 4 | 3 | 559:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::trace_frozen` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::actions_reset` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::events_expect` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::stats_cs_open` | 4 | 2 | 667:8 true, 667:37 true |
| `rsk_kernel::arch::cm4::unsafe_module::stats_cs_close` | 6 | 4 | 679:8 true, 679:37 true |
| `rsk_kernel::arch::cm4::unsafe_module::stats_response` | 6 | 4 | 504:8 true, 509:16 true |
| `rsk_kernel::arch::cm4::unsafe_module::trace_ram_push` | 2 | 1 | 750:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::events_seen_seq` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::stats_calibrate` | 4 | 0 | 579:11 true, 579:11 false, 583:12 true, 583:12 false |
| `rsk_kernel::arch::cm4::unsafe_module::stats_job_start` | 2 | 1 | 736:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::events_push_diag` | 4 | 0 | 646:8 true, 646:8 false, 657:8 true, 657:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::stats_interrupted` | 4 | 2 | 718:8 true, 726:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::KernelCell<K>::get` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::dwt_cyccnt` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::trace_pins::kernel_enter` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::trace_pins::running` | 4 | 3 | 1363:28 false |
| `rsk_kernel::arch::cm4::unsafe_module::hw::primask_set` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::vectpending` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::fault_status` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::timebase_now` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::stamp_capture` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::coverage_reset` | 10 | 7 | 183:19 false, 185:20 false, 185:34 true |
| `rsk_kernel::arch::cm4::unsafe_module::hw::stack_pointers` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::stamp_probe_init` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::svc_clear_pending` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::wait_for_interrupt` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::stacking_fault_discard` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::EndpointStorage<_>::len` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::EndpointStorage<_>::base` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::timebase::now` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::boot_info` | 12 | 6 | 963:8 false, 973:12 false, 973:32 false, 980:12 false, 980:32 true, 983:12 false |
| `rsk_kernel::arch::cm4::unsafe_module::hold` | 2 | 1 | 993:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::span` | 2 | 1 | 947:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::stats` | 2 | 1 | 425:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::events` | 2 | 1 | 1155:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::extend` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::faults` | 2 | 0 | 829:8 true, 829:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::actions` | 2 | 0 | 1120:8 true, 1120:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::windows` | 2 | 0 | 896:8 true, 896:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::frame_pc` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::epilogue_shell` | 2 | 1 | 1255:8 true |
| `rsk_kernel::arch::cm4::irq_entry_shell` | 14 | 13 | 864:20 false |
| `rsk_kernel::arch::cm4::releases_record` | 8 | 7 | 906:33 false |
| `rsk_kernel::arch::cm4::svc_check_shell` | 2 | 0 | 1021:8 true, 1021:8 false |
| `rsk_kernel::arch::cm4::svc_frame_check` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::last_resort_shell` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::mirror_events_ram` | 8 | 6 | 624:18 true, 627:22 false |
| `rsk_kernel::arch::cm4::svc` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::plan::plan_frame` | 6 | 3 | 413:8 true, 416:8 true, 425:8 true |
| `rsk_kernel::arch::cm4::plan::top_active` | 4 | 4 |  |
| `rsk_kernel::arch::cm4::plan::compare_target` | 2 | 2 |  |
| `rsk_kernel::arch::cm4::plan::frame_in_stack` | 4 | 2 | 392:5 false, 392:22 false |
| `rsk_kernel::arch::cm4::plan::TimeExt::extend` | 2 | 1 | 312:12 true |
| `rsk_kernel::arch::cm4::entry::apply_core` | 16 | 13 | 1059:48 true, 1117:12 true, 1130:12 true |
| `rsk_kernel::arch::cm4::entry::fault_core` | 4 | 0 | 5665:18 true, 5665:18 false, 5665:31 true, 5665:31 false |
| `rsk_kernel::arch::cm4::entry::raise_core` | 6 | 3 | 2107:23 false, 2112:17 false, 2124:8 false |
| `rsk_kernel::arch::cm4::entry::start_core` | 2 | 1 | 3593:8 false |
| `rsk_kernel::arch::cm4::entry::timer_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::vectors_ok` | 6 | 4 | 1202:20 true, 1213:24 true |
| `rsk_kernel::arch::cm4::entry::arm_compare` | 2 | 1 | 911:21 false |
| `rsk_kernel::arch::cm4::entry::channel_pop` | 2 | 0 | 2655:8 true, 2655:8 false |
| `rsk_kernel::arch::cm4::entry::intake_core` | 6 | 4 | 4724:43 false, 4724:72 true |
| `rsk_kernel::arch::cm4::entry::boot_vectors` | 2 | 0 | 1408:11 true, 1408:11 false |
| `rsk_kernel::arch::cm4::entry::channel_push` | 2 | 0 | 2627:8 true, 2627:8 false |
| `rsk_kernel::arch::cm4::entry::charge_point` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::observe_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::partition_in` | 6 | 0 | 2208:11 true, 2208:11 false, 2213:12 true, 2213:12 false, 2213:37 true, 2213:37 false |
| `rsk_kernel::arch::cm4::entry::psp_in_stack` | 2 | 1 | 3620:8 true |
| `rsk_kernel::arch::cm4::entry::unbound_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::channel_index` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::end_plan_core` | 2 | 2 |  |
| `rsk_kernel::arch::cm4::entry::endpoint_args` | 32 | 0 | 2880:8 true, 2880:8 false, 2880:28 true, 2880:28 false, 2880:60 true, 2880:60 false, 2880:82 true, 2880:82 false, 2880:103 true, 2880:103 false, 2880:124 true, 2880:124 false, 2884:8 true, 2884:8 false, 2884:44 true, 2884:44 false, 2884:73 true, 2884:73 false, 2889:13 true, 2889:13 false, 2890:20 true, 2890:20 false, 2891:20 true, 2891:20 false, 2892:20 true, 2892:20 false, 2893:20 true, 2893:20 false, 2894:20 true, 2894:20 false, 2899:8 true, 2899:8 false |
| `rsk_kernel::arch::cm4::entry::endpoint_slot` | 4 | 0 | 3119:8 true, 3119:8 false, 3119:41 true, 3119:41 false |
| `rsk_kernel::arch::cm4::entry::epilogue_core` | 24 | 13 | 5453:8 true, 5453:22 true, 5470:8 false, 5479:22 true, 5504:8 true, 5516:12 true, 5516:12 false, 5545:37 true, 5556:16 true, 5569:20 true, 5569:20 false |
| `rsk_kernel::arch::cm4::entry::rearm_compare` | 4 | 3 | 928:34 true |
| `rsk_kernel::arch::cm4::entry::clear_channels` | 2 | 0 | 2249:11 true, 2249:11 false |
| `rsk_kernel::arch::cm4::entry::dma_windows_ok` | 8 | 5 | 1816:12 true, 1823:12 false, 1823:29 true |
| `rsk_kernel::arch::cm4::entry::dma_write_core` | 24 | 13 | 2040:8 false, 2040:17 false, 2040:36 false, 2064:16 false, 2065:20 true, 2065:36 true, 2065:55 true, 2065:76 true, 2071:20 false, 2071:29 false, 2076:8 false |
| `rsk_kernel::arch::cm4::entry::irq_entry_core` | 22 | 10 | 4884:8 false, 4884:24 false, 4898:16 true, 4941:16 false, 4982:8 false, 4982:40 true, 4982:56 true, 4982:56 false, 4982:81 true, 4982:81 false, 4994:12 true, 4994:12 false |
| `rsk_kernel::arch::cm4::entry::rejection_core` | 4 | 0 | 2845:10 true, 2845:10 false, 2845:39 true, 2845:39 false |
| `rsk_kernel::arch::cm4::entry::svc_check_core` | 6 | 3 | 3694:8 true, 3694:31 true, 3694:66 false |
| `rsk_kernel::arch::cm4::entry::violation_core` | 34 | 0 | 2770:8 true, 2770:8 false, 2773:12 true, 2773:12 false, 2773:32 true, 2773:32 false, 2773:64 true, 2773:64 false, 2773:86 true, 2773:86 false, 2778:12 true, 2778:12 false, 2778:41 true, 2778:41 false, 2791:8 true, 2791:8 false, 2791:27 true, 2791:27 false, 2791:47 true, 2791:47 false, 2791:79 true, 2791:79 false, 2791:101 true, 2791:101 false, 2791:122 true, 2791:122 false, 2796:8 true, 2796:8 false, 2796:37 true, 2796:37 false, 2796:66 true, 2796:66 false, 2796:82 true, 2796:82 false |
| `rsk_kernel::arch::cm4::entry::copy_in_checked` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::dma_disarm_core` | 4 | 0 | 1958:23 true, 1958:23 false, 1974:8 true, 1974:8 false |
| `rsk_kernel::arch::cm4::entry::endpoint_reinit` | 12 | 0 | 2359:11 true, 2359:11 false, 2359:20 true, 2359:20 false, 2379:12 true, 2379:12 false, 2385:19 true, 2385:19 false, 2395:20 true, 2395:20 false, 2395:45 true, 2395:45 false |
| `rsk_kernel::arch::cm4::entry::watchdog_reload` | 4 | 0 | 167:8 true, 167:8 false, 172:8 true, 172:8 false |
| `rsk_kernel::arch::cm4::entry::copy_out_checked` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::dma_request_core` | 6 | 3 | 1900:23 false, 1905:17 false, 1917:8 false |
| `rsk_kernel::arch::cm4::entry::svc_service_core` | 32 | 14 | 5127:23 false, 5128:12 false, 5142:15 true, 5147:23 true, 5147:23 false, 5148:12 true, 5148:12 false, 5169:23 false, 5179:15 true, 5201:15 true, 5201:37 true, 5207:23 true, 5207:23 false, 5221:12 true, 5221:12 false, 5221:34 true, 5221:34 false, 5235:15 false |
| `rsk_kernel::arch::cm4::entry::dispatch_job_core` | 12 | 7 | 4339:38 false, 4339:84 false, 4358:8 true, 4384:8 true, 4396:8 true |
| `rsk_kernel::arch::cm4::entry::dma_stop_partition` | 10 | 0 | 1730:11 true, 1730:11 false, 1741:12 true, 1741:12 false, 1742:16 true, 1742:16 false, 1749:16 true, 1749:16 false, 1756:16 true, 1756:16 false |
| `rsk_kernel::arch::cm4::entry::endpoint_recv_core` | 4 | 0 | 3515:8 true, 3515:8 false, 3535:16 true, 3535:16 false |
| `rsk_kernel::arch::cm4::entry::endpoint_send_core` | 4 | 0 | 3347:8 true, 3347:8 false, 3423:8 true, 3423:8 false |
| `rsk_kernel::arch::cm4::entry::endpoint_reinit_one` | 4 | 0 | 2704:11 true, 2704:11 false, 2721:11 true, 2721:11 false |
| `rsk_kernel::arch::cm4::entry::dispatch_vector_core` | 34 | 14 | 4523:8 false, 4523:24 false, 4523:49 true, 4550:8 false, 4550:24 true, 4555:15 true, 4555:15 false, 4559:16 true, 4559:16 false, 4559:30 true, 4559:30 false, 4559:56 true, 4559:56 false, 4564:12 true, 4564:12 false, 4581:8 true, 4581:18 true, 4609:59 false, 4610:12 true, 4623:8 true |
| `rsk_kernel::arch::cm4::entry::fault_frame_readable` | 4 | 0 | 3719:8 true, 3719:8 false, 3722:8 true, 3722:8 false |
| `rsk_kernel::arch::cm4::entry::stack_violation_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::svc_of_ended_job_core` | 2 | 1 | 3650:8 true |
| `rsk_kernel::arch::cm4::entry::Cm4Hw::new` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::dma_boot` | 6 | 0 | 1845:11 true, 1845:11 false, 1849:12 true, 1849:12 false, 1852:12 true, 1852:12 false |
| `rsk_kernel::arch::cm4::entry::svc_core` | 12 | 9 | 5324:36 true, 5331:23 false, 5339:23 false |
| `rsk_kernel::arch::cm4::entry::boot_core` | 24 | 11 | 1512:8 true, 1546:8 true, 1549:8 true, 1552:8 false, 1555:8 true, 1559:8 true, 1572:8 true, 1580:8 true, 1588:8 false, 1613:11 true, 1613:11 false, 1613:21 true, 1613:21 false |
| `rsk_kernel::arch::cm4::entry::role_slot` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::fault` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::panic` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::reset` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::trace` | 4 | 4 |  |
| `rsk_kernel::arch::cm4::ghostv::ghost_snap` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::ghostv::ghost_snap` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::ghostv::ghost_partition` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::ghostv::ghost_seq_empty` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::ghostv::ghost_seq_push_u8` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::ghostv::no_job_in_progress` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::ghostv::ghost_seq_drop_last` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::ghostv::ghost_seq_push_usize` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::ghostv::ghost_int` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::drivers::svc_clear_pending` | 2 | 0 | 377:8 true, 377:8 false |
| `rsk_kernel::arch::cm4::drivers::stacking_fault_discard` | 2 | 0 | 398:8 true, 398:8 false |
| `rsk_kernel::arch::cm4::drivers::Mmio::new` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::drivers::Clock::new` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::drivers::timer0::now` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::svc_abi::svc_number_of` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::svc_abi::svc_read_site` | 4 | 2 | 440:8 true, 440:22 true |
| `rsk_kernel::arch::cm4::svc_abi::svc_of` | 2 | 1 | 491:8 true |
| `rsk_kernel::arch::cm4::svc_abi::svc_site` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::epilogue` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::fault_pc` | 2 | 0 | 1036:8 true, 1036:8 false |
| `rsk_kernel::arch::cm4::bus_fault` | 2 | 0 | 1364:23 true, 1364:23 false |
| `rsk_kernel::arch::cm4::irq_entry` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::svc_shell` | 24 | 17 | 1147:40 true, 1158:12 true, 1158:20 true, 1158:20 false, 1164:12 false, 1175:8 true, 1179:30 true |
| `rsk_kernel::arch::cm4::svc_shell::{closure}` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::svc_shell::{closure}` | 0 | 0 |  |
| `rsk_kernel::arch::bound::config_crc` | 20 | 20 |  |
| `rsk_kernel::arch::bound::layout_crc` | 8 | 8 |  |
| `rsk_kernel::arch::bound::basepri_for` | 2 | 2 |  |
| `rsk_kernel::arch::bound::encode_level` | 2 | 1 | 55:8 true |
| `rsk_kernel::arch::bound::basepri_for_ceiling` | 2 | 2 |  |
| `rsk_kernel::arch::bound::Crc32::new` | 0 | 0 |  |
| `rsk_kernel::arch::bound::Crc32::byte` | 4 | 4 |  |
| `rsk_kernel::arch::bound::Crc32::finish` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::job_return` | 2 | 1 | 1015:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_detail` | 2 | 1 | 1187:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::safe_state` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::svc_unlock` | 2 | 1 | 1055:12 true |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::task_count` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::basepri_now` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::boot_failed` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::budget_used` | 2 | 1 | 941:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_instant` | 2 | 1 | 1195:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::take_reinit` | 4 | 2 | 1157:12 true, 1161:12 true |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::timer_event` | 2 | 2 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::in_ro_window` | 2 | 1 | 1233:12 true |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::next_compare` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::partition_of` | 2 | 0 | 949:12 true, 949:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::record_event` | 2 | 0 | 1253:12 true, 1253:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::release_info` | 2 | 1 | 928:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::top_priority` | 2 | 2 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::dma_permitted` | 2 | 1 | 1223:12 true |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_partition` | 2 | 1 | 1203:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::source_masked` | 2 | 1 | 1148:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::take_stop_dma` | 4 | 2 | 1168:12 true, 1172:12 true |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::partition_view` | 2 | 1 | 1152:20 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::config_checksum` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::layout_checksum` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::partition_count` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::message_permitted` | 2 | 0 | 1243:12 true, 1243:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::overrun_continues` | 4 | 0 | 953:12 true, 953:12 false, 955:13 true, 955:13 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::partition_stopped` | 2 | 1 | 1219:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::top` | 2 | 2 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::init` | 2 | 2 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::depth` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::fault` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::start` | 2 | 1 | 894:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::intake` | 10 | 5 | 1109:12 false, 1110:16 false, 1111:16 false, 1112:16 false, 1114:31 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::settle` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::ceiling` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::job_due` | 2 | 1 | 937:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_len` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_seq` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::observe` | 2 | 2 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::dispatch` | 4 | 2 | 1004:12 false, 1004:35 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::eligible` | 10 | 6 | 990:12 true, 995:9 false, 996:16 false, 997:16 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::fault_of` | 2 | 0 | 1259:12 true, 1259:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::job_info` | 2 | 1 | 912:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_kind` | 2 | 1 | 1183:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_task` | 2 | 1 | 1191:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::stack_at` | 2 | 1 | 982:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::svc_lock` | 4 | 2 | 1036:12 true, 1036:44 true |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::validate` | 10 | 5 | 865:9 false, 866:16 false, 867:16 false, 868:16 false, 869:16 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::boot_info` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::budget_of` | 2 | 1 | 945:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::is_killed` | 2 | 1 | 986:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelLast>::last_resort` | 0 | 0 |  |
| `_<rsk_system::Sys$u20$as$u20$rsk_kernel::arch::System>::task_entry` | 0 | 0 |  |
| `_<rsk_system::Sys$u20$as$u20$rsk_kernel::arch::System>::kernel` | 0 | 0 |  |
| `_<rsk_system::Sys$u20$as$u20$rsk_kernel::arch::SystemTables>::stack_bottom` | 0 | 0 |  |
| `_<rsk_system::Sys$u20$as$u20$rsk_kernel::arch::SystemTables>::intake_vector` | 0 | 0 |  |
| `_<rsk_system::Sys$u20$as$u20$rsk_kernel::arch::SystemTables>::dispatch_vector` | 0 | 0 |  |
| `_<rsk_system::Sys$u20$as$u20$rsk_kernel::arch::SystemTables>::endpoint_storage` | 0 | 0 |  |
| `_<rsk_system::Sys$u20$as$u20$rsk_kernel::arch::SystemTables>::task_entry_address` | 0 | 0 |  |
| `_<rsk_system::Sys$u20$as$u20$rsk_kernel::arch::SystemTables>::dma` | 0 | 0 |  |
| `_<rsk_system::Sys$u20$as$u20$rsk_kernel::arch::SystemTables>::signal` | 0 | 0 |  |
| `_<rsk_system::Sys$u20$as$u20$rsk_kernel::arch::SystemTables>::binding` | 0 | 0 |  |
| `_<rsk_system::Sys$u20$as$u20$rsk_kernel::arch::SystemTables>::endpoint` | 0 | 0 |  |
| `_<rsk_system::Sys$u20$as$u20$rsk_kernel::arch::SystemTables>::stack_top` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysEnv<S>$u20$as$u20$rsk_kernel::arch::cm4::ShellEnv>::enter_safe_state` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysEnv<S>$u20$as$u20$rsk_kernel::arch::cm4::ShellEnv>::enter_boot_safe_state` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysEnv<S>$u20$as$u20$rsk_kernel::arch::cm4::ShellEnv>::ppi_boot` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysLast<S>$u20$as$u20$rsk_kernel::arch::cm4::LastResort>::kernel_fault` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysLast<S>$u20$as$u20$rsk_kernel::arch::cm4::LastResort>::job_panic` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::drivers::Mmio$u20$as$u20$rsk_kernel::arch::cm4::drivers::Regs>::read` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::drivers::Mmio$u20$as$u20$rsk_kernel::arch::cm4::drivers::Regs>::write` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::drivers::Clock$u20$as$u20$rsk_kernel::arch::cm4::drivers::Extend>::extend` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::entry::Cm4Hw$u20$as$u20$rsk_kernel::arch::cm4::entry::KernelArch>::svc_clear_pending` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::entry::Cm4Hw$u20$as$u20$rsk_kernel::arch::cm4::entry::KernelArch>::stacking_fault_discard` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::entry::Cm4Hw$u20$as$u20$rsk_kernel::arch::cm4::entry::KernelArch>::now` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::entry::Cm4Hw$u20$as$u20$rsk_kernel::arch::cm4::entry::KernelArch>::cycles` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::entry::Cm4Hw$u20$as$u20$rsk_kernel::arch::cm4::entry::KernelArch>::boot_info` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::boot_expect` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::signal_count` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::stack_bottom` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::timer_vector` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::intake_vector` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::endpoint_count` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::config_checksum` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::dispatch_vector` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::layout_checksum` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::endpoint_storage` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::fp_flush_to_zero` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::task_entry_address` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::dma` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::signal` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::binding` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::tick_hz` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::endpoint` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::dma_count` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::irq_count` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::stack_top` | 0 | 0 |  |
| `rsk_entry::ipsr` | 0 | 0 |  |
| `rsk_logic::logic::Config<_$C$_$C$_>::validate_slots` | 54 | 32 | 442:12 true, 448:25 false, 461:66 false, 462:60 true, 463:23 false, 463:47 false, 463:71 false, 464:21 true, 464:40 false, 464:64 false, 464:74 false, 465:21 false, 466:16 true, 474:33 false, 485:40 false, 485:51 false, 485:62 false, 486:33 true, 486:50 false, 486:61 false, 487:28 true, 496:20 true |
| `rsk_logic::logic::Config<_$C$_$C$_>::validate_partitions` | 48 | 26 | 379:25 false, 388:31 true, 388:68 false, 389:20 true, 389:20 false, 389:64 true, 389:64 false, 390:72 true, 391:20 true, 391:66 true, 392:20 false, 393:34 true, 393:84 true, 394:20 true, 394:63 false, 395:18 false, 395:35 false, 395:47 false, 395:61 false, 405:37 false, 412:28 true, 422:20 false |
| `rsk_logic::logic::Config<_$C$_$C$_>::validate` | 78 | 44 | 242:14 false, 242:24 false, 242:37 false, 242:50 false, 242:60 false, 243:16 false, 243:47 false, 254:25 false, 265:29 false, 265:51 false, 266:20 false, 267:51 false, 268:20 false, 269:20 false, 269:41 false, 270:20 false, 271:21 false, 271:53 true, 271:53 false, 272:20 false, 274:16 true, 284:12 true, 288:25 false, 300:18 false, 300:51 false, 300:71 false, 312:33 false, 326:28 true, 326:59 true, 350:22 false, 350:30 false, 360:12 true, 363:12 true, 366:12 true |
| `rsk_logic::logic::log::Log<_>::get` | 2 | 1 | 172:22 true |
| `rsk_logic::logic::log::Log<_>::new` | 0 | 0 |  |
| `rsk_logic::logic::log::Log<_>::push` | 6 | 2 | 119:12 false, 120:26 true, 133:28 true, 133:28 false |
| `rsk_logic::logic::log::Log<_>::repair` | 4 | 2 | 159:12 true, 162:12 true |
| `rsk_logic::logic::mpu::Layout<_>::check_apart` | 6 | 4 | 599:28 false, 606:16 true |
| `rsk_logic::logic::mpu::Layout<_>::validate_pair` | 50 | 28 | 712:14 false, 712:40 false, 712:65 false, 712:91 false, 715:14 false, 715:48 false, 715:81 false, 715:114 false, 720:12 true, 720:32 true, 725:25 false, 735:16 true, 737:25 false, 737:55 false, 742:33 false, 749:24 true, 751:31 true, 756:20 true, 764:25 false, 775:16 true, 777:25 false, 777:55 false |
| `rsk_logic::logic::mpu::Layout<_>::validate_partition` | 58 | 31 | 623:14 false, 623:39 false, 623:63 false, 627:14 false, 627:35 false, 630:12 true, 633:12 true, 636:14 false, 636:60 false, 636:104 false, 637:16 false, 637:61 false, 637:104 false, 642:14 false, 642:44 false, 648:28 false, 660:16 true, 666:32 false, 674:24 true, 679:20 true, 681:29 false, 681:60 false, 681:92 false, 682:24 false, 682:64 false, 685:27 true, 692:24 true |
| `rsk_logic::logic::mpu::Layout<_>::validate_kernel_windows` | 10 | 6 | 566:12 true, 574:28 false, 581:16 true, 583:23 true |
| `rsk_logic::logic::mpu::Layout<_>::view` | 2 | 2 |  |
| `rsk_logic::logic::mpu::Layout<_>::validate` | 30 | 17 | 503:14 false, 503:48 false, 503:83 false, 506:14 false, 506:69 false, 507:16 false, 511:12 true, 518:25 false, 528:16 true, 533:32 false, 540:26 false, 540:54 false, 545:20 true |
| `rsk_logic::logic::mpu::PartitionLayout::in_ro_window_exec` | 8 | 4 | 406:15 false, 413:16 false, 415:20 false, 415:53 false |
| `rsk_logic::logic::mpu::PartitionLayout::dma_permitted_exec` | 14 | 10 | 318:12 true, 325:12 true, 325:49 true, 350:16 true |
| `rsk_logic::logic::mpu::PartitionLayout::message_permitted_exec` | 4 | 0 | 302:12 true, 302:12 false, 309:9 true, 309:9 false |
| `rsk_logic::logic::mpu::Region::disabled` | 0 | 0 |  |
| `rsk_logic::logic::mpu::Interval::check_rules` | 6 | 3 | 139:14 false, 139:37 false, 148:9 false |
| `rsk_logic::logic::mpu::Interval::check_disjoint` | 2 | 2 |  |
| `rsk_logic::logic::mpu::pow2_u32` | 2 | 2 |  |
| `rsk_logic::logic::time::Slots<_>::arm` | 0 | 0 |  |
| `rsk_logic::logic::time::Slots<_>::new` | 0 | 0 |  |
| `rsk_logic::logic::time::Slots<_>::next` | 8 | 8 |  |
| `rsk_logic::logic::time::Slots<_>::disarm` | 0 | 0 |  |
| `rsk_logic::logic::time::Timing<_>::try_unmask` | 4 | 2 | 492:12 false, 492:25 true |
| `rsk_logic::logic::time::Timing<_>::job_started` | 0 | 0 |  |
| `rsk_logic::logic::time::Timing<_>::periodic_due` | 0 | 0 |  |
| `rsk_logic::logic::time::Timing<_>::intake_decision` | 8 | 4 | 291:12 true, 298:42 false, 300:19 true, 300:19 false |
| `rsk_logic::logic::time::Timing<_>::advance_periodic` | 4 | 3 | 263:20 true |
| `rsk_logic::logic::time::Timing<_>::deferred_due_clamped` | 0 | 0 |  |
| `rsk_logic::logic::time::Timing<_>::new` | 2 | 2 |  |
| `rsk_logic::logic::time::Timing<_>::mask` | 0 | 0 |  |
| `rsk_logic::logic::time::Timing<_>::defer` | 0 | 0 |  |
| `rsk_logic::logic::time::Timing<_>::accept` | 0 | 0 |  |
| `rsk_logic::logic::time::Timing<_>::unmask` | 0 | 0 |  |
| `rsk_logic::logic::sched::Sched<_$C$_$C$_>::finish_top` | 0 | 0 |  |
| `rsk_logic::logic::sched::Sched<_$C$_$C$_>::make_pending` | 0 | 0 |  |
| `rsk_logic::logic::sched::Sched<_$C$_$C$_>::clear_release` | 0 | 0 |  |
| `rsk_logic::logic::sched::Sched<_$C$_$C$_>::recompute_ceiling` | 4 | 3 | 878:16 false |
| `rsk_logic::logic::sched::Sched<_$C$_$C$_>::new` | 0 | 0 |  |
| `rsk_logic::logic::sched::Sched<_$C$_$C$_>::kill` | 0 | 0 |  |
| `rsk_logic::logic::sched::Sched<_$C$_$C$_>::lock` | 12 | 5 | 776:12 true, 782:15 true, 787:16 true, 787:16 false, 792:12 true, 795:12 true, 803:12 false |
| `rsk_logic::logic::sched::Sched<_$C$_$C$_>::defer` | 0 | 0 |  |
| `rsk_logic::logic::sched::Sched<_$C$_$C$_>::start` | 0 | 0 |  |
| `rsk_logic::logic::sched::Sched<_$C$_$C$_>::select` | 20 | 19 | 641:53 false |
| `rsk_logic::logic::sched::Sched<_$C$_$C$_>::unlock` | 6 | 3 | 847:12 true, 851:12 true, 851:37 true |
| `rsk_logic::logic::sched::Sched<_$C$_$C$_>::end_job` | 4 | 3 | 910:24 true |
| `rsk_logic::logic::sched::Sched<_$C$_$C$_>::complete` | 0 | 0 |  |
| `rsk_logic::logic::budget::Budget<_>::new` | 0 | 0 |  |
| `rsk_logic::logic::budget::Budget<_>::reset` | 0 | 0 |  |
| `rsk_logic::logic::budget::Budget<_>::charge` | 0 | 0 |  |
| `rsk_logic::logic::budget::Budget<_>::report` | 0 | 0 |  |
| `rsk_logic::logic::budget::Budget<_>::overrun` | 0 | 0 |  |
| `rsk_logic::logic::budget::Budget<_>::remaining` | 2 | 1 | 138:12 true |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::ack_reinit` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::arm_budget` | 2 | 1 | 2068:21 true |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::job_return` | 10 | 6 | 2155:12 true, 2157:27 true, 2157:27 false, 2163:12 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::no_history` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::push_event` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::serve_slot` | 20 | 14 | 2986:19 false, 2989:23 true, 2991:23 true, 2993:23 true, 2995:23 false, 3005:20 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::svc_unlock` | 4 | 2 | 2335:12 false, 2347:12 true |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::timer_event` | 18 | 16 | 2765:12 true, 2805:60 true |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::ack_stop_dma` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::budget_event` | 8 | 0 | 3312:12 true, 3312:12 false, 3312:37 true, 3312:37 false, 3315:12 true, 3315:12 false, 3318:12 true, 3318:12 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::record_event` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::deadline_miss` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::mit_violation` | 2 | 0 | 2695:12 true, 2695:12 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::apply_response` | 18 | 0 | 3489:12 true, 3489:12 false, 3489:44 true, 3489:44 false, 3495:12 true, 3495:12 false, 3498:16 true, 3498:16 false, 3500:20 true, 3500:20 false, 3502:24 true, 3502:24 false, 3524:28 true, 3524:28 false, 3553:12 true, 3553:12 false, 3557:12 true, 3557:12 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::end_mit_window` | 4 | 2 | 2257:12 false, 2257:25 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::intake_release` | 16 | 6 | 2539:12 true, 2539:31 true, 2539:48 true, 2559:12 false, 2584:16 true, 2584:16 false, 2584:37 true, 2584:37 false, 2594:29 true, 2594:29 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::stop_partition` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::unmask_instant` | 2 | 1 | 2215:12 true |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::end_top_release` | 4 | 0 | 3609:12 true, 3609:12 false, 3612:12 true, 3612:12 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::deferred_release` | 6 | 0 | 3195:12 true, 3195:12 false, 3195:48 true, 3195:48 false, 3206:12 true, 3206:12 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::enter_safe_state` | 4 | 4 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::periodic_release` | 10 | 6 | 3068:12 true, 3079:12 false, 3080:16 false, 3081:20 true |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::boot_check_failed` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::restart_partition` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::end_partition_jobs` | 4 | 0 | 3936:12 true, 3936:12 false, 3941:16 true, 3941:16 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::kill_partition_jobs` | 6 | 0 | 3778:15 true, 3778:15 false, 3798:16 true, 3798:16 false, 3798:64 true, 3798:64 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::top_holds_nothing_exec` | 4 | 0 | 2192:15 true, 2192:15 false, 2197:16 true, 2197:16 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::clear_partition_releases` | 12 | 0 | 3839:15 true, 3839:15 false, 3854:16 true, 3854:16 false, 3863:20 true, 3863:20 false, 3863:58 true, 3863:58 false, 3879:20 true, 3879:20 false, 3879:58 true, 3879:58 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::init` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::fault` | 4 | 1 | 3402:12 false, 3402:22 true, 3402:22 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::start` | 6 | 5 | 1939:24 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::intake` | 6 | 1 | 2437:12 true, 2437:23 true, 2437:23 false, 2437:50 true, 2437:50 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::settle` | 18 | 10 | 4254:41 true, 4290:20 false, 4290:36 false, 4290:56 true, 4291:24 true, 4291:24 false, 4291:69 true, 4291:69 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::end_top` | 2 | 0 | 3644:12 true, 3644:12 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::kill_at` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::observe` | 2 | 2 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::dispatch` | 2 | 2 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::fault_of` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::svc_lock` | 4 | 2 | 2296:12 false, 2308:12 true |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::boot_info` | 4 | 2 | 4090:12 false, 4093:12 false |
| `rsk_logic::logic::kernel::fault_prs` | 10 | 5 | 142:8 true, 144:15 true, 144:38 true, 146:15 true, 146:39 true |
| `rsk_logic::logic::endpoint::Fifo::pop` | 2 | 0 | 96:12 true, 96:12 false |
| `rsk_logic::logic::endpoint::Fifo::push` | 2 | 0 | 70:12 true, 70:12 false |
| `rsk_logic::logic::endpoint::Fifo::clear` | 0 | 0 |  |
| `rsk_logic::logic::endpoint::Fifo::is_wf` | 4 | 0 | 54:9 true, 54:9 false, 54:21 true, 54:21 false |
| `rsk_busfault_rust` | 0 | 0 |  |
| `rsk_default_entry` | 0 | 0 |  |
| `rsk_epilogue_rust` | 0 | 0 |  |
| `rsk_hardfault_entry` | 0 | 0 |  |
| `rsk_irq_entry_rust` | 0 | 0 |  |
| `rsk_memmanage_rust` | 0 | 0 |  |
| `rsk_nmi_entry` | 0 | 0 |  |
| `rsk_svc_rust` | 2 | 1 | 199:12 true |
| `rsk_usagefault_rust` | 0 | 0 |  |
| `rsk_entry::interrupts` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::PeekCell<T>::peek` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::PeekCell<T>::peek` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::KernelCell<K>::get` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::ResourceCell<T>::peek` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::ResourceCell<T>::peek` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::watchdog_feed` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::safe_state_idle` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::safe_state_wait` | 4 | 4 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::semihosting_exit` | 2 | 2 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::debugger_attached` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::first_memmanage` | 0 | 0 |  |
| `rsk_system::report_and_exit` | 46 | 32 | 440:19 true, 442:57 true, 495:23 false, 495:38 false, 495:53 false, 495:64 false, 495:74 false, 495:84 false, 495:100 false, 495:110 false, 496:12 false, 496:22 false, 496:35 false, 496:45 false |
| `rsk_system::print_kv` | 2 | 2 |  |
| `rsk_system::write_num` | 6 | 6 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_detail` | 2 | 1 | 1187:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_instant` | 2 | 1 | 1195:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_len` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_prs` | 2 | 1 | 1199:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_kind` | 2 | 1 | 1183:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_task` | 2 | 1 | 1191:12 false |
| `rsk_logic::logic::log::Log<_>::get` | 2 | 1 | 172:22 true |
| `rsk_system::rsk_config_encoding` | 0 | 0 |  |
| `rsk_system::rsk_config_image_is_config` | 0 | 0 |  |
| `rsk_system::rsk_put` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::ResourceCell<T>::with` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::ResourceCell<T>::with` | 0 | 0 |  |
| `p1_demo_part2::traffic_step` | 10 | 5 | 186:12 false, 192:8 true, 196:12 true, 196:12 false, 219:20 false |
| `p1_demo_part2::traffic_step::{closure}` | 2 | 1 | 210:16 false |
| `p1_demo_part2::traffic_step::{closure}` | 0 | 0 |  |
| `p1_demo_part2::traffic_step::{closure}` | 0 | 0 |  |
| `p1_demo_part2::traffic_step::{closure}` | 0 | 0 |  |
| `p1_demo_part2::traffic_step::{closure}` | 0 | 0 |  |
| `p1_demo_part2::traffic_step::{closure}` | 0 | 0 |  |
| `p1_demo_part2::Stats::record` | 2 | 1 | 423:12 false |
| `p1_demo_part2::filter` | 0 | 0 |  |
| `p1_demo_part2::filter::{closure}` | 0 | 0 |  |
| `p1_demo_part2::filter::{closure}` | 0 | 0 |  |
| `p1_demo_part2::filter::{closure}` | 0 | 0 |  |
| `p1_demo_part2::lowpass` | 0 | 0 |  |
| `p1_demo_part2::sampler` | 2 | 1 | 728:8 false |
| `p1_demo_part2::sampler::{closure}` | 0 | 0 |  |
| `p1_demo_part2::sampler::{closure}` | 0 | 0 |  |
| `p1_demo_part2::sampler::{closure}` | 0 | 0 |  |
| `p1_demo_part2::rsk_jobs::filter` | 0 | 0 |  |
| `p1_demo_part2::rsk_jobs::sampler` | 0 | 0 |  |
| `p1_demo_part2::rsk_target::ms` | 0 | 0 |  |
| `p1_demo_part2::validate_req` | 0 | 0 |  |
| `p1_demo_part2::Stats::new` | 0 | 0 |  |
| `p1_demo_part1::rsk_target::ms` | 0 | 0 |  |
| `p1_demo_part1::pulse_source::acknowledge` | 0 | 0 |  |
| `p1_demo_part1::pulse_source::start` | 0 | 0 |  |
| `p1_demo_part1::pulse_source::respond` | 6 | 6 |  |
| `p1_demo_part1::log` | 6 | 5 | 444:72 false |
| `p1_demo_part1::log::{closure}` | 0 | 0 |  |
| `p1_demo_part1::log::{closure}` | 2 | 2 |  |
| `p1_demo_part1::pulse` | 0 | 0 |  |
| `p1_demo_part1::pulse::{closure}` | 0 | 0 |  |
| `p1_demo_part1::rsk_jobs::log` | 0 | 0 |  |
| `p1_demo_part1::rsk_jobs::pulse` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::ResourceCell<T>::with` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::ResourceCell<T>::with` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::ResourceCell<T>::with` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::ResourceCell<T>::with` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::ResourceCell<T>::with` | 0 | 0 |  |
| `p1_demo_part0::rsk_target::ms` | 0 | 0 |  |
| `p1_demo_part0::echo` | 0 | 0 |  |
| `p1_demo_part0::echo::{closure}` | 0 | 0 |  |
| `p1_demo_part0::sensor` | 0 | 0 |  |
| `p1_demo_part0::sensor::{closure}` | 0 | 0 |  |
| `p1_demo_part0::sensor::{closure}` | 0 | 0 |  |
| `p1_demo_part0::sensor::{closure}` | 0 | 0 |  |
| `p1_demo_part0::sensor::{closure}` | 4 | 3 | 405:80 false |
| `p1_demo_part0::sensor::{closure}::{closure}` | 2 | 2 |  |
| `p1_demo_part0::control` | 4 | 4 |  |
| `p1_demo_part0::control::{closure}` | 0 | 0 |  |
| `p1_demo_part0::control::{closure}` | 0 | 0 |  |
| `p1_demo_part0::control::{closure}` | 0 | 0 |  |
| `p1_demo_part0::rsk_jobs::echo` | 0 | 0 |  |
| `p1_demo_part0::rsk_jobs::sensor` | 0 | 0 |  |
| `p1_demo_part0::rsk_jobs::control` | 0 | 0 |  |
| `p1_demo_part0::validate_rep` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hold_leave` | 10 | 9 | 1037:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::span_leave` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::stats_exec` | 10 | 8 | 600:8 true, 618:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::action_push` | 2 | 0 | 1139:8 true, 1139:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::build_frame` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::events_push` | 22 | 10 | 1208:8 true, 1226:20 false, 1226:33 true, 1226:61 true, 1226:61 false, 1230:21 true, 1231:8 false, 1231:21 true, 1231:40 true, 1231:40 false, 1231:53 true, 1231:53 false |
| `rsk_kernel::arch::cm4::unsafe_module::frame_words` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::record_leave` | 14 | 11 | 1057:8 true, 1062:8 false, 1087:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::stats_release` | 10 | 6 | 474:8 true, 477:8 true, 477:23 true, 477:39 true |
| `rsk_kernel::arch::cm4::unsafe_module::hw::dwt_enable` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::trace_pins::init` | 2 | 0 | 1343:19 true, 1343:19 false |
| `rsk_kernel::arch::cm4::unsafe_module::hw::boot_checks` | 38 | 20 | 878:8 true, 881:8 true, 884:8 true, 893:8 true, 897:8 true, 897:40 true, 900:8 true, 903:8 true, 921:12 false, 925:19 false, 932:12 true, 932:24 true, 935:12 true, 940:12 true, 944:8 false, 944:29 true, 951:8 false, 951:29 true |
| `rsk_kernel::arch::cm4::unsafe_module::hw::dma_program` | 6 | 3 | 1041:8 false, 1044:8 false, 1044:24 false |
| `rsk_kernel::arch::cm4::unsafe_module::hw::rasr_encode` | 8 | 8 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::rbar_encode` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::dma_list_off` | 2 | 0 | 1119:8 true, 1119:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::hw::timebase_ack` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::timebase_arm` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::mmio_write_u8` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::primask_clear` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::timebase_init` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::write_basepri` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::fpu_set_access` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::timebase_rearm` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::watchdog_start` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::ppi_disable_all` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::timebase_cancel` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::partition_reinit` | 12 | 0 | 246:19 true, 246:19 false, 248:20 true, 248:20 false, 248:34 true, 248:34 false, 251:20 true, 251:20 false, 255:27 true, 255:27 false, 255:39 true, 255:39 false |
| `rsk_kernel::arch::cm4::unsafe_module::hw::clear_fault_status` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::fpu_configure_eager` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::priority_bits_implemented` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::set_kernel_exception_priorities` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::addr::peripheral` | 4 | 2 | 80:9 false, 80:23 false |
| `rsk_kernel::arch::cm4::unsafe_module::hw::addr::kernel_access_ok` | 2 | 0 | 112:9 true, 112:9 false |
| `rsk_kernel::arch::cm4::unsafe_module::hw::addr::ppb_known` | 24 | 0 | 90:15 true, 90:15 false, 91:16 true, 91:16 false, 97:9 true, 97:9 false, 98:18 true, 98:18 false, 98:36 true, 98:36 false, 99:21 true, 99:21 false, 99:39 true, 99:39 false, 100:21 true, 100:21 false, 100:39 true, 100:39 false, 101:21 true, 101:21 false, 101:39 true, 101:39 false, 102:21 true, 102:21 false |
| `rsk_kernel::arch::cm4::unsafe_module::hw::barrier` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::dma_stop` | 2 | 0 | 1102:8 true, 1102:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::hw::mpu_load` | 2 | 2 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::ppi_boot` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::timebase::ack` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::timebase::arm` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::timebase::init` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::timebase::rearm` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::timebase::cancel` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::dma_write` | 2 | 1 | 1112:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::stats_arm` | 14 | 13 | 453:21 true |
| `rsk_kernel::arch::cm4::ppi::ppi_checksum` | 2 | 0 | 187:11 true, 187:11 false |
| `rsk_kernel::arch::cm4::ppi::ppi_boot` | 6 | 0 | 226:8 true, 226:8 false, 229:8 true, 229:8 false, 232:8 true, 232:8 false |
| `rsk_kernel::arch::cm4::ppi::ppi_write` | 4 | 0 | 107:11 true, 107:11 false, 125:24 true, 125:24 false |
| `rsk_kernel::arch::cm4::apply::apply_on` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::Cm4Hw::copy_words` | 14 | 0 | 6079:12 true, 6079:12 false, 6079:28 true, 6079:28 false, 6079:44 true, 6079:44 false, 6082:12 true, 6082:12 false, 6082:36 true, 6082:36 false, 6089:15 true, 6089:15 false, 6089:26 true, 6089:26 false |
| `rsk_kernel::arch::cm4::entry::Cm4Hw::read_label` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::Cm4Hw::ram_read` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::Cm4Hw::ram_write` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::drivers::dwt_enable` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::drivers::nvic_enable` | 2 | 1 | 253:12 false |
| `rsk_kernel::arch::cm4::drivers::nvic_disable` | 2 | 1 | 266:12 false |
| `rsk_kernel::arch::cm4::drivers::set_disdefwbuf` | 2 | 0 | 344:29 true, 344:29 false |
| `rsk_kernel::arch::cm4::drivers::nvic_set_pending` | 2 | 1 | 279:12 false |
| `rsk_kernel::arch::cm4::drivers::nvic_set_priority` | 2 | 0 | 305:12 true, 305:12 false |
| `rsk_kernel::arch::cm4::drivers::nvic_clear_pending` | 2 | 1 | 292:12 false |
| `rsk_kernel::arch::cm4::drivers::set_nonbasethrdena` | 2 | 0 | 334:27 true, 334:27 false |
| `rsk_kernel::arch::cm4::drivers::fpu_configure_eager` | 2 | 1 | 419:30 true |
| `rsk_kernel::arch::cm4::drivers::mpu_enable_background` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::drivers::set_prigroup_all_preempt` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::drivers::set_kernel_exception_priorities` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::drivers::irq_of` | 4 | 2 | 222:8 true, 222:18 true |
| `rsk_kernel::arch::cm4::drivers::timer0::ack` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::drivers::timer0::arm` | 2 | 2 |  |
| `rsk_kernel::arch::cm4::drivers::timer0::now` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::drivers::timer0::rearm` | 2 | 2 |  |
| `rsk_kernel::arch::cm4::drivers::timer0::cancel` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::trace_tag` | 0 | 0 |  |
| `rsk_kernel::arch::bound::Crc32::u32` | 0 | 0 |  |
| `rsk_kernel::arch::bound::Crc32::u64` | 0 | 0 |  |
| `rsk_kernel::version::version_bytes` | 4 | 0 | 28:11 true, 28:11 false, 29:12 true, 29:12 false |
| `_<rsk_kernel::arch::cm4::apply::Target$u20$as$u20$rsk_kernel::arch::cm4::apply::Leaves>::copy_words` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::apply::Target$u20$as$u20$rsk_kernel::arch::cm4::apply::Leaves>::dma_program` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::apply::Target$u20$as$u20$rsk_kernel::arch::cm4::apply::Leaves>::primask_set` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::apply::Target$u20$as$u20$rsk_kernel::arch::cm4::apply::Leaves>::write_frame` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::apply::Target$u20$as$u20$rsk_kernel::arch::cm4::apply::Leaves>::dma_list_off` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::apply::Target$u20$as$u20$rsk_kernel::arch::cm4::apply::Leaves>::timebase_ack` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::apply::Target$u20$as$u20$rsk_kernel::arch::cm4::apply::Leaves>::timebase_arm` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::apply::Target$u20$as$u20$rsk_kernel::arch::cm4::apply::Leaves>::primask_clear` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::apply::Target$u20$as$u20$rsk_kernel::arch::cm4::apply::Leaves>::timebase_init` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::apply::Target$u20$as$u20$rsk_kernel::arch::cm4::apply::Leaves>::watchdog_feed` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::apply::Target$u20$as$u20$rsk_kernel::arch::cm4::apply::Leaves>::write_basepri` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::apply::Target$u20$as$u20$rsk_kernel::arch::cm4::apply::Leaves>::fpu_set_access` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::apply::Target$u20$as$u20$rsk_kernel::arch::cm4::apply::Leaves>::timebase_rearm` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::apply::Target$u20$as$u20$rsk_kernel::arch::cm4::apply::Leaves>::watchdog_start` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::apply::Target$u20$as$u20$rsk_kernel::arch::cm4::apply::Leaves>::ppi_disable_all` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::apply::Target$u20$as$u20$rsk_kernel::arch::cm4::apply::Leaves>::timebase_cancel` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::apply::Target$u20$as$u20$rsk_kernel::arch::cm4::apply::Leaves>::partition_reinit` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::apply::Target$u20$as$u20$rsk_kernel::arch::cm4::apply::Leaves>::clear_fault_status` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::apply::Target$u20$as$u20$rsk_kernel::arch::cm4::apply::Leaves>::trace` | 2 | 1 | 266:12 true |
| `_<rsk_kernel::arch::cm4::apply::Target$u20$as$u20$rsk_kernel::arch::cm4::apply::Leaves>::barrier` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::apply::Target$u20$as$u20$rsk_kernel::arch::cm4::apply::Leaves>::dma_stop` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::apply::Target$u20$as$u20$rsk_kernel::arch::cm4::apply::Leaves>::mpu_load` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::apply::Target$u20$as$u20$rsk_kernel::arch::cm4::apply::Leaves>::dma_write` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::drivers::Mmio$u20$as$u20$rsk_kernel::arch::cm4::drivers::Regs>::write_u8` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::entry::Cm4Hw$u20$as$u20$rsk_kernel::arch::cm4::entry::KernelArch>::boot_checks` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::entry::Cm4Hw$u20$as$u20$rsk_kernel::arch::cm4::entry::KernelArch>::apply` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::entry::Cm4Hw$u20$as$u20$rsk_kernel::arch::cm4::entry::KernelArch>::copy_in` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::entry::Cm4Hw$u20$as$u20$rsk_kernel::arch::cm4::entry::KernelArch>::copy_out` | 0 | 0 |  |
| `rsk_kernel::arch::placeholder_view` | 0 | 0 |  |
| `rsk_kernel::arch::placeholder_kernel` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::boot_shell` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::hard_fault` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::mem_manage` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::safe_state` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::span_close` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::fault_shell` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::last_resort` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::panic_shell` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::reset_shell` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::start_shell` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::usage_fault` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::usage_fault::{closure}` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::consumed_now` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry_record` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::pushed_kinds` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::releases_due` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::mirror_events` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::all_bytes_zero` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::PeekCell<T>::peek` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::PeekCell<T>::generated` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::KernelCell<K>::get` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::KernelCell<K>::new` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::ResourceCell<T>::for_static` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::ResourceCell<T>::new` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::ResourceCell<T>::peek` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::ResourceCell<T>::with` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::trace_pins::_unused` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::nvic_enable` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::nvic_disable` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::read_basepri` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::Words<_>::fits` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::Words<_>::zero` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::set_disdefwbuf` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::safe_state_wait` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::nvic_set_pending` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::nvic_set_priority` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::nvic_clear_pending` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::set_nonbasethrdena` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::mpu_enable_background` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::EndpointStorage<_>::len` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::EndpointStorage<_>::new` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::EndpointStorage<_>::base` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::set_prigroup_all_preempt` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::addr::kernel_byte_access_ok` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::addr::ram_word` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::addr::plausible` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::epilogue_shell` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::irq_entry_shell` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::releases_record` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::svc_check_shell` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::svc_frame_check` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::last_resort_shell` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::mirror_events_ram` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::svc` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::plan::TimeExt::new` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::plan::ArchState::new` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::apply_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::fault_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::raise_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::start_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::timer_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::vectors_ok` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::arm_compare` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::intake_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::boot_vectors` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::charge_point` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::observe_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::psp_in_stack` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::unbound_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::end_plan_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::endpoint_args` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::endpoint_slot` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::epilogue_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::rearm_compare` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::dma_windows_ok` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::dma_write_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::irq_entry_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::rejection_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::svc_check_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::violation_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::copy_in_checked` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::dma_disarm_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::endpoint_reinit` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::copy_out_checked` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::dma_request_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::svc_service_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::dispatch_job_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::dma_stop_partition` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::endpoint_recv_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::endpoint_send_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::dispatch_vector_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::fault_frame_readable` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::stack_violation_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::svc_of_ended_job_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::dma_boot` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::svc_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::boot_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::fault` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::panic` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::reset` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::ghostv::ghost_snap` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::ghostv::no_job_in_progress` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::drivers::svc_clear_pending` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::drivers::stacking_fault_discard` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::svc_abi::svc_number_of` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::epilogue` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::fault_pc` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::bus_fault` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::irq_entry` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::svc_shell` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::svc_shell::{closure}` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::svc_shell::{closure}` | 0 | 0 |  |
| `rsk_kernel::arch::bound::config_crc` | 0 | 0 |  |
| `rsk_kernel::arch::bound::layout_crc` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::job_return` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_detail` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::safe_state` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::svc_unlock` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::task_count` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::basepri_now` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::boot_failed` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::budget_used` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_instant` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::take_reinit` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::timer_event` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::in_ro_window` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::next_compare` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::partition_of` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::record_event` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::release_info` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::top_priority` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::dma_permitted` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_partition` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::source_masked` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::take_stop_dma` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::partition_view` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::config_checksum` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::layout_checksum` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::partition_count` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::message_permitted` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::overrun_continues` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::partition_stopped` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::top` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::init` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::depth` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::fault` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::start` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::intake` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::select` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::settle` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::ceiling` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::job_due` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_len` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_prs` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_seq` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::observe` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::started` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::dispatch` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::eligible` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::fault_of` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::job_info` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_kind` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_task` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::stack_at` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::svc_lock` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::validate` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::boot_info` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::budget_of` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::is_killed` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelLast>::last_resort` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysEnv<S>$u20$as$u20$rsk_kernel::arch::cm4::ShellEnv>::enter_safe_state` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysEnv<S>$u20$as$u20$rsk_kernel::arch::cm4::ShellEnv>::enter_boot_safe_state` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysEnv<S>$u20$as$u20$rsk_kernel::arch::cm4::ShellEnv>::ppi_boot` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysLast<S>$u20$as$u20$rsk_kernel::arch::cm4::LastResort>::kernel_fault` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysLast<S>$u20$as$u20$rsk_kernel::arch::cm4::LastResort>::job_panic` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::boot_expect` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::signal_count` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::stack_bottom` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::timer_vector` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::intake_vector` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::priority_bits` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::endpoint_count` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::config_checksum` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::dispatch_vector` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::layout_checksum` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::endpoint_storage` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::fp_flush_to_zero` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::task_entry_address` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::dma` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::signal` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::binding` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::tick_hz` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::endpoint` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::dma_count` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::irq_count` | 0 | 0 |  |
| `_<rsk_kernel::arch::cm4::SysTables<S>$u20$as$u20$rsk_kernel::arch::cm4::entry::Tables>::stack_top` | 0 | 0 |  |

## Structural coverage of the Kernel on the Target (task 19.5, R53.3)

the Kernel on the Target: lines 59.8 % (3965 of 6628), branch outcomes 50.4 % (921 of 1826), functions 65.9 % (367 of 557) of the Kernel sources

| File | Lines | Branch outcomes | Functions |
|---|---|---|---|
| apps/p1-demo/part0/src/lib.rs | 93.3 % (42 of 45) | 90.0 % (9 of 10) | 92.3 % (12 of 13) |
| apps/p1-demo/part1/src/lib.rs | 100.0 % (47 of 47) | 92.9 % (13 of 14) | 100.0 % (8 of 8) |
| apps/p1-demo/part2/src/lib.rs | 80.7 % (67 of 83) | 50.0 % (8 of 16) | 84.2 % (16 of 19) |
| apps/p1-demo/system/src/lib.rs | 98.2 % (108 of 110) | 74.1 % (40 of 54) | 100.0 % (3 of 3) |
| crates/rsk-entry/src/lib.rs | 62.2 % (46 of 74) | 62.5 % (15 of 24) | 38.5 % (5 of 13) |
| crates/rsk-kernel/src/arch/bound.rs | 86.3 % (334 of 387) | 62.2 % (92 of 148) | 87.9 % (58 of 66) |
| crates/rsk-kernel/src/arch/cm4/apply.rs | 62.3 % (76 of 122) | 50.0 % (1 of 2) | 66.7 % (16 of 24) |
| crates/rsk-kernel/src/arch/cm4/drivers.rs | 54.0 % (74 of 137) | 39.3 % (11 of 28) | 57.7 % (15 of 26) |
| crates/rsk-kernel/src/arch/cm4/entry.rs | 44.1 % (699 of 1585) | 33.3 % (135 of 406) | 47.6 % (30 of 63) |
| crates/rsk-kernel/src/arch/cm4/ghostv.rs | 62.5 % (15 of 24) | - (0 of 0) | 62.5 % (5 of 8) |
| crates/rsk-kernel/src/arch/cm4/mod.rs | 69.0 % (360 of 522) | 62.3 % (71 of 114) | 74.6 % (50 of 67) |
| crates/rsk-kernel/src/arch/cm4/plan.rs | 64.0 % (55 of 86) | 66.7 % (12 of 18) | 71.4 % (5 of 7) |
| crates/rsk-kernel/src/arch/cm4/ppi.rs | 0.0 % (0 of 62) | 0.0 % (0 of 12) | 0.0 % (0 of 3) |
| crates/rsk-kernel/src/arch/cm4/svc_abi.rs | 87.5 % (21 of 24) | 50.0 % (3 of 6) | 100.0 % (4 of 4) |
| crates/rsk-kernel/src/arch/cm4/unsafe_module/hw.rs | 49.8 % (204 of 410) | 42.6 % (58 of 136) | 44.7 % (34 of 76) |
| crates/rsk-kernel/src/arch/cm4/unsafe_module/mod.rs | 67.2 % (358 of 533) | 61.5 % (96 of 156) | 65.5 % (36 of 55) |
| crates/rsk-kernel/src/arch/mod.rs | 0.0 % (0 of 47) | - (0 of 0) | 0.0 % (0 of 2) |
| crates/rsk-kernel/src/version.rs | 0.0 % (0 of 12) | 0.0 % (0 of 4) | 0.0 % (0 of 1) |
| crates/rsk-logic/src/logic/budget.rs | 72.7 % (16 of 22) | 50.0 % (1 of 2) | 66.7 % (4 of 6) |
| crates/rsk-logic/src/logic/endpoint.rs | 0.0 % (0 of 41) | 0.0 % (0 of 8) | 0.0 % (0 of 4) |
| crates/rsk-logic/src/logic/kernel.rs | 51.7 % (679 of 1314) | 41.5 % (88 of 212) | 56.1 % (23 of 41) |
| crates/rsk-logic/src/logic/log.rs | 67.3 % (33 of 49) | 41.7 % (5 of 12) | 100.0 % (4 of 4) |
| crates/rsk-logic/src/logic/mod.rs | 73.5 % (125 of 170) | 56.7 % (102 of 180) | 100.0 % (3 of 3) |
| crates/rsk-logic/src/logic/mpu.rs | 82.7 % (253 of 306) | 56.8 % (109 of 192) | 92.3 % (12 of 13) |
| crates/rsk-logic/src/logic/sched.rs | 86.5 % (225 of 260) | 71.7 % (33 of 46) | 84.6 % (11 of 13) |
| crates/rsk-logic/src/logic/time.rs | 82.1 % (128 of 156) | 73.1 % (19 of 26) | 86.7 % (13 of 15) |
| **total** | 59.8 % (3965 of 6628) | 50.4 % (921 of 1826) | 65.9 % (367 of 557) |
