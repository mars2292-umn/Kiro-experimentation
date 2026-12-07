# Task 9.2: measurement run, set dddr-e4

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,set-env): sha256:de265154bfdcf8d3034d93991a32247422a7c6bf31d84dde3015f608cd86c2c5, Generated_Config checksum 0x008e236d.
Scenario: nrf52840_measure, set dddr-e4, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 798 | 22180 / 346.6 | 500 | 0 | 0.430 | 3.000 | 798 | 2577 | 0 |
| `therapy.sense_v` | 375 | 25561 / 399.4 | 500 | 0 | 0.483 | 5.000 | 375 | 2364 | 0 |
| `therapy.sense_a` | 375 | 23127 / 361.4 | 500 | 0 | 0.446 | 7.000 | 375 | 2378 | 0 |
| `therapy.control` | 15000 | 39867 / 622.9 | 5000 | 0 | 1.162 | 20.000 | 0 | 0 | 7377 |
| `comms.link` | 6000 | 39161 / 611.9 | 2000 | 0 | 1.619 | 50.000 | 0 | 0 | 7377 |
| `diag.history` | 3000 | 14335 / 224.0 | 2000 | 0 | 1.807 | 100.000 | 0 | 0 | 7377 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 25548 | 3202 / 50.0 |
| timer | 21939 | 3713 / 58.0 |
| intake | 1548 | 2669 / 41.7 |
| lock | 27785 | 520 / 8.1 |
| unlock | 27785 | 1968 / 30.8 |
| job_end | 25548 | 2187 / 34.2 |
| now | 27748 | 301 / 4.7 |
| dma | 95996 | 792 / 12.4 |
| epilogue | 25548 | 1383 / 21.6 |
| view | 25552 | 416 / 6.5 |
| send | 5980 | 2824 / 44.1 |
| recv | 38978 | 1216 / 19.0 |

Hold (L_kernel): 5289 cycles (82.6 µs) over 298854 holds.

Events: 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

Verdict of the run: **pass** (no Job above its Budget, no event but the end of the Operating_Duration and the attached debugger).
