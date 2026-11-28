# Task 9.2: measurement run, set ddd-90

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,set-env): sha256:6fa1511f09a1285f9706aafb928eaa48445ec74839d7e51353f975e53dc9cb39, Generated_Config checksum 0x9586b3ab.
Scenario: nrf52840_measure, set ddd-90, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 750 | 19219 / 300.3 | 450 | 0 | 0.377 | 2.000 | 750 | 2421 | 0 |
| `therapy.sense_v` | 375 | 19097 / 298.4 | 450 | 0 | 0.377 | 3.000 | 375 | 2310 | 0 |
| `therapy.sense_a` | 375 | 18411 / 287.7 | 450 | 0 | 0.366 | 4.000 | 375 | 2309 | 0 |
| `therapy.control` | 15000 | 34660 / 541.6 | 5000 | 0 | 1.092 | 20.000 | 0 | 0 | 5445 |
| `comms.link` | 6000 | 30960 / 483.8 | 2000 | 0 | 1.519 | 50.000 | 0 | 0 | 3857 |
| `diag.history` | 3000 | 14030 / 219.2 | 2000 | 0 | 1.695 | 100.000 | 0 | 0 | 3857 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 25500 | 3050 / 47.7 |
| timer | 21896 | 3617 / 56.5 |
| intake | 1500 | 2544 / 39.8 |
| lock | 27002 | 463 / 7.2 |
| unlock | 27002 | 1952 / 30.5 |
| job_end | 25500 | 2093 / 32.7 |
| now | 23635 | 226 / 3.5 |
| dma | 83998 | 731 / 11.4 |
| epilogue | 25500 | 1316 / 20.6 |
| view | 25507 | 403 / 6.3 |
| send | 6895 | 2785 / 43.5 |
| recv | 39894 | 1162 / 18.2 |

Hold (L_kernel): 5212 cycles (81.4 µs) over 282821 holds.

Events: 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

Verdict of the run: **pass** (no Job above its Budget, no event but the end of the Operating_Duration and the attached debugger).
