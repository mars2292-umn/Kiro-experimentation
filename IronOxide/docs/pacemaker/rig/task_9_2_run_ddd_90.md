# Task 9.2: measurement run, set ddd-90

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,set-env): sha256:fbe020339c278dec07c2abe80bac64c2e4f664fd4398c509b175060d2cb2ea5a, Generated_Config checksum 0x008e236d.
Scenario: nrf52840_measure, set ddd-90, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 750 | 20715 / 323.7 | 500 | 0 | 0.406 | 3.000 | 750 | 2352 | 0 |
| `therapy.sense_v` | 375 | 19938 / 311.5 | 500 | 0 | 0.392 | 5.000 | 375 | 2370 | 0 |
| `therapy.sense_a` | 375 | 18926 / 295.7 | 500 | 0 | 0.376 | 7.000 | 375 | 2367 | 0 |
| `therapy.control` | 15000 | 36455 / 569.6 | 5000 | 0 | 1.126 | 20.000 | 0 | 0 | 6937 |
| `comms.link` | 6000 | 35537 / 555.3 | 2000 | 0 | 1.586 | 50.000 | 0 | 0 | 4991 |
| `diag.history` | 3000 | 14738 / 230.3 | 2000 | 0 | 1.773 | 100.000 | 0 | 0 | 4339 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 25500 | 3163 / 49.4 |
| timer | 21897 | 3777 / 59.0 |
| intake | 1500 | 2492 / 38.9 |
| lock | 27000 | 529 / 8.3 |
| unlock | 27000 | 1989 / 31.1 |
| job_end | 25500 | 2197 / 34.3 |
| now | 23520 | 291 / 4.5 |
| dma | 95996 | 792 / 12.4 |
| epilogue | 25500 | 486 / 7.6 |
| view | 25500 | 409 / 6.4 |
| send | 6896 | 2833 / 44.3 |
| recv | 39895 | 1249 / 19.5 |

Hold (L_kernel): 5361 cycles (83.8 µs) over 294703 holds.

Events: 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

Verdict of the run: **pass** (no Job above its Budget, no event but the end of the Operating_Duration and the attached debugger).
