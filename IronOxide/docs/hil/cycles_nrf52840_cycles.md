# HIL cycle attribution: the Budget accounting against the DWT (task 7.5, R18.1, ASM-06)

Verdict: **pass**

Target 1366:1060:001050217737; binary sha256:5c88fc078c62688db4e959be9137ed7bd0ddec00532aa8d6f862937a65970c9b (the cycle configuration `nrf52840_cycles`: control and log execute the same 24000-iteration placement-independent spin per Job).

## Steps

| Step | Result | Detail |
|---|---|---|
| target run | pass | RSK-OK after 12.6 s (operating duration 2 s) |
| Jobs recorded | pass | control 200 Jobs, log 49 Jobs (at least 150 and 40 expected over 2 s) |
| executions agree (R18.1: the preempted Job is charged its own cycles only) | pass | less the entries that interrupted a Job and switched nothing: control mean 75911 cycles (1.186 ms), log mean 81654 cycles (1.276 ms): difference 5743 cycles (7.57 %) against 10 %; as charged: control 76333, log 85201 cycles (11.62 %) |
| attribution overhead (informative: the preempted Job's excess, the Kernel entries' cycles outside the charge points) | pass | 8869 cycles (0.139 ms) per log Job over its 49 Jobs, interrupted by 150 Kernel entries: 2897 cycles per entry, exported as Δ_entry (R13.6) |
| executions tight (every Job of a Task within a narrow band) | pass | control min 75630 max 79957, log min 82514 max 91012 cycles |
| log preempted (its response times exceed its executions) | pass | log's largest response 149777 ticks (599108 cycles) against its largest execution 91012 cycles; control's largest response 41179 ticks |

## The Kernel's record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 199 | 4764 / 74.4 | 3757 | 2^12:139 2^13:60 |
| 2 | 99 | 3988 / 62.3 | 3511 | 2^12:99 |
| 3 | 49 | 3360 / 52.5 | 3297 | 2^12:49 |
| 5 | 79 | 4764 / 74.4 | 3806 | 2^12:66 2^13:13 |
| 6 | 19 | 3936 / 61.5 | 3871 | 2^12:19 |

Releases recorded: 445; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 200 | 2.574 | 0 | 0 | 0 |
| 2 | 99 | 7.710 | 0 | 0 | 0 |
| 3 | 49 | 9.361 | 0 | 0 | 0 |
| 4 | 110 | 6.406 | 111 | 2225 | 2049 |
| 5 | 80 | 8.042 | 0 | 0 | 0 |
| 6 | 20 | 2.155 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 200 | 79957 / 1.249 (min 75630, mean 76333) | 0 above the Budget; 2^15:200 |
| Task 2 entry | 99 | 406795 / 6.356 (min 402185, mean 402742) | 0 above the Budget; 2^15:99 |
| Task 3 entry | 49 | 91012 / 1.422 (min 82514, mean 85201) | 0 above the Budget; 2^15:49 |
| Task 4 entry | 110 | 4168 / 0.065 (min 3725, mean 3788) | 0 above the Budget; 2^12:109 2^13:1 |
| Task 5 entry | 80 | 11682 / 0.183 (min 7406, mean 7701) | 0 above the Budget; 2^13:76 2^14:4 |
| Task 6 entry | 20 | 9086 / 0.142 (min 7418, mean 7529) | 0 above the Budget; 2^13:19 2^14:1 |
| Task 2 on Resource 0 | 99 | 389923 / 6.093 | |
| Task 2 on Resource 1 | 198 | 658 / 0.010 | |
| Task 5 on Resource 2 | 80 | 4716 / 0.074 | |
| Task 6 on Resource 2 | 20 | 664 / 0.010 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 558 | 3228 / 50.44 | 3061 |
| timer | 494 | 3689 / 57.64 | 3103 |
| intake | 111 | 2361 / 36.89 | 2190 |
| lock | 397 | 513 / 8.02 | 511 |
| unlock | 397 | 1839 / 28.73 | 1595 |
| job_end | 558 | 2076 / 32.44 | 1737 |
| now | 36583 | 294 / 4.59 | 291 |
| dma | 1 | 777 / 12.14 | 777 |
| epilogue | 558 | 1339 / 20.92 | 785 |
| view | 753 | 329 / 5.14 | 300 |

Entries that interrupted an executing Job: Task 0: 34, Task 2: 270, Task 3: 150, Task 5: 4

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 1 (timer), 3121 cycles; Task 2: 5 (dispatch, timer, intake), 14712 cycles; Task 3: 5 (dispatch, timer, intake), 15342 cycles; Task 4: none; Task 5: 1 (timer), 3045 cycles; Task 6: none

The last recorded Releases (Task, nominal instant, lag):

- Task 5 at 1925.000 ms, 3908 cycles
- Task 0 at 1930.000 ms, 3976 cycles
- Task 0 at 1940.000 ms, 3352 cycles
- Task 2 at 1945.000 ms, 3268 cycles
- Task 0 at 1950.000 ms, 3864 cycles
- Task 5 at 1950.000 ms, 3864 cycles
- Task 0 at 1960.000 ms, 3276 cycles
- Task 2 at 1965.000 ms, 3248 cycles
- Task 0 at 1970.000 ms, 3516 cycles
- Task 5 at 1975.000 ms, 3332 cycles
- Task 0 at 1980.000 ms, 3248 cycles
- Task 0 at 1990.000 ms, 3228 cycles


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
     Finished in 8.07s
```
