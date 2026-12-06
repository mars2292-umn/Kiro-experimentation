# HIL coverage run (task 19.2, R34.4) over the release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:7fc8ed0f39ce0ff1e144a8b5f13769cd0eca282b0da22a529d17c24b517b8215

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.8 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 1799 of 1800 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x20000, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 0 at the end |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 2 below the bound with the justification recorded, 0 below without one, 5 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 204 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 239036 compares left to the hardware, the closest 3 ticks ahead of the counter captured after the write (6 below 4 ticks, 19 below 8, 42 below 16); 7690 pended by software, the instant reached |
| release timing (R9.10) | pass | 40495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 145452 cycles (2272.7 µs) against J_rel 12500 cycles |
| Kernel events | pass | 4 events mirrored (4 held, 1 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 0 actions recorded (0 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 106333 cycles (1661.5 µs) over 873218 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 25238 cycles (394.3 µs) over 960507 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 9998 stimulus pulses answered (target counted 9998; 11354 rises and 10000 response edges in the capture); latency 570 to 9560 µs, median 1590 µs, 0 later than 15 ms; Δ_stamp observed 24024 cycles (375.4 µs) against the exported bound 8000 cycles EXCEEDED; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 60.1 % of the run, the Kernel 60.5 % over 968239 entries; runs per Task [18874, 6252, 20995, 13892, 10564, 7517, 1816] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 118869 cycles (1.857 ms, cycle-counter read cost 28 cycles) against the trace pin's longest run 115840 cycles (1.810 ms at 100000 samples/s; 18874 runs for 18000 Jobs): the agent exceeds the trace beyond quantization, within a tenth |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:409 | 10_000_000 | 57 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:447 | 50_000_000 | 0 | not run |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:-` | apps/p1-demo/part1/src/lib.rs:205 | 4_000_000 | - | not observed |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:236 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:444 | 10_000_000 | 37 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 17999 | 35075 / 548.0 | 20306 | 2^15:17999 |
| 2 | 8999 | 145452 / 2272.7 | 20490 | 2^15:8999 |
| 3 | 4499 | 35075 / 548.0 | 19570 | 2^15:4499 |
| 5 | 7199 | 40077 / 626.2 | 21187 | 2^15:7199 |
| 6 | 1799 | 35075 / 548.0 | 20586 | 2^15:1799 |

Releases recorded: 40495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 8.518 | 0 | 0 | 0 |
| 1 | 5999 | 1.633 | 0 | 0 | 0 |
| 2 | 8999 | 11.506 | 0 | 0 | 0 |
| 3 | 4500 | 22.955 | 0 | 0 | 0 |
| 4 | 9998 | 9.615 | 9999 | 13655 | 12810 |
| 5 | 7200 | 17.448 | 0 | 0 | 0 |
| 6 | 1800 | 24.876 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 28 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 118869 / 1.857 (min 55380, mean 65145) | 0 above the Budget; 2^15:18000 |
| Task 1 entry | 5999 | 58191 / 0.909 (min 17351, mean 19201) | 0 above the Budget; 2^15:5999 |
| Task 2 entry | 8999 | 486920 / 7.608 (min 412507, mean 429319) | 0 above the Budget; 2^15:8999 |
| Task 3 entry | 4500 | 321671 / 5.026 (min 69125, mean 218423) | 0 above the Budget; 2^15:4500 |
| Task 4 entry | 9998 | 73766 / 1.153 (min 17809, mean 20484) | 0 above the Budget; 2^15:9998 |
| Task 5 entry | 7200 | 89200 / 1.394 (min 36678, mean 40132) | 0 above the Budget; 2^15:7200 |
| Task 6 entry | 1800 | 107886 / 1.686 (min 43771, mean 44671) | 0 above the Budget; 2^15:1800 |
| Task 0 on Resource 0 | 18000 | 63893 / 0.998 | |
| Task 0 on Resource 1 | 18000 | 41940 / 0.655 | |
| Task 2 on Resource 0 | 8999 | 353911 / 5.530 | |
| Task 2 on Resource 1 | 17998 | 42454 / 0.663 | |
| Task 5 on Resource 2 | 7200 | 33605 / 0.525 | |
| Task 6 on Resource 2 | 1800 | 33454 / 0.523 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 56496 | 16337 / 255.27 | 15191 |
| timer | 45737 | 20220 / 315.94 | 16534 |
| intake | 9999 | 14138 / 220.91 | 13278 |
| lock | 71997 | 2683 / 41.92 | 2622 |
| unlock | 71997 | 10336 / 161.50 | 9105 |
| job_end | 56496 | 11436 / 178.69 | 10249 |
| now | 639978 | 1724 / 26.94 | 1724 |
| raise | 6000 | 11447 / 178.86 | 11035 |
| dma | 1808 | 4431 / 69.23 | 3525 |
| epilogue | 56496 | 6153 / 96.14 | 4119 |
| view | 78788 | 1795 / 28.05 | 1569 |

Entries that interrupted an executing Job: Task 0: 3407, Task 1: 383, Task 2: 30584, Task 3: 15567, Task 4: 1297, Task 5: 1201, Task 6: 70

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer, intake), 46539 cycles; Task 1: 2 (timer), 31126 cycles; Task 2: 6 (dispatch, timer, intake), 94118 cycles; Task 3: 7 (dispatch, timer, intake), 109786 cycles; Task 4: 3 (dispatch, timer), 48830 cycles; Task 5: 3 (dispatch, timer, intake), 46084 cycles; Task 6: 4 (dispatch, timer, intake), 61704 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179930.000 ms, 21709 cycles
- Task 0 at 179940.000 ms, 17731 cycles
- Task 2 at 179945.000 ms, 17731 cycles
- Task 0 at 179950.000 ms, 28145 cycles
- Task 5 at 179950.000 ms, 28145 cycles
- Task 0 at 179960.000 ms, 18551 cycles
- Task 3 at 179960.000 ms, 18551 cycles
- Task 2 at 179965.000 ms, 22413 cycles
- Task 0 at 179970.000 ms, 23149 cycles
- Task 5 at 179975.000 ms, 17691 cycles
- Task 0 at 179980.000 ms, 17731 cycles
- Task 0 at 179990.000 ms, 17191 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 873218 of them, the longest 106333 cycles (1661.5 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 2048 to 4095 (32.0 to 64.0 µs) | 624401 |
| 4096 to 8191 (64.0 to 128.0 µs) | 72588 |
| 8192 to 16383 (128.0 to 256.0 µs) | 66336 |
| 16384 to 32767 (256.0 to 512.0 µs) | 58542 |
| 32768 to 65535 (512.0 to 1024.0 µs) | 50307 |
| 65536 to 131071 (1024.0 to 2048.0 µs) | 1044 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 53655 | 106333 / 1661.5 |
| timer | 26944 | 103024 / 1609.8 |
| job_end | 763324 | 12708 / 198.6 |
| epilogue | 29295 | 21776 / 340.2 |

The longest one's 6 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | now, exception 22 pending | 0 | 3123 | 3123 / 48.8 | 0 / 0.0 |
| 2 | intake, exception 40 pending | 4219 | 22043 | 17824 / 278.5 | 1096 / 17.1 |
| 3 | dispatch, started a Job, exception 24 pending | 23183 | 42693 | 19510 / 304.8 | 1140 / 17.8 |
| 4 | timer, exception 24 pending | 43816 | 65046 | 21230 / 331.7 | 1123 / 17.5 |
| 5 | timer, exception 38 pending | 66186 | 86436 | 20250 / 316.4 | 1140 / 17.8 |
| 6 | dispatch, started a Job | 87576 | 106333 | 18757 / 293.1 | 1140 / 17.8 |

Rust halves 100694 cycles (1573.3 µs), between them 5639 cycles (88.1 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 960507 of them, the longest 25238 cycles (394.3 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 20061 / 313.5 |
| timer | 25238 / 394.3 |
| job_end | 12762 / 199.4 |
| epilogue | 23027 / 359.8 |

## The Kernel's events

4 events mirrored (4 held, 1 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 1753983 | 18874 | 1.810 |
| 1 | 154392 | 6252 | 0.860 |
| 2 | 6319821 | 20995 | 6.740 |
| 3 | 1760530 | 13892 | 3.960 |
| 4 | 284386 | 10564 | 1.030 |
| 5 | 421392 | 7517 | 1.270 |
| 6 | 115517 | 1816 | 1.380 |
| none | 7184815 | 34196 | 7.310 |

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
     Finished in 20.88s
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
| `rsk_kernel::arch::cm4::boot_shell` | 4 | 1 | 521:8 true, 521:14 true, 521:14 false |
| `rsk_kernel::arch::cm4::hard_fault` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::mem_manage` | 6 | 0 | 1386:12 true, 1386:12 false, 1388:41 true, 1388:41 false, 1393:44 true, 1393:44 false |
| `rsk_kernel::arch::cm4::pins_enter` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::safe_state` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::span_close` | 10 | 10 |  |
| `rsk_kernel::arch::cm4::fault_shell` | 2 | 0 | 1361:8 true, 1361:8 false |
| `rsk_kernel::arch::cm4::last_resort` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::panic_shell` | 2 | 0 | 362:8 true, 362:8 false |
| `rsk_kernel::arch::cm4::reset_shell` | 2 | 1 | 577:8 false |
| `rsk_kernel::arch::cm4::start_shell` | 2 | 0 | 771:8 true, 771:8 false |
| `rsk_kernel::arch::cm4::usage_fault` | 2 | 0 | 1423:24 true, 1423:24 false |
| `rsk_kernel::arch::cm4::usage_fault::{closure}` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::consumed_now` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry_record` | 6 | 3 | 687:8 true, 691:8 true, 695:8 true |
| `rsk_kernel::arch::cm4::pins_running` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::pushed_kinds` | 8 | 5 | 662:18 true, 667:22 false, 669:12 false |
| `rsk_kernel::arch::cm4::releases_due` | 4 | 3 | 909:33 false |
| `rsk_kernel::arch::cm4::trace_expect` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::mirror_events` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::arch_state` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::fault_push` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hold_enter` | 2 | 2 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hold_reset` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::span_enter` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::span_reset` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::svc_number` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::stats_entry` | 4 | 3 | 765:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::stats_quiet` | 2 | 1 | 811:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::stats_reset` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::stats_stamp` | 14 | 10 | 595:8 true, 595:37 true, 599:8 true, 604:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::events_reset` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::faults_reset` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::record_enter` | 4 | 3 | 1139:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::stats_intake` | 4 | 3 | 623:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::trace_frozen` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::actions_reset` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::events_expect` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::stats_cs_open` | 4 | 2 | 738:8 true, 738:37 true |
| `rsk_kernel::arch::cm4::unsafe_module::stats_cs_close` | 6 | 4 | 750:8 true, 750:37 true |
| `rsk_kernel::arch::cm4::unsafe_module::stats_response` | 6 | 4 | 568:8 true, 573:16 true |
| `rsk_kernel::arch::cm4::unsafe_module::trace_ram_push` | 2 | 1 | 839:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::events_seen_seq` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::stats_calibrate` | 4 | 0 | 643:11 true, 643:11 false, 647:12 true, 647:12 false |
| `rsk_kernel::arch::cm4::unsafe_module::stats_job_start` | 2 | 1 | 824:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::events_push_diag` | 4 | 0 | 717:8 true, 717:8 false, 728:8 true, 728:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::stats_interrupted` | 4 | 2 | 789:8 true, 797:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::KernelCell<K>::get` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::dwt_cyccnt` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::trace_pins::kernel_enter` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::trace_pins::running` | 4 | 3 | 1370:28 false |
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
| `rsk_kernel::arch::cm4::unsafe_module::hw::boot_info` | 12 | 6 | 970:8 false, 980:12 false, 980:32 false, 987:12 false, 987:32 true, 990:12 false |
| `rsk_kernel::arch::cm4::unsafe_module::hold` | 2 | 1 | 1082:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::span` | 2 | 1 | 1036:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::stats` | 2 | 1 | 489:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::events` | 2 | 1 | 1244:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::extend` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::faults` | 2 | 0 | 918:8 true, 918:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::actions` | 2 | 0 | 1209:8 true, 1209:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::windows` | 2 | 0 | 985:8 true, 985:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::frame_pc` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::epilogue_shell` | 2 | 1 | 1295:8 true |
| `rsk_kernel::arch::cm4::irq_entry_shell` | 20 | 17 | 877:33 false, 877:50 false, 883:20 false |
| `rsk_kernel::arch::cm4::releases_record` | 8 | 7 | 925:33 false |
| `rsk_kernel::arch::cm4::svc_check_shell` | 8 | 3 | 1033:8 true, 1033:31 true, 1033:66 false, 1061:8 true, 1061:8 false |
| `rsk_kernel::arch::cm4::svc_frame_check` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::last_resort_shell` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::mirror_events_ram` | 8 | 6 | 638:18 true, 641:22 false |
| `rsk_kernel::arch::cm4::svc` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::plan::plan_frame` | 6 | 3 | 413:8 true, 416:8 true, 425:8 true |
| `rsk_kernel::arch::cm4::plan::top_active` | 4 | 4 |  |
| `rsk_kernel::arch::cm4::plan::compare_target` | 2 | 2 |  |
| `rsk_kernel::arch::cm4::plan::frame_in_stack` | 4 | 2 | 392:5 false, 392:22 false |
| `rsk_kernel::arch::cm4::plan::TimeExt::extend` | 2 | 1 | 312:12 true |
| `rsk_kernel::arch::cm4::entry::apply_core` | 16 | 13 | 1063:48 true, 1121:12 true, 1134:12 true |
| `rsk_kernel::arch::cm4::entry::fault_core` | 4 | 0 | 5786:18 true, 5786:18 false, 5786:31 true, 5786:31 false |
| `rsk_kernel::arch::cm4::entry::raise_core` | 6 | 3 | 2141:23 false, 2146:17 false, 2158:8 false |
| `rsk_kernel::arch::cm4::entry::start_core` | 2 | 1 | 3649:8 false |
| `rsk_kernel::arch::cm4::entry::timer_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::vectors_ok` | 6 | 4 | 1206:20 true, 1217:24 true |
| `rsk_kernel::arch::cm4::entry::arm_compare` | 2 | 1 | 915:21 false |
| `rsk_kernel::arch::cm4::entry::channel_pop` | 2 | 0 | 2691:8 true, 2691:8 false |
| `rsk_kernel::arch::cm4::entry::intake_core` | 6 | 4 | 4845:43 false, 4845:72 true |
| `rsk_kernel::arch::cm4::entry::boot_vectors` | 2 | 0 | 1412:11 true, 1412:11 false |
| `rsk_kernel::arch::cm4::entry::channel_push` | 2 | 0 | 2661:8 true, 2661:8 false |
| `rsk_kernel::arch::cm4::entry::charge_point` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::observe_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::partition_in` | 6 | 0 | 2242:11 true, 2242:11 false, 2247:12 true, 2247:12 false, 2247:37 true, 2247:37 false |
| `rsk_kernel::arch::cm4::entry::psp_in_stack` | 2 | 1 | 3676:8 true |
| `rsk_kernel::arch::cm4::entry::unbound_core` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::channel_index` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::dma_enable_ok` | 4 | 3 | 2041:36 true |
| `rsk_kernel::arch::cm4::entry::end_plan_core` | 2 | 2 |  |
| `rsk_kernel::arch::cm4::entry::endpoint_args` | 32 | 0 | 2916:8 true, 2916:8 false, 2916:28 true, 2916:28 false, 2916:60 true, 2916:60 false, 2916:82 true, 2916:82 false, 2916:103 true, 2916:103 false, 2916:124 true, 2916:124 false, 2920:8 true, 2920:8 false, 2920:44 true, 2920:44 false, 2920:73 true, 2920:73 false, 2925:13 true, 2925:13 false, 2926:20 true, 2926:20 false, 2927:20 true, 2927:20 false, 2928:20 true, 2928:20 false, 2929:20 true, 2929:20 false, 2930:20 true, 2930:20 false, 2935:8 true, 2935:8 false |
| `rsk_kernel::arch::cm4::entry::endpoint_slot` | 4 | 0 | 3155:8 true, 3155:8 false, 3155:41 true, 3155:41 false |
| `rsk_kernel::arch::cm4::entry::epilogue_core` | 24 | 13 | 5574:8 true, 5574:22 true, 5591:8 false, 5600:22 true, 5625:8 true, 5637:12 true, 5637:12 false, 5666:37 true, 5677:16 true, 5690:20 true, 5690:20 false |
| `rsk_kernel::arch::cm4::entry::rearm_compare` | 4 | 3 | 932:34 true |
| `rsk_kernel::arch::cm4::entry::clear_channels` | 2 | 0 | 2283:11 true, 2283:11 false |
| `rsk_kernel::arch::cm4::entry::dma_windows_ok` | 8 | 5 | 1820:12 true, 1827:12 false, 1827:29 true |
| `rsk_kernel::arch::cm4::entry::dma_write_core` | 26 | 14 | 2074:8 false, 2074:17 false, 2074:36 false, 2098:16 false, 2099:20 true, 2099:36 true, 2099:55 true, 2099:76 true, 2105:20 false, 2105:29 false, 2105:43 false, 2110:8 false |
| `rsk_kernel::arch::cm4::entry::irq_entry_core` | 22 | 10 | 5005:8 false, 5005:24 false, 5019:16 true, 5062:16 false, 5103:8 false, 5103:40 true, 5103:56 true, 5103:56 false, 5103:81 true, 5103:81 false, 5115:12 true, 5115:12 false |
| `rsk_kernel::arch::cm4::entry::rejection_core` | 4 | 0 | 2881:10 true, 2881:10 false, 2881:39 true, 2881:39 false |
| `rsk_kernel::arch::cm4::entry::svc_check_core` | 6 | 0 | 3754:8 true, 3754:8 false, 3754:31 true, 3754:31 false, 3754:66 true, 3754:66 false |
| `rsk_kernel::arch::cm4::entry::violation_core` | 34 | 0 | 2806:8 true, 2806:8 false, 2809:12 true, 2809:12 false, 2809:32 true, 2809:32 false, 2809:64 true, 2809:64 false, 2809:86 true, 2809:86 false, 2814:12 true, 2814:12 false, 2814:41 true, 2814:41 false, 2827:8 true, 2827:8 false, 2827:27 true, 2827:27 false, 2827:47 true, 2827:47 false, 2827:79 true, 2827:79 false, 2827:101 true, 2827:101 false, 2827:122 true, 2827:122 false, 2832:8 true, 2832:8 false, 2832:37 true, 2832:37 false, 2832:66 true, 2832:66 false, 2832:82 true, 2832:82 false |
| `rsk_kernel::arch::cm4::entry::copy_in_checked` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::dma_disarm_core` | 4 | 0 | 1962:23 true, 1962:23 false, 1978:8 true, 1978:8 false |
| `rsk_kernel::arch::cm4::entry::endpoint_reinit` | 12 | 0 | 2393:11 true, 2393:11 false, 2393:20 true, 2393:20 false, 2413:12 true, 2413:12 false, 2419:19 true, 2419:19 false, 2429:20 true, 2429:20 false, 2429:45 true, 2429:45 false |
| `rsk_kernel::arch::cm4::entry::floor_exhausted` | 6 | 4 | 4758:5 false, 4759:59 false |
| `rsk_kernel::arch::cm4::entry::watchdog_reload` | 4 | 0 | 171:8 true, 171:8 false, 176:8 true, 176:8 false |
| `rsk_kernel::arch::cm4::entry::copy_out_checked` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::dma_request_core` | 6 | 3 | 1904:23 false, 1909:17 false, 1921:8 false |
| `rsk_kernel::arch::cm4::entry::svc_service_core` | 32 | 14 | 5248:23 false, 5249:12 false, 5263:15 true, 5268:23 true, 5268:23 false, 5269:12 true, 5269:12 false, 5290:23 false, 5300:15 true, 5322:15 true, 5322:37 true, 5328:23 true, 5328:23 false, 5342:12 true, 5342:12 false, 5342:34 true, 5342:34 false, 5356:15 false |
| `rsk_kernel::arch::cm4::entry::dispatch_job_core` | 12 | 7 | 4418:38 false, 4418:84 false, 4437:8 true, 4464:8 true, 4476:8 true |
| `rsk_kernel::arch::cm4::entry::dma_stop_partition` | 10 | 0 | 1734:11 true, 1734:11 false, 1745:12 true, 1745:12 false, 1746:16 true, 1746:16 false, 1753:16 true, 1753:16 false, 1760:16 true, 1760:16 false |
| `rsk_kernel::arch::cm4::entry::endpoint_recv_core` | 4 | 0 | 3560:8 true, 3560:8 false, 3581:16 true, 3581:16 false |
| `rsk_kernel::arch::cm4::entry::endpoint_send_core` | 4 | 0 | 3383:8 true, 3383:8 false, 3459:8 true, 3459:8 false |
| `rsk_kernel::arch::cm4::entry::endpoint_reinit_one` | 4 | 0 | 2740:11 true, 2740:11 false, 2757:11 true, 2757:11 false |
| `rsk_kernel::arch::cm4::entry::dispatch_vector_core` | 36 | 15 | 4603:8 false, 4603:24 false, 4603:49 true, 4630:8 false, 4630:24 true, 4635:15 true, 4635:15 false, 4639:16 true, 4639:16 false, 4639:30 true, 4639:30 false, 4639:56 true, 4639:56 false, 4644:12 true, 4644:12 false, 4661:8 true, 4661:18 true, 4689:59 false, 4690:12 true, 4703:8 true, 4727:8 true |
| `rsk_kernel::arch::cm4::entry::fault_frame_readable` | 4 | 0 | 3779:8 true, 3779:8 false, 3782:8 true, 3782:8 false |
| `rsk_kernel::arch::cm4::entry::stack_violation_core` | 2 | 0 | 3834:8 true, 3834:8 false |
| `rsk_kernel::arch::cm4::entry::svc_of_ended_job_core` | 2 | 1 | 3706:8 true |
| `rsk_kernel::arch::cm4::entry::Cm4Hw::new` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::dma_boot` | 6 | 0 | 1849:11 true, 1849:11 false, 1853:12 true, 1853:12 false, 1856:12 true, 1856:12 false |
| `rsk_kernel::arch::cm4::entry::svc_core` | 12 | 9 | 5445:36 true, 5452:23 false, 5460:23 false |
| `rsk_kernel::arch::cm4::entry::boot_core` | 24 | 11 | 1516:8 true, 1550:8 true, 1553:8 true, 1556:8 false, 1559:8 true, 1563:8 true, 1576:8 true, 1584:8 true, 1592:8 false, 1617:11 true, 1617:11 false, 1617:21 true, 1617:21 false |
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
| `rsk_kernel::arch::cm4::fault_pc` | 2 | 0 | 1076:8 true, 1076:8 false |
| `rsk_kernel::arch::cm4::bus_fault` | 2 | 0 | 1404:23 true, 1404:23 false |
| `rsk_kernel::arch::cm4::irq_entry` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::svc_shell` | 24 | 17 | 1187:40 true, 1198:12 true, 1198:20 true, 1198:20 false, 1204:12 false, 1215:8 true, 1219:30 true |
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
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::job_return` | 2 | 1 | 1026:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_detail` | 2 | 1 | 1198:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::safe_state` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::svc_unlock` | 2 | 1 | 1066:12 true |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::task_count` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::basepri_now` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::boot_failed` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::budget_used` | 2 | 1 | 952:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_instant` | 2 | 1 | 1206:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::take_reinit` | 4 | 2 | 1168:12 true, 1172:12 true |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::timer_event` | 2 | 2 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::in_ro_window` | 2 | 1 | 1244:12 true |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::next_compare` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::partition_of` | 2 | 0 | 960:12 true, 960:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::record_event` | 2 | 0 | 1264:12 true, 1264:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::release_info` | 2 | 1 | 939:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::top_priority` | 2 | 2 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::dma_permitted` | 2 | 1 | 1234:12 true |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_partition` | 2 | 1 | 1214:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::source_masked` | 2 | 1 | 1159:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::take_stop_dma` | 4 | 2 | 1179:12 true, 1183:12 true |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::partition_view` | 2 | 1 | 1163:20 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::config_checksum` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::layout_checksum` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::partition_count` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::message_permitted` | 2 | 0 | 1254:12 true, 1254:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::overrun_continues` | 4 | 0 | 964:12 true, 964:12 false, 966:13 true, 966:13 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::partition_stopped` | 2 | 1 | 1230:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::top` | 2 | 2 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::init` | 2 | 2 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::depth` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::fault` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::start` | 2 | 1 | 905:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::intake` | 10 | 5 | 1120:12 false, 1121:16 false, 1122:16 false, 1123:16 false, 1125:31 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::settle` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::ceiling` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::job_due` | 2 | 1 | 948:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_len` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_seq` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::observe` | 2 | 2 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::dispatch` | 4 | 2 | 1015:12 false, 1015:35 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::eligible` | 10 | 6 | 1001:12 true, 1006:9 false, 1007:16 false, 1008:16 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::fault_of` | 2 | 0 | 1270:12 true, 1270:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::job_info` | 2 | 1 | 923:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_kind` | 2 | 1 | 1194:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_task` | 2 | 1 | 1202:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::stack_at` | 2 | 1 | 993:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::svc_lock` | 4 | 2 | 1047:12 true, 1047:44 true |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::validate` | 12 | 6 | 872:9 false, 873:16 false, 877:16 false, 878:16 false, 879:16 false, 880:16 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::boot_info` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::budget_of` | 2 | 1 | 956:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::is_killed` | 2 | 1 | 997:12 false |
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
| `rsk_logic::logic::mpu::Layout<_>::check_apart` | 6 | 4 | 603:28 false, 610:16 true |
| `rsk_logic::logic::mpu::Layout<_>::validate_pair` | 50 | 28 | 722:14 false, 722:40 false, 722:65 false, 722:91 false, 725:14 false, 725:48 false, 725:81 false, 725:114 false, 730:12 true, 730:32 true, 735:25 false, 745:16 true, 747:25 false, 747:55 false, 752:33 false, 759:24 true, 761:31 true, 766:20 true, 774:25 false, 785:16 true, 787:25 false, 787:55 false |
| `rsk_logic::logic::mpu::Layout<_>::validate_partition` | 58 | 31 | 627:14 false, 627:39 false, 627:63 false, 631:14 false, 631:35 false, 634:12 true, 637:12 true, 640:14 false, 640:60 false, 640:104 false, 641:16 false, 641:61 false, 641:104 false, 646:14 false, 646:44 false, 652:28 false, 665:16 true, 671:32 false, 679:24 true, 684:20 true, 686:29 false, 686:60 false, 686:92 false, 687:24 false, 687:64 false, 690:27 true, 701:24 true |
| `rsk_logic::logic::mpu::Layout<_>::validate_kernel_windows` | 10 | 6 | 570:12 true, 578:28 false, 585:16 true, 587:23 true |
| `rsk_logic::logic::mpu::Layout<_>::view` | 2 | 2 |  |
| `rsk_logic::logic::mpu::Layout<_>::validate` | 30 | 17 | 507:14 false, 507:48 false, 507:83 false, 510:14 false, 510:69 false, 511:16 false, 515:12 true, 522:25 false, 532:16 true, 537:32 false, 544:26 false, 544:54 false, 549:20 true |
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
| `rsk_logic::logic::sched::Sched<_$C$_$C$_>::lock` | 12 | 7 | 776:12 true, 787:16 true, 792:12 true, 795:12 true, 803:12 false |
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
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::arm_budget` | 2 | 1 | 2071:21 true |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::job_return` | 10 | 6 | 2158:12 true, 2160:27 true, 2160:27 false, 2166:12 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::no_history` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::push_event` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::serve_slot` | 24 | 14 | 2995:19 false, 2998:23 true, 3000:23 true, 3007:20 true, 3007:20 false, 3016:23 true, 3017:20 true, 3017:20 false, 3026:23 false, 3036:20 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::svc_unlock` | 4 | 2 | 2338:12 false, 2350:12 true |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::timer_event` | 18 | 16 | 2768:12 true, 2808:60 true |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::ack_stop_dma` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::budget_event` | 8 | 0 | 3359:12 true, 3359:12 false, 3359:37 true, 3359:37 false, 3362:12 true, 3362:12 false, 3365:12 true, 3365:12 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::record_event` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::deadline_miss` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::mit_violation` | 2 | 0 | 2698:12 true, 2698:12 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::apply_response` | 18 | 0 | 3536:12 true, 3536:12 false, 3536:44 true, 3536:44 false, 3542:12 true, 3542:12 false, 3545:16 true, 3545:16 false, 3547:20 true, 3547:20 false, 3549:24 true, 3549:24 false, 3571:28 true, 3571:28 false, 3600:12 true, 3600:12 false, 3604:12 true, 3604:12 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::end_mit_window` | 4 | 2 | 2260:12 false, 2260:25 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::intake_release` | 16 | 6 | 2542:12 true, 2542:31 true, 2542:48 true, 2562:12 false, 2587:16 true, 2587:16 false, 2587:37 true, 2587:37 false, 2597:29 true, 2597:29 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::stop_partition` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::unmask_instant` | 2 | 1 | 2218:12 true |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::end_top_release` | 4 | 0 | 3656:12 true, 3656:12 false, 3659:12 true, 3659:12 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::deferred_release` | 6 | 0 | 3242:12 true, 3242:12 false, 3242:48 true, 3242:48 false, 3253:12 true, 3253:12 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::enter_safe_state` | 4 | 4 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::periodic_release` | 14 | 7 | 3100:12 true, 3120:12 false, 3121:16 false, 3121:62 false, 3122:20 true, 3151:23 true, 3151:23 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::boot_check_failed` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::restart_partition` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::end_partition_jobs` | 4 | 0 | 3983:12 true, 3983:12 false, 3988:16 true, 3988:16 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::kill_partition_jobs` | 6 | 0 | 3825:15 true, 3825:15 false, 3845:16 true, 3845:16 false, 3845:64 true, 3845:64 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::top_holds_nothing_exec` | 4 | 0 | 2195:15 true, 2195:15 false, 2200:16 true, 2200:16 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::clear_partition_releases` | 12 | 0 | 3886:15 true, 3886:15 false, 3901:16 true, 3901:16 false, 3910:20 true, 3910:20 false, 3910:58 true, 3910:58 false, 3926:20 true, 3926:20 false, 3926:58 true, 3926:58 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::init` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::fault` | 4 | 1 | 3449:12 false, 3449:22 true, 3449:22 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::start` | 6 | 5 | 1942:24 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::intake` | 6 | 1 | 2440:12 true, 2440:23 true, 2440:23 false, 2440:50 true, 2440:50 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::settle` | 18 | 10 | 4306:41 true, 4342:20 false, 4342:36 false, 4342:56 true, 4343:24 true, 4343:24 false, 4343:69 true, 4343:69 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::end_top` | 2 | 0 | 3691:12 true, 3691:12 false |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::kill_at` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::observe` | 2 | 2 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::dispatch` | 2 | 2 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::fault_of` | 0 | 0 |  |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::svc_lock` | 4 | 2 | 2299:12 false, 2311:12 true |
| `rsk_logic::logic::kernel::Kernel<_$C$_$C$_$C$_$C$_$C$_>::boot_info` | 4 | 2 | 4142:12 false, 4145:12 false |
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
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_detail` | 2 | 1 | 1198:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_instant` | 2 | 1 | 1206:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_len` | 0 | 0 |  |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_prs` | 2 | 1 | 1210:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_kind` | 2 | 1 | 1194:12 false |
| `_<rsk_kernel::arch::bound::Bound<_$C$_$C$_$C$_$C$_$C$_>$u20$as$u20$rsk_kernel::arch::bound::KernelOps>::log_task` | 2 | 1 | 1202:12 false |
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
| `rsk_kernel::arch::cm4::unsafe_module::hold_leave` | 10 | 9 | 1126:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::span_leave` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::stats_exec` | 10 | 8 | 664:8 true, 689:8 true |
| `rsk_kernel::arch::cm4::unsafe_module::action_push` | 2 | 0 | 1228:8 true, 1228:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::build_frame` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::events_push` | 22 | 10 | 1297:8 true, 1315:20 false, 1315:33 true, 1315:61 true, 1315:61 false, 1319:21 true, 1320:8 false, 1320:21 true, 1320:40 true, 1320:40 false, 1320:53 true, 1320:53 false |
| `rsk_kernel::arch::cm4::unsafe_module::frame_words` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::record_leave` | 14 | 11 | 1146:8 true, 1151:8 false, 1176:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::stats_release` | 10 | 6 | 538:8 true, 541:8 true, 541:23 true, 541:39 true |
| `rsk_kernel::arch::cm4::unsafe_module::hw::dwt_enable` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::trace_pins::init` | 2 | 0 | 1350:19 true, 1350:19 false |
| `rsk_kernel::arch::cm4::unsafe_module::hw::boot_checks` | 38 | 20 | 878:8 true, 881:8 true, 884:8 true, 893:8 true, 897:8 true, 897:40 true, 900:8 true, 903:8 true, 921:12 false, 925:19 false, 932:12 true, 932:24 true, 935:12 true, 940:12 true, 944:8 false, 944:29 true, 958:8 false, 958:29 true |
| `rsk_kernel::arch::cm4::unsafe_module::hw::dma_program` | 6 | 3 | 1048:8 false, 1051:8 false, 1051:24 false |
| `rsk_kernel::arch::cm4::unsafe_module::hw::rasr_encode` | 8 | 8 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::rbar_encode` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::dma_list_off` | 2 | 0 | 1126:8 true, 1126:8 false |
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
| `rsk_kernel::arch::cm4::unsafe_module::hw::dma_stop` | 2 | 0 | 1109:8 true, 1109:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::hw::mpu_load` | 2 | 2 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::ppi_boot` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::timebase::ack` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::timebase::arm` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::timebase::init` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::timebase::rearm` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::timebase::cancel` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::unsafe_module::hw::dma_write` | 2 | 1 | 1119:8 false |
| `rsk_kernel::arch::cm4::unsafe_module::stats_arm` | 14 | 13 | 517:21 true |
| `rsk_kernel::arch::cm4::ppi::ppi_checksum` | 2 | 0 | 187:11 true, 187:11 false |
| `rsk_kernel::arch::cm4::ppi::ppi_boot` | 6 | 0 | 226:8 true, 226:8 false, 229:8 true, 229:8 false, 232:8 true, 232:8 false |
| `rsk_kernel::arch::cm4::ppi::ppi_write` | 4 | 0 | 107:11 true, 107:11 false, 125:24 true, 125:24 false |
| `rsk_kernel::arch::cm4::apply::apply_on` | 0 | 0 |  |
| `rsk_kernel::arch::cm4::entry::Cm4Hw::copy_words` | 14 | 0 | 6200:12 true, 6200:12 false, 6200:28 true, 6200:28 false, 6200:44 true, 6200:44 false, 6203:12 true, 6203:12 false, 6203:36 true, 6203:36 false, 6210:15 true, 6210:15 false, 6210:26 true, 6210:26 false |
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

the Kernel on the Target: lines 59.5 % (3991 of 6712), branch outcomes 50.3 % (939 of 1866), functions 65.9 % (369 of 560) of the Kernel sources

| File | Lines | Branch outcomes | Functions |
|---|---|---|---|
| apps/p1-demo/part0/src/lib.rs | 93.3 % (42 of 45) | 90.0 % (9 of 10) | 92.3 % (12 of 13) |
| apps/p1-demo/part1/src/lib.rs | 100.0 % (47 of 47) | 92.9 % (13 of 14) | 100.0 % (8 of 8) |
| apps/p1-demo/part2/src/lib.rs | 80.7 % (67 of 83) | 50.0 % (8 of 16) | 84.2 % (16 of 19) |
| apps/p1-demo/system/src/lib.rs | 98.2 % (108 of 110) | 74.1 % (40 of 54) | 100.0 % (3 of 3) |
| crates/rsk-entry/src/lib.rs | 62.2 % (46 of 74) | 62.5 % (15 of 24) | 38.5 % (5 of 13) |
| crates/rsk-kernel/src/arch/bound.rs | 86.3 % (335 of 388) | 62.0 % (93 of 150) | 87.9 % (58 of 66) |
| crates/rsk-kernel/src/arch/cm4/apply.rs | 62.3 % (76 of 122) | 50.0 % (1 of 2) | 66.7 % (16 of 24) |
| crates/rsk-kernel/src/arch/cm4/drivers.rs | 54.0 % (74 of 137) | 39.3 % (11 of 28) | 57.7 % (15 of 26) |
| crates/rsk-kernel/src/arch/cm4/entry.rs | 43.3 % (702 of 1623) | 33.4 % (141 of 422) | 47.7 % (31 of 65) |
| crates/rsk-kernel/src/arch/cm4/ghostv.rs | 62.5 % (15 of 24) | - (0 of 0) | 62.5 % (5 of 8) |
| crates/rsk-kernel/src/arch/cm4/mod.rs | 68.3 % (366 of 536) | 61.9 % (78 of 126) | 74.6 % (50 of 67) |
| crates/rsk-kernel/src/arch/cm4/plan.rs | 64.0 % (55 of 86) | 66.7 % (12 of 18) | 71.4 % (5 of 7) |
| crates/rsk-kernel/src/arch/cm4/ppi.rs | 0.0 % (0 of 62) | 0.0 % (0 of 12) | 0.0 % (0 of 3) |
| crates/rsk-kernel/src/arch/cm4/svc_abi.rs | 87.5 % (21 of 24) | 50.0 % (3 of 6) | 100.0 % (4 of 4) |
| crates/rsk-kernel/src/arch/cm4/unsafe_module/hw.rs | 49.8 % (204 of 410) | 42.6 % (58 of 136) | 44.7 % (34 of 76) |
| crates/rsk-kernel/src/arch/cm4/unsafe_module/mod.rs | 67.8 % (370 of 546) | 61.4 % (97 of 158) | 66.1 % (37 of 56) |
| crates/rsk-kernel/src/arch/mod.rs | 0.0 % (0 of 47) | - (0 of 0) | 0.0 % (0 of 2) |
| crates/rsk-kernel/src/version.rs | 0.0 % (0 of 12) | 0.0 % (0 of 4) | 0.0 % (0 of 1) |
| crates/rsk-logic/src/logic/budget.rs | 72.7 % (16 of 22) | 50.0 % (1 of 2) | 66.7 % (4 of 6) |
| crates/rsk-logic/src/logic/endpoint.rs | 0.0 % (0 of 41) | 0.0 % (0 of 8) | 0.0 % (0 of 4) |
| crates/rsk-logic/src/logic/kernel.rs | 51.0 % (679 of 1331) | 40.5 % (89 of 220) | 56.1 % (23 of 41) |
| crates/rsk-logic/src/logic/log.rs | 67.3 % (33 of 49) | 41.7 % (5 of 12) | 100.0 % (4 of 4) |
| crates/rsk-logic/src/logic/mod.rs | 73.5 % (125 of 170) | 56.7 % (102 of 180) | 100.0 % (3 of 3) |
| crates/rsk-logic/src/logic/mpu.rs | 82.7 % (254 of 307) | 56.8 % (109 of 192) | 92.3 % (12 of 13) |
| crates/rsk-logic/src/logic/sched.rs | 87.7 % (228 of 260) | 76.1 % (35 of 46) | 84.6 % (11 of 13) |
| crates/rsk-logic/src/logic/time.rs | 82.1 % (128 of 156) | 73.1 % (19 of 26) | 86.7 % (13 of 15) |
| **total** | 59.5 % (3991 of 6712) | 50.3 % (939 of 1866) | 65.9 % (369 of 560) |
