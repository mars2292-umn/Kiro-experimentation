# Stack painting: `nrf52840_isolation`

Binary: `sha256:ed0018bc5e256bce6b0a004613be43282402839e3631948a5fb5d7303f60f07a`. Verdict: **pass**.

The rig fills every stack region with the run's pattern and resets the board in one probe command, lets the Application run, and reads the regions back: the used depth is the distance from a region's top to its lowest word without the pattern. A lower bound on the deepest use, judged against the Link_Checker's bound (R37).

| Step | Verdict | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.5 s and reset |
| target flashed | pass | in 8.4 s |
| painted and reset | pass | 4 regions filled with 0xc5a5ad86 and the board reset by the same command; read after 60 s: part0 0x20010000..0x20011000, part1 0x20020000..0x20021000, part2 0x20018000..0x20019000, kernel 0x20000000..0x20009070 |
| the Application ran | pass | 792 periodic Releases recorded when the regions were read |
| events of the run | pass | 179 mirrored in all; the held ones by kind: memmanage 67, busfault 6, deadline_miss 6, release_overlap 1, mit_violation 13, operating_end 1, dma_rejected 5, safe_state 1, end_job 78, debugger 1 |
| regions read | pass | 4 regions |
| stack of `part0` within the Link_Checker's bound (R37) | pass | 320 bytes used of a bound of 2040 (4096 available) |
| stack of `part1` within the Link_Checker's bound (R37) | pass | 200 bytes used of a bound of 1108 (4096 available) |
| stack of `part2` within the Link_Checker's bound (R37) | pass | 264 bytes used of a bound of 2128 (4096 available) |
| stack of `kernel` within the Link_Checker's bound (R37) | pass | 1292 bytes used of a bound of 4512 (36976 available) |

| Region | Range | Available | Link_Checker bound | Used | Used of the bound |
|---|---|---|---|---|---|
| part0 | 0x20010000..0x20011000 | 4096 | 2040 | 320 | 16 % |
| part1 | 0x20020000..0x20021000 | 4096 | 1108 | 200 | 18 % |
| part2 | 0x20018000..0x20019000 | 4096 | 2128 | 264 | 12 % |
| kernel | 0x20000000..0x20009070 | 36976 | 4512 | 1292 | 29 % |

Commands:

- `probe-rs download --chip nRF52840_xxAA --probe 1366:1061:001050279833 --disable-progressbars /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/no-jump-tables/thumbv7em-none-eabihf/release/hil-stimulus`
- `probe-rs reset --chip nRF52840_xxAA --probe 1366:1061:001050279833`
- `probe-rs download --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/isolation/nrf52840_isolation/thumbv7em-none-eabihf/release/p1-demo`
- `probe-rs download --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --binary-format hex --reset /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/stack/nrf52840_isolation/paint.hex`
