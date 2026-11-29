# Task 9.2: measurement run, set vvi-90

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,set-vvi-90): sha256:081be55f607498f951babbbe63117e747dc55d215e8e7aa15eb1531503ba61a6, Generated_Config checksum 0xd5e71187.
Scenario: nrf52840_measure, set vvi-90, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 374 | 17731 / 277.0 | 450 | 0 | 0.354 | 3.000 | 374 | 2417 | 0 |
| `therapy.sense_v` | 375 | 20705 / 323.5 | 450 | 0 | 0.402 | 4.500 | 375 | 2310 | 0 |
| `therapy.sense_a` | 375 | 18179 / 284.0 | 450 | 0 | 0.362 | 6.000 | 375 | 2309 | 0 |
| `therapy.control` | 15000 | 34680 / 541.9 | 5000 | 0 | 1.080 | 20.000 | 0 | 0 | 5437 |
| `comms.link` | 6000 | 34486 / 538.8 | 2000 | 0 | 1.507 | 50.000 | 0 | 0 | 6649 |
| `diag.history` | 3000 | 11154 / 174.3 | 2000 | 0 | 1.683 | 100.000 | 0 | 0 | 3857 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 25124 | 3046 / 47.6 |
| timer | 21520 | 3617 / 56.5 |
| intake | 1124 | 2540 / 39.7 |
| lock | 28873 | 463 / 7.2 |
| unlock | 28873 | 1951 / 30.5 |
| job_end | 25124 | 2092 / 32.7 |
| now | 34757 | 226 / 3.5 |
| dma | 83998 | 731 / 11.4 |
| epilogue | 25124 | 1218 / 19.0 |
| view | 25142 | 403 / 6.3 |
| send | 6146 | 2785 / 43.5 |
| recv | 39146 | 1161 / 18.1 |

Hold (L_kernel): 5212 cycles (81.4 µs) over 294684 holds.

Events: 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

Verdict of the run: **pass** (no Job above its Budget, no event but the end of the Operating_Duration and the attached debugger).
