# Task 9.2: measurement run, set dddr-e4

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,set-env): sha256:d3c75f34cf2cdb8ed24ca64584ea39ad25611a1996f2fa2a59b999aa49356eb5, Generated_Config checksum 0x008e236d.
Scenario: nrf52840_measure, set dddr-e4, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 800 | 21687 / 338.9 | 500 | 0 | 0.619 | 3.000 | 800 | 2509 | 0 |
| `therapy.sense_v` | 375 | 20729 / 323.9 | 500 | 0 | 0.402 | 5.000 | 375 | 2310 | 0 |
| `therapy.sense_a` | 375 | 21547 / 336.7 | 500 | 0 | 0.415 | 7.000 | 375 | 2309 | 0 |
| `therapy.control` | 15000 | 43410 / 678.3 | 5000 | 0 | 1.131 | 20.000 | 0 | 0 | 6609 |
| `comms.link` | 6000 | 31024 / 484.8 | 2000 | 0 | 1.558 | 50.000 | 0 | 0 | 3857 |
| `diag.history` | 3000 | 11206 / 175.1 | 2000 | 0 | 1.734 | 100.000 | 0 | 0 | 3857 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 25550 | 3038 / 47.5 |
| timer | 21949 | 3617 / 56.5 |
| intake | 1550 | 2602 / 40.7 |
| lock | 27827 | 463 / 7.2 |
| unlock | 27827 | 1973 / 30.8 |
| job_end | 25550 | 2093 / 32.7 |
| now | 27572 | 226 / 3.5 |
| dma | 83998 | 731 / 11.4 |
| epilogue | 25550 | 1319 / 20.6 |
| view | 25560 | 403 / 6.3 |
| send | 5967 | 2785 / 43.5 |
| recv | 38964 | 1160 / 18.1 |

Hold (L_kernel): 5212 cycles (81.4 µs) over 286753 holds.

Events: 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

Verdict of the run: **pass** (no Job above its Budget, no event but the end of the Operating_Duration and the attached debugger).
