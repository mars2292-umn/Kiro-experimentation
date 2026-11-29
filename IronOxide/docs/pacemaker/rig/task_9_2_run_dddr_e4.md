# Task 9.2: measurement run, set dddr-e4

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,set-env): sha256:04c7d0697be2f5abd245f182fb554d9836ad317be845af3c475927fe6cae9855, Generated_Config checksum 0xd5e71187.
Scenario: nrf52840_measure, set dddr-e4, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 799 | 20327 / 317.6 | 450 | 0 | 0.395 | 3.000 | 799 | 2417 | 0 |
| `therapy.sense_v` | 375 | 20729 / 323.9 | 450 | 0 | 0.402 | 4.500 | 375 | 2310 | 0 |
| `therapy.sense_a` | 375 | 18379 / 287.2 | 450 | 0 | 0.366 | 6.000 | 375 | 2313 | 0 |
| `therapy.control` | 15000 | 36796 / 574.9 | 5000 | 0 | 1.131 | 20.000 | 0 | 0 | 6353 |
| `comms.link` | 6000 | 34498 / 539.0 | 2000 | 0 | 1.558 | 50.000 | 0 | 0 | 3857 |
| `diag.history` | 3000 | 13446 / 210.1 | 2000 | 0 | 1.734 | 100.000 | 0 | 0 | 3857 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 25549 | 3098 / 48.4 |
| timer | 21944 | 3617 / 56.5 |
| intake | 1549 | 2540 / 39.7 |
| lock | 27495 | 463 / 7.2 |
| unlock | 27495 | 2033 / 31.8 |
| job_end | 25549 | 2114 / 33.0 |
| now | 27486 | 226 / 3.5 |
| dma | 83998 | 731 / 11.4 |
| epilogue | 25549 | 1316 / 20.6 |
| view | 25551 | 403 / 6.3 |
| send | 6075 | 2785 / 43.5 |
| recv | 39072 | 1160 / 18.1 |

Hold (L_kernel): 5212 cycles (81.4 µs) over 286211 holds.

Events: 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

Verdict of the run: **pass** (no Job above its Budget, no event but the end of the Operating_Duration and the attached debugger).
