# Stack painting: `nrf52840_timing_short`

Binary: `sha256:c249f60f38093a44851f283f3a6f1303faa6303db3b6767ebdbe2d5725f2f0cd`. Verdict: **pass**.

The rig fills every stack region with the run's pattern and resets the board in one probe command, lets the Application run, and reads the regions back: the used depth is the distance from a region's top to its lowest word without the pattern. A lower bound on the deepest use, judged against the Link_Checker's bound (R37).

| Step | Verdict | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.5 s and reset |
| target flashed | pass | in 8.5 s |
| painted and reset | pass | 4 regions filled with 0xc5a52905 and the board reset by the same command; read after 165 s: part0 0x20008000..0x20009000, part1 0x20010000..0x20011000, part2 0x20018000..0x20019000, kernel 0x20000000..0x200012f0 |
| the Application ran | pass | 37169 periodic Releases recorded when the regions were read |
| events of the run | pass | 3 mirrored in all; the held ones by kind: deadline_miss 2, debugger 1 |
| regions read | pass | 4 regions |
| stack of `part0` within the Link_Checker's bound (R37) | pass | 152 bytes used of a bound of 2008 (4096 available) |
| stack of `part1` within the Link_Checker's bound (R37) | pass | 88 bytes used of a bound of 160 (4096 available) |
| stack of `part2` within the Link_Checker's bound (R37) | pass | 168 bytes used of a bound of 2080 (4096 available) |
| stack of `kernel` within the Link_Checker's bound (R37) | pass | 1188 bytes used of a bound of 4704 (4848 available) |

| Region | Range | Available | Link_Checker bound | Used | Used of the bound |
|---|---|---|---|---|---|
| part0 | 0x20008000..0x20009000 | 4096 | 2008 | 152 | 8 % |
| part1 | 0x20010000..0x20011000 | 4096 | 160 | 88 | 55 % |
| part2 | 0x20018000..0x20019000 | 4096 | 2080 | 168 | 8 % |
| kernel | 0x20000000..0x200012f0 | 4848 | 4704 | 1188 | 25 % |

Commands:

- `probe-rs download --chip nRF52840_xxAA --probe 1366:1061:001050279833 --disable-progressbars /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/no-jump-tables/thumbv7em-none-eabihf/release/hil-stimulus`
- `probe-rs reset --chip nRF52840_xxAA --probe 1366:1061:001050279833`
- `probe-rs download --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/release-timing/nrf52840_timing_short/thumbv7em-none-eabihf/release/p1-demo`
- `probe-rs download --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --binary-format hex --reset /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/stack/nrf52840_timing_short/paint.hex`
