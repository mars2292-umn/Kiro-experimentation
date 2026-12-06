# Stack painting: `nrf52840_response`

Binary: `sha256:2a6054257166a67ee92b672fd884b78be41d578f69fe8f1ade8e0881ca61c396`. Verdict: **pass**.

The rig fills every stack region with the run's pattern and resets the board in one probe command, lets the Application run, and reads the regions back: the used depth is the distance from a region's top to its lowest word without the pattern. A lower bound on the deepest use, judged against the Link_Checker's bound (R37).

| Step | Verdict | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.5 s and reset |
| target flashed | pass | in 8.5 s |
| painted and reset | pass | 4 regions filled with 0xc5a5ad12 and the board reset by the same command; read after 90 s: part0 0x20008000..0x20009000, part1 0x20010000..0x20011000, part2 0x20018000..0x20019000, kernel 0x20000000..0x20001290 |
| the Application ran | pass | 321 periodic Releases recorded when the regions were read |
| events of the run | pass | 46 mirrored in all; the held ones by kind: memmanage 2, deadline_miss 9, release_overlap 2, mit_violation 12, protocol_violation 4, partition_restart 2, partition_stop 1, safe_state 1, debugger 1, endpoint_full 11, message_rejected 1 |
| regions read | pass | 4 regions |
| stack of `part0` within the Link_Checker's bound (R37) | pass | 256 bytes used of a bound of 1936 (4096 available) |
| stack of `part1` within the Link_Checker's bound (R37) | pass | 160 bytes used of a bound of 232 (4096 available) |
| stack of `part2` within the Link_Checker's bound (R37) | pass | 152 bytes used of a bound of 1864 (4096 available) |
| stack of `kernel` within the Link_Checker's bound (R37) | pass | 1140 bytes used of a bound of 4480 (4752 available) |

| Region | Range | Available | Link_Checker bound | Used | Used of the bound |
|---|---|---|---|---|---|
| part0 | 0x20008000..0x20009000 | 4096 | 1936 | 256 | 13 % |
| part1 | 0x20010000..0x20011000 | 4096 | 232 | 160 | 69 % |
| part2 | 0x20018000..0x20019000 | 4096 | 1864 | 152 | 8 % |
| kernel | 0x20000000..0x20001290 | 4752 | 4480 | 1140 | 25 % |

Commands:

- `probe-rs download --chip nRF52840_xxAA --probe 1366:1061:001050279833 --disable-progressbars /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/no-jump-tables/thumbv7em-none-eabihf/release/hil-stimulus`
- `probe-rs reset --chip nRF52840_xxAA --probe 1366:1061:001050279833`
- `probe-rs download --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/response/nrf52840_response/thumbv7em-none-eabihf/release/p1-demo`
- `probe-rs download --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --binary-format hex --reset /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/stack/nrf52840_response/paint.hex`
