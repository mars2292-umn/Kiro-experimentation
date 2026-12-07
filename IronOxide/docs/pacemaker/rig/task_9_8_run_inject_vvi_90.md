# Task 9.8: injection run, set vvi-90

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,inject,set-vvi-90): sha256:d5534af94207b7632a294d566491d8084b3ea115ccbb9c4c4f2351f9772abe01, Generated_Config checksum 0x008e236d.
Scenario: nrf52840_measure, set vvi-90, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 300 | 17552 / 274.2 | 500 | 0 | 0.352 | 3.000 | 300 | 2324 | 0 |
| `therapy.sense_v` | 375 | 18765 / 293.2 | 500 | 0 | 0.374 | 5.000 | 375 | 2340 | 0 |
| `therapy.sense_a` | 375 | 14927 / 233.2 | 500 | 0 | 0.369 | 7.000 | 375 | 2362 | 0 |
| `therapy.control` | 14850 | 37144 / 580.4 | 5000 | 0 | 1.144 | 20.000 | 0 | 0 | 5541 |
| `comms.link` | 6000 | 36945 / 577.3 | 2000 | 0 | 5.858 | 50.000 | 0 | 0 | 5797 |
| `diag.history` | 3000 | 11695 / 182.7 | 2000 | 0 | 6.043 | 100.000 | 0 | 0 | 5057 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 25050 | 3154 / 49.3 |
| timer | 21522 | 7556 / 118.1 |
| intake | 1050 | 2546 / 39.8 |
| lock | 28421 | 520 / 8.1 |
| unlock | 28421 | 1968 / 30.8 |
| job_end | 24900 | 2185 / 34.1 |
| now | 88453 | 301 / 4.7 |
| dma | 95996 | 792 / 12.4 |
| fault | 75 | 6306 / 98.5 |
| epilogue | 25050 | 496 / 7.8 |
| restart | 150 | 7556 / 118.1 |
| enforce | 75 | 7556 / 118.1 |
| view | 25050 | 416 / 6.5 |
| send | 6206 | 2800 / 43.8 |
| recv | 39078 | 1194 / 18.7 |

Hold (L_kernel): 9395 cycles (146.8 µs) over 359171 holds.

Events: 2 events mirrored (2 held, 0 of them the post-detach reboot's): overrun of Task 3: 1, debugger of Task none: 1; the trace froze at event 1 (overrun of Task 3 at 1005.111 ms)

The trace's last 48 entries before it froze:

```
# 48 entries; t_ms tag value
   950.292 svc       0x000006 number=6
   950.311 svc       0x000006 number=6
   950.331 svc       0x00000b number=11
   950.356 svc       0x000009 number=9
   950.383 svc       0x000009 number=9
   950.414 svc       0x000006 number=6
   950.434 svc       0x000006 number=6
   950.457 svc       0x000006 number=6
   950.482 svc       0x000006 number=6
   950.501 svc       0x000006 number=6
   950.522 svc       0x000003 number=3
   950.565 epilogue  0x000028
   960.006 irq       0x000018 vector=24
   960.013 tick      0xea60ae
   960.072 irq       0x000027 vector=39
   960.113 dispatch  0x013fe3 task=3 frame=0x13fe0
   960.139 svc       0x000009 number=9
   960.162 svc       0x000001 number=1
   960.312 svc       0x000002 number=2
   960.354 svc       0x000001 number=1
   960.376 svc       0x000002 number=2
   960.457 svc       0x000003 number=3
   960.500 epilogue  0x000027
   980.006 irq       0x000018 vector=24
   980.013 tick      0xef42ae
   980.072 irq       0x000027 vector=39
   980.113 dispatch  0x013fe3 task=3 frame=0x13fe0
   980.139 svc       0x000009 number=9
   980.162 svc       0x000001 number=1
   980.312 svc       0x000002 number=2
   980.354 svc       0x000001 number=1
   980.376 svc       0x000002 number=2
   980.457 svc       0x000003 number=3
   980.500 epilogue  0x000027
  1000.006 irq       0x000018 vector=24
  1000.013 tick      0xf424ae
  1000.090 irq       0x000027 vector=39
  1000.133 dispatch  0x013fe3 task=3 frame=0x13fe0
  1000.152 irq       0x000018 vector=24
  1000.159 tick      0xf42dc2
  1000.220 svc       0x000009 number=9
  1000.244 svc       0x000001 number=1
  1000.394 svc       0x000002 number=2
  1000.437 svc       0x000001 number=1
  1000.458 svc       0x000002 number=2
  1005.106 irq       0x000018 vector=24
  1005.113 tick      0xf5636a
  1005.162 reinit    0x000000
```

Verdict of the run: **pass** (a fault, an enforcement and a restart entry each ran, and the cycle counter ran).
