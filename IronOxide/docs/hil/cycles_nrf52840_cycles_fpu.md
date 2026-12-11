# HIL cycle attribution: the Budget accounting against the DWT (task 7.5, R18.1, ASM-06)

Verdict: **pass**

Target 1366:1060:001050217737; binary sha256:e43bb2f9f2032be3c0c689f1b47deff65abf529b0869bb9056300f11b69fcc25 (the cycle configuration `nrf52840_cycles_fpu`: control and filter (the FPU Task) execute the same 24000-iteration placement-independent spin per Job).

## Steps

| Step | Result | Detail |
|---|---|---|
| target run | pass | RSK-OK after 12.7 s (operating duration 2 s) |
| Jobs recorded | pass | control 200 Jobs, log 49 Jobs (at least 150 and 40 expected over 2 s) |
| executions agree (R18.1: the preempted Job is charged its own cycles only) | pass | less the entries that interrupted a Job and switched nothing: control mean 75791 cycles (1.184 ms), filter mean 79555 cycles (1.243 ms): difference 3764 cycles (4.97 %) against 15 %; as charged: control 75821, filter 83074 cycles (9.57 %) |
| attribution overhead (informative: the preempted Job's excess, the Kernel entries' cycles outside the charge points) | pass | 7252 cycles (0.113 ms) per log Job over its 49 Jobs, interrupted by 100 Kernel entries: 3554 cycles per entry, exported as Δ_entry (R13.6) |
| executions tight (every Job of a Task within a narrow band) | pass | control min 75638 max 79718, log min 82903 max 86939 cycles |
| log preempted (its response times exceed its executions) | pass | log's largest response 144667 ticks (578668 cycles) against its largest execution 86939 cycles; control's largest response 41143 ticks |

## The Kernel's record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 199 | 4115 / 64.3 | 3636 | 2^12:198 2^13:1 |
| 2 | 99 | 3895 / 60.9 | 3588 | 2^12:99 |
| 3 | 49 | 3661 / 57.2 | 3658 | 2^12:49 |
| 5 | 49 | 3661 / 57.2 | 3658 | 2^12:49 |
| 6 | 19 | 3661 / 57.2 | 3657 | 2^12:19 |

Releases recorded: 415; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 200 | 2.571 | 0 | 0 | 0 |
| 2 | 99 | 7.705 | 0 | 0 | 0 |
| 3 | 49 | 10.286 | 0 | 0 | 0 |
| 4 | 2 | 0.131 | 2 | 2010 | 1996 |
| 5 | 49 | 9.042 | 0 | 0 | 0 |
| 6 | 20 | 1.973 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 200 | 79718 / 1.246 (min 75638, mean 75821) | 0 above the Budget; 2^15:200 |
| Task 2 entry | 99 | 407206 / 6.363 (min 402561, mean 403064) | 0 above the Budget; 2^15:99 |
| Task 3 entry | 49 | 75806 / 1.184 (min 75746, mean 75747) | 0 above the Budget; 2^15:49 |
| Task 4 entry | 2 | 3784 / 0.059 (min 3784, mean 3784) | 0 above the Budget; 2^12:2 |
| Task 5 entry | 49 | 86939 / 1.358 (min 82903, mean 83074) | 0 above the Budget; 2^15:49 |
| Task 6 entry | 20 | 9128 / 0.143 (min 7552, mean 7631) | 0 above the Budget; 2^13:19 2^14:1 |
| Task 2 on Resource 0 | 99 | 386174 / 6.034 | |
| Task 2 on Resource 1 | 198 | 653 / 0.010 | |
| Task 6 on Resource 2 | 20 | 659 / 0.010 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 419 | 3218 / 50.28 | 3063 |
| timer | 366 | 3496 / 54.62 | 3236 |
| intake | 2 | 2201 / 34.39 | 2188 |
| lock | 317 | 512 / 8.00 | 511 |
| unlock | 317 | 1842 / 28.78 | 1680 |
| job_end | 419 | 1930 / 30.16 | 1796 |
| now | 36812 | 290 / 4.53 | 289 |
| dma | 1 | 779 / 12.17 | 779 |
| epilogue | 419 | 1327 / 20.73 | 779 |
| view | 567 | 335 / 5.23 | 295 |

Entries that interrupted an executing Job: Task 0: 2, Task 2: 204, Task 5: 100

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 1 (timer), 2999 cycles; Task 2: 3 (dispatch, timer), 9475 cycles; Task 3: none; Task 4: none; Task 5: 3 (dispatch, timer), 9575 cycles; Task 6: none

The last recorded Releases (Task, nominal instant, lag):

- Task 3 at 1924.000 ms, 3661 cycles
- Task 5 at 1924.000 ms, 3661 cycles
- Task 2 at 1925.000 ms, 3819 cycles
- Task 0 at 1930.000 ms, 3867 cycles
- Task 0 at 1940.000 ms, 3369 cycles
- Task 2 at 1945.000 ms, 3365 cycles
- Task 0 at 1950.000 ms, 3847 cycles
- Task 0 at 1960.000 ms, 3369 cycles
- Task 2 at 1965.000 ms, 3317 cycles
- Task 0 at 1970.000 ms, 3743 cycles
- Task 0 at 1980.000 ms, 3317 cycles
- Task 0 at 1990.000 ms, 3289 cycles


## Commands

    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/cycles-fpu/thumbv7em-none-eabihf/release/p1-demo

## Target console

```

RSK-SAFE-STATE
control=200
sensor=99
log=49
pulse=2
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
     Finished in 8.27s
```
