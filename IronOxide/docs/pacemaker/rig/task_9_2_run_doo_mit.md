# Task 9.2: measurement run, set doo-mit

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,set-env): sha256:5bf1f7214f14a4e9ba9c2cd3362ff247fc78216e6f24f7daf87db4dcd5109854, Generated_Config checksum 0xd5e71187.
Scenario: nrf52840_measure, set doo-mit, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 1749 | 19315 / 301.8 | 450 | 0 | 0.379 | 3.000 | 1749 | 2533 | 0 |
| `therapy.sense_v` | 375 | 18105 / 282.9 | 450 | 0 | 0.361 | 4.500 | 375 | 2310 | 0 |
| `therapy.sense_a` | 375 | 14543 / 227.2 | 450 | 0 | 0.306 | 6.000 | 375 | 2309 | 0 |
| `therapy.control` | 15000 | 35168 / 549.5 | 5000 | 0 | 1.097 | 20.000 | 0 | 0 | 5633 |
| `comms.link` | 6000 | 36398 / 568.7 | 2000 | 0 | 1.524 | 50.000 | 0 | 0 | 3857 |
| `diag.history` | 3000 | 14342 / 224.1 | 2000 | 0 | 1.700 | 100.000 | 0 | 0 | 3857 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 26499 | 3070 / 48.0 |
| timer | 22895 | 3617 / 56.5 |
| intake | 2499 | 2626 / 41.0 |
| lock | 27250 | 463 / 7.2 |
| unlock | 27250 | 1952 / 30.5 |
| job_end | 26499 | 2098 / 32.8 |
| now | 25256 | 226 / 3.5 |
| dma | 83998 | 731 / 11.4 |
| epilogue | 26499 | 1218 / 19.0 |
| view | 26618 | 403 / 6.3 |
| send | 7147 | 2785 / 43.5 |
| recv | 40146 | 1162 / 18.2 |

Hold (L_kernel): 5212 cycles (81.4 µs) over 289438 holds.

Events: 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

Verdict of the run: **pass** (no Job above its Budget, no event but the end of the Operating_Duration and the attached debugger).
