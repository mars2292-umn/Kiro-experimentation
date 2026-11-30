# HIL cycle attribution: the Budget accounting against the DWT (task 7.5, R18.1, ASM-06)

Verdict: **pass**

Target 1366:1060:001050217737; binary sha256:5b84ea0cc90fc1961063b65f25791d6f8f37d92ac178b1833af365dee07563f0 (the cycle configuration `nrf52840_cycles`: control and log execute the same 8000-iteration spin per Job).

## Steps

| Step | Result | Detail |
|---|---|---|
| target run | pass | RSK-OK after 13.9 s (operating duration 2 s) |
| Jobs recorded | pass | control 200 Jobs, log 49 Jobs (at least 150 and 40 expected over 2 s) |
| executions agree (R18.1: the preempted Job is charged its own cycles only) | pass | control mean 77984 cycles (1.219 ms), log mean 84990 cycles (1.328 ms): difference 7006 cycles (8.98 %) against 10 % |
| attribution overhead (informative: the preempted Job's excess, the Kernel entries' cycles outside the charge points) | pass | 7006 cycles (0.109 ms) per log Job over its 49 Jobs, interrupted by 157 Kernel entries: 2187 cycles per entry, exported as Δ_entry (R13.6) |
| executions tight (every Job of a Task within a narrow band) | pass | control min 75501 max 86558, log min 82055 max 93855 cycles |
| log preempted (its response times exceed its executions) | pass | log's largest response 151842 ticks (607368 cycles) against its largest execution 93855 cycles; control's largest response 42666 ticks |

## The Kernel's record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 199 | 5840 / 91.2 | 3588 | 2^12:171 2^13:28 |
| 2 | 99 | 5360 / 83.8 | 3404 | 2^12:97 2^13:2 |
| 3 | 49 | 4788 / 74.8 | 3207 | 2^12:48 2^13:1 |
| 5 | 79 | 5840 / 91.2 | 3689 | 2^12:67 2^13:12 |
| 6 | 19 | 5840 / 91.2 | 3944 | 2^12:17 2^13:2 |

Releases recorded: 445; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 200 | 2.667 | 0 | 0 | 0 |
| 2 | 99 | 7.795 | 0 | 0 | 0 |
| 3 | 49 | 9.490 | 0 | 0 | 0 |
| 4 | 132 | 7.899 | 133 | 2191 | 1983 |
| 5 | 80 | 8.177 | 0 | 0 | 0 |
| 6 | 20 | 2.196 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 200 | 86558 / 1.352 (min 75501, mean 77984) | 0 above the Budget; 2^15:200 |
| Task 2 entry | 99 | 408935 / 6.390 (min 401546, mean 402526) | 0 above the Budget; 2^15:99 |
| Task 3 entry | 49 | 93855 / 1.466 (min 82055, mean 84990) | 0 above the Budget; 2^15:49 |
| Task 4 entry | 132 | 13810 / 0.216 (min 3596, mean 5315) | 0 above the Budget; 2^12:76 2^13:54 2^14:2 |
| Task 5 entry | 80 | 20055 / 0.313 (min 7128, mean 8576) | 0 above the Budget; 2^13:55 2^14:23 2^15:2 |
| Task 6 entry | 20 | 8778 / 0.137 (min 7170, mean 7260) | 0 above the Budget; 2^13:19 2^14:1 |
| Task 2 on Resource 0 | 99 | 393000 / 6.141 | |
| Task 2 on Resource 1 | 198 | 7400 / 0.116 | |
| Task 5 on Resource 2 | 80 | 689 / 0.011 | |
| Task 6 on Resource 2 | 20 | 669 / 0.010 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 580 | 3070 / 47.97 | 2881 |
| timer | 692 | 3553 / 55.52 | 2968 |
| intake | 133 | 2326 / 36.34 | 2101 |
| lock | 397 | 457 / 7.14 | 455 |
| unlock | 397 | 1682 / 26.28 | 1513 |
| job_end | 580 | 1955 / 30.55 | 1665 |
| now | 39693 | 233 / 3.64 | 233 |
| dma | 1 | 744 / 11.62 | 744 |
| epilogue | 580 | 1274 / 19.91 | 720 |
| view | 781 | 327 / 5.11 | 298 |

Entries that interrupted an executing Job: Task 0: 127, Task 2: 292, Task 3: 157, Task 4: 60, Task 5: 30

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer, intake), 8174 cycles; Task 2: 4 (dispatch, timer, intake), 11048 cycles; Task 3: 6 (dispatch, timer, intake), 17498 cycles; Task 4: 3 (dispatch, timer), 8916 cycles; Task 5: 4 (dispatch, timer, intake), 11020 cycles; Task 6: none

The last recorded Releases (Task, nominal instant, lag):

- Task 5 at 1925.000 ms, 3716 cycles
- Task 0 at 1930.000 ms, 3800 cycles
- Task 0 at 1940.000 ms, 3176 cycles
- Task 2 at 1945.000 ms, 3184 cycles
- Task 0 at 1950.000 ms, 3888 cycles
- Task 5 at 1950.000 ms, 3888 cycles
- Task 0 at 1960.000 ms, 3192 cycles
- Task 2 at 1965.000 ms, 3148 cycles
- Task 0 at 1970.000 ms, 3388 cycles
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
     Finished in 8.75s
```
