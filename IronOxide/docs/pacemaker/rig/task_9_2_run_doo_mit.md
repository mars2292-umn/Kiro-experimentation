# Task 9.2: measurement run, set doo-mit

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,set-env): sha256:0a3656d664c4405fd76a91ede180b674b0fa3b13751f554a90af670db19b4259, Generated_Config checksum 0x008e236d.
Scenario: nrf52840_measure, set doo-mit, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 1749 | 16680 / 260.6 | 500 | 0 | 0.391 | 3.000 | 1749 | 2603 | 0 |
| `therapy.sense_v` | 375 | 18466 / 288.5 | 500 | 0 | 0.366 | 5.000 | 375 | 2370 | 0 |
| `therapy.sense_a` | 375 | 18594 / 290.5 | 500 | 0 | 0.371 | 7.000 | 375 | 2367 | 0 |
| `therapy.control` | 15000 | 36379 / 568.4 | 5000 | 0 | 1.126 | 20.000 | 0 | 0 | 5123 |
| `comms.link` | 6000 | 41194 / 643.7 | 2000 | 0 | 1.585 | 50.000 | 0 | 0 | 5331 |
| `diag.history` | 3000 | 14986 / 234.2 | 2000 | 0 | 1.773 | 100.000 | 0 | 0 | 4527 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 26499 | 3267 / 51.0 |
| timer | 22895 | 3777 / 59.0 |
| intake | 2499 | 2696 / 42.1 |
| lock | 27250 | 529 / 8.3 |
| unlock | 27250 | 1989 / 31.1 |
| job_end | 26499 | 2202 / 34.4 |
| now | 25256 | 291 / 4.5 |
| dma | 95996 | 792 / 12.4 |
| epilogue | 26499 | 1271 / 19.9 |
| view | 26623 | 409 / 6.4 |
| send | 7147 | 2834 / 44.3 |
| recv | 40146 | 1249 / 19.5 |

Hold (L_kernel): 5361 cycles (83.8 µs) over 301436 holds.

Events: 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

Verdict of the run: **pass** (no Job above its Budget, no event but the end of the Operating_Duration and the attached debugger).
