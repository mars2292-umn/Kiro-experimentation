# HIL cycle attribution: the Budget accounting against the DWT (task 7.5, R18.1, ASM-06)

Verdict: **pass**

Target 1366:1060:001050217737; binary sha256:b4c7e84e111a62c8f35eb5bf2dc64dd3789bd96768c3ef2cd9e52351b07c5ecd (the cycle configuration `nrf52840_cycles_fpu`: control and filter (the FPU Task) execute the same 24000-iteration placement-independent spin per Job).

## Steps

| Step | Result | Detail |
|---|---|---|
| target run | pass | RSK-OK after 12.7 s (operating duration 2 s) |
| Jobs recorded | pass | control 200 Jobs, log 49 Jobs (at least 150 and 40 expected over 2 s) |
| executions agree (R18.1: the preempted Job is charged its own cycles only) | pass | less the entries that interrupted a Job and switched nothing: control mean 75862 cycles (1.185 ms), filter mean 80668 cycles (1.260 ms): difference 4806 cycles (6.34 %) against 15 %; as charged: control 76174, filter 84673 cycles (11.16 %) |
| attribution overhead (informative: the preempted Job's excess, the Kernel entries' cycles outside the charge points) | pass | 8499 cycles (0.133 ms) per log Job over its 49 Jobs, interrupted by 130 Kernel entries: 3204 cycles per entry, exported as Δ_entry (R13.6) |
| executions tight (every Job of a Task within a narrow band) | pass | control min 75602 max 79694, log min 82728 max 89230 cycles |
| log preempted (its response times exceed its executions) | pass | log's largest response 146830 ticks (587320 cycles) against its largest execution 89230 cycles; control's largest response 40976 ticks |

## The Kernel's record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 199 | 4584 / 71.6 | 3555 | 2^12:184 2^13:15 |
| 2 | 99 | 3796 / 59.3 | 3508 | 2^12:99 |
| 3 | 49 | 3876 / 60.6 | 3608 | 2^12:49 |
| 5 | 49 | 3876 / 60.6 | 3608 | 2^12:49 |
| 6 | 19 | 3824 / 59.8 | 3591 | 2^12:19 |

Releases recorded: 415; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 200 | 2.561 | 0 | 0 | 0 |
| 2 | 99 | 7.692 | 0 | 0 | 0 |
| 3 | 49 | 10.418 | 0 | 0 | 0 |
| 4 | 109 | 6.928 | 110 | 2221 | 2042 |
| 5 | 49 | 9.177 | 0 | 0 | 0 |
| 6 | 20 | 1.968 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 200 | 79694 / 1.245 (min 75602, mean 76174) | 0 above the Budget; 2^15:200 |
| Task 2 entry | 99 | 406659 / 6.354 (min 402185, mean 402743) | 0 above the Budget; 2^15:99 |
| Task 3 entry | 49 | 81273 / 1.270 (min 75692, mean 76275) | 0 above the Budget; 2^15:49 |
| Task 4 entry | 109 | 3955 / 0.062 (min 3713, mean 3782) | 0 above the Budget; 2^12:109 |
| Task 5 entry | 49 | 89230 / 1.394 (min 82728, mean 84673) | 0 above the Budget; 2^15:49 |
| Task 6 entry | 20 | 9090 / 0.142 (min 7418, mean 7526) | 0 above the Budget; 2^13:19 2^14:1 |
| Task 2 on Resource 0 | 99 | 389823 / 6.091 | |
| Task 2 on Resource 1 | 198 | 4433 / 0.069 | |
| Task 6 on Resource 2 | 20 | 664 / 0.010 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 526 | 3248 / 50.75 | 3064 |
| timer | 474 | 3409 / 53.27 | 3110 |
| intake | 110 | 2357 / 36.83 | 2186 |
| lock | 317 | 513 / 8.02 | 512 |
| unlock | 317 | 1839 / 28.73 | 1621 |
| job_end | 526 | 1994 / 31.16 | 1736 |
| now | 36583 | 294 / 4.59 | 291 |
| dma | 1 | 780 / 12.19 | 780 |
| epilogue | 526 | 1337 / 20.89 | 766 |
| view | 700 | 329 / 5.14 | 296 |

Entries that interrupted an executing Job: Task 0: 24, Task 2: 270, Task 3: 10, Task 5: 130

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 1 (timer), 3017 cycles; Task 2: 3 (dispatch, timer), 9290 cycles; Task 3: 2 (dispatch, intake), 5461 cycles; Task 4: none; Task 5: 4 (dispatch, timer), 12826 cycles; Task 6: none

The last recorded Releases (Task, nominal instant, lag):

- Task 3 at 1924.000 ms, 3572 cycles
- Task 5 at 1924.000 ms, 3572 cycles
- Task 2 at 1925.000 ms, 3720 cycles
- Task 0 at 1930.000 ms, 4584 cycles
- Task 0 at 1940.000 ms, 3272 cycles
- Task 2 at 1945.000 ms, 3276 cycles
- Task 0 at 1950.000 ms, 3488 cycles
- Task 0 at 1960.000 ms, 3276 cycles
- Task 2 at 1965.000 ms, 3308 cycles
- Task 0 at 1970.000 ms, 3620 cycles
- Task 0 at 1980.000 ms, 3236 cycles
- Task 0 at 1990.000 ms, 3176 cycles


## Commands

    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/cycles-fpu/thumbv7em-none-eabihf/release/p1-demo

## Target console

```

RSK-SAFE-STATE
control=200
sensor=99
log=49
pulse=109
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
     Finished in 8.06s
```
