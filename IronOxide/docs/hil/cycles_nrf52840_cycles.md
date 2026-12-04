# HIL cycle attribution: the Budget accounting against the DWT (task 7.5, R18.1, ASM-06)

Verdict: **FAIL**

Target 1366:1060:001050217737; binary sha256:19d1434e079d91eb77b3c7b8063979461a77180e05889503205117f0a5fda32f (the cycle configuration `nrf52840_cycles`: control and log execute the same 24000-iteration placement-independent spin per Job).

## Steps

| Step | Result | Detail |
|---|---|---|
| target run | pass | RSK-OK after 12.6 s (operating duration 2 s) |
| Jobs recorded | pass | control 200 Jobs, log 49 Jobs (at least 150 and 40 expected over 2 s) |
| executions agree (R18.1: the preempted Job is charged its own cycles only) | FAIL | control mean 76333 cycles (1.193 ms), log mean 85597 cycles (1.337 ms): difference 9264 cycles (12.14 %) against 10 % |
| attribution overhead (informative: the preempted Job's excess, the Kernel entries' cycles outside the charge points) | pass | 9264 cycles (0.145 ms) per log Job over its 49 Jobs, interrupted by 160 Kernel entries: 2837 cycles per entry, exported as Δ_entry (R13.6) |
| executions tight (every Job of a Task within a narrow band) | pass | control min 75607 max 82972, log min 82378 max 94561 cycles |
| log preempted (its response times exceed its executions) | pass | log's largest response 150539 ticks (602156 cycles) against its largest execution 94561 cycles; control's largest response 41961 ticks |

## The Kernel's record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 199 | 9504 / 148.5 | 3754 | 2^12:150 2^13:48 2^14:1 |
| 2 | 99 | 8096 / 126.5 | 3559 | 2^12:97 2^13:2 |
| 3 | 49 | 3384 / 52.9 | 3306 | 2^12:49 |
| 5 | 79 | 9504 / 148.5 | 3926 | 2^12:63 2^13:15 2^14:1 |
| 6 | 19 | 9504 / 148.5 | 4173 | 2^12:18 2^13:0 2^14:1 |

Releases recorded: 445; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 200 | 2.623 | 0 | 0 | 0 |
| 2 | 99 | 7.756 | 0 | 0 | 0 |
| 3 | 49 | 9.409 | 0 | 0 | 0 |
| 4 | 132 | 7.792 | 133 | 2266 | 2061 |
| 5 | 80 | 8.090 | 0 | 0 | 0 |
| 6 | 20 | 2.151 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 200 | 82972 / 1.296 (min 75607, mean 76333) | 0 above the Budget; 2^15:200 |
| Task 2 entry | 99 | 410106 / 6.408 (min 402170, mean 403053) | 0 above the Budget; 2^15:99 |
| Task 3 entry | 49 | 94561 / 1.478 (min 82378, mean 85597) | 0 above the Budget; 2^15:49 |
| Task 4 entry | 132 | 4112 / 0.064 (min 3715, mean 3785) | 0 above the Budget; 2^12:130 2^13:2 |
| Task 5 entry | 80 | 16934 / 0.265 (min 7373, mean 7638) | 0 above the Budget; 2^13:78 2^14:1 2^15:1 |
| Task 6 entry | 20 | 9091 / 0.142 (min 7427, mean 7512) | 0 above the Budget; 2^13:19 2^14:1 |
| Task 2 on Resource 0 | 99 | 392919 / 6.139 | |
| Task 2 on Resource 1 | 198 | 726 / 0.011 | |
| Task 5 on Resource 2 | 80 | 690 / 0.011 | |
| Task 6 on Resource 2 | 20 | 670 / 0.010 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 580 | 3170 / 49.53 | 2973 |
| timer | 516 | 3682 / 57.53 | 3094 |
| intake | 133 | 2379 / 37.17 | 2178 |
| lock | 397 | 512 / 8.00 | 510 |
| unlock | 397 | 1775 / 27.73 | 1592 |
| job_end | 580 | 2052 / 32.06 | 1744 |
| now | 36385 | 299 / 4.67 | 296 |
| dma | 1 | 792 / 12.38 | 792 |
| epilogue | 580 | 1341 / 20.95 | 784 |
| view | 780 | 329 / 5.14 | 301 |

Entries that interrupted an executing Job: Task 0: 34, Task 2: 288, Task 3: 160, Task 5: 4

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 2 (timer, intake), 5345 cycles; Task 2: 5 (dispatch, timer, intake), 14665 cycles; Task 3: 6 (dispatch, timer, intake), 18121 cycles; Task 4: none; Task 5: 3 (dispatch, timer, intake), 8569 cycles; Task 6: none

The last recorded Releases (Task, nominal instant, lag):

- Task 5 at 1925.000 ms, 3870 cycles
- Task 0 at 1930.000 ms, 3946 cycles
- Task 0 at 1940.000 ms, 3300 cycles
- Task 2 at 1945.000 ms, 3300 cycles
- Task 0 at 1950.000 ms, 4570 cycles
- Task 5 at 1950.000 ms, 4570 cycles
- Task 0 at 1960.000 ms, 3304 cycles
- Task 2 at 1965.000 ms, 3272 cycles
- Task 0 at 1970.000 ms, 3562 cycles
- Task 5 at 1975.000 ms, 3280 cycles
- Task 0 at 1980.000 ms, 3276 cycles
- Task 0 at 1990.000 ms, 3244 cycles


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
     Finished in 8.06s
```
