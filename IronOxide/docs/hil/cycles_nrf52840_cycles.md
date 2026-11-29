# HIL cycle attribution: the Budget accounting against the DWT (task 7.5, R18.1, ASM-06)

Verdict: **pass**

Target 1366:1060:001050217737; binary sha256:5ed9468b814bc31dc9fbfe1630a2d958417b2fb3a5fa4117ce4daf2cb1a4b6d2 (the cycle configuration `nrf52840_cycles`: control and log execute the same 8000-iteration spin per Job).

## Steps

| Step | Result | Detail |
|---|---|---|
| target run | pass | RSK-OK after 12.5 s (operating duration 2 s) |
| Jobs recorded | pass | control 200 Jobs, log 49 Jobs (at least 150 and 40 expected over 2 s) |
| executions agree (R18.1: the preempted Job is charged its own cycles only) | pass | control mean 77950 cycles (1.218 ms), log mean 84889 cycles (1.326 ms): difference 6939 cycles (8.90 %) against 10 % |
| attribution overhead (informative: the preempted Job's excess, the Kernel entries' cycles outside the charge points) | pass | 6939 cycles (0.108 ms) per log Job over its 49 Jobs, interrupted by 156 Kernel entries: 2180 cycles per entry, exported as Δ_entry (R13.6) |
| executions tight (every Job of a Task within a narrow band) | pass | control min 75485 max 86542, log min 82039 max 93819 cycles |
| log preempted (its response times exceed its executions) | pass | log's largest response 151736 ticks (606944 cycles) against its largest execution 93819 cycles; control's largest response 42562 ticks |

## The Kernel's record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 199 | 8612 / 134.6 | 3503 | 2^12:195 2^13:3 2^14:1 |
| 2 | 99 | 5492 / 85.8 | 3400 | 2^12:97 2^13:2 |
| 3 | 49 | 3272 / 51.1 | 3176 | 2^12:49 |
| 5 | 79 | 8612 / 134.6 | 3675 | 2^12:76 2^13:2 2^14:1 |
| 6 | 19 | 8612 / 134.6 | 4123 | 2^12:17 2^13:1 2^14:1 |

Releases recorded: 445; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 200 | 2.660 | 0 | 0 | 0 |
| 2 | 99 | 7.789 | 0 | 0 | 0 |
| 3 | 49 | 9.483 | 0 | 0 | 0 |
| 4 | 132 | 7.917 | 133 | 2191 | 1983 |
| 5 | 80 | 8.171 | 0 | 0 | 0 |
| 6 | 20 | 2.196 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 200 | 86542 / 1.352 (min 75485, mean 77950) | 0 above the Budget; 2^15:200 |
| Task 2 entry | 99 | 409243 / 6.394 (min 401366, mean 402339) | 0 above the Budget; 2^15:99 |
| Task 3 entry | 49 | 93819 / 1.466 (min 82039, mean 84889) | 0 above the Budget; 2^15:49 |
| Task 4 entry | 132 | 13585 / 0.212 (min 3580, mean 5283) | 0 above the Budget; 2^12:75 2^13:56 2^14:1 |
| Task 5 entry | 80 | 20147 / 0.315 (min 7120, mean 8719) | 0 above the Budget; 2^13:52 2^14:26 2^15:2 |
| Task 6 entry | 20 | 8750 / 0.137 (min 7158, mean 7247) | 0 above the Budget; 2^13:19 2^14:1 |
| Task 2 on Resource 0 | 99 | 392611 / 6.135 | |
| Task 2 on Resource 1 | 198 | 7339 / 0.115 | |
| Task 5 on Resource 2 | 80 | 4467 / 0.070 | |
| Task 6 on Resource 2 | 20 | 666 / 0.010 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 580 | 3070 / 47.97 | 2881 |
| timer | 696 | 3553 / 55.52 | 2966 |
| intake | 133 | 2304 / 36.00 | 2101 |
| lock | 397 | 462 / 7.22 | 460 |
| unlock | 397 | 1689 / 26.39 | 1519 |
| job_end | 580 | 1956 / 30.56 | 1668 |
| now | 39981 | 233 / 3.64 | 231 |
| dma | 1 | 731 / 11.42 | 731 |
| epilogue | 580 | 1274 / 19.91 | 719 |
| view | 781 | 327 / 5.11 | 298 |

Entries that interrupted an executing Job: Task 0: 126, Task 2: 293, Task 3: 156, Task 4: 59, Task 5: 33

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer, intake), 8174 cycles; Task 2: 4 (dispatch, timer, intake), 11376 cycles; Task 3: 6 (dispatch, timer, intake), 17476 cycles; Task 4: 3 (dispatch, timer), 8816 cycles; Task 5: 4 (dispatch, timer, intake), 11020 cycles; Task 6: none

The last recorded Releases (Task, nominal instant, lag):

- Task 5 at 1925.000 ms, 3716 cycles
- Task 0 at 1930.000 ms, 4032 cycles
- Task 0 at 1940.000 ms, 3176 cycles
- Task 2 at 1945.000 ms, 3184 cycles
- Task 0 at 1950.000 ms, 4056 cycles
- Task 5 at 1950.000 ms, 4056 cycles
- Task 0 at 1960.000 ms, 3192 cycles
- Task 2 at 1965.000 ms, 3148 cycles
- Task 0 at 1970.000 ms, 3556 cycles
- Task 5 at 1975.000 ms, 3152 cycles
- Task 0 at 1980.000 ms, 3152 cycles
- Task 0 at 1990.000 ms, 3128 cycles


## Commands

    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/cycles/thumbv7em-none-eabihf/release/p1-demo

## Target console

```

RSK-SAFE-STATE
control=200
sensor=99
log=49
pulse=132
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
     Finished in 7.94s
```
