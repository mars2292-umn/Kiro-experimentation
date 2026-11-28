# Task 9.2: measurement run, set aai-90

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,set-aai-90): sha256:4771296e7b4ae14a3618c17b0f2a1fa8f22b561a53aebd5684282cd9190d1454, Generated_Config checksum 0x9586b3ab.
Scenario: nrf52840_measure, set aai-90, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 374 | 17363 / 271.3 | 450 | 0 | 0.349 | 2.000 | 374 | 2290 | 0 |
| `therapy.sense_v` | 375 | 18181 / 284.1 | 450 | 0 | 0.363 | 3.000 | 375 | 2310 | 0 |
| `therapy.sense_a` | 375 | 18447 / 288.2 | 450 | 0 | 0.367 | 4.000 | 375 | 2309 | 0 |
| `therapy.control` | 15000 | 34700 / 542.2 | 5000 | 0 | 1.074 | 20.000 | 0 | 0 | 5361 |
| `comms.link` | 6000 | 31016 / 484.6 | 2000 | 0 | 1.501 | 50.000 | 0 | 0 | 3857 |
| `diag.history` | 3000 | 14426 / 225.4 | 2000 | 0 | 1.678 | 100.000 | 0 | 0 | 3857 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 25124 | 2994 / 46.8 |
| timer | 21520 | 3617 / 56.5 |
| intake | 1124 | 2445 / 38.2 |
| lock | 28873 | 463 / 7.2 |
| unlock | 28873 | 1951 / 30.5 |
| job_end | 25124 | 2093 / 32.7 |
| now | 34883 | 226 / 3.5 |
| dma | 83998 | 731 / 11.4 |
| epilogue | 25124 | 441 / 6.9 |
| view | 25124 | 403 / 6.3 |
| send | 6146 | 2785 / 43.5 |
| recv | 39146 | 1162 / 18.2 |

Hold (L_kernel): 5212 cycles (81.4 µs) over 294810 holds.

Events: 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

Verdict of the run: **pass** (no Job above its Budget, no event but the end of the Operating_Duration and the attached debugger).
