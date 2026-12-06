# HIL cycle attribution: the Budget accounting against the DWT (task 7.5, R18.1, ASM-06)

Verdict: **pass**

Target 1366:1060:001050217737; binary sha256:9566931fe3692cc244e5e36a2274a68601de4fe30aa0a84c46ff790d2cb9902b (the cycle configuration `nrf52840_cycles_fpu`: control and filter (the FPU Task) execute the same 24000-iteration placement-independent spin per Job).

## Steps

| Step | Result | Detail |
|---|---|---|
| target run | pass | RSK-OK after 12.5 s (operating duration 2 s) |
| Jobs recorded | pass | control 200 Jobs, log 49 Jobs (at least 150 and 40 expected over 2 s) |
| executions agree (R18.1: the preempted Job is charged its own cycles only) | pass | less the entries that interrupted a Job and switched nothing: control mean 75863 cycles (1.185 ms), filter mean 80551 cycles (1.259 ms): difference 4687 cycles (6.18 %) against 15 %; as charged: control 76164, filter 83997 cycles (10.28 %) |
| attribution overhead (informative: the preempted Job's excess, the Kernel entries' cycles outside the charge points) | pass | 7832 cycles (0.122 ms) per log Job over its 49 Jobs, interrupted by 125 Kernel entries: 3070 cycles per entry, exported as Δ_entry (R13.6) |
| executions tight (every Job of a Task within a narrow band) | pass | control min 75609 max 79935, log min 81486 max 88431 cycles |
| log preempted (its response times exceed its executions) | pass | log's largest response 146833 ticks (587332 cycles) against its largest execution 88431 cycles; control's largest response 41182 ticks |

## The Kernel's record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 199 | 4469 / 69.8 | 3770 | 2^12:117 2^13:82 |
| 2 | 99 | 6435 / 100.5 | 3688 | 2^12:93 2^13:6 |
| 3 | 49 | 3647 / 57.0 | 3593 | 2^12:49 |
| 5 | 49 | 3647 / 57.0 | 3593 | 2^12:49 |
| 6 | 19 | 3643 / 56.9 | 3586 | 2^12:19 |

Releases recorded: 415; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 200 | 2.574 | 0 | 0 | 0 |
| 2 | 99 | 7.707 | 0 | 0 | 0 |
| 3 | 49 | 10.419 | 0 | 0 | 0 |
| 4 | 110 | 7.823 | 111 | 2263 | 2063 |
| 5 | 49 | 9.177 | 0 | 0 | 0 |
| 6 | 20 | 1.970 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 200 | 79935 / 1.249 (min 75609, mean 76164) | 0 above the Budget; 2^15:200 |
| Task 2 entry | 99 | 407218 / 6.363 (min 402530, mean 403200) | 0 above the Budget; 2^15:99 |
| Task 3 entry | 49 | 79633 / 1.244 (min 75705, mean 76116) | 0 above the Budget; 2^15:49 |
| Task 4 entry | 110 | 10844 / 0.169 (min 3719, mean 4116) | 0 above the Budget; 2^12:104 2^13:1 2^14:5 |
| Task 5 entry | 49 | 88431 / 1.382 (min 81486, mean 83997) | 0 above the Budget; 2^15:49 |
| Task 6 entry | 20 | 9110 / 0.142 (min 7450, mean 7540) | 0 above the Budget; 2^13:19 2^14:1 |
| Task 2 on Resource 0 | 99 | 386653 / 6.041 | |
| Task 2 on Resource 1 | 198 | 669 / 0.010 | |
| Task 6 on Resource 2 | 20 | 675 / 0.011 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 527 | 3266 / 51.03 | 3080 |
| timer | 474 | 3398 / 53.09 | 3105 |
| intake | 111 | 2392 / 37.38 | 2199 |
| lock | 317 | 503 / 7.86 | 502 |
| unlock | 317 | 1837 / 28.70 | 1622 |
| job_end | 527 | 2004 / 31.31 | 1749 |
| now | 36779 | 286 / 4.47 | 285 |
| dma | 1 | 794 / 12.41 | 794 |
| epilogue | 527 | 1336 / 20.88 | 754 |
| view | 702 | 333 / 5.20 | 299 |

Entries that interrupted an executing Job: Task 0: 23, Task 2: 270, Task 3: 5, Task 4: 10, Task 5: 125

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 1 (timer), 3105 cycles; Task 2: 5 (dispatch, timer, intake), 14703 cycles; Task 3: 1 (timer), 2957 cycles; Task 4: 2 (dispatch, timer), 6506 cycles; Task 5: 4 (dispatch, timer, intake), 12086 cycles; Task 6: none

The last recorded Releases (Task, nominal instant, lag):

- Task 3 at 1924.000 ms, 3575 cycles
- Task 5 at 1924.000 ms, 3575 cycles
- Task 2 at 1925.000 ms, 3701 cycles
- Task 0 at 1930.000 ms, 4317 cycles
- Task 0 at 1940.000 ms, 3347 cycles
- Task 2 at 1945.000 ms, 3275 cycles
- Task 0 at 1950.000 ms, 4365 cycles
- Task 0 at 1960.000 ms, 3279 cycles
- Task 2 at 1965.000 ms, 3223 cycles
- Task 0 at 1970.000 ms, 4209 cycles
- Task 0 at 1980.000 ms, 3227 cycles
- Task 0 at 1990.000 ms, 3195 cycles


## Commands

    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/cycles-fpu/thumbv7em-none-eabihf/release/p1-demo

## Target console

```

RSK-SAFE-STATE
control=200
sensor=99
log=49
pulse=110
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
