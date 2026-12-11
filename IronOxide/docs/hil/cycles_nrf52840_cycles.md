# HIL cycle attribution: the Budget accounting against the DWT (task 7.5, R18.1, ASM-06)

Verdict: **pass**

Target 1366:1060:001050217737; binary sha256:51f3dbc979e698b8bb654edd37ef75101f290c5c5634134ce193edd070c4d6fe (the cycle configuration `nrf52840_cycles`: control and log execute the same 24000-iteration placement-independent spin per Job).

## Steps

| Step | Result | Detail |
|---|---|---|
| target run | pass | RSK-OK after 12.8 s (operating duration 2 s) |
| Jobs recorded | pass | control 200 Jobs, log 49 Jobs (at least 150 and 40 expected over 2 s) |
| executions agree (R18.1: the preempted Job is charged its own cycles only) | pass | less the entries that interrupted a Job and switched nothing: control mean 75802 cycles (1.184 ms), log mean 80442 cycles (1.257 ms): difference 4640 cycles (6.12 %) against 10 %; as charged: control 75855, log 83838 cycles (10.52 %) |
| attribution overhead (informative: the preempted Job's excess, the Kernel entries' cycles outside the charge points) | pass | 7983 cycles (0.125 ms) per log Job over its 49 Jobs, interrupted by 118 Kernel entries: 3315 cycles per entry, exported as Δ_entry (R13.6) |
| executions tight (every Job of a Task within a narrow band) | pass | control min 75650 max 79778, log min 82746 max 85790 cycles |
| log preempted (its response times exceed its executions) | pass | log's largest response 147826 ticks (591304 cycles) against its largest execution 85790 cycles; control's largest response 41256 ticks |

## The Kernel's record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 199 | 4591 / 71.7 | 3661 | 2^12:179 2^13:20 |
| 2 | 99 | 4091 / 63.9 | 3603 | 2^12:99 |
| 3 | 49 | 3373 / 52.7 | 3370 | 2^12:49 |
| 5 | 79 | 4131 / 64.5 | 3787 | 2^12:69 2^13:10 |
| 6 | 19 | 3945 / 61.6 | 3945 | 2^12:19 |

Releases recorded: 445; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 200 | 2.579 | 0 | 0 | 0 |
| 2 | 99 | 7.715 | 0 | 0 | 0 |
| 3 | 49 | 9.239 | 0 | 0 | 0 |
| 4 | 2 | 0.727 | 2 | 2054 | 2040 |
| 5 | 80 | 7.915 | 0 | 0 | 0 |
| 6 | 20 | 2.277 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 200 | 79778 / 1.247 (min 75650, mean 75855) | 0 above the Budget; 2^15:200 |
| Task 2 entry | 99 | 407182 / 6.362 (min 402701, mean 403124) | 0 above the Budget; 2^15:99 |
| Task 3 entry | 49 | 85790 / 1.340 (min 82746, mean 83838) | 0 above the Budget; 2^15:49 |
| Task 4 entry | 2 | 3792 / 0.059 (min 3792, mean 3792) | 0 above the Budget; 2^12:2 |
| Task 5 entry | 80 | 11359 / 0.177 (min 7499, mean 7657) | 0 above the Budget; 2^13:79 2^14:1 |
| Task 6 entry | 20 | 9124 / 0.143 (min 7552, mean 7631) | 0 above the Budget; 2^13:19 2^14:1 |
| Task 2 on Resource 0 | 99 | 390002 / 6.094 | |
| Task 2 on Resource 1 | 198 | 653 / 0.010 | |
| Task 5 on Resource 2 | 80 | 680 / 0.011 | |
| Task 6 on Resource 2 | 20 | 659 / 0.010 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 450 | 3222 / 50.34 | 3060 |
| timer | 386 | 3724 / 58.19 | 3227 |
| intake | 2 | 2238 / 34.97 | 2225 |
| lock | 397 | 512 / 8.00 | 510 |
| unlock | 397 | 1834 / 28.66 | 1661 |
| job_end | 450 | 2079 / 32.48 | 1799 |
| now | 36811 | 290 / 4.53 | 289 |
| dma | 1 | 781 / 12.20 | 781 |
| epilogue | 450 | 1349 / 21.08 | 800 |
| view | 618 | 335 / 5.23 | 299 |

Entries that interrupted an executing Job: Task 0: 4, Task 2: 204, Task 3: 118, Task 5: 1

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 1 (timer), 3043 cycles; Task 2: 3 (dispatch, timer), 9459 cycles; Task 3: 3 (dispatch, timer), 10037 cycles; Task 4: none; Task 5: 1 (timer), 2923 cycles; Task 6: none

The last recorded Releases (Task, nominal instant, lag):

- Task 5 at 1925.000 ms, 4015 cycles
- Task 0 at 1930.000 ms, 4291 cycles
- Task 0 at 1940.000 ms, 3369 cycles
- Task 2 at 1945.000 ms, 3365 cycles
- Task 0 at 1950.000 ms, 4131 cycles
- Task 5 at 1950.000 ms, 4131 cycles
- Task 0 at 1960.000 ms, 3369 cycles
- Task 2 at 1965.000 ms, 3341 cycles
- Task 0 at 1970.000 ms, 3823 cycles
- Task 5 at 1975.000 ms, 3349 cycles
- Task 0 at 1980.000 ms, 3345 cycles
- Task 0 at 1990.000 ms, 3313 cycles


## Commands

    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/cycles/thumbv7em-none-eabihf/release/p1-demo

## Target console

```

RSK-SAFE-STATE
control=200
sensor=99
log=49
pulse=2
echo=0
blocked_releases=0
filter=80
filter_state_bits=1120403155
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
     Finished in 8.28s
```
