# Task 9.2: measurement run, set dddr-e4

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,set-env): sha256:23f2d0d9f0a9a2757b30c968195551e413ac22faa0dc3862cc6ff6a5e1b96f12, Generated_Config checksum 0x9586b3ab.
Scenario: nrf52840_measure, set dddr-e4, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 802 | 17735 / 277.1 | 450 | 0 | 0.354 | 2.000 | 802 | 2509 | 0 |
| `therapy.sense_v` | 375 | 20733 / 324.0 | 450 | 0 | 0.447 | 3.000 | 375 | 2310 | 0 |
| `therapy.sense_a` | 375 | 18035 / 281.8 | 450 | 0 | 0.365 | 4.000 | 375 | 2309 | 0 |
| `therapy.control` | 15000 | 36388 / 568.6 | 5000 | 0 | 1.126 | 20.000 | 0 | 0 | 6769 |
| `comms.link` | 6000 | 31016 / 484.6 | 2000 | 0 | 1.553 | 50.000 | 0 | 0 | 3857 |
| `diag.history` | 3000 | 11202 / 175.0 | 2000 | 0 | 1.729 | 100.000 | 0 | 0 | 3857 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 25552 | 3038 / 47.5 |
| timer | 21947 | 3617 / 56.5 |
| intake | 1552 | 2632 / 41.1 |
| lock | 27816 | 463 / 7.2 |
| unlock | 27816 | 1952 / 30.5 |
| job_end | 25552 | 2093 / 32.7 |
| now | 27579 | 226 / 3.5 |
| dma | 83998 | 731 / 11.4 |
| epilogue | 25552 | 1317 / 20.6 |
| view | 25553 | 403 / 6.3 |
| send | 5971 | 2785 / 43.5 |
| recv | 38968 | 1162 / 18.2 |

Hold (L_kernel): 5212 cycles (81.4 µs) over 286750 holds.

Events: 3 events mirrored (3 held, 0 of them the post-detach reboot's): operating_end of Task none: 1, safe_state of Task none: 1, debugger of Task none: 1; the trace never froze during the run

Verdict of the run: **pass** (no Job above its Budget, no event but the end of the Operating_Duration and the attached debugger).
