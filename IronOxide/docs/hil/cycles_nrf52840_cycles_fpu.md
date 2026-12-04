# HIL cycle attribution: the Budget accounting against the DWT (task 7.5, R18.1, ASM-06)

Verdict: **pass**

Target 1366:1060:001050217737; binary sha256:8a7716dcd5486c24c97fd9ff30182d794ede2f35bf7c530f06b7ce0c298f2aa0 (the cycle configuration `nrf52840_cycles_fpu`: control and filter (the FPU Task) execute the same 24000-iteration placement-independent spin per Job).

## Steps

| Step | Result | Detail |
|---|---|---|
| target run | pass | RSK-OK after 12.6 s (operating duration 2 s) |
| Jobs recorded | pass | control 200 Jobs, log 49 Jobs (at least 150 and 40 expected over 2 s) |
| executions agree (R18.1: the preempted Job is charged its own cycles only) | pass | control mean 76351 cycles (1.193 ms), filter mean 84640 cycles (1.322 ms): difference 8289 cycles (10.86 %) against 15 % |
| attribution overhead (informative: the preempted Job's excess, the Kernel entries' cycles outside the charge points) | pass | 8289 cycles (0.130 ms) per log Job over its 49 Jobs, interrupted by 137 Kernel entries: 2965 cycles per entry, exported as Δ_entry (R13.6) |
| executions tight (every Job of a Task within a narrow band) | pass | control min 75583 max 82976, log min 82579 max 92100 cycles |
| log preempted (its response times exceed its executions) | pass | log's largest response 147555 ticks (590220 cycles) against its largest execution 92100 cycles; control's largest response 41862 ticks |

## The Kernel's record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 199 | 6526 / 102.0 | 3621 | 2^12:167 2^13:32 |
| 2 | 99 | 8070 / 126.1 | 3535 | 2^12:98 2^13:1 |
| 3 | 49 | 3668 / 57.3 | 3590 | 2^12:49 |
| 5 | 49 | 3668 / 57.3 | 3590 | 2^12:49 |
| 6 | 19 | 3588 / 56.1 | 3588 | 2^12:19 |

Releases recorded: 415; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 200 | 2.616 | 0 | 0 | 0 |
| 2 | 99 | 7.750 | 0 | 0 | 0 |
| 3 | 49 | 10.462 | 0 | 0 | 0 |
| 4 | 131 | 7.707 | 132 | 2270 | 2070 |
| 5 | 49 | 9.222 | 0 | 0 | 0 |
| 6 | 20 | 1.965 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 200 | 82976 / 1.296 (min 75583, mean 76351) | 0 above the Budget; 2^15:200 |
| Task 2 entry | 99 | 410330 / 6.411 (min 402362, mean 403092) | 0 above the Budget; 2^15:99 |
| Task 3 entry | 49 | 84996 / 1.328 (min 75704, mean 76575) | 0 above the Budget; 2^15:49 |
| Task 4 entry | 131 | 10268 / 0.160 (min 3707, mean 3840) | 0 above the Budget; 2^12:127 2^13:3 2^14:1 |
| Task 5 entry | 49 | 92100 / 1.439 (min 82579, mean 84640) | 0 above the Budget; 2^15:49 |
| Task 6 entry | 20 | 9099 / 0.142 (min 7427, mean 7513) | 0 above the Budget; 2^13:19 2^14:1 |
| Task 2 on Resource 0 | 99 | 393563 / 6.149 | |
| Task 2 on Resource 1 | 198 | 7496 / 0.117 | |
| Task 6 on Resource 2 | 20 | 670 / 0.010 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 548 | 3150 / 49.22 | 2977 |
| timer | 495 | 3410 / 53.28 | 3101 |
| intake | 132 | 2403 / 37.55 | 2187 |
| lock | 317 | 512 / 8.00 | 511 |
| unlock | 317 | 1849 / 28.89 | 1614 |
| job_end | 548 | 2016 / 31.50 | 1746 |
| now | 36439 | 299 / 4.67 | 296 |
| dma | 1 | 795 / 12.42 | 795 |
| epilogue | 548 | 1340 / 20.94 | 771 |
| view | 731 | 329 / 5.14 | 297 |

Entries that interrupted an executing Job: Task 0: 35, Task 2: 287, Task 3: 14, Task 4: 2, Task 5: 137

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 2 (timer, intake), 5353 cycles; Task 2: 4 (dispatch, timer, intake), 11645 cycles; Task 3: 3 (dispatch, timer, intake), 8373 cycles; Task 4: 2 (dispatch, timer), 6192 cycles; Task 5: 5 (dispatch, timer, intake), 14941 cycles; Task 6: none

The last recorded Releases (Task, nominal instant, lag):

- Task 3 at 1924.000 ms, 3588 cycles
- Task 5 at 1924.000 ms, 3588 cycles
- Task 2 at 1925.000 ms, 3678 cycles
- Task 0 at 1930.000 ms, 4350 cycles
- Task 0 at 1940.000 ms, 3300 cycles
- Task 2 at 1945.000 ms, 3300 cycles
- Task 0 at 1950.000 ms, 3638 cycles
- Task 0 at 1960.000 ms, 3300 cycles
- Task 2 at 1965.000 ms, 3248 cycles
- Task 0 at 1970.000 ms, 3482 cycles
- Task 0 at 1980.000 ms, 3248 cycles
- Task 0 at 1990.000 ms, 3192 cycles


## Commands

    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/cycles-fpu/thumbv7em-none-eabihf/release/p1-demo

## Target console

```

RSK-SAFE-STATE
control=200
sensor=99
log=49
pulse=131
echo=0
blocked_releases=0
filter=49
filter_state_bits=1120384580
sampler=20
dma_ok=20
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
  at_ms=2000
  detail=0
  prs_lo=0
  prs_hi=0
event=18
  task=255
  at_ms=2000
  detail=0
  prs_lo=0
  prs_hi=0
RSK-OK
Firmware exited successfully
     Finished in 8.05s
```
