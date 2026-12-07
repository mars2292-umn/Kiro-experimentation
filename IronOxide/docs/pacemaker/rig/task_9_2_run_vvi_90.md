# Task 9.2: measurement run, set vvi-90

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,set-vvi-90): sha256:6781b7e24188c07deca66b2a6641071b3fc0f504879a93a8f13d419b89dc31f0, Generated_Config checksum 0x008e236d.
Scenario: nrf52840_measure, set vvi-90, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 375 | 14592 / 228.0 | 500 | 0 | 0.356 | 3.000 | 375 | 2625 | 0 |
| `therapy.sense_v` | 375 | 19401 / 303.1 | 500 | 0 | 0.544 | 5.000 | 375 | 2637 | 0 |
| `therapy.sense_a` | 375 | 15255 / 238.4 | 500 | 0 | 0.497 | 7.000 | 375 | 2599 | 0 |
| `therapy.control` | 15000 | 40256 / 629.0 | 5000 | 0 | 1.109 | 20.000 | 0 | 0 | 7053 |
| `comms.link` | 6000 | 43324 / 676.9 | 2000 | 0 | 1.639 | 50.000 | 0 | 0 | 7053 |
| `diag.history` | 3000 | 14283 / 223.2 | 2000 | 0 | 1.864 | 100.000 | 0 | 0 | 7053 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 25125 | 3274 / 51.2 |
| timer | 21512 | 3713 / 58.0 |
| intake | 1125 | 2785 / 43.5 |
| lock | 28871 | 520 / 8.1 |
| unlock | 28871 | 2055 / 32.1 |
| job_end | 25125 | 2221 / 34.7 |
| now | 34757 | 301 / 4.7 |
| dma | 95996 | 792 / 12.4 |
| epilogue | 25125 | 1383 / 21.6 |
| view | 25695 | 416 / 6.5 |
| send | 6148 | 2824 / 44.1 |
| recv | 39148 | 1216 / 19.0 |

Hold (L_kernel): 5293 cycles (82.7 µs) over 306677 holds.

Events: 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

Verdict of the run: **pass** (no Job above its Budget, no event but the end of the Operating_Duration and the attached debugger).
