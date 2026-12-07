# Task 9.2: measurement run, set aai-90

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,set-aai-90): sha256:b45cd5cdbea06f1e58baac68254c6653ecad03dc6955aeea8df430f70e1733f5, Generated_Config checksum 0x008e236d.
Scenario: nrf52840_measure, set aai-90, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 375 | 18085 / 282.6 | 500 | 0 | 0.373 | 3.000 | 375 | 2577 | 0 |
| `therapy.sense_v` | 375 | 18685 / 292.0 | 500 | 0 | 0.373 | 5.000 | 375 | 2364 | 0 |
| `therapy.sense_a` | 375 | 21451 / 335.2 | 500 | 0 | 0.417 | 7.000 | 375 | 2378 | 0 |
| `therapy.control` | 15000 | 36508 / 570.4 | 5000 | 0 | 1.109 | 20.000 | 0 | 0 | 6165 |
| `comms.link` | 6000 | 40985 / 640.4 | 2000 | 0 | 1.566 | 50.000 | 0 | 0 | 6165 |
| `diag.history` | 3000 | 11763 / 183.8 | 2000 | 0 | 1.754 | 100.000 | 0 | 0 | 6165 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 25125 | 3202 / 50.0 |
| timer | 21520 | 3713 / 58.0 |
| intake | 1125 | 2725 / 42.6 |
| lock | 28871 | 520 / 8.1 |
| unlock | 28871 | 1968 / 30.8 |
| job_end | 25125 | 2187 / 34.2 |
| now | 34885 | 301 / 4.7 |
| dma | 95996 | 792 / 12.4 |
| epilogue | 25125 | 1278 / 20.0 |
| view | 25227 | 416 / 6.5 |
| send | 6147 | 2821 / 44.1 |
| recv | 39147 | 1216 / 19.0 |

Hold (L_kernel): 5285 cycles (82.6 µs) over 306811 holds.

Events: 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

Verdict of the run: **pass** (no Job above its Budget, no event but the end of the Operating_Duration and the attached debugger).
