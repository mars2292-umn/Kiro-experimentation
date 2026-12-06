# Task 9.2: measurement run, set vvi-90

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,set-vvi-90): sha256:7d847096ef8d79eb506920c8b98f097e817bdf727d0d8d7fb7e31ce9a42a957a, Generated_Config checksum 0x008e236d.
Scenario: nrf52840_measure, set vvi-90, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 374 | 17707 / 276.7 | 500 | 0 | 0.354 | 3.000 | 374 | 2352 | 0 |
| `therapy.sense_v` | 375 | 18910 / 295.5 | 500 | 0 | 0.376 | 5.000 | 375 | 2366 | 0 |
| `therapy.sense_a` | 375 | 14934 / 233.3 | 500 | 0 | 0.314 | 7.000 | 375 | 2367 | 0 |
| `therapy.control` | 15000 | 33235 / 519.3 | 5000 | 0 | 1.107 | 20.000 | 0 | 0 | 6127 |
| `comms.link` | 6000 | 35477 / 554.3 | 2000 | 0 | 1.567 | 50.000 | 0 | 0 | 5399 |
| `diag.history` | 3000 | 14374 / 224.6 | 2000 | 0 | 1.754 | 100.000 | 0 | 0 | 4595 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 25124 | 3163 / 49.4 |
| timer | 21521 | 3777 / 59.0 |
| intake | 1124 | 2492 / 38.9 |
| lock | 28873 | 529 / 8.3 |
| unlock | 28873 | 1989 / 31.1 |
| job_end | 25124 | 2197 / 34.3 |
| now | 34757 | 291 / 4.5 |
| dma | 95996 | 792 / 12.4 |
| epilogue | 25124 | 486 / 7.6 |
| view | 25124 | 409 / 6.4 |
| send | 6146 | 2831 / 44.2 |
| recv | 39146 | 1249 / 19.5 |

Hold (L_kernel): 5361 cycles (83.8 µs) over 306683 holds.

Events: 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

Verdict of the run: **pass** (no Job above its Budget, no event but the end of the Operating_Duration and the attached debugger).
