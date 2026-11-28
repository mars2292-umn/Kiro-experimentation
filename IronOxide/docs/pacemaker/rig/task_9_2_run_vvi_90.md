# Task 9.2: measurement run, set vvi-90

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,set-vvi-90): sha256:98c0bb1a534a46659ccb311ae4294f8ece0534956ead642204eacff01c771137, Generated_Config checksum 0x9586b3ab.
Scenario: nrf52840_measure, set vvi-90, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 374 | 17903 / 279.7 | 450 | 0 | 0.359 | 2.000 | 374 | 2509 | 0 |
| `therapy.sense_v` | 375 | 18329 / 286.4 | 450 | 0 | 0.365 | 3.000 | 375 | 2310 | 0 |
| `therapy.sense_a` | 375 | 18183 / 284.1 | 450 | 0 | 0.363 | 4.000 | 375 | 2313 | 0 |
| `therapy.control` | 15000 | 34752 / 543.0 | 5000 | 0 | 1.075 | 20.000 | 0 | 0 | 6625 |
| `comms.link` | 6000 | 31012 / 484.6 | 2000 | 0 | 1.501 | 50.000 | 0 | 0 | 3857 |
| `diag.history` | 3000 | 13610 / 212.7 | 2000 | 0 | 1.678 | 100.000 | 0 | 0 | 3857 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 25124 | 3038 / 47.5 |
| timer | 21519 | 3617 / 56.5 |
| intake | 1124 | 2602 / 40.7 |
| lock | 28873 | 463 / 7.2 |
| unlock | 28873 | 1951 / 30.5 |
| job_end | 25124 | 2093 / 32.7 |
| now | 34757 | 226 / 3.5 |
| dma | 83998 | 731 / 11.4 |
| epilogue | 25124 | 1317 / 20.6 |
| view | 25130 | 403 / 6.3 |
| send | 6147 | 2785 / 43.5 |
| recv | 39147 | 1162 / 18.2 |

Hold (L_kernel): 5212 cycles (81.4 µs) over 294685 holds.

Events: 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

Verdict of the run: **pass** (no Job above its Budget, no event but the end of the Operating_Duration and the attached debugger).
