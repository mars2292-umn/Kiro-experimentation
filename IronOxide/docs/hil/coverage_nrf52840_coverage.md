# HIL coverage run (task 19.2, R34.4) over the release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:41cc484029cc6fd44d18c44ab51c0269f8ef2ad14444279c3755982d62d039bf

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.5 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 1799 of 1800 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x20000, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 0 at the end |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 2 below the bound with the justification recorded, 0 below without one, 5 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 204 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 239601 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (3 below 4 ticks, 19 below 8, 29 below 16); 7494 pended by software, the instant reached |
| release timing (R9.10) | pass | 40495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 146221 cycles (2284.7 µs) against J_rel 12500 cycles |
| Kernel events | pass | 4 events mirrored (4 held, 1 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 0 actions recorded (0 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 107128 cycles (1673.9 µs) over 893836 spans, closed by a timer entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 25029 cycles (391.1 µs) over 980891 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 9998 stimulus pulses answered (target counted 9998; 11327 rises and 9999 response edges in the capture); latency 570 to 9720 µs, median 2070 µs, 0 later than 15 ms; Δ_stamp observed 24504 cycles (382.9 µs) against the exported bound 8000 cycles EXCEEDED; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 59.8 % of the run, the Kernel 59.9 % over 989469 entries; runs per Task [18848, 6252, 20993, 13405, 10595, 7381, 1998] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 114911 cycles (1.795 ms, cycle-counter read cost 27 cycles) against the trace pin's longest run 112000 cycles (1.750 ms at 100000 samples/s; 18848 runs for 18000 Jobs): the agent exceeds the trace beyond quantization, within a tenth |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:409 | 10_000_000 | 59 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:447 | 50_000_000 | 0 | not run |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:-` | apps/p1-demo/part1/src/lib.rs:205 | 4_000_000 | - | not observed |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:236 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:444 | 10_000_000 | 38 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 17999 | 33261 / 519.7 | 19717 | 2^15:17999 |
| 2 | 8999 | 146221 / 2284.7 | 20884 | 2^15:8999 |
| 3 | 4499 | 31060 / 485.3 | 18966 | 2^15:4499 |
| 5 | 7199 | 42829 / 669.2 | 21032 | 2^15:7199 |
| 6 | 1799 | 32492 / 507.7 | 20034 | 2^15:1799 |

Releases recorded: 40495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 8.518 | 0 | 0 | 0 |
| 1 | 5999 | 1.684 | 0 | 0 | 0 |
| 2 | 8999 | 11.516 | 0 | 0 | 0 |
| 3 | 4500 | 22.954 | 0 | 0 | 0 |
| 4 | 9998 | 9.806 | 9999 | 13574 | 12624 |
| 5 | 7200 | 17.450 | 0 | 0 | 0 |
| 6 | 1800 | 24.854 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 27 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 114911 / 1.795 (min 54823, mean 66044) | 0 above the Budget; 2^15:18000 |
| Task 1 entry | 5999 | 56125 / 0.877 (min 17173, mean 17831) | 0 above the Budget; 2^15:5999 |
| Task 2 entry | 8999 | 474231 / 7.410 (min 412319, mean 426155) | 0 above the Budget; 2^15:8999 |
| Task 3 entry | 4500 | 302819 / 4.732 (min 62040, mean 218192) | 0 above the Budget; 2^15:4500 |
| Task 4 entry | 9998 | 74044 / 1.157 (min 17631, mean 20334) | 0 above the Budget; 2^15:9998 |
| Task 5 entry | 7200 | 88215 / 1.378 (min 36294, mean 38768) | 0 above the Budget; 2^15:7200 |
| Task 6 entry | 1800 | 100050 / 1.563 (min 43302, mean 47557) | 0 above the Budget; 2^15:1800 |
| Task 0 on Resource 0 | 18000 | 45223 / 0.707 | |
| Task 0 on Resource 1 | 18000 | 24218 / 0.378 | |
| Task 2 on Resource 0 | 8999 | 353457 / 5.523 | |
| Task 2 on Resource 1 | 17998 | 24293 / 0.380 | |
| Task 5 on Resource 2 | 7200 | 44034 / 0.688 | |
| Task 6 on Resource 2 | 1800 | 43583 / 0.681 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 56496 | 16237 / 253.70 | 15080 |
| timer | 46106 | 20089 / 313.89 | 16408 |
| intake | 9999 | 14269 / 222.95 | 13292 |
| lock | 71997 | 2557 / 39.95 | 2554 |
| unlock | 71997 | 10177 / 159.02 | 9003 |
| job_end | 56496 | 11389 / 177.95 | 10148 |
| now | 659993 | 1604 / 25.06 | 1602 |
| raise | 6000 | 11413 / 178.33 | 10902 |
| dma | 1808 | 4361 / 68.14 | 3455 |
| epilogue | 56496 | 6115 / 95.55 | 4061 |
| view | 78379 | 1794 / 28.03 | 1573 |

Entries that interrupted an executing Job: Task 0: 4850, Task 1: 31, Task 2: 29655, Task 3: 15198, Task 4: 1342, Task 5: 782, Task 6: 446

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer, intake), 45151 cycles; Task 1: 2 (timer, intake), 29002 cycles; Task 2: 5 (dispatch, timer), 77913 cycles; Task 3: 6 (dispatch, timer), 95166 cycles; Task 4: 3 (dispatch, timer), 49187 cycles; Task 5: 3 (dispatch, timer, intake), 45215 cycles; Task 6: none

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179930.000 ms, 22021 cycles
- Task 0 at 179940.000 ms, 17648 cycles
- Task 2 at 179945.000 ms, 23408 cycles
- Task 0 at 179950.000 ms, 20917 cycles
- Task 5 at 179950.000 ms, 20917 cycles
- Task 0 at 179960.000 ms, 18628 cycles
- Task 3 at 179960.000 ms, 18628 cycles
- Task 2 at 179965.000 ms, 22149 cycles
- Task 0 at 179970.000 ms, 20221 cycles
- Task 5 at 179975.000 ms, 17608 cycles
- Task 0 at 179980.000 ms, 17808 cycles
- Task 0 at 179990.000 ms, 17296 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 893836 of them, the longest 107128 cycles (1673.9 µs), closed by a timer entry:

| Span (cycles) | Spans |
|---|---|
| 2048 to 4095 (32.0 to 64.0 µs) | 644916 |
| 4096 to 8191 (64.0 to 128.0 µs) | 72700 |
| 8192 to 16383 (128.0 to 256.0 µs) | 65935 |
| 16384 to 32767 (256.0 to 512.0 µs) | 59143 |
| 32768 to 65535 (512.0 to 1024.0 µs) | 49753 |
| 65536 to 131071 (1024.0 to 2048.0 µs) | 1389 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 52988 | 106247 / 1660.1 |
| timer | 28052 | 107128 / 1673.9 |
| job_end | 783551 | 31646 / 494.5 |
| epilogue | 29245 | 21506 / 336.0 |

The longest one's 6 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | now, exception 22 pending | 0 | 2984 | 2984 / 46.6 | 0 / 0.0 |
| 2 | intake, exception 40 pending | 4080 | 21921 | 17841 / 278.8 | 1096 / 17.1 |
| 3 | dispatch, started a Job, exception 24 pending | 23056 | 42227 | 19171 / 299.5 | 1135 / 17.7 |
| 4 | timer, exception 38 pending | 43390 | 66223 | 22833 / 356.8 | 1163 / 18.2 |
| 5 | dispatch, started a Job, exception 24 pending | 67358 | 86611 | 19253 / 300.8 | 1135 / 17.7 |
| 6 | timer | 87774 | 107128 | 19354 / 302.4 | 1163 / 18.2 |

Rust halves 101436 cycles (1584.9 µs), between them 5692 cycles (88.9 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 980891 of them, the longest 25029 cycles (391.1 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 19736 / 308.4 |
| timer | 25029 / 391.1 |
| job_end | 12829 / 200.5 |
| epilogue | 22917 / 358.1 |

## The Kernel's events

4 events mirrored (4 held, 1 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 1781289 | 18848 | 1.750 |
| 1 | 142012 | 6252 | 0.840 |
| 2 | 6272119 | 20993 | 6.740 |
| 3 | 1743428 | 13405 | 3.950 |
| 4 | 283955 | 10595 | 1.020 |
| 5 | 403508 | 7381 | 1.240 |
| 6 | 128759 | 1998 | 1.260 |
| none | 7239631 | 34605 | 8.200 |

## Commands

    probe-rs download --chip nRF52840_xxAA --probe 1366:1061:001050279833 --disable-progressbars /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/no-jump-tables/thumbv7em-none-eabihf/release/hil-stimulus
    probe-rs reset --chip nRF52840_xxAA --probe 1366:1061:001050279833
    sigrok-cli -d fx2lafw -c samplerate=100000 --time 272000 -O binary -o /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/coverage/nrf52840_coverage/run/capture.bin
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/coverage/nrf52840_coverage/thumbv7em-none-eabihf/release/p1-demo

## Target console

```

RSK-SAFE-STATE
control=18000
sensor=8999
log=4500
pulse=9998
echo=5999
blocked_releases=8999
filter=7200
filter_state_bits=1120403452
sampler=1800
dma_ok=1800
loop:part0:spin_ms:spin=0
loop:part0:sensor:hold=59
loop:part0:sensor:late=0
loop:part1:spin_ms:spin=0
loop:part1:log:busy=38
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
     Finished in 20.42s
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
| `Reset` | 0 | 0 |  |
| `__rustc::rust_begin_unwind` | 2 | 0 | 214:8 true, 214:8 false |
| `_<rsk_kernel::arch::cm4::unsafe_module::FlashRead$u20$as$u20$rsk_kernel::arch::cm4::svc_abi::SiteRead>::halfword` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::boot_shell` | 4 | 1 | 535:8 true, 535:14 true, 535:14 false |
| `rsk_kernel::arch::cm4::hard_fault` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::mem_manage` | 6 | 0 | 1400:12 true, 1400:12 false, 1402:41 true, 1402:41 false, 1407:44 true, 1407:44 false |
| `rsk_kernel::arch::cm4::pins_enter` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::safe_state` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::span_close` | 10 | 10 |  |
| `rsk_kernel::arch::cm4::fault_shell` | 2 | 0 | 1375:8 true, 1375:8 false |
| `rsk_kernel::arch::cm4::last_resort` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::panic_shell` | 2 | 0 | 371:8 true, 371:8 false |
| `rsk_kernel::arch::cm4::reset_shell` | 2 | 1 | 591:8 false |
| `rsk_kernel::arch::cm4::start_shell` | 2 | 0 | 785:8 true, 785:8 false |
| `rsk_kernel::arch::cm4::usage_fault` | 6 | 0 | 1437:24 true, 1437:24 false, 1450:29 true, 1450:29 false, 1451:12 true, 1451:12 false |
| `rsk_kernel::arch::cm4::usage_fault::{closure}` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::consumed_now` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry_record` | 6 | 3 | 701:8 true, 705:8 true, 709:8 true |
| `rsk_kernel::arch::cm4::pins_running` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::pushed_kinds` | 8 | 5 | 676:18 true, 681:22 false, 683:12 false |
| `rsk_kernel::arch::cm4::releases_due` | 4 | 3 | 923:33 false |
| `rsk_kernel::arch::cm4::trace_expect` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::mirror_events` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::arch_state` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::fault_push` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::frame_diag` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::frame_diag::{closure}` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hold_enter` | 2 | 2 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hold_reset` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::span_enter` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::span_reset` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::svc_number` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::stats_entry` | 4 | 3 | 769:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::stats_quiet` | 2 | 1 | 815:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::stats_reset` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::events_reset` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::faults_reset` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::record_enter` | 4 | 3 | 1177:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::stats_intake` | 4 | 3 | 627:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::trace_frozen` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::actions_reset` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::events_expect` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::stats_cs_open` | 4 | 2 | 742:8 true, 742:37 true |
| `rsk_kernel::arch::cm4::unsafe_module::stats_cs_close` | 6 | 4 | 754:8 true, 754:37 true |
| `rsk_kernel::arch::cm4::unsafe_module::stats_response` | 6 | 4 | 568:8 true, 573:16 true |
| `rsk_kernel::arch::cm4::unsafe_module::trace_ram_push` | 2 | 1 | 843:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::events_seen_seq` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::stats_calibrate` | 4 | 0 | 647:11 true, 647:11 false, 651:12 true, 651:12 false |
| `rsk_kernel::arch::cm4::unsafe_module::stats_job_start` | 2 | 1 | 828:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::events_push_diag` | 4 | 0 | 721:8 true, 721:8 false, 732:8 true, 732:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::stats_interrupted` | 4 | 2 | 793:8 true, 801:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::KernelCell<K>::get` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::dwt_cyccnt` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::trace_pins::kernel_enter` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::trace_pins::running` | 4 | 3 | 1398:28 false |
| `rsk_kernel::arch::cm4::unsafe_module::hw::primask_set` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::vectpending` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::fault_status` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::timebase_now` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::stamp_capture` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::coverage_reset` | 10 | 7 | 232:19 false, 234:20 false, 234:34 true |
| `rsk_kernel::arch::cm4::unsafe_module::hw::stack_pointers` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::stamp_probe_init` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::wait_for_interrupt` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::EndpointStorage<_>::len` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::EndpointStorage<_>::base` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::timebase::now` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::boot_info` | 12 | 6 | 998:8 false, 1008:12 false, 1008:32 false, 1015:12 false, 1015:32 true, 1018:12 false |
| `rsk_kernel::arch::cm4::unsafe_module::hold` | 2 | 1 | 1098:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::span` | 2 | 1 | 1040:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::stats` | 2 | 1 | 489:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::events` | 2 | 1 | 1282:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::extend` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::faults` | 2 | 0 | 922:8 true, 922:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::actions` | 2 | 0 | 1247:8 true, 1247:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::windows` | 2 | 0 | 989:8 true, 989:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::frame_pc` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::epilogue_shell` | 2 | 1 | 1309:8 true |
| `rsk_kernel::arch::cm4::irq_entry_shell` | 20 | 17 | 891:33 false, 891:50 false, 897:20 false |
| `rsk_kernel::arch::cm4::releases_record` | 8 | 7 | 939:33 false |
| `rsk_kernel::arch::cm4::svc_check_shell` | 8 | 3 | 1047:8 true, 1047:31 true, 1047:66 false, 1075:8 true, 1075:8 false |
| `rsk_kernel::arch::cm4::svc_frame_check` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::last_resort_shell` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::mirror_events_ram` | 8 | 6 | 652:18 true, 655:22 false |
| `rsk_kernel::arch::cm4::svc` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::plan::plan_frame` | 6 | 3 | 413:8 true, 416:8 true, 425:8 true |
| `rsk_kernel::arch::cm4::plan::top_active` | 4 | 4 |  |
| `rsk_kernel::arch::cm4::plan::compare_target` | 2 | 2 |  |
| `rsk_kernel::arch::cm4::plan::frame_in_stack` | 4 | 2 | 392:5 false, 392:22 false |
| `rsk_kernel::arch::cm4::plan::TimeExt::extend` | 2 | 1 | 312:12 true |
| `rsk_kernel::arch::cm4::entry::apply_core` | 16 | 13 | 1174:48 true, 1232:12 true, 1245:12 true |
| `rsk_kernel::arch::cm4::entry::fault_core` | 4 | 0 | 5910:18 true, 5910:18 false, 5910:31 true, 5910:31 false |
| `rsk_kernel::arch::cm4::entry::raise_core` | 6 | 3 | 2252:23 false, 2257:17 false, 2269:8 false |
| `rsk_kernel::arch::cm4::entry::start_core` | 2 | 1 | 3766:8 false |
| `rsk_kernel::arch::cm4::entry::timer_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::vectors_ok` | 6 | 4 | 1317:20 true, 1328:24 true |
| `rsk_kernel::arch::cm4::entry::arm_compare` | 2 | 1 | 1026:21 false |
| `rsk_kernel::arch::cm4::entry::channel_pop` | 2 | 0 | 2802:8 true, 2802:8 false |
| `rsk_kernel::arch::cm4::entry::intake_core` | 6 | 4 | 4962:43 false, 4962:72 true |
| `rsk_kernel::arch::cm4::entry::boot_vectors` | 2 | 0 | 1523:11 true, 1523:11 false |
| `rsk_kernel::arch::cm4::entry::channel_push` | 2 | 0 | 2772:8 true, 2772:8 false |
| `rsk_kernel::arch::cm4::entry::charge_point` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::observe_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::partition_in` | 6 | 0 | 2353:11 true, 2353:11 false, 2358:12 true, 2358:12 false, 2358:37 true, 2358:37 false |
| `rsk_kernel::arch::cm4::entry::psp_in_stack` | 2 | 1 | 3793:8 true |
| `rsk_kernel::arch::cm4::entry::unbound_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::channel_index` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::dma_enable_ok` | 4 | 3 | 2152:36 true |
| `rsk_kernel::arch::cm4::entry::end_plan_core` | 2 | 2 |  |
| `rsk_kernel::arch::cm4::entry::endpoint_args` | 32 | 0 | 3027:8 true, 3027:8 false, 3027:28 true, 3027:28 false, 3027:60 true, 3027:60 false, 3027:82 true, 3027:82 false, 3027:103 true, 3027:103 false, 3027:124 true, 3027:124 false, 3031:8 true, 3031:8 false, 3031:44 true, 3031:44 false, 3031:73 true, 3031:73 false, 3036:13 true, 3036:13 false, 3037:20 true, 3037:20 false, 3038:20 true, 3038:20 false, 3039:20 true, 3039:20 false, 3040:20 true, 3040:20 false, 3041:20 true, 3041:20 false, 3046:8 true, 3046:8 false |
| `rsk_kernel::arch::cm4::entry::endpoint_slot` | 4 | 0 | 3266:8 true, 3266:8 false, 3266:41 true, 3266:41 false |
| `rsk_kernel::arch::cm4::entry::epilogue_core` | 24 | 13 | 5696:8 true, 5696:22 true, 5713:8 false, 5724:22 true, 5749:8 true, 5761:12 true, 5761:12 false, 5790:37 true, 5801:16 true, 5814:20 true, 5814:20 false |
| `rsk_kernel::arch::cm4::entry::rearm_compare` | 4 | 3 | 1043:34 true |
| `rsk_kernel::arch::cm4::entry::clear_channels` | 2 | 0 | 2394:11 true, 2394:11 false |
| `rsk_kernel::arch::cm4::entry::dma_windows_ok` | 8 | 5 | 1931:12 true, 1938:12 false, 1938:29 true |
| `rsk_kernel::arch::cm4::entry::dma_write_core` | 26 | 14 | 2185:8 false, 2185:17 false, 2185:36 false, 2209:16 false, 2210:20 true, 2210:36 true, 2210:55 true, 2210:76 true, 2216:20 false, 2216:29 false, 2216:43 false, 2221:8 false |
| `rsk_kernel::arch::cm4::entry::irq_entry_core` | 22 | 10 | 5122:8 false, 5122:24 false, 5136:16 true, 5179:16 false, 5220:8 false, 5220:40 true, 5220:56 true, 5220:56 false, 5220:81 true, 5220:81 false, 5232:12 true, 5232:12 false |
| `rsk_kernel::arch::cm4::entry::rejection_core` | 4 | 0 | 2992:10 true, 2992:10 false, 2992:39 true, 2992:39 false |
| `rsk_kernel::arch::cm4::entry::svc_check_core` | 6 | 0 | 3871:8 true, 3871:8 false, 3871:31 true, 3871:31 false, 3871:66 true, 3871:66 false |
| `rsk_kernel::arch::cm4::entry::violation_core` | 34 | 0 | 2917:8 true, 2917:8 false, 2920:12 true, 2920:12 false, 2920:32 true, 2920:32 false, 2920:64 true, 2920:64 false, 2920:86 true, 2920:86 false, 2925:12 true, 2925:12 false, 2925:41 true, 2925:41 false, 2938:8 true, 2938:8 false, 2938:27 true, 2938:27 false, 2938:47 true, 2938:47 false, 2938:79 true, 2938:79 false, 2938:101 true, 2938:101 false, 2938:122 true, 2938:122 false, 2943:8 true, 2943:8 false, 2943:37 true, 2943:37 false, 2943:66 true, 2943:66 false, 2943:82 true, 2943:82 false |
| `rsk_kernel::arch::cm4::entry::copy_in_checked` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::dma_disarm_core` | 4 | 0 | 2073:23 true, 2073:23 false, 2089:8 true, 2089:8 false |
| `rsk_kernel::arch::cm4::entry::endpoint_reinit` | 12 | 0 | 2504:11 true, 2504:11 false, 2504:20 true, 2504:20 false, 2524:12 true, 2524:12 false, 2530:19 true, 2530:19 false, 2540:20 true, 2540:20 false, 2540:45 true, 2540:45 false |
| `rsk_kernel::arch::cm4::entry::floor_exhausted` | 6 | 4 | 4875:5 false, 4876:59 false |
| `rsk_kernel::arch::cm4::entry::watchdog_reload` | 4 | 0 | 171:8 true, 171:8 false, 176:8 true, 176:8 false |
| `rsk_kernel::arch::cm4::entry::copy_out_checked` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::dma_request_core` | 6 | 3 | 2015:23 false, 2020:17 false, 2032:8 false |
| `rsk_kernel::arch::cm4::entry::svc_service_core` | 32 | 14 | 5365:23 false, 5366:12 false, 5380:15 true, 5385:23 true, 5385:23 false, 5386:12 true, 5386:12 false, 5407:23 false, 5417:15 true, 5439:15 true, 5439:37 true, 5445:23 true, 5445:23 false, 5459:12 true, 5459:12 false, 5459:34 true, 5459:34 false, 5473:15 false |
| `rsk_kernel::arch::cm4::entry::dispatch_job_core` | 12 | 7 | 4535:38 false, 4535:84 false, 4554:8 true, 4581:8 true, 4593:8 true |
| `rsk_kernel::arch::cm4::entry::dma_stop_partition` | 10 | 0 | 1845:11 true, 1845:11 false, 1856:12 true, 1856:12 false, 1857:16 true, 1857:16 false, 1864:16 true, 1864:16 false, 1871:16 true, 1871:16 false |
| `rsk_kernel::arch::cm4::entry::endpoint_recv_core` | 4 | 0 | 3671:8 true, 3671:8 false, 3692:16 true, 3692:16 false |
| `rsk_kernel::arch::cm4::entry::endpoint_send_core` | 4 | 0 | 3494:8 true, 3494:8 false, 3570:8 true, 3570:8 false |
| `rsk_kernel::arch::cm4::entry::endpoint_reinit_one` | 4 | 0 | 2851:11 true, 2851:11 false, 2868:11 true, 2868:11 false |
| `rsk_kernel::arch::cm4::entry::dispatch_vector_core` | 36 | 15 | 4720:8 false, 4720:24 false, 4720:49 true, 4747:8 false, 4747:24 true, 4752:15 true, 4752:15 false, 4756:16 true, 4756:16 false, 4756:30 true, 4756:30 false, 4756:56 true, 4756:56 false, 4761:12 true, 4761:12 false, 4778:8 true, 4778:18 true, 4806:59 false, 4807:12 true, 4820:8 true, 4844:8 true |
| `rsk_kernel::arch::cm4::entry::fault_frame_readable` | 4 | 0 | 3896:8 true, 3896:8 false, 3899:8 true, 3899:8 false |
| `rsk_kernel::arch::cm4::entry::stack_violation_core` | 2 | 0 | 3951:8 true, 3951:8 false |
| `rsk_kernel::arch::cm4::entry::svc_of_ended_job_core` | 2 | 1 | 3823:8 true |
| `rsk_kernel::arch::cm4::entry::Cm4Hw::new` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::dma_boot` | 6 | 0 | 1960:11 true, 1960:11 false, 1964:12 true, 1964:12 false, 1967:12 true, 1967:12 false |
| `rsk_kernel::arch::cm4::entry::svc_core` | 12 | 9 | 5562:36 true, 5569:23 false, 5577:23 false |
| `rsk_kernel::arch::cm4::entry::boot_core` | 24 | 11 | 1627:8 true, 1661:8 true, 1664:8 true, 1667:8 false, 1670:8 true, 1674:8 true, 1687:8 true, 1695:8 true, 1703:8 false, 1728:11 true, 1728:11 false, 1728:21 true, 1728:21 false |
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
| `rsk_kernel::arch::cm4::fault_pc` | 2 | 0 | 1090:8 true, 1090:8 false |
| `rsk_kernel::arch::cm4::bus_fault` | 2 | 0 | 1418:23 true, 1418:23 false |
| `rsk_kernel::arch::cm4::irq_entry` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::svc_shell` | 24 | 17 | 1201:40 true, 1212:12 true, 1212:20 true, 1212:20 false, 1218:12 false, 1229:8 true, 1233:30 true |
| `rsk_kernel::arch::cm4::svc_shell::{closure}` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::svc_shell::{closure}` | 0 | 0 |  |
| `rsk_kernel::arch::bound::config_crc` | 20 | 20 |  |
| `rsk_kernel::arch::bound::layout_crc` | 8 | 8 |  |
| `rsk_kernel::arch::bound::basepri_for` | 2 | 2 |  |
| `rsk_kernel::arch::bound::encode_level` | 2 | 1 | 62:8 true |
| `rsk_kernel::arch::bound::basepri_for_ceiling` | 2 | 2 |  |
| `rsk_kernel::arch::bound::Crc32::new` | 0 | 0 |  |
| `rsk_kernel::arch::bound::Crc32::byte` | 4 | 4 |  |
| `rsk_kernel::arch::bound::Crc32::finish` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::job_return` | 2 | 1 | 1029:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_detail` | 2 | 1 | 1201:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::safe_state` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::svc_unlock` | 2 | 1 | 1069:12 true |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::task_count` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::basepri_now` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::boot_failed` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::budget_used` | 2 | 1 | 955:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_instant` | 2 | 1 | 1209:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::take_reinit` | 4 | 2 | 1171:12 true, 1175:12 true |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::timer_event` | 2 | 2 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::in_ro_window` | 2 | 1 | 1247:12 true |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::next_compare` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::partition_of` | 2 | 0 | 963:12 true, 963:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::record_event` | 2 | 0 | 1267:12 true, 1267:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::release_info` | 2 | 1 | 942:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::top_priority` | 2 | 2 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::dma_permitted` | 2 | 1 | 1237:12 true |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_partition` | 2 | 1 | 1217:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::source_masked` | 2 | 1 | 1162:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::take_stop_dma` | 4 | 2 | 1182:12 true, 1186:12 true |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::partition_view` | 2 | 1 | 1166:20 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::config_checksum` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::layout_checksum` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::partition_count` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::message_permitted` | 2 | 0 | 1257:12 true, 1257:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::overrun_continues` | 4 | 0 | 967:12 true, 967:12 false, 969:13 true, 969:13 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::partition_stopped` | 2 | 1 | 1233:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::top` | 2 | 2 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::init` | 2 | 2 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::depth` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::fault` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::start` | 2 | 1 | 908:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::intake` | 10 | 5 | 1123:12 false, 1124:16 false, 1125:16 false, 1126:16 false, 1128:31 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::settle` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::ceiling` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::job_due` | 2 | 1 | 951:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_len` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_seq` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::observe` | 2 | 2 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::dispatch` | 4 | 2 | 1018:12 false, 1018:35 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::eligible` | 10 | 6 | 1004:12 true, 1009:9 false, 1010:16 false, 1011:16 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::fault_of` | 2 | 0 | 1273:12 true, 1273:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::job_info` | 2 | 1 | 926:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_kind` | 2 | 1 | 1197:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_task` | 2 | 1 | 1205:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::stack_at` | 2 | 1 | 996:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::svc_lock` | 4 | 2 | 1050:12 true, 1050:44 true |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::validate` | 12 | 6 | 875:9 false, 876:16 false, 880:16 false, 881:16 false, 882:16 false, 883:16 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::boot_info` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::budget_of` | 2 | 1 | 959:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::is_killed` | 2 | 1 | 1000:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelLast>::last_resort` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelLast>::last_instant` | 0 | 0 |  |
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
| `rsk_logic::logic::mpu::Layout<_>::check_apart` | 6 | 4 | 628:28 false, 635:16 true |
| `rsk_logic::logic::mpu::Layout<_>::validate_pair` | 50 | 28 | 785:14 false, 785:40 false, 785:65 false, 785:91 false, 788:14 false, 788:48 false, 788:81 false, 788:114 false, 793:12 true, 793:32 true, 798:25 false, 810:16 true, 817:25 false, 817:55 false, 826:33 false, 835:24 true, 842:31 true, 850:20 true, 866:25 false, 879:16 true, 886:25 false, 886:55 false |
| `rsk_logic::logic::mpu::Layout<_>::validate_partition` | 58 | 31 | 652:14 false, 652:39 false, 652:63 false, 656:14 false, 656:35 false, 659:12 true, 662:12 true, 665:14 false, 665:60 false, 665:104 false, 666:16 false, 666:61 false, 666:104 false, 671:14 false, 671:44 false, 677:28 false, 691:16 true, 701:32 false, 710:24 true, 718:20 true, 725:29 false, 725:60 false, 725:92 false, 726:24 false, 726:64 false, 735:27 true, 750:24 true |
| `rsk_logic::logic::mpu::Layout<_>::validate_kernel_windows` | 10 | 6 | 587:12 true, 595:28 false, 603:16 true, 608:23 true |
| `rsk_logic::logic::mpu::Layout<_>::view` | 2 | 2 |  |
| `rsk_logic::logic::mpu::Layout<_>::validate` | 30 | 17 | 511:14 false, 511:48 false, 511:83 false, 514:14 false, 514:69 false, 515:16 false, 519:12 true, 526:25 false, 537:16 true, 545:32 false, 556:26 false, 556:54 false, 566:20 true |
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
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::arm_budget` | 2 | 1 | 2100:21 true |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::job_return` | 10 | 6 | 2187:12 true, 2189:27 true, 2189:27 false, 2195:12 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::no_history` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::push_event` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::serve_slot` | 24 | 14 | 3024:19 false, 3027:23 true, 3029:23 true, 3036:20 true, 3036:20 false, 3045:23 true, 3046:20 true, 3046:20 false, 3055:23 false, 3065:20 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::svc_unlock` | 4 | 2 | 2367:12 false, 2379:12 true |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::timer_event` | 18 | 16 | 2797:12 true, 2837:60 true |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::ack_stop_dma` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::budget_event` | 8 | 0 | 3388:12 true, 3388:12 false, 3388:37 true, 3388:37 false, 3391:12 true, 3391:12 false, 3394:12 true, 3394:12 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::observe_last` | 4 | 3 | 1864:34 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::record_event` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::deadline_miss` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::mit_violation` | 2 | 0 | 2727:12 true, 2727:12 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::apply_response` | 18 | 0 | 3565:12 true, 3565:12 false, 3565:44 true, 3565:44 false, 3571:12 true, 3571:12 false, 3574:16 true, 3574:16 false, 3576:20 true, 3576:20 false, 3578:24 true, 3578:24 false, 3600:28 true, 3600:28 false, 3629:12 true, 3629:12 false, 3633:12 true, 3633:12 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::end_mit_window` | 4 | 2 | 2289:12 false, 2289:25 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::intake_release` | 16 | 6 | 2571:12 true, 2571:31 true, 2571:48 true, 2591:12 false, 2616:16 true, 2616:16 false, 2616:37 true, 2616:37 false, 2626:29 true, 2626:29 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::stop_partition` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::unmask_instant` | 2 | 1 | 2247:12 true |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::end_top_release` | 4 | 0 | 3685:12 true, 3685:12 false, 3688:12 true, 3688:12 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::deferred_release` | 6 | 0 | 3271:12 true, 3271:12 false, 3271:48 true, 3271:48 false, 3282:12 true, 3282:12 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::enter_safe_state` | 4 | 4 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::periodic_release` | 14 | 7 | 3129:12 true, 3149:12 false, 3150:16 false, 3150:62 false, 3151:20 true, 3180:23 true, 3180:23 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::boot_check_failed` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::restart_partition` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::end_partition_jobs` | 4 | 0 | 4012:12 true, 4012:12 false, 4017:16 true, 4017:16 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::kill_partition_jobs` | 6 | 0 | 3854:15 true, 3854:15 false, 3874:16 true, 3874:16 false, 3874:64 true, 3874:64 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::top_holds_nothing_exec` | 4 | 0 | 2224:15 true, 2224:15 false, 2229:16 true, 2229:16 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::clear_partition_releases` | 12 | 0 | 3915:15 true, 3915:15 false, 3930:16 true, 3930:16 false, 3939:20 true, 3939:20 false, 3939:58 true, 3939:58 false, 3955:20 true, 3955:20 false, 3955:58 true, 3955:58 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::init` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::fault` | 4 | 1 | 3478:12 false, 3478:22 true, 3478:22 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::start` | 6 | 5 | 1971:24 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::intake` | 6 | 1 | 2469:12 true, 2469:23 true, 2469:23 false, 2469:50 true, 2469:50 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::settle` | 18 | 10 | 4335:41 true, 4371:20 false, 4371:36 false, 4371:56 true, 4372:24 true, 4372:24 false, 4372:69 true, 4372:69 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::end_top` | 2 | 0 | 3720:12 true, 3720:12 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::kill_at` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::observe` | 2 | 2 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::dispatch` | 2 | 2 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::fault_of` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::svc_lock` | 4 | 2 | 2328:12 false, 2340:12 true |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::boot_info` | 4 | 2 | 4171:12 false, 4174:12 false |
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
| `rsk_svc_rust` | 2 | 1 | 154:12 true |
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
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_detail` | 2 | 1 | 1201:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_instant` | 2 | 1 | 1209:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_len` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_prs` | 2 | 1 | 1213:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_kind` | 2 | 1 | 1197:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_task` | 2 | 1 | 1205:12 false |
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
| `p1_demo_part0::sensor::{closure}` | 4 | 3 | 409:80 false |
| `p1_demo_part0::sensor::{closure}::{closure}` | 2 | 2 |  |
| `p1_demo_part0::control` | 4 | 4 |  |
| `p1_demo_part0::control::{closure}` | 0 | 0 |  |
| `p1_demo_part0::control::{closure}` | 0 | 0 |  |
| `p1_demo_part0::control::{closure}` | 0 | 0 |  |
| `p1_demo_part0::rsk_jobs::echo` | 0 | 0 |  |
| `p1_demo_part0::rsk_jobs::sensor` | 0 | 0 |  |
| `p1_demo_part0::rsk_jobs::control` | 0 | 0 |  |
| `p1_demo_part0::validate_rep` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hold_leave` | 10 | 9 | 1164:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::span_leave` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::stats_exec` | 10 | 8 | 668:8 true, 693:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::action_push` | 2 | 0 | 1266:8 true, 1266:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::build_frame` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::events_push` | 22 | 10 | 1335:8 true, 1353:20 false, 1353:33 true, 1353:61 true, 1353:61 false, 1357:21 true, 1358:8 false, 1358:21 true, 1358:40 true, 1358:40 false, 1358:53 true, 1358:53 false |
| `rsk_kernel::arch::cm4::unsafe_module::frame_words` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::stamp_clear` | 4 | 4 |  |
| `rsk_kernel::arch::cm4::unsafe_module::stats_stamp` | 14 | 10 | 598:8 true, 598:37 true, 602:8 true, 607:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::record_leave` | 14 | 11 | 1184:8 true, 1189:8 false, 1214:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::stats_release` | 10 | 6 | 538:8 true, 541:8 true, 541:23 true, 541:39 true |
| `rsk_kernel::arch::cm4::unsafe_module::hw::dwt_enable` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::trace_pins::init` | 2 | 0 | 1378:19 true, 1378:19 false |
| `rsk_kernel::arch::cm4::unsafe_module::hw::boot_checks` | 38 | 20 | 906:8 true, 909:8 true, 912:8 true, 921:8 true, 925:8 true, 925:40 true, 928:8 true, 931:8 true, 949:12 false, 953:19 false, 960:12 true, 960:24 true, 963:12 true, 968:12 true, 972:8 false, 972:29 true, 986:8 false, 986:29 true |
| `rsk_kernel::arch::cm4::unsafe_module::hw::dma_program` | 6 | 3 | 1076:8 false, 1079:8 false, 1079:24 false |
| `rsk_kernel::arch::cm4::unsafe_module::hw::rasr_encode` | 8 | 8 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::rbar_encode` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::dma_list_off` | 2 | 0 | 1154:8 true, 1154:8 false |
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
| `rsk_kernel::arch::cm4::unsafe_module::hw::partition_reinit` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::clear_fault_status` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::fpu_configure_eager` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::priority_bits_implemented` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::set_kernel_exception_priorities` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::addr::peripheral` | 4 | 2 | 80:9 false, 80:23 false |
| `rsk_kernel::arch::cm4::unsafe_module::hw::addr::kernel_access_ok` | 2 | 0 | 112:9 true, 112:9 false |
| `rsk_kernel::arch::cm4::unsafe_module::hw::addr::ppb_known` | 24 | 0 | 90:15 true, 90:15 false, 91:16 true, 91:16 false, 97:9 true, 97:9 false, 98:18 true, 98:18 false, 98:36 true, 98:36 false, 99:21 true, 99:21 false, 99:39 true, 99:39 false, 100:21 true, 100:21 false, 100:39 true, 100:39 false, 101:21 true, 101:21 false, 101:39 true, 101:39 false, 102:21 true, 102:21 false |
| `rsk_kernel::arch::cm4::unsafe_module::hw::barrier` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::dma_stop` | 2 | 0 | 1137:8 true, 1137:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::hw::mpu_load` | 2 | 2 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::ppi_boot` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::timebase::ack` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::timebase::arm` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::timebase::init` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::timebase::rearm` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::timebase::cancel` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::dma_write` | 2 | 1 | 1147:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::stats_arm` | 14 | 13 | 517:21 true |
| `rsk_kernel::arch::cm4::ppi::ppi_checksum` | 2 | 0 | 187:11 true, 187:11 false |
| `rsk_kernel::arch::cm4::ppi::ppi_boot` | 6 | 0 | 226:8 true, 226:8 false, 229:8 true, 229:8 false, 232:8 true, 232:8 false |
| `rsk_kernel::arch::cm4::ppi::ppi_write` | 4 | 0 | 107:11 true, 107:11 false, 125:24 true, 125:24 false |
| `rsk_kernel::arch::cm4::apply::apply_on` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::Cm4Hw::boot_image` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::Cm4Hw::copy_words` | 14 | 0 | 6765:12 true, 6765:12 false, 6765:28 true, 6765:28 false, 6765:44 true, 6765:44 false, 6768:12 true, 6768:12 false, 6768:36 true, 6768:36 false, 6775:15 true, 6775:15 false, 6775:26 true, 6775:26 false |
| `rsk_kernel::arch::cm4::entry::Cm4Hw::fill_words` | 18 | 12 | 6634:12 true, 6634:30 true, 6634:46 true, 6634:71 true, 6634:88 true, 6642:26 false |
| `rsk_kernel::arch::cm4::entry::Cm4Hw::read_label` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::Cm4Hw::zero_words` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::Cm4Hw::image_entry` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::Cm4Hw::reinit` | 14 | 0 | 6585:15 true, 6585:15 false, 6585:35 true, 6585:35 false, 6585:61 true, 6585:61 false, 6585:73 true, 6585:73 false, 6600:12 true, 6600:12 false, 6600:35 true, 6600:35 false, 6600:47 true, 6600:47 false |
| `rsk_kernel::arch::cm4::entry::Cm4Hw::ram_read` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::Cm4Hw::boot_walk` | 6 | 5 | 6711:28 false |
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
| `rsk_kernel::arch::cm4::unsafe_module::frame_diag::{closure}` | 0 | 0 |  |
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
| `rsk_kernel::arch::cm4::unsafe_module::hw::svc_clear_pending` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::nvic_clear_pending` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::set_nonbasethrdena` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::mpu_enable_background` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::stacking_fault_discard` | 0 | 0 |  |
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
| `rsk_kernel::arch::cm4::entry::floor_exhausted` | 0 | 0 |  |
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
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelLast>::last_instant` | 0 | 0 |  |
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

the Kernel on the Target: lines 59.0 % (4063 of 6889), branch outcomes 50.3 % (947 of 1884), functions 66.2 % (378 of 571) of the Kernel sources

| File | Lines | Branch outcomes | Functions |
|---|---|---|---|
| apps/p1-demo/part0/src/lib.rs | 93.3 % (42 of 45) | 90.0 % (9 of 10) | 92.3 % (12 of 13) |
| apps/p1-demo/part1/src/lib.rs | 100.0 % (47 of 47) | 92.9 % (13 of 14) | 100.0 % (8 of 8) |
| apps/p1-demo/part2/src/lib.rs | 80.7 % (67 of 83) | 50.0 % (8 of 16) | 84.2 % (16 of 19) |
| apps/p1-demo/system/src/lib.rs | 98.2 % (108 of 110) | 74.1 % (40 of 54) | 100.0 % (3 of 3) |
| crates/rsk-entry/src/lib.rs | 42.9 % (21 of 49) | 25.0 % (1 of 4) | 38.5 % (5 of 13) |
| crates/rsk-kernel/src/arch/bound.rs | 86.4 % (338 of 391) | 62.0 % (93 of 150) | 88.1 % (59 of 67) |
| crates/rsk-kernel/src/arch/cm4/apply.rs | 62.3 % (76 of 122) | 50.0 % (1 of 2) | 66.7 % (16 of 24) |
| crates/rsk-kernel/src/arch/cm4/drivers.rs | 54.0 % (74 of 137) | 39.3 % (11 of 28) | 57.7 % (15 of 26) |
| crates/rsk-kernel/src/arch/cm4/entry.rs | 44.9 % (776 of 1728) | 34.3 % (158 of 460) | 52.1 % (37 of 71) |
| crates/rsk-kernel/src/arch/cm4/ghostv.rs | 62.5 % (15 of 24) | - (0 of 0) | 62.5 % (5 of 8) |
| crates/rsk-kernel/src/arch/cm4/mod.rs | 67.9 % (368 of 542) | 60.0 % (78 of 130) | 74.6 % (50 of 67) |
| crates/rsk-kernel/src/arch/cm4/plan.rs | 64.0 % (55 of 86) | 66.7 % (12 of 18) | 71.4 % (5 of 7) |
| crates/rsk-kernel/src/arch/cm4/ppi.rs | 0.0 % (0 of 62) | 0.0 % (0 of 12) | 0.0 % (0 of 3) |
| crates/rsk-kernel/src/arch/cm4/svc_abi.rs | 87.5 % (21 of 24) | 50.0 % (3 of 6) | 100.0 % (4 of 4) |
| crates/rsk-kernel/src/arch/cm4/unsafe_module/hw.rs | 51.9 % (204 of 393) | 46.8 % (58 of 124) | 44.7 % (34 of 76) |
| crates/rsk-kernel/src/arch/cm4/unsafe_module/mod.rs | 68.0 % (383 of 563) | 62.3 % (101 of 162) | 64.4 % (38 of 59) |
| crates/rsk-kernel/src/arch/mod.rs | 0.0 % (0 of 47) | - (0 of 0) | 0.0 % (0 of 2) |
| crates/rsk-kernel/src/version.rs | 0.0 % (0 of 12) | 0.0 % (0 of 4) | 0.0 % (0 of 1) |
| crates/rsk-logic/src/logic/budget.rs | 72.7 % (16 of 22) | 50.0 % (1 of 2) | 66.7 % (4 of 6) |
| crates/rsk-logic/src/logic/endpoint.rs | 0.0 % (0 of 41) | 0.0 % (0 of 8) | 0.0 % (0 of 4) |
| crates/rsk-logic/src/logic/kernel.rs | 51.2 % (684 of 1336) | 41.1 % (92 of 224) | 57.1 % (24 of 42) |
| crates/rsk-logic/src/logic/log.rs | 67.3 % (33 of 49) | 41.7 % (5 of 12) | 100.0 % (4 of 4) |
| crates/rsk-logic/src/logic/mod.rs | 73.5 % (125 of 170) | 56.7 % (102 of 180) | 100.0 % (3 of 3) |
| crates/rsk-logic/src/logic/mpu.rs | 65.9 % (257 of 390) | 56.8 % (109 of 192) | 92.3 % (12 of 13) |
| crates/rsk-logic/src/logic/sched.rs | 86.5 % (225 of 260) | 71.7 % (33 of 46) | 84.6 % (11 of 13) |
| crates/rsk-logic/src/logic/time.rs | 82.1 % (128 of 156) | 73.1 % (19 of 26) | 86.7 % (13 of 15) |
| **total** | 59.0 % (4063 of 6889) | 50.3 % (947 of 1884) | 66.2 % (378 of 571) |
