# Task 9.2: measurement run, set ddd-90

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,set-env): sha256:ddfbdde5053a145a3a7b080f9de1b47ca43a2dbdb9f48f98de1bf3ad8b6c5ad0, Generated_Config checksum 0x008e236d.
Scenario: nrf52840_measure, set ddd-90, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 751 | 19219 / 300.3 | 500 | 0 | 0.378 | 3.000 | 751 | 2294 | 0 |
| `therapy.sense_v` | 375 | 19097 / 298.4 | 500 | 0 | 0.377 | 5.000 | 375 | 2310 | 0 |
| `therapy.sense_a` | 375 | 18403 / 287.5 | 500 | 0 | 0.366 | 7.000 | 375 | 2309 | 0 |
| `therapy.control` | 15000 | 35208 / 550.1 | 5000 | 0 | 1.097 | 20.000 | 0 | 0 | 4765 |
| `comms.link` | 6000 | 30960 / 483.8 | 2000 | 0 | 1.524 | 50.000 | 0 | 0 | 3857 |
| `diag.history` | 3000 | 13422 / 209.7 | 2000 | 0 | 1.701 | 100.000 | 0 | 0 | 3857 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 25501 | 2994 / 46.8 |
| timer | 21896 | 3617 / 56.5 |
| intake | 1501 | 2449 / 38.3 |
| lock | 26997 | 463 / 7.2 |
| unlock | 26997 | 1952 / 30.5 |
| job_end | 25501 | 2093 / 32.7 |
| now | 23522 | 226 / 3.5 |
| dma | 83998 | 731 / 11.4 |
| epilogue | 25501 | 441 / 6.9 |
| view | 25501 | 403 / 6.3 |
| send | 6897 | 2785 / 43.5 |
| recv | 39897 | 1161 / 18.1 |

Hold (L_kernel): 5212 cycles (81.4 µs) over 282706 holds.

Events: 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

Verdict of the run: **pass** (no Job above its Budget, no event but the end of the Operating_Duration and the attached debugger).
