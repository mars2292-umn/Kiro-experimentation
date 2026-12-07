# Task 9.2: measurement run, set doo-mit

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,set-env): sha256:4df7b0b71e537aaf36b994b0b983dab1c6991e1a59ab70369a24c7c13e07bd7f, Generated_Config checksum 0x008e236d.
Scenario: nrf52840_measure, set doo-mit, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 1749 | 20128 / 314.5 | 500 | 0 | 0.394 | 3.000 | 1749 | 2597 | 0 |
| `therapy.sense_v` | 375 | 14913 / 233.0 | 500 | 0 | 0.315 | 5.000 | 375 | 2364 | 0 |
| `therapy.sense_a` | 375 | 18719 / 292.5 | 500 | 0 | 0.374 | 7.000 | 375 | 2378 | 0 |
| `therapy.control` | 15000 | 36236 / 566.2 | 5000 | 0 | 1.128 | 20.000 | 0 | 0 | 6113 |
| `comms.link` | 6000 | 41021 / 641.0 | 2000 | 0 | 1.585 | 50.000 | 0 | 0 | 6113 |
| `diag.history` | 3000 | 15115 / 236.2 | 2000 | 0 | 1.772 | 100.000 | 0 | 0 | 6113 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 26499 | 3242 / 50.7 |
| timer | 22895 | 3713 / 58.0 |
| intake | 2499 | 2689 / 42.0 |
| lock | 27250 | 520 / 8.1 |
| unlock | 27250 | 1968 / 30.8 |
| job_end | 26499 | 2187 / 34.2 |
| now | 25256 | 301 / 4.7 |
| dma | 95996 | 792 / 12.4 |
| epilogue | 26499 | 1278 / 20.0 |
| view | 26623 | 416 / 6.5 |
| send | 7148 | 2827 / 44.2 |
| recv | 40147 | 1218 / 19.0 |

Hold (L_kernel): 5285 cycles (82.6 µs) over 301438 holds.

Events: 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

Verdict of the run: **pass** (no Job above its Budget, no event but the end of the Operating_Duration and the attached debugger).
