# Task 9.2: measurement run, set doo-mit

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,set-env): sha256:0ea4558a512c0a8eaa18945def237f0012f147372aa224607efe399f4e42ef42, Generated_Config checksum 0x9586b3ab.
Scenario: nrf52840_measure, set doo-mit, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 1749 | 19315 / 301.8 | 450 | 0 | 0.379 | 2.000 | 1749 | 2533 | 0 |
| `therapy.sense_v` | 375 | 14533 / 227.1 | 450 | 0 | 0.306 | 3.000 | 375 | 2310 | 0 |
| `therapy.sense_a` | 375 | 14555 / 227.4 | 450 | 0 | 0.306 | 4.000 | 375 | 2309 | 0 |
| `therapy.control` | 15000 | 37968 / 593.2 | 5000 | 0 | 1.092 | 20.000 | 0 | 0 | 6085 |
| `comms.link` | 6000 | 36402 / 568.8 | 2000 | 0 | 1.518 | 50.000 | 0 | 0 | 3857 |
| `diag.history` | 3000 | 13602 / 212.5 | 2000 | 0 | 1.695 | 100.000 | 0 | 0 | 3857 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 26499 | 3070 / 48.0 |
| timer | 22878 | 3617 / 56.5 |
| intake | 2499 | 2626 / 41.0 |
| lock | 27250 | 463 / 7.2 |
| unlock | 27250 | 1951 / 30.5 |
| job_end | 26499 | 2098 / 32.8 |
| now | 25256 | 226 / 3.5 |
| dma | 83998 | 731 / 11.4 |
| epilogue | 26499 | 1218 / 19.0 |
| view | 26619 | 403 / 6.3 |
| send | 7147 | 2785 / 43.5 |
| recv | 40146 | 1162 / 18.2 |

Hold (L_kernel): 5212 cycles (81.4 µs) over 289421 holds.

Events: 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

Verdict of the run: **pass** (no Job above its Budget, no event but the end of the Operating_Duration and the attached debugger).
