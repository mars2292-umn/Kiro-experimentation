# The rig tests and their results so far

Written 2026-12-04 from the records under `docs/hil/` and `docs/pacemaker/rig/`. No rig run was made for this document.

**Every result below is of an earlier binary.** The Kernel's code changed three times on 2026-12-04 after the last of these records was made (a refused receive, the safe state, the EasyDMA write service, deadline and Budget events in the safe state), so every flight binary is different now and none of these runs has been repeated on it. The dates given are the dates the record was last committed, which is on or after the day of the run.

## 1. The rig

Three nRF52840-DK boards (PCA10056) on J-Link probes and one logic analyzer (`docs/hil/flight_loopback_nrf52840.md`):

| Role | Probe serial | Runs |
|---|---|---|
| Target | 1366:1060:001050217737 | the Application under test |
| Stimulus | 1366:1061:001050279833 | `hil-stimulus`, which drives pulses into the target |
| Spare | 1366:1061:001050211852 | not wired |

The stimulus line goes from the stimulus board (P1.01) to the GPIOTE input of the target's sporadic Task `pulse`. The target toggles a response line (P1.10) in every `pulse` Job. The analyzer (fx2lafw, eight channels) captures the response line on D0 and a mirror of the stimulus on D6. Tools: probe-rs 0.32.0, sigrok-cli 0.7.2.

A run is one command, `cargo xtask hil …`. It builds the Application for a named declaration variant, checks the binary (Config_Checker, Link_Checker), flashes it, reads the flash back against the Build_Manifest's hash, runs it, and then reads the Kernel's records out of RAM over the probe: the event mirror, a ring of the last 512 Kernel entries, the release-timing record, the Budget accounts. A judge in `rsk-hil` turns those and the analyzer's capture into the steps of a report. One rig job runs at a time.

## 2. The tests of the Kernel (the P1 demo Application)

### Self-test: `cargo xtask hil`

Finds the three boards by serial and the analyzer, flashes the stimulus and the plain flight build, reads both back, and checks the target prints `RSK-OK` and counts stimulus pulses.

Result (2026-11-16): **pass**. Read-back hashes equal to the Build_Manifest's; `RSK-OK` in 9.4 s; 11 pulse Releases counted.

### Hardware_Model differential tests: part of `--isolation` (task 3.3, R49.3)

For each rule of the hardware model the proofs assume (HW-01 to HW-15), code in the Kernel's two boot phases and in Task probes does the thing on the chip and records what happened; the judge compares the record with what the model says.

Result (2026-11-29): **pass**, 14 rules matched, 0 mismatched, 3 with parts not tested. Matched: priority encoding with 3 implemented bits; execution priority; BASEPRI and BASEPRI_MAX; PRIMASK and privilege; NVIC arbitration; the exception frame; exception return; Handler-mode privilege; MPU region match, overlap and subregions; eager floating-point stacking; precise BusFaults; the timer's compare and the near-counter rule; the cycle counter; tail-chaining and late arrival. HW-15 (the EasyDMA footprint) is the measurement run's step below.

### Boot checks: `--boot-checks` (task 7.2, R12.6)

A build with the `boot-mutation` feature. For each case the rig writes a mutation number over the probe and resets; the boot then corrupts one thing before the checks. The judge requires the safe state, exactly the one boot-check bit, and no Task released. The unmutated build must run to `RSK-OK`.

Result (2026-12-04): **pass**, all cases and the unmutated run. Cases 1 to 4 for example: a recorded CPUID that differs (bit 8 alone), recorded priority bits of 8 against 3 implemented (bit 4), the wrong clock source (bit 10), PRIGROUP changed (bit 9). Added that day: case 11, lazy floating-point stacking switched on (bit 17 alone), and case 12, the main stack overflowing below RAM (a HardFault escalated from a BusFault at 0x1FFFFFE8, nothing reported). Not shown: the lockup reset after case 12 and its boot record; the chip gives no lockup reset with the probe attached.

### Isolation: `--isolation` (task 7.4, R16.8, R17.7)

A Task in each Partition walks an access matrix: reads, writes and executes at addresses it must not reach (another Partition's RAM and code, Kernel RAM, Kernel peripherals, below its own stack, a read-only window). Each attempt must fault and end the Job. Then the EasyDMA cases: requests with a buffer on the stack, in another Partition, in Kernel RAM, past the end of RAM, and on an absent channel must be refused.

Result (2026-11-29): **pass**. `part0.control` 27 attempts, 25 faults (23 MemManage, 2 BusFault), each followed by END_JOB; `part1.log` 27 attempts, 24 faults; `part2.sampler` 27 attempts, 24 faults; no walker survived an attempt. EasyDMA: 5 requests refused of 5 expected, 2 accepted of 2 expected.

### Fault responses: `--response` (task 7.5, R14.11)

Tasks inject each fault of R14.5 at a fixed instant: Budget overruns under each Overrun_Response, a memory fault, an overrun inside a Critical_Section, a restart, a stop, the safe state. The judge checks every event is recorded in order with the declared response, and that the Partition that injects nothing is unchanged.

Result (2026-11-29): **pass**, 45 events in the expected order. `part0`, the untouched Partition, ran control 190 Jobs (189 or 190 expected), echo 63, sensor 90 by the safe state at 1.9 s.

Two witness builds exist for one audit finding (`--response --stack-probe intake|spin`): a stacking fault left pending behind an entry that ended a Job. The defect was reproduced on the rig with them (the Kernel entered the safe state 0.86 ms after an intake's stack violation) and then fixed; they are not part of the suite.

### Release timing: `--release-timing [--short]` (task 7.3, R9.10)

The timing configuration runs for 180 s (short) or 3,660 s. The stimulus pulses the sporadic Task throughout while SPIM0 chains EasyDMA transfers. The judge checks: every periodic Release at its nominal instant O + kT; the release lag against the bound J_rel; the timer compares written near the counter; the counter's wraps; that no interrupt was re-entered without a dispatch; the longest stretch a Kernel-level interrupt could not be taken (the hold, L_kernel); and that every stimulus pulse was answered.

| | Short (2026-12-04) | Hour (2026-12-04) |
|---|---|---|
| Verdict | **pass** | **pass** |
| Periodic Releases, all at O + kT | 40,487 | 823,330 |
| Largest release lag, bound 12,500 cycles | 7,986 cycles (124.8 µs) | 8,866 cycles (138.5 µs) |
| Hold, against L_kernel 11,000 cycles | 6,821 cycles (106.6 µs) | 6,980 cycles (109.1 µs) |
| Longest run of back-to-back Kernel entries | 16,495 cycles (257.7 µs) | 23,047 cycles (360.1 µs) |
| Stimulus pulses answered | 9,999 of 9,999 | 203,333 of 203,333 |
| Pulse to response | 100 to 12,240 µs, median 2,380 µs | 100 to 12,640 µs, median 2,450 µs |
| Counter wraps handled | 0 | 13 |
| Compares left to the hardware; closest to the counter | 237,527; 2 ticks | 4,835,881; 1 tick |

The first hour-long run (2026-11-01, `release_timing_nrf52840_timing_run1.md`) **failed** one step: one of 203,333 pulses was not answered, 587.879 s into the capture, with every Kernel-side check passing. `release_timing_nrf52840_timing_run1_missed_pulse.md` is the analysis. The run was repeated after the Kernel changes that followed and has passed since; that one pulse stays recorded as an open observation against task 7.5.

### Stress: `--stress [--short]` (task 7.5, R18.8, R19.3)

Lower-criticality Tasks overrun their Budgets on purpose and the stimulus storms the sporadic Task's interrupt faster than its MIT, for 180 s or 3,660 s. The judge checks the protected Partition's Jobs stay within their analysed response times, the storm is cut to one intake per MIT window, and everything the timing run checks.

| | Short (2026-12-04) | Hour (2026-12-04) |
|---|---|---|
| Verdict | **pass** | **pass** |
| `part0.control`: Jobs, longest response, WCRT | 18,000; 0.767 ms; 8.717 ms | 366,000; 0.767 ms; 8.717 ms |
| `part0.echo` | 5,999; 0.319 ms; 9.128 ms | 121,999; 0.375 ms; 9.128 ms |
| `part0.sensor`, longest response | 5.930 ms | 5.970 ms |
| Storm: intakes against MIT windows of 15 ms | 11,944 of at most 12,001 | 242,850 of at most 244,001 |
| Intake handler, bound 2,600 cycles | at most 2,296 cycles (35.9 µs) | at most 2,296 cycles |
| Largest release lag, bound 12,500 cycles | 9,492 cycles | 10,708 cycles |
| Hold, against 11,000 cycles | 7,450 cycles (116.4 µs) | 7,450 cycles |
| Entries taken in the dispatch stub's entry window (5.8a) | 1 | 5 |

The Analyzer's verdict on the stress configuration as a whole is FAIL: the unprotected Tasks `part1.log` and `part2.sampler` are not schedulable, by design of the scenario. What the run claims is the protected Partition, and the margin its measured values must keep is 15 % for this pair of configurations (25 % elsewhere), by decision of 2026-12-04.

### Measurement: the `measure` configuration (task 19.2)

The configuration every Kernel timing parameter and execution time is measured on. It adds the EasyDMA footprint test (HW-15): transfers into a 64-byte buffer with 8-byte guards on both sides, at three bit rates and on a second peripheral.

Result (2026-12-04): **pass**. The guards were untouched in all four footprint steps (8 Mbps, 1 Mbps, 125 kbps on SPIM0; 8 Mbps on SPIM1). 40,495 Releases, largest lag 5,964 cycles (93.2 µs); hold 5,784 cycles (90.4 µs); 9,999 of 9,999 pulses answered, median latency 110 µs.

### Cycle attribution: `--cycles [--fpu]` (task 7.5, R18.1)

Two Tasks run the same fixed spin; one is preempted and one is not. If a preempted Job is charged only its own cycles, their mean accounts agree. The difference per interrupting Kernel entry is exported as the parameter Δ_entry.

| Variant | Verdict | Result |
|---|---|---|
| Plain (2026-12-04) | **FAIL** | control 76,333 cycles, log 85,597: difference 9,264 cycles, 12.14 % against a limit of 10 %; 2,837 cycles per interrupting entry |
| Floating-point Task (2026-12-04) | **pass** | control 76,351, filter 84,640: 10.86 % against 15 %; 2,965 cycles per entry |
| Older, shorter spin (2026-11-05) | pass | 5.30 % against 10 % |

The plain variant's failure is open. A Job's account includes the Kernel entries that interrupt it without a switch (about 3,500 to 3,700 cycles each, found 2026-11-16), so the two Tasks differ by more than the limit allows once the preempted one is interrupted often enough. A change of the judgement (subtract those entries' cycles, keep 10 %) is queued and not started.

### Stack painting: `--stack` (R37)

The rig fills every stack region with a pattern, resets, lets the Application run, and reads the regions back. The deepest use seen is a lower bound on the true maximum; it must be within the Link_Checker's bound.

| Configuration | Verdict | Kernel main stack: used of bound (available) | Partitions: used of bound |
|---|---|---|---|
| measure (2026-11-16) | pass | 2,268 of 3,928 (5,564) | 280 of 2,088; 184 of 256; 208 of 2,056 |
| stress, short (2026-12-04) | pass | 1,268 of 4,576 (4,944) | 152 of 1,880; 176 of 280; 336 of 2,008 |
| isolation, response, timing short (2026-11-16) | pass | in their records | in their records |

### Coverage: `--coverage`

The same runs on an instrumented build; the counters are read back and merged into a source-coverage report per configuration. All six recorded runs (coverage, isolation, measure, response, stress short, timing short; 2026-12-04) have the verdict **pass**, which is the verdict of the underlying run on the instrumented binary. The coverage figures themselves are in the records.

### The nightly campaign: `cargo xtask nightly`

The verification job, then the hour-long timing and stress runs. The campaigns of 2026-11-18, 2026-11-27 and 2026-12-04 each failed on something they then led to fixing: on 2026-11-27 the Link_Checker's decoder (it under-counted a class of stack frames by about 1,700 bytes) and the main-stack bound on four rig builds; on 2026-12-04 the cycles test above, the stress margin, and four tool findings. No campaign has run on the present tree.

## 3. The tests of the PACEMAKER Application

Records under `docs/pacemaker/rig/`; a heart-simulator board plays the heart, and a judge written from the requirements reads the analyzer's capture of the pace and sense lines. Every record's runs have the verdict PASS. They were last made between 2026-11-22 and 2026-11-29; the pacing step changed on 2026-12-04 (finding B52) and none has been repeated since.

| Record | What it runs | Runs |
|---|---|---|
| `task_9_4_e1_runs.json` | Stage E1: single-Chamber pacing over the parameter table (intervals, pulse widths, refractory periods), 30 s each | 37 |
| `task_9_5_inhibition_window.json` | A Sense close before a pending Pace withdraws it | 24 |
| `task_9_4_hour_vvi90.json`, `task_13_2_hour_ddd.json` | Hour-long runs in VVI and DDD | 2 and 1 |
| `task_13_2_e2_runs.json` | Stage E2: dual-Chamber Modes; 613 Paces judged against the instant each was due | 16 |
| `task_15_*`, `task_16_*` | The link to the programmer: loopback, interrogation, pacing during traffic, link loss, programming, the States | 2 to 4 each |
| `task_17_fault_responses.json` | Stage E3: injected faults and the Partition's responses | 16 |
| `task_20_e4_runs.json` | Stage E4: rate-adaptive pacing, hysteresis, rate smoothing, the atrial tachycardia response, noise | 29 |
| `task_22_e5_runs.json` | Stage E5: the magnet, battery states, temporary pacing | 12 |
| `task_9_2_*`, `task_9_8_*`, `task_9_9_*` | Kernel timing parameters, execution times and coverage for this Application | measurements |

Measured on those runs (`docs/pacemaker/evidence.md`): release lag at most 108.0 µs; sense edge to the Kernel's timestamp at most 64.4 µs; hold at most 81.4 µs; longest responses 0.363 ms (`pace`), 0.521 ms (`sense_v`), 0.482 ms (`sense_a`), 1.080 ms (`control`). The Analyzer's bounds in that document are for deadlines that were changed on 2026-11-28; the final campaign after that change passed on 2026-11-29.

## 4. What the rig does not show

- Anything about the present binaries, until the runs are repeated.
- The chain case of a stack exhaustion: no declared configuration produces the order of Jobs it needs. It is run on the host through the real entry cores.
- The lockup reset after a main-stack overflow, with a probe attached.
- That an ENABLE write of 0 moves no byte, and the EasyDMA write service's new refusal.
- A late ventricular report in the pacemaker (finding B52): it needs the `pace` Job hundreds of milliseconds late, which the rig does not provoke.
- A worst case. Every timing figure is the largest seen in a run, not a bound.
