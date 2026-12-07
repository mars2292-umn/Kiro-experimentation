# HIL boot-check suite: mismatched values and corrupted tables (task 7.2, R12.6)

Verdict: **pass**

Target 1366:1060:001050217737; binary sha256:e14f2dd20a8ad14ef5d906fc1b4b325a28b3376af064a2f40b988e6958001152 (the HIL build with the `boot-mutation` feature; one run per case, the mutation word written over the probe before each).

## Cases

| Case | Result | Detail |
|---|---|---|
| case 1 (R12.1): the recorded CPUID differs from the Target's (ASM-01) | pass | safe state reached; boot_check detail 0x100; bit 8 recorded alone; no Task released |
| case 2 (R12.1): the recorded priority bits (8) differ from the implemented 3 (ASM-03) | pass | safe state reached; boot_check detail 0x10; bit 4 recorded alone; no Task released |
| case 3 (R12.1): the recorded clock source (the RC oscillator) differs from the running crystal (ASM-05) | pass | safe state reached; boot_check detail 0x400; bit 10 recorded alone; no Task released |
| case 4 (R12.1): PRIGROUP changed from its reset value before the check (ASM-03) | pass | safe state reached; boot_check detail 0x200; bit 9 recorded alone; no Task released |
| case 5 (R12.1): the instruction cache enabled before the check (ASM-04) | pass | safe state reached; boot_check detail 0x800; bit 11 recorded alone; no Task released |
| case 6 (R12.3): the recorded CONFIG checksum differs from the tables' | pass | safe state reached; boot_check detail 0x20; bit 5 recorded alone; no Task released |
| case 7 (R12.3): the CONFIG table corrupted in memory (a Task's Budget changed) | pass | safe state reached; boot_check detail 0x20; bit 5 recorded alone; no Task released |
| case 8 (R12.3): the recorded LAYOUT checksum differs from the tables' | pass | safe state reached; boot_check detail 0x2000; bit 13 recorded alone; no Task released |
| case 9 (R12.2): the recorded interrupt-line count (600) exceeds what the Kernel can serve | pass | safe state reached; boot_check detail 0x40; bit 6 recorded alone; no Task released |
| case 11 (R12.1): lazy floating-point stacking switched on after the boot wrote the context-preservation settings (R11.2, DD-04) | pass | safe state reached; boot_check detail 0x20000; bit 17 recorded alone; no Task released |
| case 12 (R16.5): the main stack overflows below the Kernel's RAM before the checks: the push is a BusFault below the bottom of RAM that escalates to a HardFault, and nothing is reported (the lockup reset that follows without a debugger, and its boot record, are not observable with the probe attached) (R16.5) | pass | the core stopped in a HardFault escalated from a BusFault; the fault's address 0x1fffffe8 is below the bottom of RAM; nothing reported (no check ran, no Task ran) |
| case 10 (R12.2): the watchdog started with a 50 ms reload and never fed: the reset lands inside the run and the next boot fails the watchdog check (ORQ-31) | pass | safe state reached; boot_check detail 0x80; bit 7 recorded alone; no Task released |
| no mutation: the build boots and runs (RSK-OK) | pass | RSK-OK after 11.1 s |

## Target consoles

### mutation 1

```

RSK-SAFE-STATE
control=0
sensor=0
log=0
pulse=0
echo=0
blocked_releases=0
filter=0
filter_state_bits=0
sampler=0
dma_ok=0
first_memmanage_cfsr=0
first_memmanage_mmfar=0
events=3
event=23
  task=255
  at_ms=0
  detail=1
  prs_lo=0
  prs_hi=0
event=14
  task=255
  at_ms=0
  detail=256
  prs_lo=0
  prs_hi=0
event=18
  task=255
  at_ms=0
  detail=0
  prs_lo=0
  prs_hi=0
RSK-FAIL
Firmware exited with: Application exit (Unknown exit code 1)
Core 0
    Frame 0: semihosting_exit @ 0xc58
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/unsafe_module/hw.rs:1498:17
    Frame 1: report_and_exit @ 0x10ce8
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/apps/p1-demo/system/src/lib.rs:587:5
    Frame 2: safe_state @ 0x111d8
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/apps/p1-demo/decl/src/nrf52840.rs:9:1
    Frame 3: enter_boot_safe_state<rsk_system::Sys> @ 0x45a8 inline
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:412:9
    Frame 4: reset_shell<rsk_kernel::arch::bound::Bound<7, 3, 3, 6, 23, 32>, rsk_kernel::arch::cm4::entry::Cm4Hw, rsk_kernel::arch::cm4::SysTables<rsk_system::Sys>, rsk_kernel::arch::cm4::SysEnv<rsk_system::Sys>> @ 0x45a6 inline
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:592:13
    Frame 5: reset<rsk_system::Sys> @ 0x392a
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:494:5
    Frame 6: Reset @ 0x2242
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-entry/src/lib.rs:131:5
    Frame 7: Reset @ 0x0
     Finished in 8.35s
Error: Application exit
```

### mutation 2

```

RSK-SAFE-STATE
control=0
sensor=0
log=0
pulse=0
echo=0
blocked_releases=0
filter=0
filter_state_bits=0
sampler=0
dma_ok=0
first_memmanage_cfsr=0
first_memmanage_mmfar=0
events=3
event=23
  task=255
  at_ms=0
  detail=1
  prs_lo=0
  prs_hi=0
event=14
  task=255
  at_ms=0
  detail=16
  prs_lo=0
  prs_hi=0
event=18
  task=255
  at_ms=0
  detail=0
  prs_lo=0
  prs_hi=0
RSK-FAIL
Firmware exited with: Application exit (Unknown exit code 1)
Core 0
    Frame 0: semihosting_exit @ 0xc58
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/unsafe_module/hw.rs:1498:17
    Frame 1: report_and_exit @ 0x10ce8
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/apps/p1-demo/system/src/lib.rs:587:5
    Frame 2: safe_state @ 0x111d8
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/apps/p1-demo/decl/src/nrf52840.rs:9:1
    Frame 3: enter_boot_safe_state<rsk_system::Sys> @ 0x45a8 inline
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:412:9
    Frame 4: reset_shell<rsk_kernel::arch::bound::Bound<7, 3, 3, 6, 23, 32>, rsk_kernel::arch::cm4::entry::Cm4Hw, rsk_kernel::arch::cm4::SysTables<rsk_system::Sys>, rsk_kernel::arch::cm4::SysEnv<rsk_system::Sys>> @ 0x45a6 inline
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:592:13
    Frame 5: reset<rsk_system::Sys> @ 0x392a
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:494:5
    Frame 6: Reset @ 0x2242
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-entry/src/lib.rs:131:5
    Frame 7: Reset @ 0x0
     Finished in 8.35s
Error: Application exit
```

### mutation 3

```

RSK-SAFE-STATE
control=0
sensor=0
log=0
pulse=0
echo=0
blocked_releases=0
filter=0
filter_state_bits=0
sampler=0
dma_ok=0
first_memmanage_cfsr=0
first_memmanage_mmfar=0
events=3
event=23
  task=255
  at_ms=0
  detail=1
  prs_lo=0
  prs_hi=0
event=14
  task=255
  at_ms=0
  detail=1024
  prs_lo=0
  prs_hi=0
event=18
  task=255
  at_ms=0
  detail=0
  prs_lo=0
  prs_hi=0
RSK-FAIL
Firmware exited with: Application exit (Unknown exit code 1)
Core 0
    Frame 0: semihosting_exit @ 0xc58
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/unsafe_module/hw.rs:1498:17
    Frame 1: report_and_exit @ 0x10ce8
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/apps/p1-demo/system/src/lib.rs:587:5
    Frame 2: safe_state @ 0x111d8
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/apps/p1-demo/decl/src/nrf52840.rs:9:1
    Frame 3: enter_boot_safe_state<rsk_system::Sys> @ 0x45a8 inline
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:412:9
    Frame 4: reset_shell<rsk_kernel::arch::bound::Bound<7, 3, 3, 6, 23, 32>, rsk_kernel::arch::cm4::entry::Cm4Hw, rsk_kernel::arch::cm4::SysTables<rsk_system::Sys>, rsk_kernel::arch::cm4::SysEnv<rsk_system::Sys>> @ 0x45a6 inline
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:592:13
    Frame 5: reset<rsk_system::Sys> @ 0x392a
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:494:5
    Frame 6: Reset @ 0x2242
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-entry/src/lib.rs:131:5
    Frame 7: Reset @ 0x0
     Finished in 8.34s
Error: Application exit
```

### mutation 4

```

RSK-SAFE-STATE
control=0
sensor=0
log=0
pulse=0
echo=0
blocked_releases=0
filter=0
filter_state_bits=0
sampler=0
dma_ok=0
first_memmanage_cfsr=0
first_memmanage_mmfar=0
events=3
event=23
  task=255
  at_ms=0
  detail=1
  prs_lo=0
  prs_hi=0
event=14
  task=255
  at_ms=0
  detail=512
  prs_lo=0
  prs_hi=0
event=18
  task=255
  at_ms=0
  detail=0
  prs_lo=0
  prs_hi=0
RSK-FAIL
Firmware exited with: Application exit (Unknown exit code 1)
Core 0
    Frame 0: semihosting_exit @ 0xc58
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/unsafe_module/hw.rs:1498:17
    Frame 1: report_and_exit @ 0x10ce8
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/apps/p1-demo/system/src/lib.rs:587:5
    Frame 2: safe_state @ 0x111d8
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/apps/p1-demo/decl/src/nrf52840.rs:9:1
    Frame 3: enter_boot_safe_state<rsk_system::Sys> @ 0x45a8 inline
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:412:9
    Frame 4: reset_shell<rsk_kernel::arch::bound::Bound<7, 3, 3, 6, 23, 32>, rsk_kernel::arch::cm4::entry::Cm4Hw, rsk_kernel::arch::cm4::SysTables<rsk_system::Sys>, rsk_kernel::arch::cm4::SysEnv<rsk_system::Sys>> @ 0x45a6 inline
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:592:13
    Frame 5: reset<rsk_system::Sys> @ 0x392a
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:494:5
    Frame 6: Reset @ 0x2242
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-entry/src/lib.rs:131:5
    Frame 7: Reset @ 0x0
     Finished in 8.34s
Error: Application exit
```

### mutation 5

```

RSK-SAFE-STATE
control=0
sensor=0
log=0
pulse=0
echo=0
blocked_releases=0
filter=0
filter_state_bits=0
sampler=0
dma_ok=0
first_memmanage_cfsr=0
first_memmanage_mmfar=0
events=3
event=23
  task=255
  at_ms=0
  detail=1
  prs_lo=0
  prs_hi=0
event=14
  task=255
  at_ms=0
  detail=2048
  prs_lo=0
  prs_hi=0
event=18
  task=255
  at_ms=0
  detail=0
  prs_lo=0
  prs_hi=0
RSK-FAIL
Firmware exited with: Application exit (Unknown exit code 1)
Core 0
    Frame 0: semihosting_exit @ 0xc58
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/unsafe_module/hw.rs:1498:17
    Frame 1: report_and_exit @ 0x10ce8
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/apps/p1-demo/system/src/lib.rs:587:5
    Frame 2: safe_state @ 0x111d8
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/apps/p1-demo/decl/src/nrf52840.rs:9:1
    Frame 3: enter_boot_safe_state<rsk_system::Sys> @ 0x45a8 inline
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:412:9
    Frame 4: reset_shell<rsk_kernel::arch::bound::Bound<7, 3, 3, 6, 23, 32>, rsk_kernel::arch::cm4::entry::Cm4Hw, rsk_kernel::arch::cm4::SysTables<rsk_system::Sys>, rsk_kernel::arch::cm4::SysEnv<rsk_system::Sys>> @ 0x45a6 inline
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:592:13
    Frame 5: reset<rsk_system::Sys> @ 0x392a
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:494:5
    Frame 6: Reset @ 0x2242
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-entry/src/lib.rs:131:5
    Frame 7: Reset @ 0x0
     Finished in 8.34s
Error: Application exit
```

### mutation 6

```

RSK-SAFE-STATE
control=0
sensor=0
log=0
pulse=0
echo=0
blocked_releases=0
filter=0
filter_state_bits=0
sampler=0
dma_ok=0
first_memmanage_cfsr=0
first_memmanage_mmfar=0
events=3
event=23
  task=255
  at_ms=0
  detail=1
  prs_lo=0
  prs_hi=0
event=14
  task=255
  at_ms=0
  detail=32
  prs_lo=0
  prs_hi=0
event=18
  task=255
  at_ms=0
  detail=0
  prs_lo=0
  prs_hi=0
RSK-FAIL
Firmware exited with: Application exit (Unknown exit code 1)
Core 0
    Frame 0: semihosting_exit @ 0xc58
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/unsafe_module/hw.rs:1498:17
    Frame 1: report_and_exit @ 0x10ce8
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/apps/p1-demo/system/src/lib.rs:587:5
    Frame 2: safe_state @ 0x111d8
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/apps/p1-demo/decl/src/nrf52840.rs:9:1
    Frame 3: enter_boot_safe_state<rsk_system::Sys> @ 0x45a8 inline
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:412:9
    Frame 4: reset_shell<rsk_kernel::arch::bound::Bound<7, 3, 3, 6, 23, 32>, rsk_kernel::arch::cm4::entry::Cm4Hw, rsk_kernel::arch::cm4::SysTables<rsk_system::Sys>, rsk_kernel::arch::cm4::SysEnv<rsk_system::Sys>> @ 0x45a6 inline
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:592:13
    Frame 5: reset<rsk_system::Sys> @ 0x392a
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:494:5
    Frame 6: Reset @ 0x2242
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-entry/src/lib.rs:131:5
    Frame 7: Reset @ 0x0
     Finished in 8.34s
Error: Application exit
```

### mutation 7

```

RSK-SAFE-STATE
control=0
sensor=0
log=0
pulse=0
echo=0
blocked_releases=0
filter=0
filter_state_bits=0
sampler=0
dma_ok=0
first_memmanage_cfsr=0
first_memmanage_mmfar=0
events=3
event=23
  task=255
  at_ms=0
  detail=1
  prs_lo=0
  prs_hi=0
event=14
  task=255
  at_ms=0
  detail=32
  prs_lo=0
  prs_hi=0
event=18
  task=255
  at_ms=0
  detail=0
  prs_lo=0
  prs_hi=0
RSK-FAIL
Firmware exited with: Application exit (Unknown exit code 1)
Core 0
    Frame 0: semihosting_exit @ 0xc58
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/unsafe_module/hw.rs:1498:17
    Frame 1: report_and_exit @ 0x10ce8
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/apps/p1-demo/system/src/lib.rs:587:5
    Frame 2: safe_state @ 0x111d8
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/apps/p1-demo/decl/src/nrf52840.rs:9:1
    Frame 3: enter_boot_safe_state<rsk_system::Sys> @ 0x45a8 inline
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:412:9
    Frame 4: reset_shell<rsk_kernel::arch::bound::Bound<7, 3, 3, 6, 23, 32>, rsk_kernel::arch::cm4::entry::Cm4Hw, rsk_kernel::arch::cm4::SysTables<rsk_system::Sys>, rsk_kernel::arch::cm4::SysEnv<rsk_system::Sys>> @ 0x45a6 inline
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:592:13
    Frame 5: reset<rsk_system::Sys> @ 0x392a
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:494:5
    Frame 6: Reset @ 0x2242
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-entry/src/lib.rs:131:5
    Frame 7: Reset @ 0x0
     Finished in 8.35s
Error: Application exit
```

### mutation 8

```

RSK-SAFE-STATE
control=0
sensor=0
log=0
pulse=0
echo=0
blocked_releases=0
filter=0
filter_state_bits=0
sampler=0
dma_ok=0
first_memmanage_cfsr=0
first_memmanage_mmfar=0
events=3
event=23
  task=255
  at_ms=0
  detail=1
  prs_lo=0
  prs_hi=0
event=14
  task=255
  at_ms=0
  detail=8192
  prs_lo=0
  prs_hi=0
event=18
  task=255
  at_ms=0
  detail=0
  prs_lo=0
  prs_hi=0
RSK-FAIL
Firmware exited with: Application exit (Unknown exit code 1)
Core 0
    Frame 0: semihosting_exit @ 0xc58
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/unsafe_module/hw.rs:1498:17
    Frame 1: report_and_exit @ 0x10ce8
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/apps/p1-demo/system/src/lib.rs:587:5
    Frame 2: safe_state @ 0x111d8
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/apps/p1-demo/decl/src/nrf52840.rs:9:1
    Frame 3: enter_boot_safe_state<rsk_system::Sys> @ 0x45a8 inline
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:412:9
    Frame 4: reset_shell<rsk_kernel::arch::bound::Bound<7, 3, 3, 6, 23, 32>, rsk_kernel::arch::cm4::entry::Cm4Hw, rsk_kernel::arch::cm4::SysTables<rsk_system::Sys>, rsk_kernel::arch::cm4::SysEnv<rsk_system::Sys>> @ 0x45a6 inline
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:592:13
    Frame 5: reset<rsk_system::Sys> @ 0x392a
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:494:5
    Frame 6: Reset @ 0x2242
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-entry/src/lib.rs:131:5
    Frame 7: Reset @ 0x0
     Finished in 8.34s
Error: Application exit
```

### mutation 9

```

RSK-SAFE-STATE
control=0
sensor=0
log=0
pulse=0
echo=0
blocked_releases=0
filter=0
filter_state_bits=0
sampler=0
dma_ok=0
first_memmanage_cfsr=0
first_memmanage_mmfar=0
events=3
event=23
  task=255
  at_ms=0
  detail=1
  prs_lo=0
  prs_hi=0
event=14
  task=255
  at_ms=0
  detail=64
  prs_lo=0
  prs_hi=0
event=18
  task=255
  at_ms=0
  detail=0
  prs_lo=0
  prs_hi=0
RSK-FAIL
Firmware exited with: Application exit (Unknown exit code 1)
Core 0
    Frame 0: semihosting_exit @ 0xc58
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/unsafe_module/hw.rs:1498:17
    Frame 1: report_and_exit @ 0x10ce8
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/apps/p1-demo/system/src/lib.rs:587:5
    Frame 2: safe_state @ 0x111d8
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/apps/p1-demo/decl/src/nrf52840.rs:9:1
    Frame 3: enter_boot_safe_state<rsk_system::Sys> @ 0x45a8 inline
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:412:9
    Frame 4: reset_shell<rsk_kernel::arch::bound::Bound<7, 3, 3, 6, 23, 32>, rsk_kernel::arch::cm4::entry::Cm4Hw, rsk_kernel::arch::cm4::SysTables<rsk_system::Sys>, rsk_kernel::arch::cm4::SysEnv<rsk_system::Sys>> @ 0x45a6 inline
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:592:13
    Frame 5: reset<rsk_system::Sys> @ 0x392a
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:494:5
    Frame 6: Reset @ 0x2242
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-entry/src/lib.rs:131:5
    Frame 7: Reset @ 0x0
     Finished in 8.34s
Error: Application exit
```

### mutation 11

```

RSK-SAFE-STATE
control=0
sensor=0
log=0
pulse=0
echo=0
blocked_releases=0
filter=0
filter_state_bits=0
sampler=0
dma_ok=0
first_memmanage_cfsr=0
first_memmanage_mmfar=0
events=3
event=23
  task=255
  at_ms=0
  detail=1
  prs_lo=0
  prs_hi=0
event=14
  task=255
  at_ms=0
  detail=131072
  prs_lo=0
  prs_hi=0
event=18
  task=255
  at_ms=0
  detail=0
  prs_lo=0
  prs_hi=0
RSK-FAIL
Firmware exited with: Application exit (Unknown exit code 1)
Core 0
    Frame 0: semihosting_exit @ 0xc58
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/unsafe_module/hw.rs:1498:17
    Frame 1: report_and_exit @ 0x10ce8
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/apps/p1-demo/system/src/lib.rs:587:5
    Frame 2: safe_state @ 0x111d8
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/apps/p1-demo/decl/src/nrf52840.rs:9:1
    Frame 3: enter_boot_safe_state<rsk_system::Sys> @ 0x45a8 inline
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:412:9
    Frame 4: reset_shell<rsk_kernel::arch::bound::Bound<7, 3, 3, 6, 23, 32>, rsk_kernel::arch::cm4::entry::Cm4Hw, rsk_kernel::arch::cm4::SysTables<rsk_system::Sys>, rsk_kernel::arch::cm4::SysEnv<rsk_system::Sys>> @ 0x45a6 inline
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:592:13
    Frame 5: reset<rsk_system::Sys> @ 0x392a
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:494:5
    Frame 6: Reset @ 0x2242
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-entry/src/lib.rs:131:5
    Frame 7: Reset @ 0x0
     Finished in 8.34s
Error: Application exit
```

### mutation 12

```
Firmware exited unexpectedly: Multiple
Core 0
    Frame 0: rsk_default_entry @ 0xca02
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-entry/src/lib.rs:199:1
    Frame 1: HardFault <Cause: Escalated BusFault <Cause: Derived fault on exception entry at location: 0x1fffffe8>> @ 0x4862
    Frame 2: overflow_main_stack @ 0x4862 inline
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/unsafe_module/mod.rs:106:9
    Frame 3: boot_mutation<rsk_system::Sys> @ 0x485e inline
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:479:27
    Frame 4: reset<rsk_system::Sys> @ 0x38d2
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:493:5
    Frame 5: Reset @ 0x2242
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-entry/src/lib.rs:131:5
    Frame 6: Reset @ 0x0
     Finished in 8.32s
Error: Multiple
```

### mutation 10

```

RSK-SAFE-STATE
control=0
sensor=0
log=0
pulse=0
echo=0
blocked_releases=0
filter=0
filter_state_bits=0
sampler=0
dma_ok=0
first_memmanage_cfsr=0
first_memmanage_mmfar=0
events=4
event=23
  task=255
  at_ms=0
  detail=1
  prs_lo=0
  prs_hi=0
event=15
  task=255
  at_ms=0
  detail=1
  prs_lo=0
  prs_hi=0
event=14
  task=255
  at_ms=0
  detail=128
  prs_lo=0
  prs_hi=0
event=18
  task=255
  at_ms=0
  detail=0
  prs_lo=0
  prs_hi=0
RSK-FAIL
Firmware exited with: Application exit (Unknown exit code 1)
Core 0
    Frame 0: semihosting_exit @ 0xc58
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/unsafe_module/hw.rs:1498:17
    Frame 1: report_and_exit @ 0x10ce8
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/apps/p1-demo/system/src/lib.rs:587:5
    Frame 2: safe_state @ 0x111d8
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/apps/p1-demo/decl/src/nrf52840.rs:9:1
    Frame 3: enter_boot_safe_state<rsk_system::Sys> @ 0x45a8 inline
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:412:9
    Frame 4: reset_shell<rsk_kernel::arch::bound::Bound<7, 3, 3, 6, 23, 32>, rsk_kernel::arch::cm4::entry::Cm4Hw, rsk_kernel::arch::cm4::SysTables<rsk_system::Sys>, rsk_kernel::arch::cm4::SysEnv<rsk_system::Sys>> @ 0x45a6 inline
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:592:13
    Frame 5: reset<rsk_system::Sys> @ 0x392a
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-kernel/src/arch/cm4/mod.rs:494:5
    Frame 6: Reset @ 0x2242
        /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/crates/rsk-entry/src/lib.rs:131:5
    Frame 7: Reset @ 0x0
     Finished in 8.34s
Error: Application exit
```

### mutation 0

```

RSK-SAFE-STATE
control=20
sensor=9
log=5
pulse=10
echo=6
blocked_releases=9
filter=8
filter_state_bits=1115899705
sampler=2
dma_ok=2
first_memmanage_cfsr=0
first_memmanage_mmfar=0
events=3
event=23
  task=255
  at_ms=0
  detail=1
  prs_lo=0
  prs_hi=0
event=10
  task=255
  at_ms=200
  detail=0
  prs_lo=0
  prs_hi=0
event=18
  task=255
  at_ms=200
  detail=0
  prs_lo=0
  prs_hi=0
RSK-OK
Firmware exited successfully
     Finished in 8.38s
```

## Commands

    probe-rs write --chip nRF52840_xxAA --probe 1366:1060:001050217737 b32 0x2003fff0 0x1
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/target/xtask-hil/boot-checks/thumbv7em-none-eabihf/release/p1-demo
    probe-rs write --chip nRF52840_xxAA --probe 1366:1060:001050217737 b32 0x2003fff0 0x2
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/target/xtask-hil/boot-checks/thumbv7em-none-eabihf/release/p1-demo
    probe-rs write --chip nRF52840_xxAA --probe 1366:1060:001050217737 b32 0x2003fff0 0x3
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/target/xtask-hil/boot-checks/thumbv7em-none-eabihf/release/p1-demo
    probe-rs write --chip nRF52840_xxAA --probe 1366:1060:001050217737 b32 0x2003fff0 0x4
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/target/xtask-hil/boot-checks/thumbv7em-none-eabihf/release/p1-demo
    probe-rs write --chip nRF52840_xxAA --probe 1366:1060:001050217737 b32 0x2003fff0 0x5
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/target/xtask-hil/boot-checks/thumbv7em-none-eabihf/release/p1-demo
    probe-rs write --chip nRF52840_xxAA --probe 1366:1060:001050217737 b32 0x2003fff0 0x6
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/target/xtask-hil/boot-checks/thumbv7em-none-eabihf/release/p1-demo
    probe-rs write --chip nRF52840_xxAA --probe 1366:1060:001050217737 b32 0x2003fff0 0x7
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/target/xtask-hil/boot-checks/thumbv7em-none-eabihf/release/p1-demo
    probe-rs write --chip nRF52840_xxAA --probe 1366:1060:001050217737 b32 0x2003fff0 0x8
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/target/xtask-hil/boot-checks/thumbv7em-none-eabihf/release/p1-demo
    probe-rs write --chip nRF52840_xxAA --probe 1366:1060:001050217737 b32 0x2003fff0 0x9
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/target/xtask-hil/boot-checks/thumbv7em-none-eabihf/release/p1-demo
    probe-rs write --chip nRF52840_xxAA --probe 1366:1060:001050217737 b32 0x2003fff0 0xb
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/target/xtask-hil/boot-checks/thumbv7em-none-eabihf/release/p1-demo
    probe-rs write --chip nRF52840_xxAA --probe 1366:1060:001050217737 b32 0x2003fff0 0xc
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/target/xtask-hil/boot-checks/thumbv7em-none-eabihf/release/p1-demo
    probe-rs write --chip nRF52840_xxAA --probe 1366:1060:001050217737 b32 0x2003fff0 0xa
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault --no-catch-reset /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/target/xtask-hil/boot-checks/thumbv7em-none-eabihf/release/p1-demo
    probe-rs write --chip nRF52840_xxAA --probe 1366:1060:001050217737 b32 0x2003fff0 0x0
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /private/tmp/claude-502/-Users-mars2292-repos-Kiro-experimentation-IronOxide/a0552a76-c9d5-4875-a71e-1cf42e82cd5d/scratchpad/rig/IronOxide/target/xtask-hil/boot-checks/thumbv7em-none-eabihf/release/p1-demo
