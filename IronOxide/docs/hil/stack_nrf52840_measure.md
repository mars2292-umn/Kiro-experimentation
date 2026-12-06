# Stack painting: `nrf52840_measure`

Binary: `sha256:d411fc16a6d8e80e6b4a38b37ace98bbe8d913ff285b2ad4c2964950e91b12e7`. Verdict: **pass**.

The rig fills every stack region with the run's pattern and resets the board in one probe command, lets the Application run, and reads the regions back: the used depth is the distance from a region's top to its lowest word without the pattern. A lower bound on the deepest use, judged against the Link_Checker's bound (R37).

| Step | Verdict | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.7 s and reset |
| target flashed | pass | in 9.2 s |
| painted and reset | pass | 4 regions filled with 0xc5a55bff and the board reset by the same command; read after 165 s: part0 0x20010000..0x20011000, part1 0x20018000..0x20019000, part2 0x20020000..0x20021000, kernel 0x20000000..0x20009208 |
| the Application ran | pass | 37168 periodic Releases recorded when the regions were read |
| events of the run | pass | 2 mirrored in all; the held ones by kind: deadline_miss 1, debugger 1 |
| regions read | pass | 4 regions |
| stack of `part0` within the Link_Checker's bound (R37) | pass | 280 bytes used of a bound of 2072 (4096 available) |
| stack of `part1` within the Link_Checker's bound (R37) | pass | 184 bytes used of a bound of 256 (4096 available) |
| stack of `part2` within the Link_Checker's bound (R37) | pass | 416 bytes used of a bound of 2196 (4096 available) |
| stack of `kernel` within the Link_Checker's bound (R37) | pass | 1148 bytes used of a bound of 4704 (37384 available) |

| Region | Range | Available | Link_Checker bound | Used | Used of the bound |
|---|---|---|---|---|---|
| part0 | 0x20010000..0x20011000 | 4096 | 2072 | 280 | 14 % |
| part1 | 0x20018000..0x20019000 | 4096 | 256 | 184 | 72 % |
| part2 | 0x20020000..0x20021000 | 4096 | 2196 | 416 | 19 % |
| kernel | 0x20000000..0x20009208 | 37384 | 4704 | 1148 | 24 % |

Commands:

- `probe-rs download --chip nRF52840_xxAA --probe 1366:1061:001050279833 --disable-progressbars /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/no-jump-tables/thumbv7em-none-eabihf/release/hil-stimulus`
- `probe-rs reset --chip nRF52840_xxAA --probe 1366:1061:001050279833`
- `probe-rs download --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/measure/nrf52840_measure/thumbv7em-none-eabihf/release/p1-demo`
- `probe-rs download --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --binary-format hex --reset /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/stack/nrf52840_measure/paint.hex`
