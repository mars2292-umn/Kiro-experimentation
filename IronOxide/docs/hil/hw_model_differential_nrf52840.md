# Hardware_Model differential tests on the nRF52840-DK (task 3.3, R49.3)

Verdict: **pass** (15 rules matched, 0 mismatched, 3 with untested parts)

Target 1366:1060:001050217737; binary sha256:91e9c4ff7e969f4ef6124fcce97307e3ed6479103ef7ac64543f23b8a9c15d4c. The record `DT_RECORD` is written by the Kernel's two boot phases (feature `hw-dt`); the Task-side rows come from the isolation configuration's probes and the access matrix.

## Per rule

| Rule | Behaviour | Verdict |
|---|---|---|
| HW-01 | priority encoding, 3 implemented bits, PRIGROUP | match |
| HW-02 | execution priority | match |
| HW-03 | BASEPRI and BASEPRI_MAX | match |
| HW-04 | PRIMASK; CPS and MSR only when privileged | match |
| HW-05 | NVIC arbitration among pending exceptions | match |
| HW-06 | exception entry stacks R0-R3, R12, LR, PC, xPSR on the selected stack | match |
| HW-07 | exception return deactivates; NONBASETHRDENA | match |
| HW-08 | Handler mode is privileged; Thread privilege is CONTROL.nPRIV | match |
| HW-09 | MPU region match, overlap precedence, background map, subregions | match |
| HW-10 | eager FP stacking and FPDSCR defaults | match |
| HW-11 | precise BusFaults with DISDEFWBUF | match |
| HW-12 | TIMER compare semantics and the near-counter rule | match |
| HW-13 | DWT CYCCNT | match |
| HW-14 | tail-chaining and late arrival | match |
| HW-15 | an EasyDMA transfer touches its count's bytes and no other: a count of 0 moves none | match |

## Observations

| Rule | Test | Predicted (Hardware_Model) | Observed (Target) | Result |
|---|---|---|---|---|
| HW-01 | IPR read-back after writing 0xFF | 0xe0 | 0xe0 | match |
| HW-01 | AIRCR.PRIGROUP at reset, then after the Kernel's boot (every implemented bit a group bit) | 0, then 4 | 0, then 4 | match |
| HW-01 | IPR read-back of encode_level(1..7) | 0xe0 0xc0 0xa0 0x80 0x60 0x40 0x20 | 0xe0 0xc0 0xa0 0x80 0x60 0x40 0x20 | match |
| HW-02 | with BASEPRI 0x80: B (0x60) taken, A (0xA0) held pending (ISPR bit 30 set, bit 31 clear) | log 1 entry; ISPR bit 30 only | log 1 entries; ISPR 0x40000000 | match |
| HW-03 | BASEPRI after MSR 0x80, MSR BASEPRI_MAX 0xA0, MSR BASEPRI_MAX 0x60, MSR 0 | 0x80 0x80 0x60 0x0 | 0x80 0x80 0x60 0x0 | match |
| HW-03 | BASEPRI 0 lets the held A through | log 2 entries | log 2 entries | match |
| HW-04 | PRIMASK read-back after CPSID I; both pended exceptions held (ISPR bits 30 and 31, log empty) | 1; ISPR bits 30 and 31; log 0 | 1; ISPR 0xc0000000; log 0 | match |
| HW-04 | CPSID I from unprivileged Thread mode ignored: PRIMASK still clear at the SVC that follows (an SVC under PRIMASK would escalate to HardFault), and A, held by BASEPRI, not yet taken | PRIMASK 0; log 8 entries at SVC 15 | PRIMASK 0; log 8 entries at SVC 15 | match |
| HW-04 | MSR PRIMASK/BASEPRI from unprivileged Thread mode ignored | no effect | not tested on silicon: the Link_Checker excludes msr/mrs/cps from every Task's code (PR-22, R16.10), so no Job can execute them; the CPSIE I case above is the one the Kernel_Proofs rely on (`lemma_job_cannot_set_mask`) | not tested (disposition in the observed column) |
| HW-05 | handler order: test 1 (B more urgent) B A; test 2 (A 0xC0 pended first, B 0x40) B A; test 3 (equal, B pended first) A B (lowest number); test 4 A A; unprivileged test A | [47, 46, 47, 46, 46, 47, 46, 46, 46] | [47, 46, 47, 46, 46, 47, 46, 46, 46] | match |
| HW-06 | SVC frame R0-R3, R12 hold the patterns loaded before the SVC | 0x11111111 0x22222222 0x33333333 0x44444444 0xcccccccc | 0x11111111 0x22222222 0x33333333 0x44444444 0xcccccccc | match |
| HW-06 | stacked PC is the instruction after the SVC (the PC that instruction reads, less 4); xPSR.T set; frame 8-byte aligned (MSP) | pc 0x1696; T; aligned | pc 0x1696; xpsr 0x21000000; frame at 0x20008f08 | match |
| HW-06 | a Job's R2-R5, R8, R10, R12 preserved across preemptions (Property 2, R7.5): the FPU Task's pattern probe | 0 failures | 141 runs, 0 failures, mask 0x0 | match |
| HW-07 | after the handlers returned: IABR clear, ICSR.VECTACTIVE 0 | 0; 0 | 0x0; 0 | match |
| HW-07 | CCR.NONBASETHRDENA after the Kernel's boot | 0 | 0 | match |
| HW-08 | the handler of A read CONTROL.nPRIV set (Thread mode unprivileged), read ICSR with VECTACTIVE 46 (privileged in Handler mode), and Thread mode read CONTROL 0 afterwards | nPRIV 1; VECTACTIVE 46; CONTROL 0 | CONTROL 0x1; VECTACTIVE 46; CONTROL 0x0 | match |
| HW-08 | a Job's access to the Private Peripheral Bus faults (unprivileged Thread mode) | 6 BusFaults | 6 BusFaults | match |
| HW-09 | the access matrix (R16.8): every access outside the Partition's view refused | every attempt a MemManage fault of the Partition | part0.control: 27 attempts (25 with an address), 25 fault events (23 MemManage, 2 BusFault), 25 followed by END_JOB \| part1.log: 27 attempts (24 with an address), 24 fault events (22 MemManage, 2 BusFault), 24 followed by END_JOB \| part2.sampler: 27 attempts (24 with an address), 24 fault events (22 MemManage, 2 BusFault), 24 followed by END_JOB \| fault record: every one of the 73 attempts has its fault with the attempted address and class (IACCVIOL for fetches, DACCVIOL with MMFAR for data, a BusFault for the PPB) | match |
| HW-09 | a write to the word below the Partition's stack refused (R16.5) | MemManage | MemManage | match |
| HW-09 | MPU_CTRL after the Kernel's boot: ENABLE and PRIVDEFENA (background map for privileged code only) | 0x5 | 0x5 | match |
| HW-09 | a write into a disabled subregion of the Partition's own RAM region refused (the region matches, its subregion is disabled) | MemManage (DACCVIOL) at the attempted address | 1 attempt(s): each with its fault | match |
| HW-09 | overlap precedence | the highest-numbered region decides | not exercised: no view has two enabled regions covering one address; the encoding is checked at field level by the Kani harnesses | not tested (disposition in the observed column) |
| HW-10 | FPCCR.ASPEN set, FPCCR.LSPEN clear (eager stacking) | ASPEN 1, LSPEN 0 | FPCCR 0x80000000 | match |
| HW-10 | FPDSCR as the declaration asks (FZ for `fp_flush_to_zero`, erratum 839676's workaround; the other defaults 0) | 0x1000000 | 0x1000000 | match |
| HW-10 | FPSCR of a new FP context equals FPDSCR | 0x1000000 | 0x1000000 | match |
| HW-10 | FPSCR of every later Job's FP context equals the first Job's, each after a Job that left round-toward-zero (R11.8) | every Job as the first | 141 Jobs, each as the first | match |
| HW-10 | S0-S31 preserved across preemptions (the hardware's S0-S15 under eager stacking, the stubs' S16-S31) | 0 failures | 141 runs, 0 failures, mask 0x0 | match |
| HW-11 | ACTLR.DISDEFWBUF after the Kernel's boot | 1 | 1 | match |
| HW-11 | every BusFault of the PPB attempts precise, with BFAR valid | 6 precise | 6 faults: PRECISERR+BFARVALID at 0xe000e100, PRECISERR+BFARVALID at 0xe000e100, PRECISERR+BFARVALID at 0xe000e100, PRECISERR+BFARVALID at 0xe000e100, PRECISERR+BFARVALID at 0xe000e100, PRECISERR+BFARVALID at 0xe000e100 | match |
| HW-12 | COMPARE fires for every distance of MIN_COMPARE_DISTANCE (16, revised from 2 by this test's first run) ticks or more from the counter captured before the write; below it the event is not guaranteed (ASM-19) | fired for every d >= 16; the model's former 2 refuted (0 to 7 never fire: the capture-to-write path is about 7 ticks) | smallest distance that fired: 8 ticks; d=0: no event after 12561 ticks; d=1: no event after 12561 ticks; d=2: no event after 12561 ticks; d=3: no event after 12561 ticks; d=4: no event after 12561 ticks; d=5: no event after 12561 ticks; d=6: no event after 12561 ticks; d=7: no event after 12561 ticks; d=8: fired after 22 ticks; d=10: fired after 22 ticks; d=12: fired after 22 ticks; d=16: fired after 24 ticks | match |
| HW-12 | every compare the time-base driver left to the hardware was at least as far ahead of the counter, captured after the write, as a probe compare that fired (ASM-19) | smallest distance left >= smallest that fired | probe: fired from -1 ticks after the write's capture, no event up to -2; Kernel: 4728 compares left to the hardware, the closest 14 ticks ahead of the counter captured after the write (0 below 4 ticks, 0 below 8, 4 below 16); 87 pended by software, the instant reached | match |
| HW-13 | CYCCNT counts up between two readings | second > first by a few cycles | 0x8 then 0xc | match |
| HW-13 | CYCCNT wraps at 2^32: a few dozen cycles after writing 0xFFFF_FFF0, two readings have wrapped past zero, count up, and lie within the model's `elapsed_cycles` of the written value | both below 0x2000; second > first; elapsed from 0xFFFF_FFF0 below 0x2000 | 0x3a then 0x3e (elapsed from the write 78) | match |
| HW-14 | tail-chaining: fewer cycles from one handler's exit to the next's entry when the next was already pending than when it is pended after the return | tail-chained gap below the separate gap | tail-chained 157 cycles, separate 238 cycles | match |
| HW-14 | late arrival (a higher-priority exception replacing the one being entered) | the stub sees the context actually preempted | not driven deliberately: the timing window is a few cycles wide and no probe can place an exception in it; observed in the field by the response suite of task 7.5 (a Job's SVC overtaken by the time base, `SVC_STALE`), where the stub's EXC_RETURN and frame described the context the hardware had preempted, as HW-14 states | not tested (disposition in the observed column) |
| HW-15 | an EasyDMA transfer started with a count of 0 in both directions ends with both AMOUNT registers 0 and every byte of the receive buffer as it was, while the same probe with a count of 4 moves 4 bytes (the control) | count 0: END, AMOUNT 0 and 0, buffer kept; count 4: END, AMOUNT 4 and 4, buffer changed | count 0: END, AMOUNT 0 and 0, buffer kept; count 4: END, AMOUNT 4 and 4, buffer changed | match |

## The handler log

| # | Vector | CYCCNT at entry | at exit | CONTROL |
|---|---|---|---|---|
| 0 | 47 | 252 | 311 | 0x0 |
| 1 | 46 | 553 | 612 | 0x0 |
| 2 | 47 | 955 | 1014 | 0x0 |
| 3 | 46 | 1171 | 1230 | 0x0 |
| 4 | 46 | 1551 | 1610 | 0x0 |
| 5 | 47 | 1767 | 1826 | 0x0 |
| 6 | 46 | 2081 | 2140 | 0x0 |
| 7 | 46 | 2378 | 2437 | 0x0 |
| 8 | 46 | 2932 | 3007 | 0x1 |

## The record

```
  0: 52534b44 00000001 00000003 000000e0 00000000 000000e0 000000c0 000000a0
  8: 00000080 00000060 00000040 00000020 00000080 00000080 00000060 00000000
 16: 00000001 c0000000 00000000 40000000 00000001 00000002 00000000 00000000
 24: 00000008 00000001 0000082e 00000000 11111111 22222222 33333333 44444444
 32: cccccccc e000e41e 00001696 21000000 20008f08 0000169a 00000008 0000000c
 40: 0000003a 0000003e 0000009d 000000ee 00000009 0000002f 000000fc 00000137
 48: 00000000 0000002e 00000229 00000264 00000000 0000002f 000003bb 000003f6
 56: 00000000 0000002e 00000493 000004ce 00000000 0000002e 0000060f 0000064a
 64: 00000000 0000002f 000006e7 00000722 00000000 0000002e 00000821 0000085c
 72: 00000000 0000002e 0000094a 00000985 00000000 0000002e 00000b74 00000bbf
 80: 00000001 00000000 00000000 00000000 00000000 00000000 00000000 00000000
 88: 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000
 96: 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000
104: 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00003111
112: 00000000 00003111 00000000 00003111 00000000 00003111 00000000 00003111
120: 00000000 00003111 00000000 00003111 00000000 00003111 00000001 00000016
128: 00000001 00000016 00000001 00000016 00000001 00000018 80000000 01000000
136: 00000002 00000200 00000005 00000004 fffffff7 fffffff8 fffffff9 fffffffa
144: fffffffb fffffffc fffffffd fffffffe ffffffff 00000001 00000003 00000007
152: 00000001 00000000 00000000 00000001 00000001 00000004 00000004 00000001
```
