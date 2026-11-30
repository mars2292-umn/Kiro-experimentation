# HIL cycle attribution: the Budget accounting against the DWT (task 7.5, R18.1, ASM-06)

Verdict: **pass**

Target 1366:1060:001050217737; binary sha256:5879d040865e60a049c2eb5caf52dedb0dd24c598f3149372417000d242f8c54 (the cycle configuration `nrf52840_cycles_fpu`: control and filter (the FPU Task) execute the same 8000-iteration spin per Job).

## Steps

| Step | Result | Detail |
|---|---|---|
| target run | pass | RSK-OK after 13.9 s (operating duration 2 s) |
| Jobs recorded | pass | control 200 Jobs, log 49 Jobs (at least 150 and 40 expected over 2 s) |
| executions agree (R18.1: the preempted Job is charged its own cycles only) | pass | control mean 78041 cycles (1.219 ms), filter mean 84188 cycles (1.315 ms): difference 6147 cycles (7.88 %) against 15 % |
| attribution overhead (informative: the preempted Job's excess, the Kernel entries' cycles outside the charge points) | pass | 6147 cycles (0.096 ms) per log Job over its 49 Jobs, interrupted by 136 Kernel entries: 2215 cycles per entry, exported as Δ_entry (R13.6) |
| executions tight (every Job of a Task within a narrow band) | pass | control min 75473 max 86570, log min 82245 max 91459 cycles |
| log preempted (its response times exceed its executions) | pass | log's largest response 149134 ticks (596536 cycles) against its largest execution 91459 cycles; control's largest response 42572 ticks |

## The Kernel's record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 199 | 8272 / 129.2 | 3396 | 2^12:197 2^13:1 2^14:1 |
| 2 | 99 | 9152 / 143.0 | 3425 | 2^12:97 2^13:1 2^14:1 |
| 3 | 49 | 4672 / 73.0 | 3475 | 2^12:48 2^13:1 |
| 5 | 49 | 4672 / 73.0 | 3475 | 2^12:48 2^13:1 |
| 6 | 19 | 3472 / 54.2 | 3464 | 2^12:19 |

Releases recorded: 415; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 200 | 2.661 | 0 | 0 | 0 |
| 2 | 99 | 7.790 | 0 | 0 | 0 |
| 3 | 49 | 10.557 | 0 | 0 | 0 |
| 4 | 131 | 7.927 | 132 | 2187 | 1991 |
| 5 | 49 | 9.321 | 0 | 0 | 0 |
| 6 | 20 | 2.015 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 200 | 86570 / 1.353 (min 75473, mean 78041) | 0 above the Budget; 2^15:200 |
| Task 2 entry | 99 | 406399 / 6.350 (min 401731, mean 402215) | 0 above the Budget; 2^15:99 |
| Task 3 entry | 49 | 84580 / 1.322 (min 75598, mean 76441) | 0 above the Budget; 2^15:49 |
| Task 4 entry | 131 | 13713 / 0.214 (min 3608, mean 5228) | 0 above the Budget; 2^12:77 2^13:53 2^14:1 |
| Task 5 entry | 49 | 91459 / 1.429 (min 82245, mean 84188) | 0 above the Budget; 2^15:49 |
| Task 6 entry | 20 | 12742 / 0.199 (min 7170, mean 10568) | 0 above the Budget; 2^13:2 2^14:18 |
| Task 2 on Resource 0 | 99 | 386600 / 6.041 | |
| Task 2 on Resource 1 | 198 | 4301 / 0.067 | |
| Task 6 on Resource 2 | 20 | 669 / 0.010 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 548 | 3050 / 47.66 | 2885 |
| timer | 662 | 3281 / 51.27 | 2973 |
| intake | 132 | 2300 / 35.94 | 2110 |
| lock | 317 | 457 / 7.14 | 455 |
| unlock | 317 | 1760 / 27.50 | 1537 |
| job_end | 548 | 1922 / 30.03 | 1665 |
| now | 39662 | 233 / 3.64 | 233 |
| dma | 1 | 744 / 11.62 | 744 |
| epilogue | 548 | 1274 / 19.91 | 704 |
| view | 730 | 327 / 5.11 | 294 |

Entries that interrupted an executing Job: Task 0: 130, Task 2: 285, Task 3: 14, Task 4: 56, Task 5: 136, Task 6: 18

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer, intake), 8190 cycles; Task 2: 5 (dispatch, timer, intake), 14081 cycles; Task 3: 3 (dispatch, timer, intake), 8055 cycles; Task 4: 3 (dispatch, timer), 8804 cycles; Task 5: 5 (dispatch, timer, intake), 14410 cycles; Task 6: 1 (timer), 2937 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 3 at 1924.000 ms, 3448 cycles
- Task 5 at 1924.000 ms, 3448 cycles
- Task 2 at 1925.000 ms, 3544 cycles
- Task 0 at 1930.000 ms, 3684 cycles
- Task 0 at 1940.000 ms, 3184 cycles
- Task 2 at 1945.000 ms, 3176 cycles
- Task 0 at 1950.000 ms, 3480 cycles
- Task 0 at 1960.000 ms, 3184 cycles
- Task 2 at 1965.000 ms, 3124 cycles
- Task 0 at 1970.000 ms, 3316 cycles
- Task 0 at 1980.000 ms, 3124 cycles
- Task 0 at 1990.000 ms, 3072 cycles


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
     Finished in 8.75s
```
