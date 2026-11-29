# Task 9.8: injection run, set vvi-90

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,inject,set-vvi-90): sha256:a323fdc4d41d7616c7e90acef0c3177183448e86127b93c0844a9a69e8db1733, Generated_Config checksum 0x008e236d.
Scenario: nrf52840_measure, set vvi-90, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 299 | 17179 / 268.4 | 500 | 0 | 0.345 | 3.000 | 299 | 2262 | 0 |
| `therapy.sense_v` | 375 | 18281 / 285.6 | 500 | 0 | 0.364 | 5.000 | 375 | 2286 | 0 |
| `therapy.sense_a` | 375 | 14531 / 227.0 | 500 | 0 | 0.305 | 7.000 | 375 | 2289 | 0 |
| `therapy.control` | 14850 | 37108 / 579.8 | 5000 | 0 | 1.111 | 20.000 | 0 | 0 | 5685 |
| `comms.link` | 6000 | 32096 / 501.5 | 2000 | 0 | 5.779 | 50.000 | 0 | 0 | 3857 |
| `diag.history` | 3000 | 11006 / 172.0 | 2000 | 0 | 5.953 | 100.000 | 0 | 0 | 3857 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 25049 | 2974 / 46.5 |
| timer | 21597 | 7751 / 121.1 |
| intake | 1049 | 2425 / 37.9 |
| lock | 28423 | 463 / 7.2 |
| unlock | 28423 | 1951 / 30.5 |
| job_end | 24899 | 2093 / 32.7 |
| now | 90770 | 226 / 3.5 |
| dma | 83998 | 731 / 11.4 |
| fault | 75 | 6544 / 102.2 |
| epilogue | 25049 | 441 / 6.9 |
| restart | 150 | 7751 / 121.1 |
| enforce | 75 | 7751 / 121.1 |
| view | 25049 | 403 / 6.3 |
| send | 6204 | 2762 / 43.2 |
| recv | 39000 | 1137 / 17.8 |

Hold (L_kernel): 9509 cycles (148.6 µs) over 349486 holds.

Events: 2 events mirrored (2 held, 0 of them the post-detach reboot's): overrun of Task 3: 1, debugger of Task none: 1; the trace froze at event 1 (overrun of Task 3 at 1005.106 ms)

The trace's last 48 entries before it froze:

```
# 48 entries; t_ms tag value
   950.274 svc       0x000006 number=6
   950.299 svc       0x000009 number=9
   950.324 svc       0x000009 number=9
   950.353 svc       0x000006 number=6
   950.371 svc       0x000006 number=6
   950.393 svc       0x000006 number=6
   950.416 svc       0x000006 number=6
   950.434 svc       0x000006 number=6
   950.453 svc       0x000003 number=3
   950.494 epilogue  0x000028
   960.005 irq       0x000018 vector=24
   960.012 tick      0xea609b
   960.069 irq       0x000027 vector=39
   960.110 dispatch  0x013fe3 task=3 frame=0x13fe0
   960.133 svc       0x000009 number=9
   960.156 svc       0x000001 number=1
   960.300 svc       0x000002 number=2
   960.341 svc       0x000001 number=1
   960.361 svc       0x000002 number=2
   960.439 svc       0x000003 number=3
   960.480 epilogue  0x000027
   980.005 irq       0x000018 vector=24
   980.012 tick      0xef429b
   980.069 irq       0x000027 vector=39
   980.110 dispatch  0x013fe3 task=3 frame=0x13fe0
   980.133 svc       0x000009 number=9
   980.156 svc       0x000001 number=1
   980.300 svc       0x000002 number=2
   980.341 svc       0x000001 number=1
   980.361 svc       0x000002 number=2
   980.439 svc       0x000003 number=3
   980.480 epilogue  0x000027
  1000.005 irq       0x000018 vector=24
  1000.012 tick      0xf4249b
  1000.088 irq       0x000027 vector=39
  1000.129 dispatch  0x013fe3 task=3 frame=0x13fe0
  1000.146 irq       0x000018 vector=24
  1000.153 tick      0xf42d6d
  1000.212 svc       0x000009 number=9
  1000.235 svc       0x000001 number=1
  1000.379 svc       0x000002 number=2
  1000.421 svc       0x000001 number=1
  1000.442 svc       0x000002 number=2
  1005.026 irq       0x000018 vector=24
  1005.033 tick      0xf55e6c
  1005.101 irq       0x000018 vector=24
  1005.108 tick      0xf5631b
  1005.157 reinit    0x000000
```

Verdict of the run: **pass** (a fault, an enforcement and a restart entry each ran, and the cycle counter ran).
