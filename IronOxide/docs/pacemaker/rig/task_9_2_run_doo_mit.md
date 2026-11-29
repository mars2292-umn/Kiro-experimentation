# Task 9.2: measurement run, set doo-mit

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,set-env): sha256:f5402f1a200ffcb055c380ed4cb1c84858cfbc357311ae635817aa70f2360910, Generated_Config checksum 0x008e236d.
Scenario: nrf52840_measure, set doo-mit, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 1749 | 19259 / 300.9 | 500 | 0 | 0.378 | 3.000 | 1749 | 2533 | 0 |
| `therapy.sense_v` | 375 | 18765 / 293.2 | 500 | 0 | 0.374 | 5.000 | 375 | 2525 | 0 |
| `therapy.sense_a` | 375 | 18119 / 283.1 | 500 | 0 | 0.361 | 7.000 | 375 | 2309 | 0 |
| `therapy.control` | 15000 | 34844 / 544.4 | 5000 | 0 | 1.097 | 20.000 | 0 | 0 | 6625 |
| `comms.link` | 6000 | 36394 / 568.7 | 2000 | 0 | 1.524 | 50.000 | 0 | 0 | 6821 |
| `diag.history` | 3000 | 14250 / 222.7 | 2000 | 0 | 1.700 | 100.000 | 0 | 0 | 6625 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 26499 | 3070 / 48.0 |
| timer | 22876 | 3737 / 58.4 |
| intake | 2499 | 2649 / 41.4 |
| lock | 27250 | 463 / 7.2 |
| unlock | 27250 | 1952 / 30.5 |
| job_end | 26499 | 2098 / 32.8 |
| now | 25256 | 226 / 3.5 |
| dma | 83998 | 731 / 11.4 |
| epilogue | 26499 | 1218 / 19.0 |
| view | 26789 | 403 / 6.3 |
| send | 7146 | 2785 / 43.5 |
| recv | 40145 | 1160 / 18.1 |

Hold (L_kernel): 5212 cycles (81.4 µs) over 289417 holds.

Events: 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

Verdict of the run: **pass** (no Job above its Budget, no event but the end of the Operating_Duration and the attached debugger).
