# Task 9.8: injection run, set vvi-90

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,inject,set-vvi-90): sha256:cf0a40d222a2b1e6d2d780c2c852fc78904e177d4a4f4d59ee243e8638570761, Generated_Config checksum 0x9586b3ab.
Scenario: nrf52840_measure, set vvi-90, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 299 | 13651 / 213.3 | 450 | 0 | 0.290 | 2.000 | 299 | 2266 | 0 |
| `therapy.sense_v` | 375 | 18273 / 285.5 | 450 | 0 | 0.364 | 3.000 | 375 | 2310 | 0 |
| `therapy.sense_a` | 375 | 18043 / 281.9 | 450 | 0 | 0.360 | 4.000 | 375 | 2285 | 0 |
| `therapy.control` | 14850 | 35916 / 561.2 | 5000 | 0 | 1.106 | 20.000 | 0 | 0 | 5881 |
| `comms.link` | 6000 | 32096 / 501.5 | 2000 | 0 | 5.780 | 50.000 | 0 | 0 | 3857 |
| `diag.history` | 3000 | 10966 / 171.3 | 2000 | 0 | 5.954 | 100.000 | 0 | 0 | 3857 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 25049 | 2994 / 46.8 |
| timer | 21594 | 7751 / 121.1 |
| intake | 1049 | 2449 / 38.3 |
| lock | 28573 | 463 / 7.2 |
| unlock | 28573 | 1951 / 30.5 |
| job_end | 24899 | 2090 / 32.7 |
| now | 91149 | 226 / 3.5 |
| dma | 83998 | 731 / 11.4 |
| fault | 75 | 6544 / 102.2 |
| epilogue | 25049 | 441 / 6.9 |
| restart | 150 | 7751 / 121.1 |
| enforce | 75 | 7751 / 121.1 |
| view | 25049 | 403 / 6.3 |
| send | 6204 | 2762 / 43.2 |
| recv | 39000 | 1136 / 17.8 |

Hold (L_kernel): 9509 cycles (148.6 µs) over 350162 holds.

Events: 2 events mirrored (2 held, 0 of them the post-detach reboot's): overrun of Task 3: 1, debugger of Task none: 1; the trace froze at event 1 (overrun of Task 3 at 1005.107 ms)

The trace's last 48 entries before it froze:

```
# 48 entries; t_ms tag value
   950.298 svc       0x000009 number=9
   950.323 svc       0x000009 number=9
   950.352 svc       0x000006 number=6
   950.371 svc       0x000006 number=6
   950.393 svc       0x000006 number=6
   950.416 svc       0x000006 number=6
   950.434 svc       0x000006 number=6
   950.452 svc       0x000003 number=3
   950.492 epilogue  0x000028
   960.005 irq       0x000018 vector=24
   960.012 tick      0xea609b
   960.068 irq       0x000027 vector=39
   960.109 dispatch  0x013fe3 task=3 frame=0x13fe0
   960.130 svc       0x000009 number=9
   960.153 svc       0x000001 number=1
   960.293 svc       0x000002 number=2
   960.334 svc       0x000001 number=1
   960.354 svc       0x000002 number=2
   960.396 svc       0x000008 number=8
   960.448 svc       0x000001 number=1
   960.467 svc       0x000002 number=2
   960.543 svc       0x000003 number=3
   960.583 epilogue  0x000027
   980.005 irq       0x000018 vector=24
   980.012 tick      0xef429b
   980.068 irq       0x000027 vector=39
   980.109 dispatch  0x013fe3 task=3 frame=0x13fe0
   980.130 svc       0x000009 number=9
   980.153 svc       0x000001 number=1
   980.293 svc       0x000002 number=2
   980.370 svc       0x000003 number=3
   980.410 epilogue  0x000027
   994.842 irq       0x000018 vector=24
   994.849 tick      0xf2e1ee
  1000.005 irq       0x000018 vector=24
  1000.012 tick      0xf4249b
  1000.088 irq       0x000027 vector=39
  1000.129 dispatch  0x013fe3 task=3 frame=0x13fe0
  1000.146 irq       0x000018 vector=24
  1000.153 tick      0xf42d6d
  1000.210 svc       0x000009 number=9
  1000.233 svc       0x000001 number=1
  1000.374 svc       0x000002 number=2
  1005.027 irq       0x000018 vector=24
  1005.034 tick      0xf55e7b
  1005.102 irq       0x000018 vector=24
  1005.109 tick      0xf5632a
  1005.158 reinit    0x000000
```

Verdict of the run: **pass** (a fault, an enforcement and a restart entry each ran, and the cycle counter ran).
