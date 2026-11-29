# Task 9.2: measurement run, set ddd-90

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,set-env): sha256:060b50b5c26e1035c75f29adcec00c5005d02719ddad1ac50a82e982f371b1f3, Generated_Config checksum 0xd5e71187.
Scenario: nrf52840_measure, set ddd-90, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 750 | 19259 / 300.9 | 450 | 0 | 0.378 | 3.000 | 750 | 2294 | 0 |
| `therapy.sense_v` | 375 | 23041 / 360.0 | 450 | 0 | 0.597 | 4.500 | 375 | 2529 | 0 |
| `therapy.sense_a` | 375 | 18931 / 295.8 | 450 | 0 | 0.550 | 6.000 | 375 | 2588 | 0 |
| `therapy.control` | 15000 | 39924 / 623.8 | 5000 | 0 | 1.097 | 20.000 | 0 | 0 | 5029 |
| `comms.link` | 6000 | 36370 / 568.3 | 2000 | 0 | 1.526 | 50.000 | 0 | 0 | 3857 |
| `diag.history` | 3000 | 13506 / 211.0 | 2000 | 0 | 1.739 | 100.000 | 0 | 0 | 3857 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 25500 | 3122 / 48.8 |
| timer | 21935 | 3617 / 56.5 |
| intake | 1500 | 2708 / 42.3 |
| lock | 27002 | 463 / 7.2 |
| unlock | 27002 | 2042 / 31.9 |
| job_end | 25500 | 2133 / 33.3 |
| now | 23633 | 226 / 3.5 |
| dma | 83998 | 731 / 11.4 |
| epilogue | 25500 | 1319 / 20.6 |
| view | 25983 | 403 / 6.3 |
| send | 6895 | 2785 / 43.5 |
| recv | 39895 | 1161 / 18.1 |

Hold (L_kernel): 5212 cycles (81.4 µs) over 282859 holds.

Events: 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

Verdict of the run: **pass** (no Job above its Budget, no event but the end of the Operating_Duration and the attached debugger).
