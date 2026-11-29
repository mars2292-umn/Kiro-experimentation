# HIL cycle attribution: the Budget accounting against the DWT (task 7.5, R18.1, ASM-06)

Verdict: **pass**

Target 1366:1060:001050217737; binary sha256:fd1851e3ba6b9775e0a3cc2cc61cf33fd223479bcfdd9e1e7adb40a4055b2639 (the cycle configuration `nrf52840_cycles_fpu`: control and filter (the FPU Task) execute the same 8000-iteration spin per Job).

## Steps

| Step | Result | Detail |
|---|---|---|
| target run | pass | RSK-OK after 12.4 s (operating duration 2 s) |
| Jobs recorded | pass | control 200 Jobs, log 49 Jobs (at least 150 and 40 expected over 2 s) |
| executions agree (R18.1: the preempted Job is charged its own cycles only) | pass | control mean 78004 cycles (1.219 ms), filter mean 84102 cycles (1.314 ms): difference 6097 cycles (7.82 %) against 15 % |
| attribution overhead (informative: the preempted Job's excess, the Kernel entries' cycles outside the charge points) | pass | 6097 cycles (0.095 ms) per log Job over its 49 Jobs, interrupted by 135 Kernel entries: 2213 cycles per entry, exported as Δ_entry (R13.6) |
| executions tight (every Job of a Task within a narrow band) | pass | control min 75457 max 86558, log min 82229 max 91447 cycles |
| log preempted (its response times exceed its executions) | pass | log's largest response 148818 ticks (595272 cycles) against its largest execution 91447 cycles; control's largest response 42468 ticks |

## The Kernel's record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 199 | 8488 / 132.6 | 3519 | 2^12:195 2^13:3 2^14:1 |
| 2 | 99 | 4044 / 63.2 | 3365 | 2^12:99 |
| 3 | 49 | 5424 / 84.8 | 3491 | 2^12:48 2^13:1 |
| 5 | 49 | 5424 / 84.8 | 3491 | 2^12:48 2^13:1 |
| 6 | 19 | 3472 / 54.2 | 3461 | 2^12:19 |

Releases recorded: 415; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 200 | 2.654 | 0 | 0 | 0 |
| 2 | 99 | 7.783 | 0 | 0 | 0 |
| 3 | 49 | 10.537 | 0 | 0 | 0 |
| 4 | 131 | 7.840 | 132 | 2187 | 1991 |
| 5 | 49 | 9.301 | 0 | 0 | 0 |
| 6 | 20 | 2.015 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 200 | 86558 / 1.352 (min 75457, mean 78004) | 0 above the Budget; 2^15:200 |
| Task 2 entry | 99 | 405967 / 6.343 (min 401386, mean 401892) | 0 above the Budget; 2^15:99 |
| Task 3 entry | 49 | 84564 / 1.321 (min 75582, mean 76425) | 0 above the Budget; 2^15:49 |
| Task 4 entry | 131 | 7745 / 0.121 (min 3592, mean 5106) | 0 above the Budget; 2^12:79 2^13:52 |
| Task 5 entry | 49 | 91447 / 1.429 (min 82229, mean 84102) | 0 above the Budget; 2^15:49 |
| Task 6 entry | 20 | 12714 / 0.199 (min 7158, mean 10558) | 0 above the Budget; 2^13:2 2^14:18 |
| Task 2 on Resource 0 | 99 | 386231 / 6.035 | |
| Task 2 on Resource 1 | 198 | 660 / 0.010 | |
| Task 6 on Resource 2 | 20 | 666 / 0.010 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 548 | 3050 / 47.66 | 2884 |
| timer | 657 | 3401 / 53.14 | 2974 |
| intake | 132 | 2300 / 35.94 | 2109 |
| lock | 317 | 462 / 7.22 | 460 |
| unlock | 317 | 1767 / 27.61 | 1541 |
| job_end | 548 | 1924 / 30.06 | 1667 |
| now | 39997 | 233 / 3.64 | 231 |
| dma | 1 | 731 / 11.42 | 731 |
| epilogue | 548 | 1272 / 19.88 | 701 |
| view | 729 | 327 / 5.11 | 294 |

Entries that interrupted an executing Job: Task 0: 129, Task 2: 284, Task 3: 14, Task 4: 52, Task 5: 135, Task 6: 18

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer, intake), 8190 cycles; Task 2: 5 (dispatch, timer, intake), 14081 cycles; Task 3: 3 (dispatch, timer, intake), 8055 cycles; Task 4: 1 (timer), 2949 cycles; Task 5: 5 (dispatch, timer, intake), 14406 cycles; Task 6: 1 (timer), 2937 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 3 at 1924.000 ms, 3448 cycles
- Task 5 at 1924.000 ms, 3448 cycles
- Task 2 at 1925.000 ms, 3544 cycles
- Task 0 at 1930.000 ms, 3940 cycles
- Task 0 at 1940.000 ms, 3184 cycles
- Task 2 at 1945.000 ms, 3176 cycles
- Task 0 at 1950.000 ms, 3644 cycles
- Task 0 at 1960.000 ms, 3184 cycles
- Task 2 at 1965.000 ms, 3124 cycles
- Task 0 at 1970.000 ms, 3536 cycles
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
     Finished in 7.93s
```
