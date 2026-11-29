# Task 9.2: measurement run, set vvi-90

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,set-vvi-90): sha256:1738843a26e4f3f7d64dfe4814cf8ba8b23709ef0c7d9258ad05f7b0a5354b1c, Generated_Config checksum 0x008e236d.
Scenario: nrf52840_measure, set vvi-90, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 374 | 13727 / 214.5 | 500 | 0 | 0.363 | 3.000 | 374 | 2509 | 0 |
| `therapy.sense_v` | 375 | 21341 / 333.5 | 500 | 0 | 0.521 | 5.000 | 375 | 2529 | 0 |
| `therapy.sense_a` | 375 | 18827 / 294.2 | 500 | 0 | 0.482 | 7.000 | 375 | 2532 | 0 |
| `therapy.control` | 15000 | 41138 / 642.8 | 5000 | 0 | 1.080 | 20.000 | 0 | 0 | 6913 |
| `comms.link` | 6000 | 30960 / 483.8 | 2000 | 0 | 1.507 | 50.000 | 0 | 0 | 3857 |
| `diag.history` | 3000 | 13610 / 212.7 | 2000 | 0 | 1.683 | 100.000 | 0 | 0 | 3857 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 25124 | 3062 / 47.8 |
| timer | 21526 | 3617 / 56.5 |
| intake | 1124 | 2653 / 41.5 |
| lock | 28873 | 463 / 7.2 |
| unlock | 28873 | 1994 / 31.2 |
| job_end | 25124 | 2092 / 32.7 |
| now | 34757 | 226 / 3.5 |
| dma | 83998 | 731 / 11.4 |
| epilogue | 25124 | 1319 / 20.6 |
| view | 25561 | 403 / 6.3 |
| send | 6148 | 2785 / 43.5 |
| recv | 39148 | 1161 / 18.1 |

Hold (L_kernel): 5212 cycles (81.4 µs) over 294694 holds.

Events: 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

Verdict of the run: **pass** (no Job above its Budget, no event but the end of the Operating_Duration and the attached debugger).
