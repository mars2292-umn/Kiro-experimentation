# Task 9.2: measurement run, set ddd-90

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,set-env): sha256:c5deb4fd399084db8722f55034019838175e0de15037dd6608a15f6a1d6b628f, Generated_Config checksum 0x008e236d.
Scenario: nrf52840_measure, set ddd-90, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 750 | 20684 / 323.2 | 500 | 0 | 0.405 | 3.000 | 750 | 2352 | 0 |
| `therapy.sense_v` | 375 | 19957 / 311.8 | 500 | 0 | 0.393 | 5.000 | 375 | 2364 | 0 |
| `therapy.sense_a` | 375 | 18539 / 289.7 | 500 | 0 | 0.375 | 7.000 | 375 | 2378 | 0 |
| `therapy.control` | 15000 | 35904 / 561.0 | 5000 | 0 | 1.128 | 20.000 | 0 | 0 | 6897 |
| `comms.link` | 6000 | 37549 / 586.7 | 2000 | 0 | 1.585 | 50.000 | 0 | 0 | 5785 |
| `diag.history` | 3000 | 14607 / 228.2 | 2000 | 0 | 1.773 | 100.000 | 0 | 0 | 4989 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 25500 | 3150 / 49.2 |
| timer | 21896 | 3785 / 59.1 |
| intake | 1500 | 2562 / 40.0 |
| lock | 26999 | 520 / 8.1 |
| unlock | 26999 | 1968 / 30.8 |
| job_end | 25500 | 2187 / 34.2 |
| now | 23518 | 301 / 4.7 |
| dma | 95996 | 792 / 12.4 |
| epilogue | 25500 | 496 / 7.8 |
| view | 25500 | 416 / 6.5 |
| send | 6896 | 2823 / 44.1 |
| recv | 39896 | 1216 / 19.0 |

Hold (L_kernel): 5357 cycles (83.7 µs) over 294699 holds.

Events: 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

Verdict of the run: **pass** (no Job above its Budget, no event but the end of the Operating_Duration and the attached debugger).
