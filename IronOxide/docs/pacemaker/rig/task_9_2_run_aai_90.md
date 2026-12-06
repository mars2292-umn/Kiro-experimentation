# Task 9.2: measurement run, set aai-90

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,set-aai-90): sha256:65ac9973a9e53f8a1425c1c3e5a6a76e6feeefcfbeeee5050c64e380c8e804e0, Generated_Config checksum 0x008e236d.
Scenario: nrf52840_measure, set aai-90, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 374 | 18011 / 281.4 | 500 | 0 | 0.362 | 3.000 | 374 | 2352 | 0 |
| `therapy.sense_v` | 375 | 14918 / 233.1 | 500 | 0 | 0.370 | 5.000 | 375 | 2374 | 0 |
| `therapy.sense_a` | 375 | 18854 / 294.6 | 500 | 0 | 0.375 | 7.000 | 375 | 2367 | 0 |
| `therapy.control` | 15000 | 36439 / 569.4 | 5000 | 0 | 1.107 | 20.000 | 0 | 0 | 6155 |
| `comms.link` | 6000 | 35537 / 555.3 | 2000 | 0 | 1.566 | 50.000 | 0 | 0 | 5623 |
| `diag.history` | 3000 | 11874 / 185.5 | 2000 | 0 | 1.754 | 100.000 | 0 | 0 | 4971 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 25124 | 3163 / 49.4 |
| timer | 21521 | 3777 / 59.0 |
| intake | 1124 | 2497 / 39.0 |
| lock | 28873 | 529 / 8.3 |
| unlock | 28873 | 1988 / 31.1 |
| job_end | 25124 | 2197 / 34.3 |
| now | 34883 | 291 / 4.5 |
| dma | 95996 | 792 / 12.4 |
| epilogue | 25124 | 486 / 7.6 |
| view | 25124 | 409 / 6.4 |
| send | 6146 | 2833 / 44.3 |
| recv | 39146 | 1249 / 19.5 |

Hold (L_kernel): 5361 cycles (83.8 µs) over 306809 holds.

Events: 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

Verdict of the run: **pass** (no Job above its Budget, no event but the end of the Operating_Duration and the attached debugger).
