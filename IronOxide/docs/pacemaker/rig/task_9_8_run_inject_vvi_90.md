# Task 9.8: injection run, set vvi-90

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,inject,set-vvi-90): sha256:15e254422a6efe1f3c5f14bd7efbc82b717d4e7d4386dd86ce52c5edf8e9f1d8, Generated_Config checksum 0x008e236d.
Scenario: nrf52840_measure, set vvi-90, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 299 | 14099 / 220.3 | 500 | 0 | 0.350 | 3.000 | 299 | 2324 | 0 |
| `therapy.sense_v` | 375 | 17574 / 274.6 | 500 | 0 | 0.355 | 5.000 | 375 | 2346 | 0 |
| `therapy.sense_a` | 375 | 18538 / 289.7 | 500 | 0 | 0.370 | 7.000 | 375 | 2339 | 0 |
| `therapy.control` | 14850 | 37947 / 592.9 | 5000 | 0 | 1.142 | 20.000 | 0 | 0 | 6067 |
| `comms.link` | 6000 | 36737 / 574.0 | 2000 | 0 | 5.862 | 50.000 | 0 | 0 | 5843 |
| `diag.history` | 3000 | 14042 / 219.4 | 2000 | 0 | 6.047 | 100.000 | 0 | 0 | 5843 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 25049 | 3163 / 49.4 |
| timer | 21520 | 7890 / 123.3 |
| intake | 1049 | 2469 / 38.6 |
| lock | 28573 | 529 / 8.3 |
| unlock | 28573 | 1989 / 31.1 |
| job_end | 24899 | 2194 / 34.3 |
| now | 88378 | 291 / 4.5 |
| dma | 95996 | 792 / 12.4 |
| fault | 75 | 6620 / 103.4 |
| epilogue | 25049 | 486 / 7.6 |
| restart | 150 | 7890 / 123.3 |
| enforce | 75 | 7890 / 123.3 |
| view | 25049 | 409 / 6.4 |
| send | 6204 | 2809 / 43.9 |
| recv | 39001 | 1224 / 19.1 |

Hold (L_kernel): 9723 cycles (151.9 µs) over 359316 holds.

Events: 2 events mirrored (2 held, 0 of them the post-detach reboot's): overrun of Task 3: 1, debugger of Task none: 1; the trace froze at event 1 (overrun of Task 3 at 1005.108 ms)

The trace's last 48 entries before it froze:

```
# 48 entries; t_ms tag value
   950.292 svc       0x000006 number=6
   950.312 svc       0x000006 number=6
   950.332 svc       0x00000b number=11
   950.357 svc       0x000009 number=9
   950.384 svc       0x000009 number=9
   950.415 svc       0x000006 number=6
   950.435 svc       0x000006 number=6
   950.459 svc       0x000006 number=6
   950.484 svc       0x000006 number=6
   950.503 svc       0x000006 number=6
   950.524 svc       0x000003 number=3
   950.567 epilogue  0x000028
   960.006 irq       0x000018 vector=24
   960.013 tick      0xea60ae
   960.071 irq       0x000027 vector=39
   960.113 dispatch  0x013fe3 task=3 frame=0x13fe0
   960.138 svc       0x000009 number=9
   960.163 svc       0x000001 number=1
   960.312 svc       0x000002 number=2
   960.354 svc       0x000001 number=1
   960.375 svc       0x000002 number=2
   960.457 svc       0x000003 number=3
   960.500 epilogue  0x000027
   980.006 irq       0x000018 vector=24
   980.013 tick      0xef42ae
   980.071 irq       0x000027 vector=39
   980.113 dispatch  0x013fe3 task=3 frame=0x13fe0
   980.138 svc       0x000009 number=9
   980.163 svc       0x000001 number=1
   980.312 svc       0x000002 number=2
   980.354 svc       0x000001 number=1
   980.375 svc       0x000002 number=2
   980.457 svc       0x000003 number=3
   980.500 epilogue  0x000027
  1000.006 irq       0x000018 vector=24
  1000.013 tick      0xf424ae
  1000.090 irq       0x000027 vector=39
  1000.133 dispatch  0x013fe3 task=3 frame=0x13fe0
  1000.151 irq       0x000018 vector=24
  1000.158 tick      0xf42dc2
  1000.221 svc       0x000009 number=9
  1000.245 svc       0x000001 number=1
  1000.394 svc       0x000002 number=2
  1000.437 svc       0x000001 number=1
  1000.459 svc       0x000002 number=2
  1005.103 irq       0x000018 vector=24
  1005.110 tick      0xf56342
  1005.160 reinit    0x000000
```

Verdict of the run: **pass** (a fault, an enforcement and a restart entry each ran, and the cycle counter ran).
