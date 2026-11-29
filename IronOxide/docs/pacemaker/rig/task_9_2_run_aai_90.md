# Task 9.2: measurement run, set aai-90

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,set-aai-90): sha256:2fd0060d6332773cd0a267299fa60f16550cf221f177e4d20bda7c5d8dcb0d78, Generated_Config checksum 0xd5e71187.
Scenario: nrf52840_measure, set aai-90, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 375 | 13771 / 215.2 | 450 | 0 | 0.293 | 3.000 | 375 | 2294 | 0 |
| `therapy.sense_v` | 375 | 18753 / 293.0 | 450 | 0 | 0.377 | 4.500 | 375 | 2525 | 0 |
| `therapy.sense_a` | 375 | 20603 / 321.9 | 450 | 0 | 0.400 | 6.000 | 375 | 2309 | 0 |
| `therapy.control` | 15000 | 34688 / 542.0 | 5000 | 0 | 1.079 | 20.000 | 0 | 0 | 6649 |
| `comms.link` | 6000 | 36204 / 565.7 | 2000 | 0 | 1.506 | 50.000 | 0 | 0 | 6829 |
| `diag.history` | 3000 | 11110 / 173.6 | 2000 | 0 | 1.683 | 100.000 | 0 | 0 | 6649 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 25125 | 3058 / 47.8 |
| timer | 21501 | 3737 / 58.4 |
| intake | 1125 | 2649 / 41.4 |
| lock | 28874 | 463 / 7.2 |
| unlock | 28874 | 1951 / 30.5 |
| job_end | 25125 | 2093 / 32.7 |
| now | 34883 | 226 / 3.5 |
| dma | 83998 | 731 / 11.4 |
| epilogue | 25125 | 1216 / 19.0 |
| view | 25151 | 403 / 6.3 |
| send | 6146 | 2785 / 43.5 |
| recv | 39146 | 1161 / 18.1 |

Hold (L_kernel): 5212 cycles (81.4 µs) over 294796 holds.

Events: 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

Verdict of the run: **pass** (no Job above its Budget, no event but the end of the Operating_Duration and the attached debugger).
