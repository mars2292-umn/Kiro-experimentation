# HIL cycle attribution: the Budget accounting against the DWT (task 7.5, R18.1, ASM-06)

Verdict: **pass**

Target 1366:1060:001050217737; binary sha256:c9698f359d834a1456550731b86c57a9a12a51e6315e01be54dd87c2498fbb08 (the cycle configuration `nrf52840_cycles`: control and log execute the same 24000-iteration placement-independent spin per Job).

## Steps

| Step | Result | Detail |
|---|---|---|
| target run | pass | RSK-OK after 12.6 s (operating duration 2 s) |
| Jobs recorded | pass | control 200 Jobs, log 49 Jobs (at least 150 and 40 expected over 2 s) |
| executions agree (R18.1: the preempted Job is charged its own cycles only) | pass | less the entries that interrupted a Job and switched nothing: control mean 75922 cycles (1.186 ms), log mean 81694 cycles (1.276 ms): difference 5772 cycles (7.60 %) against 10 %; as charged: control 76360, log 85275 cycles (11.67 %) |
| attribution overhead (informative: the preempted Job's excess, the Kernel entries' cycles outside the charge points) | pass | 8914 cycles (0.139 ms) per log Job over its 49 Jobs, interrupted by 151 Kernel entries: 2893 cycles per entry, exported as Δ_entry (R13.6) |
| executions tight (every Job of a Task within a narrow band) | pass | control min 75609 max 79951, log min 82530 max 91017 cycles |
| log preempted (its response times exceed its executions) | pass | log's largest response 150665 ticks (602660 cycles) against its largest execution 91017 cycles; control's largest response 41379 ticks |

## The Kernel's record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 199 | 4657 / 72.8 | 3777 | 2^12:143 2^13:56 |
| 2 | 99 | 3977 / 62.1 | 3508 | 2^12:99 |
| 3 | 49 | 3351 / 52.4 | 3300 | 2^12:49 |
| 5 | 79 | 4657 / 72.8 | 3829 | 2^12:60 2^13:19 |
| 6 | 19 | 3931 / 61.4 | 3874 | 2^12:19 |

Releases recorded: 445; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 200 | 2.586 | 0 | 0 | 0 |
| 2 | 99 | 7.722 | 0 | 0 | 0 |
| 3 | 49 | 9.417 | 0 | 0 | 0 |
| 4 | 110 | 6.415 | 111 | 2231 | 2060 |
| 5 | 80 | 8.040 | 0 | 0 | 0 |
| 6 | 20 | 2.157 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 200 | 79951 / 1.249 (min 75609, mean 76360) | 0 above the Budget; 2^15:200 |
| Task 2 entry | 99 | 407246 / 6.363 (min 402330, mean 403042) | 0 above the Budget; 2^15:99 |
| Task 3 entry | 49 | 91017 / 1.422 (min 82530, mean 85275) | 0 above the Budget; 2^15:49 |
| Task 4 entry | 110 | 4117 / 0.064 (min 3731, mean 3800) | 0 above the Budget; 2^12:109 2^13:1 |
| Task 5 entry | 80 | 11678 / 0.182 (min 7394, mean 7662) | 0 above the Budget; 2^13:77 2^14:3 |
| Task 6 entry | 20 | 9110 / 0.142 (min 7450, mean 7547) | 0 above the Budget; 2^13:19 2^14:1 |
| Task 2 on Resource 0 | 99 | 390413 / 6.100 | |
| Task 2 on Resource 1 | 198 | 669 / 0.010 | |
| Task 5 on Resource 2 | 80 | 4673 / 0.073 | |
| Task 6 on Resource 2 | 20 | 675 / 0.011 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 558 | 3246 / 50.72 | 3077 |
| timer | 494 | 3682 / 57.53 | 3097 |
| intake | 111 | 2360 / 36.88 | 2194 |
| lock | 397 | 503 / 7.86 | 502 |
| unlock | 397 | 1833 / 28.64 | 1600 |
| job_end | 558 | 2071 / 32.36 | 1749 |
| now | 36763 | 286 / 4.47 | 285 |
| dma | 1 | 795 / 12.42 | 795 |
| epilogue | 558 | 1338 / 20.91 | 773 |
| view | 753 | 333 / 5.20 | 303 |

Entries that interrupted an executing Job: Task 0: 35, Task 2: 269, Task 3: 151, Task 5: 3

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 1 (timer), 3113 cycles; Task 2: 3 (dispatch, timer), 9299 cycles; Task 3: 5 (dispatch, timer, intake), 15387 cycles; Task 4: none; Task 5: 1 (timer), 3065 cycles; Task 6: none

The last recorded Releases (Task, nominal instant, lag):

- Task 5 at 1925.000 ms, 3897 cycles
- Task 0 at 1930.000 ms, 3825 cycles
- Task 0 at 1940.000 ms, 3279 cycles
- Task 2 at 1945.000 ms, 3275 cycles
- Task 0 at 1950.000 ms, 4553 cycles
- Task 5 at 1950.000 ms, 4553 cycles
- Task 0 at 1960.000 ms, 3279 cycles
- Task 2 at 1965.000 ms, 3251 cycles
- Task 0 at 1970.000 ms, 4109 cycles
- Task 5 at 1975.000 ms, 3255 cycles
- Task 0 at 1980.000 ms, 3251 cycles
- Task 0 at 1990.000 ms, 3195 cycles


## Commands

    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/cycles/thumbv7em-none-eabihf/release/p1-demo

## Target console

```

RSK-SAFE-STATE
control=200
sensor=99
log=49
pulse=110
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
     Finished in 8.05s
```
