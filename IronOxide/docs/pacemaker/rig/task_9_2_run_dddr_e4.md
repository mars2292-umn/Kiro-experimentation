# Task 9.2: measurement run, set dddr-e4

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,set-env): sha256:dc34952f0c04d20c1b71adec51173062ac2d5e71e8a474afe38ff4cb366428ff, Generated_Config checksum 0x008e236d.
Scenario: nrf52840_measure, set dddr-e4, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 798 | 18176 / 284.0 | 500 | 0 | 0.551 | 3.000 | 798 | 2631 | 0 |
| `therapy.sense_v` | 375 | 21330 / 333.3 | 500 | 0 | 0.414 | 5.000 | 375 | 2366 | 0 |
| `therapy.sense_a` | 375 | 18766 / 293.2 | 500 | 0 | 0.375 | 7.000 | 375 | 2367 | 0 |
| `therapy.control` | 15000 | 38979 / 609.0 | 5000 | 0 | 1.160 | 20.000 | 0 | 0 | 5763 |
| `comms.link` | 6000 | 39506 / 617.3 | 2000 | 0 | 1.619 | 50.000 | 0 | 0 | 5643 |
| `diag.history` | 3000 | 14386 / 224.8 | 2000 | 0 | 1.807 | 100.000 | 0 | 0 | 5643 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 25548 | 3267 / 51.0 |
| timer | 21943 | 3701 / 57.8 |
| intake | 1548 | 2724 / 42.6 |
| lock | 27845 | 529 / 8.3 |
| unlock | 27845 | 2057 / 32.1 |
| job_end | 25548 | 2222 / 34.7 |
| now | 27567 | 291 / 4.5 |
| dma | 95996 | 792 / 12.4 |
| epilogue | 25548 | 1372 / 21.4 |
| view | 25571 | 409 / 6.4 |
| send | 5961 | 2833 / 44.3 |
| recv | 38958 | 1251 / 19.5 |

Hold (L_kernel): 5293 cycles (82.7 µs) over 298758 holds.

Events: 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

Verdict of the run: **pass** (no Job above its Budget, no event but the end of the Operating_Duration and the attached debugger).
