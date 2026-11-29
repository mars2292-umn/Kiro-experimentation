# Task 9.2: measurement run, set aai-90

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,set-aai-90): sha256:25c1d82e41f5a11ed105ab6c913aa3dc6564f4e3ed5f46da9f1b6617224c38ec, Generated_Config checksum 0x008e236d.
Scenario: nrf52840_measure, set aai-90, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 374 | 13771 / 215.2 | 500 | 0 | 0.293 | 3.000 | 374 | 2290 | 0 |
| `therapy.sense_v` | 375 | 18193 / 284.3 | 500 | 0 | 0.363 | 5.000 | 375 | 2314 | 0 |
| `therapy.sense_a` | 375 | 18443 / 288.2 | 500 | 0 | 0.367 | 7.000 | 375 | 2317 | 0 |
| `therapy.control` | 15000 | 35136 / 549.0 | 5000 | 0 | 1.079 | 20.000 | 0 | 0 | 5629 |
| `comms.link` | 6000 | 31020 / 484.7 | 2000 | 0 | 1.506 | 50.000 | 0 | 0 | 3857 |
| `diag.history` | 3000 | 11154 / 174.3 | 2000 | 0 | 1.683 | 100.000 | 0 | 0 | 3857 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 25124 | 2994 / 46.8 |
| timer | 21520 | 3617 / 56.5 |
| intake | 1124 | 2453 / 38.3 |
| lock | 28873 | 463 / 7.2 |
| unlock | 28873 | 1951 / 30.5 |
| job_end | 25124 | 2092 / 32.7 |
| now | 34883 | 226 / 3.5 |
| dma | 83998 | 731 / 11.4 |
| epilogue | 25124 | 441 / 6.9 |
| view | 25124 | 403 / 6.3 |
| send | 6146 | 2785 / 43.5 |
| recv | 39146 | 1161 / 18.1 |

Hold (L_kernel): 5212 cycles (81.4 µs) over 294810 holds.

Events: 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

Verdict of the run: **pass** (no Job above its Budget, no event but the end of the Operating_Duration and the attached debugger).
