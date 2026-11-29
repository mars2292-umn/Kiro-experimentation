# Task 9.8: injection run, set vvi-90

Binary `pacemaker` (nrf52840,debug-port,quiet,trace-ram,measure,inject,set-vvi-90): sha256:5ad354f31d55b713c72d0b918a0647532bacb16b83b7e188819bc7c9f19a7f04, Generated_Config checksum 0xd5e71187.
Scenario: nrf52840_measure, set vvi-90, Heart_Simulator `fixed` (300 s).

| Task | Jobs | Execution max (cycles / µs) | Budget (µs) | Above Budget | Response max (ms) | Deadline (ms) | Intakes | Intake max (cycles) | Release lag max (cycles) |
|---|---|---|---|---|---|---|---|---|---|
| `therapy.pace` | 299 | 13651 / 213.3 | 450 | 0 | 0.290 | 3.000 | 299 | 2262 | 0 |
| `therapy.sense_v` | 375 | 24605 / 384.5 | 450 | 0 | 0.574 | 4.500 | 375 | 2505 | 0 |
| `therapy.sense_a` | 375 | 18615 / 290.9 | 450 | 0 | 0.479 | 6.000 | 375 | 2532 | 0 |
| `therapy.control` | 14850 | 42492 / 663.9 | 5000 | 0 | 1.111 | 20.000 | 0 | 0 | 6825 |
| `comms.link` | 6000 | 31940 / 499.1 | 2000 | 0 | 5.783 | 50.000 | 0 | 0 | 3857 |
| `diag.history` | 3000 | 11006 / 172.0 | 2000 | 0 | 5.956 | 100.000 | 0 | 0 | 3857 |

Kernel entries (Rust halves):

| Entry | Runs | Max (cycles / µs) |
|---|---|---|
| dispatch | 25050 | 3062 / 47.8 |
| timer | 21632 | 7619 / 119.0 |
| intake | 1049 | 2653 / 41.5 |
| lock | 28427 | 463 / 7.2 |
| unlock | 28427 | 1970 / 30.8 |
| job_end | 24899 | 2093 / 32.7 |
| now | 90972 | 226 / 3.5 |
| dma | 83998 | 731 / 11.4 |
| fault | 75 | 6544 / 102.2 |
| epilogue | 25049 | 1317 / 20.6 |
| restart | 150 | 7619 / 119.0 |
| enforce | 75 | 7619 / 119.0 |
| view | 25348 | 403 / 6.3 |
| send | 6205 | 2762 / 43.2 |
| recv | 39076 | 1137 / 17.8 |

Hold (L_kernel): 9345 cycles (146.0 µs) over 349809 holds.

Events: 2 events mirrored (2 held, 0 of them the post-detach reboot's): overrun of Task 3: 1, debugger of Task none: 1; the trace froze at event 1 (overrun of Task 3 at 1005.095 ms)

The trace's last 48 entries before it froze:

```
# 48 entries; t_ms tag value
   960.341 svc       0x000001 number=1
   960.361 svc       0x000002 number=2
   960.401 irq       0x000019 vector=25
   960.455 irq       0x000026 vector=38
   960.498 dispatch  0x013ba2 task=2 frame=0x13ba0
   960.517 svc       0x000001 number=1
   960.649 svc       0x000002 number=2
   960.689 svc       0x000003 number=3
   960.732 epilogue  0x000026
   960.799 svc       0x000003 number=3
   960.839 epilogue  0x000027
   980.005 irq       0x000018 vector=24
   980.012 tick      0xef429b
   980.068 irq       0x000027 vector=39
   980.109 dispatch  0x013fe3 task=3 frame=0x13fe0
   980.132 svc       0x000009 number=9
   980.155 svc       0x000001 number=1
   980.299 svc       0x000002 number=2
   980.339 svc       0x000001 number=1
   980.359 svc       0x000002 number=2
   980.435 svc       0x000003 number=3
   980.475 epilogue  0x000027
   987.434 irq       0x00002a vector=42
   987.482 irq       0x000024 vector=36
   987.522 dispatch  0x013fe0 task=0 frame=0x13fe0
   987.540 svc       0x000001 number=1
   987.660 svc       0x000002 number=2
   987.698 svc       0x000003 number=3
   987.737 epilogue  0x000024
  1000.005 irq       0x000018 vector=24
  1000.012 tick      0xf4249b
  1000.085 irq       0x000027 vector=39
  1000.126 dispatch  0x013fe3 task=3 frame=0x13fe0
  1000.144 irq       0x000018 vector=24
  1000.151 tick      0xf42d46
  1000.207 svc       0x000009 number=9
  1000.230 svc       0x000001 number=1
  1000.374 svc       0x000002 number=2
  1000.413 svc       0x000001 number=1
  1000.434 svc       0x000002 number=2
  1000.475 svc       0x000008 number=8
  1000.526 svc       0x000001 number=1
  1000.545 svc       0x000002 number=2
  1005.018 irq       0x000018 vector=24
  1005.025 tick      0xf55de6
  1005.091 irq       0x000018 vector=24
  1005.098 tick      0xf56276
  1005.144 reinit    0x000000
```

Verdict of the run: **pass** (a fault, an enforcement and a restart entry each ran, and the cycle counter ran).
