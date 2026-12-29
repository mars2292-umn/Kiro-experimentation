//! The recomputation of every R26.2 value class from the declared values,
//! and the comparison with the Task_Model's derived values (`check_model`)
//! and with the tables extracted from the binary (`check_binary`).

use crate::image::{self, Image, LayoutImg, Tables};
use crate::model::{Model, Region};
use crate::Outcome;

/// The Kernel-owned peripherals of each Target (R15.6, PR-29): the time
/// base and the core peripherals a Partition may never own. The checker's
/// own list, kept in step with the Generator's Target table by the
/// comparison on the conformance Application.
pub fn kernel_owned(target: &str) -> &'static [&'static str] {
    match target {
        "nrf52840" | "nrf52840_coverage" => &["CLOCK", "TIMER0", "WDT", "PPI"],
        "qemu-mps2-an386" => &["CMSDK_TIMER0", "CMSDK_TIMER1"],
        _ => &[],
    }
}

/// The pins of each Target a Partition may declare (R15.8), as the
/// number of pins of each port: the nRF52840 has P0.00 to P0.31 and P1.00
/// to P1.15 (Product Specification, GPIO); the QEMU board models none.
/// The checker's own table.
pub fn pin_ports(target: &str) -> &'static [u8] {
    match target {
        "nrf52840" | "nrf52840_coverage" => &[32, 16],
        _ => &[],
    }
}

/// Whether `name` is a pin of the Target, written as the declaration
/// writes it: `P`, the port's digit, `_`, the pin in two digits (`P0_28`).
pub fn pin_of(target: &str, name: &str) -> bool {
    let b = name.as_bytes();
    if b.len() != 5 || b[0] != b'P' || b[2] != b'_' || !b[1].is_ascii_digit() || !b[3].is_ascii_digit() || !b[4].is_ascii_digit() {
        return false;
    }
    let (port, pin) = ((b[1] - b'0') as usize, (b[3] - b'0') * 10 + (b[4] - b'0'));
    pin_ports(target).get(port).is_some_and(|n| pin < *n)
}

/// The Kernel peripheral intervals of each Target's layout (R16.2): the
/// Private Peripheral Bus (Armv7-M, 0xE0000000, 1 MiB: the core
/// peripherals PR-22 reserves to the Kernel) first, then the register
/// windows of the Kernel-owned peripherals in the order of
/// `kernel_owned`, as `(name, base, size_log2)`. The checker's own table.
pub fn kernel_windows(target: &str) -> Vec<(&'static str, u64, u8)> {
    let mut out = vec![("PPB", 0xE000_0000, 20)];
    let windows: &[(&str, u64)] = match target {
        "nrf52840" | "nrf52840_coverage" => &[("CLOCK", 0x4000_0000), ("TIMER0", 0x4000_8000), ("WDT", 0x4001_0000), ("PPI", 0x4001_F000)],
        "qemu-mps2-an386" => &[("CMSDK_TIMER0", 0x4000_0000), ("CMSDK_TIMER1", 0x4000_1000)],
        _ => &[],
    };
    out.extend(windows.iter().map(|(n, b)| (*n, *b, 12u8)));
    out
}

/// The peripherals of each Target and the base of each one's 4 KiB
/// register block (nRF52840 Product Specification, the instantiation
/// table; Application Note 386, the CMSDK memory map). The checker's own
/// table: a Partition's window is compared with it (R16.5, DD-07;
/// 2026-11-29: until then a window's base was the Task_Model's with
/// nothing to compare it with).
pub fn peripheral_bases(target: &str) -> &'static [(&'static str, u64)] {
    match target {
        "nrf52840" | "nrf52840_coverage" => &[
            ("CLOCK", 0x4000_0000),
            ("RADIO", 0x4000_1000),
            ("UARTE0", 0x4000_2000),
            ("SPIM0", 0x4000_3000),
            ("SPIM1", 0x4000_4000),
            ("GPIOTE", 0x4000_6000),
            ("SAADC", 0x4000_7000),
            ("TIMER0", 0x4000_8000),
            ("TIMER1", 0x4000_9000),
            ("TIMER2", 0x4000_A000),
            ("RTC0", 0x4000_B000),
            ("WDT", 0x4001_0000),
            ("RTC1", 0x4001_1000),
            ("TIMER3", 0x4001_A000),
            ("PWM0", 0x4001_C000),
            ("PPI", 0x4001_F000),
            ("P0", 0x5000_0000),
        ],
        "qemu-mps2-an386" => &[
            ("CMSDK_TIMER0", 0x4000_0000),
            ("CMSDK_TIMER1", 0x4000_1000),
            ("CMSDK_DUALTIMER", 0x4000_2000),
            ("CMSDK_UART0", 0x4000_4000),
            ("CMSDK_UART1", 0x4000_5000),
            ("CMSDK_GPIO0", 0x4001_0000),
        ],
        _ => &[],
    }
}

/// The interrupt lines of each Target (the vector table has 16 words and
/// one per line). The checker's own table.
pub fn irq_lines(target: &str) -> usize {
    match target {
        "nrf52840" | "nrf52840_coverage" => 48,
        "qemu-mps2-an386" => 32,
        _ => 0,
    }
}

/// The handlers of exceptions 1 to 15 by their symbols (Armv7-M ARM
/// B1.5.2; DD-01), `None` for a reserved word: the reset, the NMI, the
/// HardFault, the three configurable faults, the supervisor call; the
/// debug monitor, PendSV and SysTick, which the Kernel does not use, go
/// to the default handler. The checker's own table.
pub const EXCEPTION_HANDLERS: [Option<&str>; 15] = [
    Some("Reset"),
    Some("rsk_nmi_entry"),
    Some("rsk_hardfault_entry"),
    Some("rsk_memmanage_entry"),
    Some("rsk_busfault_entry"),
    Some("rsk_usagefault_entry"),
    None,
    None,
    None,
    None,
    Some("rsk_svc_entry"),
    Some("rsk_default_entry"),
    None,
    Some("rsk_default_entry"),
    Some("rsk_default_entry"),
];

/// The handler of every interrupt line (DD-01: one stub, which reads the
/// exception number and consults the bindings).
pub const INTERRUPT_HANDLER: &str = "rsk_irq_entry";

/// The vector table of the binary against the one the layout and the
/// exception numbers call for (2026-11-29; R12.4, DD-01): it lies at the
/// base of the Kernel's flash, word 0 is the top of the Kernel's RAM (the
/// initial main stack pointer), words 1 to 15 are the handlers of
/// `EXCEPTION_HANDLERS` in that order with the Thumb bit and 0 where a
/// word is reserved, and one word per interrupt line of the Target is
/// `INTERRUPT_HANDLER`. Until this date the order of the table was the
/// entry crate's array and nothing compared it: a handler in another
/// exception's place would have been taken for that exception.
/// `symbol` gives the address of a handler by its name. The comparison is
/// `tables_v::first_difference`, verified.
pub fn check_vectors(m: &Model, address: u32, words: &[u32], symbol: &dyn Fn(&str) -> Option<u32>, out: &mut Outcome) {
    out.mismatch(".vector_table address", format!("0x{:08x}", m.kernel_flash.base), format!("0x{address:08x}"));
    let Some(top) = derive_v::size_of(m.kernel_ram.size_log2).and_then(|s| m.kernel_ram.base.checked_add(s)).and_then(|t| u32::try_from(t).ok()) else {
        out.require(".vector_table[0]", false, "the top of the Kernel's RAM within 32 bits", "beyond");
        return;
    };
    // The initial main stack pointer (2026-12-03): since the Kernel's
    // stack is at the bottom of the Kernel's RAM with its data above it
    // (R16.5), the pointer is no longer the top of that RAM but a place
    // inside it, 8-byte aligned (the procedure call standard), which the
    // linker computes from the sizes of the data sections. That the data
    // lies above it is the Link_Checker's rule on the stack's place.
    let base = u32::try_from(m.kernel_ram.base).unwrap_or(u32::MAX);
    let sp_ok = words.first().is_some_and(|w| *w > base && *w <= top && w % 8 == 0);
    let mut expected = vec![if sp_ok { words[0] } else { top }];
    let mut names: Vec<String> = vec![format!("the initial main stack pointer, inside the Kernel's RAM (above 0x{base:08x}, at most 0x{top:08x}) and 8-byte aligned")];
    let mut handler = |name: Option<&str>, out: &mut Outcome| match name {
        None => (0, "reserved".to_string()),
        Some(n) => match symbol(n) {
            Some(a) => (a | 1, format!("`{n}`")),
            None => {
                out.require(format!("handler `{n}`"), false, "a symbol of the binary", "absent");
                (0, format!("`{n}` (absent)"))
            }
        },
    };
    for name in EXCEPTION_HANDLERS {
        let (word, text) = handler(name, out);
        expected.push(word);
        names.push(text);
    }
    let (irq, text) = handler(Some(INTERRUPT_HANDLER), out);
    for _ in 0..irq_lines(&m.target) {
        expected.push(irq);
        names.push(text.clone());
    }
    match crate::tables_v::first_difference(&expected, &words.to_vec()) {
        None => out.checked += expected.len(),
        Some(i) => match (expected.get(i), words.get(i)) {
            (Some(e), Some(w)) => out.require(format!(".vector_table[{i}]"), false, format!("0x{e:08x}, {}", names[i]), format!("0x{w:08x}")),
            _ => out.require(".vector_table length", false, format!("{} words (16 and one per interrupt line of `{}`)", expected.len(), m.target), format!("{} words", words.len())),
        },
    }
}

/// The programmable PPI channels of each Target (docs/pacemaker PM33.1).
/// The checker's own table.
pub fn ppi_channels(target: &str) -> usize {
    match target {
        "nrf52840" | "nrf52840_coverage" => 20,
        _ => 0,
    }
}

/// docs/pacemaker PM33.4: the channel table recomputed from the Task_Model,
/// per channel the addresses of its event, task and fork registers (0: no
/// fork), with every rule of PM33.1 and PM33.2 checked on the way: the
/// channel number is the position, there are no more channels than the
/// Target has, each register is a word at an event or a task offset of a
/// peripheral, its address is that offset from the base of the window
/// through which a Partition owns the peripheral (the layout's, which this
/// checker recomputes), and one Partition owns every peripheral of the
/// channel. A register that fails a rule is reported and recomputed as 0.
pub fn expected_ppi(m: &Model, out: &mut Outcome) -> Vec<[u32; 3]> {
    let limit = ppi_channels(&m.target);
    out.require("ppi (PM33.1): channels", m.ppi.len() <= limit, format!("at most {limit} on Target `{}`", m.target), m.ppi.len());
    // (owning Partition, window base) of a peripheral.
    let owner = |per: &str| {
        m.partitions.iter().find_map(|p| p.windows.iter().find(|w| w.peripherals.iter().any(|x| x == per)).filter(|_| p.peripherals.iter().any(|x| x == per)).map(|w| (p.id.as_str(), w.region.base)))
    };
    let mut table = Vec::new();
    for (i, c) in m.ppi.iter().enumerate() {
        out.mismatch(format!("ppi {}.channel", c.id), i, c.channel);
        let mut owners: Vec<&str> = Vec::new();
        let mut register = |what: &str, r: &crate::model::PpiRegister, lo: u64, hi: u64| -> u32 {
            let item = format!("ppi {}.{what}", c.id);
            let placed = r.offset % 4 == 0 && r.offset >= lo && r.offset < hi;
            out.require(format!("{item}.offset"), placed, format!("a multiple of 4 from 0x{lo:03x} to 0x{:03x}", hi - 4), format!("0x{:03x}", r.offset));
            match owner(&r.peripheral) {
                Some((partition, base)) => {
                    owners.push(partition);
                    // Checked (the audit of 2026-12-05, finding 56; until
                    // 2026-12-06 an offset near 2^64 made this sum panic
                    // or wrap): a sum beyond 64 bits is no address.
                    match base.checked_add(r.offset) {
                        Some(expected) => {
                            out.mismatch(format!("{item}.address"), format!("0x{expected:08x}"), format!("0x{:08x}", r.address));
                            if placed {
                                u32::try_from(expected).unwrap_or(0)
                            } else {
                                0
                            }
                        }
                        None => {
                            out.require(format!("{item}.address"), false, "an address within 64 bits", format!("base 0x{base:08x} + offset 0x{:x}", r.offset));
                            0
                        }
                    }
                }
                None => {
                    out.require(format!("{item}.peripheral ({})", r.peripheral), false, "a peripheral owned by a Partition (PM33.2)", "owned by none");
                    0
                }
            }
        };
        let event = register("event", &c.event, 0x100, 0x200);
        let task = register("task", &c.task, 0, 0x100);
        let fork = match &c.fork {
            Some(f) => register("fork", f, 0, 0x100),
            None => 0,
        };
        out.require(format!("ppi {} (PM33.2): owner", c.id), owners.windows(2).all(|w| w[0] == w[1]), "one Partition owns every peripheral of the channel", format!("{owners:?}"));
        table.push([event, task, fork]);
    }
    table
}

/// The channel table's image: the tail of the configuration image
/// (`rsk_gen::derive::ppi_bytes`, `rsk_kernel::arch::cm4::ppi`). Empty
/// when there is no channel.
pub fn ppi_image(table: &[[u32; 3]]) -> Vec<u8> {
    let mut out = Vec::new();
    if table.is_empty() {
        return out;
    }
    out.push(table.len() as u8);
    for (i, row) in table.iter().enumerate() {
        out.push(i as u8);
        for word in row {
            out.extend_from_slice(&word.to_le_bytes());
        }
    }
    out
}

/// docs/pacemaker PM33.4: the binary's channels against the recomputed
/// table. `image` is the whole configuration image, whose tail must be the
/// table's image; `symbol` is the content of `RSK_PPI`, the table the
/// Kernel writes from, absent exactly when there is no channel. Returns the
/// length of the tables' part of the image, when the image is long enough.
pub fn check_ppi_binary(table: &[[u32; 3]], image: &[u8], symbol: Option<&[u8]>, out: &mut Outcome) -> Option<usize> {
    let tail = ppi_image(table);
    let words: Vec<u8> = table.iter().flatten().flat_map(|w| w.to_le_bytes()).collect();
    match symbol {
        None => out.require("RSK_PPI", table.is_empty(), "present when the Task_Model declares PPI channels", "absent from the binary"),
        Some(found) => {
            out.require("RSK_PPI", !table.is_empty(), "absent when the Task_Model declares no PPI channel", "present in the binary");
            out.require("RSK_PPI (PM33.4): the table the Kernel writes", found == words.as_slice(), format!("{} channels: {table:08x?}", table.len()), format!("{} bytes: {found:02x?}", found.len()));
        }
    }
    let Some(head) = image.len().checked_sub(tail.len()) else {
        out.require("CONFIG image: PPI channels (PM33.4)", false, format!("{} bytes of channels at its end", tail.len()), format!("an image of {} bytes", image.len()));
        return None;
    };
    if !tail.is_empty() {
        out.require("CONFIG image: PPI channels (PM33.4)", image[head..] == tail[..], format!("{tail:02x?}"), format!("{:02x?}", &image[head..]));
    }
    Some(head)
}

/// The EasyDMA channels of a peripheral in the Kernel's table (DD-08): the
/// pointer and count register pairs the Kernel mediates, each stopped on
/// a stop of the owning Partition. This tool's own table (R26.1).
pub fn dma_channels(target: &str, peripheral: &str) -> u64 {
    match (target, peripheral) {
        ("nrf52840" | "nrf52840_coverage", "SPIM0" | "SPIM1") => 2,
        ("qemu-mps2-an386", "CMSDK_GPIO0") => 1,
        _ => 0,
    }
}

/// R14.10, R24.1 (2026-12-04): the stop and restart bound of Partition
/// `p`, recomputed from the model's own lists: the Tasks and Resources
/// that name it, the EasyDMA channels of its windows' peripherals, and the
/// Endpoint roles bound to its Tasks.
pub fn stop_work(m: &Model, p: &crate::model::Partition) -> [u64; 4] {
    let tasks = m.tasks.iter().filter(|t| t.partition == p.id).count() as u64;
    let resources = m.resources.iter().filter(|r| r.partition == p.id).count() as u64;
    let dma = p.windows.iter().flat_map(|w| w.peripherals.iter()).map(|x| dma_channels(&m.target, x)).sum();
    let roles = m
        .endpoints
        .iter()
        .flat_map(|e| e.roles.iter())
        .filter(|(task, _)| m.tasks.iter().any(|t| &t.id == task && t.partition == p.id))
        .count() as u64;
    [tasks, resources, dma, roles]
}

/// The EasyDMA-capable peripherals of each Target (DD-08): their windows
/// are read-only to the owning Partition.
pub fn easy_dma(target: &str) -> &'static [&'static str] {
    match target {
        "nrf52840" | "nrf52840_coverage" => &["RADIO", "UARTE0", "SPIM0", "SPIM1", "SAADC", "PWM0"],
        // The QEMU spike's EasyDMA stand-in (rsk-gen target.rs, task 14).
        "qemu-mps2-an386" => &["CMSDK_GPIO0"],
        _ => &[],
    }
}

use crate::derive_v;

/// DD-02: the NVIC priority byte of a Task level (3 implemented bits).
/// The computation is `derive_v::encode_level` (verified; until 2026-11-13
/// a level above 8 underflowed here before its range was reported).
pub fn encode_level(level: u64) -> u64 {
    derive_v::encode_level(level)
}

/// The region arithmetic is `derive_v`'s (verified, free of overflow for
/// every base and size; until 2026-11-13 a `size_log2` of 64 or more
/// overflowed the shift, and a base near the top of the address space the
/// sum).
fn size_text(r: &Region) -> String {
    match derive_v::size_of(r.size_log2) {
        Some(s) => s.to_string(),
        None => format!("2^{}", r.size_log2),
    }
}

fn disjoint(a: &Region, b: &Region) -> bool {
    derive_v::disjoint(a.base, a.size_log2, b.base, b.size_log2)
}

fn aligned(r: &Region) -> bool {
    derive_v::aligned(r.base, r.size_log2)
}

/// The recomputed values against the Task_Model's derived values.
pub fn check_model(m: &Model, out: &mut Outcome) {
    // docs/pacemaker PM33: the fixed PPI channels (every rule is reported
    // by the recomputation itself).
    let _ = expected_ppi(m, out);
    // Ceilings (R8.7, R23): the maximum Priority of the accessors.
    for res in &m.resources {
        let mut priorities: Vec<u64> = Vec::new();
        for a in &res.accessors {
            match m.task_index(a) {
                Some(t) => priorities.push(m.tasks[t].priority),
                None => out.require(format!("{}.accessors", res.id), false, "a declared Task", format!("`{a}` (no such Task)")),
            }
        }
        let ceiling = derive_v::ceiling_of(&priorities);
        out.mismatch(format!("{}.ceiling", res.id), ceiling, res.ceiling);
        // Every accessor lists the Resource, and the Resource's Partition is theirs.
        for a in &res.accessors {
            if let Some(t) = m.task_index(a) {
                out.require(format!("{a}.resources"), m.tasks[t].resources.contains(&res.id), format!("contains {}", res.id), "absent");
                out.mismatch(format!("{}.partition (accessor {a})", res.id), &m.tasks[t].partition, &res.partition);
            }
        }
    }
    // Priority-to-hardware mapping (DD-02): every Task level once, ascending,
    // with its encoding; the Kernel level is 0.
    let priorities: Vec<u64> = m.tasks.iter().map(|t| t.priority).collect();
    let levels = derive_v::levels_of(&priorities);
    let expected_map: Vec<(u64, u64)> = levels.iter().map(|&l| (l, encode_level(l))).collect();
    out.mismatch("priority_map", format!("{expected_map:?}"), format!("{:?}", m.priority_map));
    out.mismatch("kernel_levels", "[0]", format!("{:?}", m.kernel_levels));
    for t in &m.tasks {
        out.require(format!("{}.priority", t.id), (1..=7).contains(&t.priority), "1 to 7", t.priority);
    }
    // Nesting depths (PR-07): the number of Resources the Task accesses.
    for t in &m.tasks {
        out.mismatch(format!("{}.nesting_depth", t.id), t.resources.len(), t.nesting_depth);
        for r in &t.resources {
            match m.resources.iter().find(|x| &x.id == r) {
                Some(res) => out.require(format!("{}.accessors", res.id), res.accessors.contains(&t.id), format!("contains {}", t.id), "absent"),
                None => out.require(format!("{}.resources", t.id), false, "a declared Resource", format!("`{r}` (no such Resource)")),
            }
        }
    }
    // Capacities (R23.4): the lock stack holds every Task's nested sections at
    // once; the timer queue holds a slot per declared timed event plus the
    // end-of-operation and housekeeping slots (R9.4); the log capacity is declared.
    let depths: Vec<u64> = m.tasks.iter().map(|t| t.resources.len() as u64).collect();
    match derive_v::sum_checked(&depths) {
        // At least one slot: the Generator's floor (`derive`: the sum, or 1
        // for an Application whose Tasks access no Resource, the Kernel's
        // lock stack being an array of the capacity). Until 2026-11-17 the
        // floor was missing here, and such an Application (the HIL
        // stimulus) was reported with "expected 0, found 1".
        Some(depth_sum) => out.mismatch("capacities.lock_stack", depth_sum.max(1), m.lock_stack),
        None => out.require("capacities.lock_stack", false, "a sum within 64 bits", "overflow"),
    }
    // Slots (R9.4, `tables_v::slot_plan`, verified): in the Tasks' order a
    // release slot (a Periodic_Task, or a Sporadic_Task that does not
    // discard), a deadline slot and a Budget slot; the capacity is those
    // and the Kernel's two. Until 2026-11-29 three slots were expected for
    // every Task, the Generator's count only when no Sporadic_Task
    // discards.
    out.require("capacities.event_log", m.event_log > 0, "> 0", m.event_log);
    match crate::tables_v::slot_plan(m) {
        Some((plan, slots)) => {
            out.mismatch("capacities.timer_slots", slots, m.timer_slots);
            for (t, s) in m.tasks.iter().zip(plan.iter()) {
                out.mismatch(format!("{}.slots.release", t.id), s.release.unwrap_or(image::NO_SLOT as u64), t.slot_release);
                out.mismatch(format!("{}.slots.deadline", t.id), s.deadline, t.slot_deadline);
                out.mismatch(format!("{}.slots.budget", t.id), s.budget, t.slot_budget);
            }
        }
        None => out.require("capacities.timer_slots", false, "a count within 64 bits", "overflow"),
    }
    // Vectors: dispatch vectors ascend with the Task index (DD-03).
    for w in m.tasks.windows(2) {
        out.require(format!("{}.vector", w[1].id), w[1].vector > w[0].vector, format!("> {}", w[0].vector), w[1].vector);
    }
    // Declared timing: deadline within period or MIT, positive budget.
    for t in &m.tasks {
        out.require(format!("{}.deadline_ticks", t.id), t.deadline_ticks > 0 && t.deadline_ticks <= t.period_ticks, format!("1 to {}", t.period_ticks), t.deadline_ticks);
        out.require(format!("{}.budget_cycles", t.id), t.budget_cycles > 0, "> 0", t.budget_cycles);
    }
    // R14.10, R24.1 (2026-12-04): the stop and restart bound of each
    // Partition is the one its own Tasks, Resources, windows and Endpoint
    // roles give.
    for p in &m.partitions {
        let w = stop_work(m, p);
        for (k, name) in ["tasks", "resources", "dma_channels", "endpoint_roles"].iter().enumerate() {
            out.mismatch(format!("{}.stop_work.{name}", p.id), w[k], p.stop_work[k]);
        }
    }
    // Kernel-owned peripherals (R15.6) and single ownership (PR-28).
    let owned_by_kernel = kernel_owned(&m.target);
    let dma = easy_dma(&m.target);
    let bases: Vec<crate::tables_v::PerAddr> = peripheral_bases(&m.target).iter().map(|(n, b)| crate::tables_v::PerAddr { name: n.to_string(), base: *b }).collect();
    let mut seen: Vec<&str> = Vec::new();
    let mut seen_pins: Vec<&str> = Vec::new();
    for p in &m.partitions {
        for per in &p.peripherals {
            out.require(format!("{}.peripherals ({per})", p.id), !owned_by_kernel.contains(&per.as_str()), "a Partition-assignable peripheral", "Kernel-owned (R15.6)");
            out.require(format!("{}.peripherals ({per})", p.id), !seen.contains(&per.as_str()), "owned by one Partition", "owned twice");
            seen.push(per);
        }
        // R15.8 (2026-12-29; the audit of 2026-12-22, H7): a declared pin
        // is a pin of the Target and has one owner.
        for pin in &p.pins {
            out.require(format!("{}.pins ({pin})", p.id), pin_of(&m.target, pin), format!("a pin of the Target `{}`", m.target), "no pin of it (R15.8)");
            out.require(format!("{}.pins ({pin})", p.id), !seen_pins.contains(&pin.as_str()), "declared by one Partition", "declared twice (R15.8)");
            seen_pins.push(pin);
        }
        // MPU permissions (DD-07, DD-08, R16.5).
        out.require(format!("{}.mpu.code", p.id), aligned(&p.code), "an aligned power-of-two region", format!("{:?}", p.code));
        out.require(format!("{}.mpu.ram", p.id), aligned(&p.ram), "an aligned power-of-two region", format!("{:?}", p.ram));
        out.require(format!("{}.regions.stack", p.id), derive_v::stack_fits(p.stack, p.ram.size_log2), format!("1 to {}", size_text(&p.ram)), p.stack);
        // R24.5, R16.5 (the audit of 2026-12-05, finding 55): each region
        // is the one the rule gives for the declared bytes (its size, the
        // subregions it disables, its usable bytes), and the stack lies
        // within the usable bytes of the RAM, the part the MPU view
        // enables. Until 2026-12-06 neither the declared bytes nor the
        // usable bytes were read, the subregion byte was compared with the
        // binary's only, and the stack with the whole power-of-two size.
        for (name, bytes, min, r, usable) in [("code", p.code_bytes, 5u8, &p.code, p.code_usable), ("ram", p.ram_bytes, 8u8, &p.ram, p.ram_usable)] {
            out.require(
                format!("{}.mpu.{name} (R24.5: the region of the declared {bytes} bytes)", p.id),
                derive_v::region_from(bytes, min, r.size_log2, r.srd, usable),
                format!("the smallest power-of-two size of at least 2^{min} that holds them, the fewest whole subregions that hold them usable, the ones above them disabled"),
                format!("size_log2 {}, srd 0x{:02x}, usable_bytes {usable}", r.size_log2, r.srd),
            );
        }
        out.require(format!("{}.regions.stack (R16.5: within the usable bytes of the RAM region)", p.id), derive_v::stack_usable(p.stack, p.ram_usable), format!("1 to {}", p.ram_usable), p.stack);
        out.require(format!("{}.mpu.code/ram", p.id), disjoint(&p.code, &p.ram), "disjoint", "overlapping");
        for k in [&m.kernel_flash, &m.shared_code, &m.kernel_ram] {
            out.require(format!("{}.mpu vs Kernel regions", p.id), disjoint(&p.code, k) && disjoint(&p.ram, k), "disjoint", "overlapping");
        }
        let mut windowed: Vec<&str> = Vec::new();
        for w in &p.windows {
            // The window lies on the registers of the peripherals it names
            // (`tables_v::window_check`, verified; 2026-11-29).
            match crate::tables_v::window_check(&bases, &w.peripherals, w.region.base) {
                None => out.checked += 1,
                Some(i) => match w.peripherals.get(i) {
                    Some(x) => out.require(
                        format!("{}.mpu.windows (0x{:08x}) base ({x})", p.id, w.region.base),
                        false,
                        match crate::tables_v::base_of(&bases, x) {
                            Some(b) => format!("0x{b:08x}, the register block of {x}"),
                            None => format!("a peripheral of the Target `{}`", m.target),
                        },
                        format!("0x{:08x}", w.region.base),
                    ),
                    None => out.require(format!("{}.mpu.windows (0x{:08x}) peripherals", p.id, w.region.base), false, "at least one peripheral", "none"),
                },
            }
            out.require(format!("{}.mpu.windows (0x{:08x})", p.id, w.region.base), aligned(&w.region) && w.region.size_log2 == 12, "a 4 KiB aligned window", format!("{:?}", w.region));
            let any_dma = w.peripherals.iter().any(|x| dma.contains(&x.as_str()));
            out.mismatch(format!("{}.mpu.windows (0x{:08x}).read_only", p.id, w.region.base), any_dma, w.read_only);
            for x in &w.peripherals {
                out.require(format!("{}.mpu.windows ({x})", p.id), p.peripherals.contains(x), "an owned peripheral", "not owned");
                windowed.push(x);
            }
        }
        for per in &p.peripherals {
            out.require(format!("{}.peripherals ({per})", p.id), windowed.contains(&per.as_str()), "a window", "no window");
        }
    }
    // The regions the Target fixes (finding 55): no subregion disabled, the
    // smallest size that holds the usable bytes the model states.
    for (name, r, usable) in [("kernel_flash", &m.kernel_flash, m.kernel_usable[0]), ("shared_code", &m.shared_code, m.kernel_usable[1]), ("kernel_ram", &m.kernel_ram, m.kernel_usable[2])] {
        out.require(
            format!("layout.{name} (R24.5: size, subregions and usable bytes)"),
            derive_v::fixed_region(r.size_log2, r.srd, usable),
            "no subregion disabled, and the smallest power-of-two size of at least 32 bytes that holds the usable bytes",
            format!("size_log2 {}, srd 0x{:02x}, usable_bytes {usable}", r.size_log2, r.srd),
        );
    }
    for pair in [(&m.kernel_flash, &m.shared_code), (&m.kernel_flash, &m.kernel_ram), (&m.shared_code, &m.kernel_ram)] {
        out.require("layout (Kernel regions)", disjoint(pair.0, pair.1), "disjoint", "overlapping");
    }
    // The Kernel peripheral intervals (R16.2): the PPB and every Kernel-owned
    // peripheral, each with its register window, and no Partition interval
    // over any of them (what the verified layout keeps and the Kernel checks
    // at boot).
    let expected = kernel_windows(&m.target);
    out.mismatch("layout.kernel_windows (count)", expected.len(), m.kernel_windows.len());
    for (k, (name, base, size_log2)) in expected.iter().enumerate() {
        let Some(w) = m.kernel_windows.get(k) else { continue };
        out.mismatch(format!("layout.kernel_windows[{k}].peripherals"), format!("{name:?}"), format!("{:?}", w.peripherals.join(",")));
        out.mismatch(format!("layout.kernel_windows[{k}].base ({name})"), format!("0x{base:08x}"), format!("0x{:08x}", w.region.base));
        out.mismatch(format!("layout.kernel_windows[{k}].size_log2 ({name})"), *size_log2, w.region.size_log2);
        out.require(format!("layout.kernel_windows[{k}] ({name})"), aligned(&w.region), "an aligned power-of-two region", format!("{:?}", w.region));
        out.mismatch(format!("layout.kernel_windows[{k}].read_only ({name}: a Kernel interval, not a Partition's read-only window)"), false, w.read_only);
        out.require(format!("layout.kernel_windows[{k}] vs shared code"), disjoint(&w.region, &m.shared_code), "disjoint", "overlapping");
        for p in &m.partitions {
            out.require(format!("{}.mpu vs Kernel peripheral interval {name} (R16.2)", p.id), disjoint(&p.code, &w.region) && disjoint(&p.ram, &w.region), "disjoint", "overlapping");
            for win in &p.windows {
                out.require(format!("{}.mpu.windows (0x{:08x}) vs Kernel peripheral interval {name} (R16.2)", p.id, win.region.base), disjoint(&win.region, &w.region), "disjoint", "overlapping");
            }
        }
    }
    for (i, a) in m.partitions.iter().enumerate() {
        for b in &m.partitions[i + 1..] {
            out.require(format!("{}/{} regions", a.id, b.id), disjoint(&a.code, &b.code) && disjoint(&a.ram, &b.ram), "disjoint", "overlapping");
            // R16.7 (2026-11-13): no Partition's RAM, which it writes, lies
            // over another Partition's code. Until this date only code
            // against code and RAM against RAM were compared.
            out.require(format!("{}/{} regions (RAM against code)", a.id, b.id), disjoint(&a.code, &b.ram) && disjoint(&a.ram, &b.code), "disjoint", "overlapping");
        }
    }
}

/// The Link_Checker's stack bounds (`rsk-stack-bounds/1`, R37.4) against
/// the declared stack regions (R26.2): every Partition has a bound, its
/// `available` is the declared size, and the bound fits; the Kernel MSP
/// bound is within the bytes available, and those within the Kernel's RAM
/// as the Task_Model states it. With `binary` (the hash of the binary the
/// Config_Checker was given, R33.3), the export's `binary` is that hash
/// (audit of 2026-12-20, low): until then nothing tied the file to the
/// binary, and the bounds of another build of the same Task_Model passed.
pub fn check_stack_bounds(m: &Model, bounds: &serde_json::Value, binary: Option<&str>, out: &mut Outcome) -> Result<(), String> {
    let schema = bounds.get("schema").and_then(|v| v.as_str()).unwrap_or("");
    if schema != "rsk-stack-bounds/1" {
        return Err(format!("stack bounds: unsupported schema `{schema}`"));
    }
    if let Some(hash) = binary {
        let theirs = bounds.get("binary").and_then(|v| v.as_str()).unwrap_or("absent");
        out.mismatch("stack bounds: the binary they were computed from (R37.4)", hash, theirs);
    }
    let regions = bounds.get("regions").and_then(|v| v.as_array()).ok_or("stack bounds: no regions")?;
    for p in &m.partitions {
        match regions.iter().find(|r| r.get("name").and_then(|v| v.as_str()) == Some(p.id.as_str()) && r.get("kind").and_then(|v| v.as_str()) == Some("partition")) {
            Some(r) => {
                let bound = r.get("bound").and_then(|v| v.as_u64()).unwrap_or(u64::MAX);
                let available = r.get("available").and_then(|v| v.as_u64()).unwrap_or(0);
                out.mismatch(format!("{}.regions.stack (Link_Checker's view of the declared size)", p.id), p.stack, available);
                out.require(format!("{}.regions.stack (worst case {bound})", p.id), bound <= p.stack, format!(">= {bound}"), p.stack);
            }
            None => out.require(format!("{}.regions.stack", p.id), false, "a Link_Checker bound", "none"),
        }
    }
    match regions.iter().find(|r| r.get("kind").and_then(|v| v.as_str()) == Some("msp")) {
        Some(r) => {
            // R26.2 (the audit of 2026-12-05, finding 58): the comparison
            // is this checker's own. Until 2026-12-06 it repeated the
            // Link_Checker's `ok` flag, so a bound above the room, and a
            // room larger than the Kernel's RAM, passed with `ok: true`.
            let number = |k: &str| r.get(k).and_then(|v| v.as_u64());
            let text = |k: &str| r.get(k).map_or("absent".to_string(), |v| v.to_string());
            match (number("bound"), number("available")) {
                (Some(bound), Some(available)) => {
                    out.require(format!("kernel MSP (worst case {bound})"), bound <= available, format!("at most the {available} bytes available"), bound);
                    // The room is below `_stack_start`, inside the Kernel's
                    // RAM, so it is no more than the RAM's usable bytes as
                    // the Task_Model states them (`layout.kernel_ram`).
                    let ram = derive_v::size_of(m.kernel_ram.size_log2).map_or(0, |size| size.min(m.kernel_usable[2]));
                    out.require("kernel MSP (bytes available against layout.kernel_ram)", available <= ram, format!("at most {ram}"), available);
                    out.mismatch("kernel MSP (the Link_Checker's `ok` against its own numbers)", bound <= available, text("ok"));
                }
                _ => out.require("kernel MSP", false, "`bound` and `available` as numbers", format!("bound {}, available {}", text("bound"), text("available"))),
            }
        }
        None => out.require("kernel MSP", false, "a Link_Checker bound", "none"),
    }
    Ok(())
}

/// The `LAYOUT` image extracted from the binary against the Task_Model's
/// MPU values (R26.2 MPU permissions, R16.7) and its checksums.
/// The `LAYOUT` image the Task_Model calls for (R16.7, R26.4): every
/// interval, every window slot (an unused one is `(0, 5)`, not read-only)
/// and each Partition's stack size, from the model's MPU values.
pub fn expected_layout(m: &Model) -> Result<LayoutImg, String> {
    // The layout is `tables_v::build_layout`'s (verified, 2026-11-26);
    // this function words its refusals.
    use crate::tables_v::LayoutErr;
    let beyond = |what: &str, base: u64| format!("{what}: base 0x{base:x} beyond 32 bits");
    let slots = |what: &str, n: usize, max: usize| format!("{what}: {n} windows, the table has {max} slots");
    crate::tables_v::build_layout(m).map_err(|e| match e {
        LayoutErr::KernelWindowBase => "the Kernel: a window base beyond 32 bits".to_string(),
        LayoutErr::WindowBase(p) => format!("{}: a window base beyond 32 bits", m.partitions[p].id),
        LayoutErr::PartitionBase(p, which) => {
            let part = &m.partitions[p];
            beyond(&part.id, if which == 0 { part.code.base } else { part.ram.base })
        }
        LayoutErr::Stack(p) => format!("{}: stack size beyond 32 bits", m.partitions[p].id),
        LayoutErr::Windows(p) => slots(&m.partitions[p].id, m.partitions[p].windows.len(), image::MAX_WINDOWS),
        LayoutErr::KernelBase(which) => match which {
            0 => beyond("kernel_flash", m.kernel_flash.base),
            1 => beyond("shared_code", m.shared_code.base),
            _ => beyond("kernel_ram", m.kernel_ram.base),
        },
        LayoutErr::KernelWindows => slots("the Kernel", m.kernel_windows.len(), image::MAX_KERNEL_WINDOWS),
    })
}

pub fn check_layout_binary(m: &Model, img: &Image, l: &LayoutImg, out: &mut Outcome) {
    // The verdict (2026-11-21): the image is, byte for byte, the encoding of
    // the layout the Task_Model calls for (`image_v::layout_image_is`,
    // proven). The items after it name the fields for the reader.
    let whole = "LAYOUT image as a whole (R16.7, R26.4)";
    match expected_layout(m) {
        Ok(expected) => out.require(whole, crate::image_v::layout_image_is(&img.bytes, &expected), "the encoding of the layout the Task_Model calls for", "another image (the items that follow name the fields)"),
        Err(why) => out.require(whole, false, "a layout that the Task_Model's values fit", why),
    }
    let computed = image::crc32(&img.bytes);
    out.mismatch("RSK_LAYOUT_CHECKSUM (CRC-32 of the extracted image)", format!("0x{computed:08x}"), format!("0x{:08x}", img.stored_checksum));
    out.mismatch("task_model.layout_checksum", format!("0x{computed:08x}"), format!("0x{:08x}", m.layout_checksum));
    let same = |item: &str, want: &Region, got: &image::IntervalImg, out: &mut Outcome| {
        out.mismatch(format!("{item}.base"), want.base, got.base);
        out.mismatch(format!("{item}.size_log2"), want.size_log2, got.size_log2);
        out.mismatch(format!("{item}.srd"), want.srd, got.srd);
    };
    same("LAYOUT.kernel_flash", &m.kernel_flash, &l.kernel_flash, out);
    same("LAYOUT.shared_code", &m.shared_code, &l.shared_code, out);
    same("LAYOUT.kernel_ram", &m.kernel_ram, &l.kernel_ram, out);
    out.mismatch("LAYOUT.kernel_window_count", m.kernel_windows.len(), l.kernel_window_count);
    for (k, slot) in l.kernel_windows.iter().enumerate() {
        let want = m.kernel_windows.get(k).map_or((0u64, 5u8), |win| (win.region.base, win.region.size_log2));
        out.mismatch(format!("LAYOUT.kernel_windows[{k}]"), format!("{:?}", want), format!("{:?}", (slot.0 as u64, slot.1)));
    }
    out.mismatch("LAYOUT.NP", m.partitions.len(), l.partitions.len());
    for (p, part) in m.partitions.iter().enumerate() {
        let Some(c) = l.partitions.get(p) else { continue };
        let item = |f: &str| format!("LAYOUT.partitions[{p}].{f} ({})", part.id);
        same(&item("code"), &part.code, &c.code, out);
        same(&item("ram"), &part.ram, &c.ram, out);
        out.mismatch(item("stack_size"), part.stack, c.stack_size);
        out.mismatch(item("window_count"), part.windows.len(), c.window_count);
        for (w, slot) in c.windows.iter().enumerate() {
            let want = part.windows.get(w).map_or((0u64, 5u8), |win| (win.region.base, win.region.size_log2));
            out.mismatch(item(&format!("windows[{w}]")), format!("{:?}", want), format!("{:?}", (slot.0 as u64, slot.1)));
            // DD-08 (audit finding 1): the view maps the window read-only exactly when the model says so.
            out.mismatch(item(&format!("windows[{w}].read_only")), part.windows.get(w).is_some_and(|win| win.read_only), slot.2);
        }
    }
}

/// The `CONFIG` tables the Task_Model calls for (R26.4): every field of
/// every entry from the declared values, the Ceilings recomputed from the
/// accessors' Priorities, the slot count from the Task count. `Err` names
/// the first value that has no place in the Kernel's table.
pub fn expected_tables(m: &Model) -> Result<Tables, String> {
    // The tables are `tables_v::build_tables`'s (verified, 2026-11-26:
    // field by field the model's values, no value truncated); this
    // function words its refusals.
    use crate::tables_v::{BuildErr, Field};
    crate::tables_v::build_tables(m).map_err(|e| match e {
        BuildErr::Narrow(field, v) => {
            let what = match field {
                Field::Priority => "priority",
                Field::Budget => "budget",
                Field::SlotRelease => "slot_release",
                Field::SlotDeadline => "slot_deadline",
                Field::SlotBudget => "slot_budget",
                Field::Ceiling => "ceiling",
                Field::MitThreshold => "mit_threshold",
                Field::SlotCount => "slot_count",
            };
            format!("{what} = {v} does not fit the table's field")
        }
        BuildErr::TaskPartition(i) => format!("{}: no Partition `{}`", m.tasks[i].id, m.tasks[i].partition),
        BuildErr::ResourcePartition(i) => format!("{}: no Partition `{}`", m.resources[i].id, m.resources[i].partition),
        BuildErr::Level(p) => format!("Partition `{}`: no level `{}`", m.partitions[p].id, m.partitions[p].level),
        BuildErr::Response(p, which) => {
            let part = &m.partitions[p];
            let name = match which {
                0 => &part.fault,
                1 => &part.overrun,
                _ => &part.deadline_miss,
            };
            format!("Partition `{}`: no response `{name}`", part.id)
        }
    })
}

/// The tables extracted from the binary against the declared values
/// (R26.4), and the checksums (R25.2).
/// `tables_len`: the length of the tables' part of the image; what follows
/// it is the PPI channels' image, checked by `check_ppi_binary` (the whole
/// image when there is no channel). The checksum covers the whole image.
pub fn check_binary(m: &Model, img: &Image, tables_len: usize, t: &Tables, out: &mut Outcome) {
    // The verdict (2026-11-21): the image is, byte for byte, the encoding of
    // the tables the Task_Model calls for (`image_v::image_is`, proven:
    // every byte read in order, none left over, every field of every entry
    // compared). The items after it name the fields for the reader.
    let item = "CONFIG image as a whole (R26.4)";
    match expected_tables(m) {
        Ok(expected) => out.require(item, crate::image_v::image_is(&img.bytes[..tables_len.min(img.bytes.len())], &expected), "the encoding of the tables the Task_Model calls for", "another image (the items that follow name the fields)"),
        Err(why) => out.require(item, false, "tables that the Task_Model's values fit", why),
    }
    let computed = image::crc32(&img.bytes);
    out.mismatch("RSK_CONFIG_CHECKSUM (CRC-32 of the extracted image)", format!("0x{computed:08x}"), format!("0x{:08x}", img.stored_checksum));
    out.mismatch("task_model.config_checksum", format!("0x{computed:08x}"), format!("0x{:08x}", m.config_checksum));
    out.mismatch("CONFIG.NT", m.tasks.len(), t.tasks.len());
    out.mismatch("CONFIG.NR", m.resources.len(), t.resources.len());
    out.mismatch("CONFIG.NP", m.partitions.len(), t.partitions.len());
    out.mismatch("CONFIG.operating_duration", m.operating_duration_ticks, t.operating_duration);
    out.mismatch("CONFIG.slot_count", crate::tables_v::slot_plan(m).map_or(u64::MAX, |x| x.1), t.slot_count as u64);
    for (i, task) in m.tasks.iter().enumerate() {
        let Some(c) = t.tasks.get(i) else { continue };
        let item = |f: &str| format!("CONFIG.tasks[{i}].{f} ({})", task.id);
        out.mismatch(item("priority"), task.priority, c.priority);
        out.mismatch(item("partition"), m.partition_index(&task.partition).map_or(255, |p| p as u8), c.partition);
        out.mismatch(item("kind"), if task.sporadic { image::KIND_SPORADIC } else { image::KIND_PERIODIC }, c.kind);
        out.mismatch(item("offset"), task.offset_ticks, c.offset);
        out.mismatch(item("period/mit"), task.period_ticks, c.period);
        out.mismatch(item("deadline"), task.deadline_ticks, c.deadline);
        out.mismatch(item("budget"), task.budget_cycles, c.budget);
        let policy = match task.mit_policy.as_deref() {
            Some("discard") => image::MIT_DISCARD,
            _ => image::MIT_DEFER,
        };
        out.mismatch(item("mit_policy"), policy, c.mit_policy);
        out.mismatch(item("fpu"), task.fpu, c.fpu);
        if let (Some(a), Some(b), Some(d)) = (t.slot_release.get(i), t.slot_deadline.get(i), t.slot_budget.get(i)) {
            out.mismatch(item("slot_release"), task.slot_release, *a);
            out.mismatch(item("slot_deadline"), task.slot_deadline, *b);
            out.mismatch(item("slot_budget"), task.slot_budget, *d);
        }
        for (r, res) in m.resources.iter().enumerate() {
            if let Some(row) = t.access.get(i) {
                if let Some(bit) = row.get(r) {
                    out.mismatch(format!("CONFIG.access[{i}][{r}] ({} / {})", task.id, res.id), res.accessors.contains(&task.id), *bit);
                }
            }
        }
    }
    for (r, res) in m.resources.iter().enumerate() {
        let Some(c) = t.resources.get(r) else { continue };
        let ceiling = res.accessors.iter().filter_map(|a| m.task_index(a)).map(|i| m.tasks[i].priority).max().unwrap_or(0);
        out.mismatch(format!("CONFIG.resources[{r}].ceiling ({})", res.id), ceiling, c.ceiling);
        out.mismatch(format!("CONFIG.resources[{r}].partition ({})", res.id), m.partition_index(&res.partition).map_or(255, |p| p as u8), c.partition);
    }
    for (p, part) in m.partitions.iter().enumerate() {
        let Some(c) = t.partitions.get(p) else { continue };
        let item = |f: &str| format!("CONFIG.partitions[{p}].{f} ({})", part.id);
        out.mismatch(item("level"), image::level_code(&part.level).map_or("?".to_string(), |v| v.to_string()), c.level);
        out.mismatch(item("fault_response"), image::response_code(&part.fault).map_or("?".to_string(), |v| v.to_string()), c.fault_response);
        out.mismatch(item("overrun_response"), image::response_code(&part.overrun).map_or("?".to_string(), |v| v.to_string()), c.overrun_response);
        out.mismatch(item("deadline_response"), image::response_code(&part.deadline_miss).map_or("?".to_string(), |v| v.to_string()), c.deadline_response);
        out.mismatch(item("mit_threshold"), part.mit_threshold, c.mit_threshold);
    }
}

/// The receives of a local type as the Task_Model renders it
/// (`rec X.T`, `peer!{L(p).T, ..}`, `peer?{L(p).T, ..}`, `end`, a
/// recursion variable): (the sending role's name, the label, whether the
/// message has a payload), one entry per branch of each receive. A text
/// that is not of this form is refused.
pub fn receives_of(text: &str) -> Result<Vec<(String, String, bool)>, String> {
    fn ident(s: &[u8], at: &mut usize) -> Option<String> {
        let start = *at;
        while *at < s.len() && (s[*at].is_ascii_alphanumeric() || s[*at] == b'_') {
            *at += 1;
        }
        (*at > start).then(|| String::from_utf8_lossy(&s[start..*at]).into_owned())
    }
    fn take(s: &[u8], at: &mut usize, c: u8) -> Result<(), String> {
        if s.get(*at) == Some(&c) {
            *at += 1;
            Ok(())
        } else {
            Err(format!("`{}` expected at byte {}", c as char, *at))
        }
    }
    fn ty(s: &[u8], at: &mut usize, depth: u32, out: &mut Vec<(String, String, bool)>) -> Result<(), String> {
        if depth > 64 {
            return Err("nested more than 64 deep".to_string());
        }
        let name = ident(s, at).ok_or_else(|| format!("a name expected at byte {}", *at))?;
        if name == "rec" && s.get(*at) == Some(&b' ') {
            *at += 1;
            ident(s, at).ok_or_else(|| format!("a recursion variable expected at byte {}", *at))?;
            take(s, at, b'.')?;
            return ty(s, at, depth + 1, out);
        }
        let receive = match s.get(*at) {
            Some(b'!') => false,
            Some(b'?') => true,
            // `end` or a recursion variable.
            _ => return Ok(()),
        };
        *at += 1;
        take(s, at, b'{')?;
        loop {
            let label = ident(s, at).ok_or_else(|| format!("a label expected at byte {}", *at))?;
            take(s, at, b'(')?;
            let start = *at;
            let mut open = 1u32;
            while open > 0 {
                match s.get(*at) {
                    Some(b'(') => open += 1,
                    Some(b')') => open -= 1,
                    Some(_) => {}
                    None => return Err("a payload without its closing parenthesis".to_string()),
                }
                *at += 1;
            }
            let payload = *at - 1 > start;
            if receive {
                out.push((name.clone(), label, payload));
            }
            take(s, at, b'.')?;
            ty(s, at, depth + 1, out)?;
            if s.get(*at) == Some(&b',') {
                *at += 1;
                take(s, at, b' ')?;
            } else {
                break;
            }
        }
        take(s, at, b'}')
    }
    let s = text.as_bytes();
    let (mut at, mut out) = (0usize, Vec::new());
    ty(s, &mut at, 0, &mut out)?;
    if at != s.len() {
        return Err(format!("text after the type at byte {at}"));
    }
    Ok(out)
}

/// R42.4 (audit finding 2 of 2026-11-13; restated 2026-12-22 after the
/// audit of 2026-12-20, M2): `validates[r][f]`, the edges on which the
/// Kernel accepts a rejection report: role `r` declares a validation
/// function for a message it receives from role `f`, and `f` is of
/// another Partition of lower Criticality_Level. Recomputed from the
/// Task_Model alone: the Partitions and levels by its indices, and what a
/// role receives from whom by the plain form's rule (two roles, each
/// receives the payload from the other) or, for a Protocol, by the role's
/// own local type as the model renders it (`receives_of`). Until
/// 2026-12-22 the flag was computed as the Generator computed it before
/// its change of 2026-12-21, for every such `f` once `r` declared any
/// function, and the two tools disagreed on an Endpoint whose validating
/// role receives nothing with a payload from one of its lower peers.
pub fn validation_edges(m: &Model, e: &crate::model::Endpoint) -> Result<Vec<Vec<bool>>, String> {
    let part_of = |r: usize| e.roles.get(r).and_then(|(task, _)| m.task_index(task)).and_then(|t| m.partition_index(&m.tasks[t].partition));
    // Per role: (label, the sender's role index) of what it receives with a payload.
    let mut received: Vec<Vec<(Option<String>, usize)>> = Vec::new();
    for r in 0..e.roles.len() {
        let mut row = Vec::new();
        if !e.protocol {
            if e.roles.len() == 2 {
                row.push((None, 1 - r));
            }
        } else if e.validated.get(r).is_some_and(|v| !v.is_empty()) {
            let name = e.role_names.get(r).map(String::as_str).unwrap_or("");
            let text = e.projections.iter().find(|(role, _)| role == name).map(|(_, t)| t.as_str()).ok_or_else(|| format!("Endpoint `{}`: role `{name}` declares a validation function and the Task_Model has no local type of it", e.id))?;
            for (from, label, payload) in receives_of(text).map_err(|why| format!("Endpoint `{}`: the local type of role `{name}` is not read ({why})", e.id))? {
                let f = e.role_names.iter().position(|n| *n == from).ok_or_else(|| format!("Endpoint `{}`: the local type of role `{name}` receives from `{from}`, which is no role of the Endpoint", e.id))?;
                if payload {
                    row.push((Some(label), f));
                }
            }
        }
        received.push(row);
    }
    let mut out = Vec::new();
    for r in 0..image::MAX_ROLES {
        let mut row = Vec::new();
        for f in 0..image::MAX_ROLES {
            row.push(match (part_of(r), part_of(f)) {
                (Some(pr), Some(pf)) => {
                    pr != pf
                        && m.partitions[pr].level < m.partitions[pf].level
                        && received.get(r).is_some_and(|got| got.iter().any(|(label, from)| *from == f && e.validated.get(r).is_some_and(|v| v.contains(label))))
                }
                _ => false,
            });
        }
        out.push(row);
    }
    Ok(out)
}

/// R26.4 for the Endpoint table (task 21.2): the Kernel's table against
/// the Task_Model's Endpoints, recomputed independently: each capacity and
/// payload as declared, the role Tasks and their Partitions by the model's
/// indices, the arrival-release flags from the Tasks' sources, and the
/// storage offsets as the running sum of `2 * capacity * payload`.
/// The Endpoint table the Task_Model calls for (task 21.2, R26.4), with
/// the storage size: recomputed as `check_endpoints` describes.
pub fn expected_endpoints(m: &Model) -> Result<(Vec<image::EndpointCfg>, u32), String> {
    let mut out = Vec::new();
    let mut offset: u64 = 0;
    for e in &m.endpoints {
        if !(2..=image::MAX_ROLES).contains(&e.roles.len()) {
            return Err(format!("Endpoint `{}`: {} roles", e.id, e.roles.len()));
        }
        let part_of = |r: usize| e.roles.get(r).and_then(|(task, _)| m.task_index(task)).and_then(|t| m.partition_index(&m.tasks[t].partition));
        let (mut tasks, mut partitions, mut release) = (Vec::new(), Vec::new(), Vec::new());
        let validates = validation_edges(m, e)?;
        for r in 0..image::MAX_ROLES {
            let ti = e.roles.get(r).and_then(|(task, _)| m.task_index(task));
            tasks.push(ti.map_or(255, |t| t as u8));
            partitions.push(part_of(r).map_or(255, |p| p as u8));
            release.push(e.roles.get(r).is_some_and(|(_, release)| *release));
        }
        out.push(image::EndpointCfg {
            capacity: u8::try_from(e.capacity).map_err(|_| format!("Endpoint `{}`: capacity {}", e.id, e.capacity))?,
            payload: u16::try_from(e.payload_bytes).map_err(|_| format!("Endpoint `{}`: payload {}", e.id, e.payload_bytes))?,
            roles: e.roles.len() as u8,
            tasks,
            partitions,
            release,
            storage: u32::try_from(offset).map_err(|_| format!("Endpoint `{}`: storage offset {offset}", e.id))?,
            validates,
        });
        // Checked (the audit of 2026-12-05, finding 56): a product or sum
        // beyond 64 bits is a discrepancy to report, not a panic.
        let roles = e.roles.len() as u64;
        offset = roles
            .checked_mul(roles)
            .and_then(|n| n.checked_mul(e.capacity))
            .and_then(|n| n.checked_mul(e.payload_bytes))
            .and_then(|n| offset.checked_add(n))
            .ok_or_else(|| format!("Endpoint `{}`: storage of {} roles squared, capacity {} and payload {} bytes beyond 64 bits", e.id, roles, e.capacity, e.payload_bytes))?;
    }
    Ok((out, u32::try_from(offset).map_err(|_| format!("Endpoint storage of {offset} bytes"))?))
}

/// The image of the stop and restart counts the Task_Model calls for:
/// per Partition in order, the four counts of `stop_work` as little-endian
/// 16-bit values (`rsk_gen::emit::stop_work_bytes`). `None`: a count that
/// 16 bits do not hold.
pub fn expected_stop_work(m: &Model) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    for p in &m.partitions {
        for c in stop_work(m, p) {
            out.extend_from_slice(&u16::try_from(c).ok()?.to_le_bytes());
        }
    }
    Some(out)
}

/// R14.10, R24.1, R26.4: the binary's record of the stop and restart
/// counts is, byte for byte, the image of the counts the Task_Model's own
/// lists give, and its checksum is the image's.
pub fn check_stop_work_binary(m: &Model, img: &Image, out: &mut Outcome) {
    let whole = "STOP_WORK image as a whole (R14.10, R24.1, R26.4)";
    match expected_stop_work(m) {
        Some(expected) => {
            out.require(whole, img.bytes == expected, "the encoding of the counts the Task_Model calls for", "another image (the items that follow name the counts)");
            out.mismatch("STOP_WORK.partitions", m.partitions.len(), img.bytes.len() / 8);
            for (i, p) in m.partitions.iter().enumerate() {
                let w = stop_work(m, p);
                for (k, name) in ["tasks", "resources", "dma_channels", "endpoint_roles"].iter().enumerate() {
                    if let Some(b) = img.bytes.get(i * 8 + k * 2..i * 8 + k * 2 + 2) {
                        out.mismatch(format!("STOP_WORK[{}].{name}", p.id), w[k], u16::from_le_bytes([b[0], b[1]]) as u64);
                    }
                }
            }
        }
        None => out.require(whole, false, "counts that 16 bits hold", "a count above 65,535"),
    }
    let computed = image::crc32(&img.bytes);
    out.mismatch("RSK_STOP_WORK_CHECKSUM (CRC-32 of the extracted image)", format!("0x{computed:08x}"), format!("0x{:08x}", img.stored_checksum));
}

pub fn check_endpoints(m: &Model, img: &Image, table: &[image::EndpointCfg], storage_bytes: u32, out: &mut Outcome) {
    // The verdict (2026-11-21): the image is, byte for byte, the encoding of
    // the table the Task_Model calls for (`image_v::endpoint_image_is`,
    // proven). The items after it name the fields for the reader.
    let whole = "ENDPOINT image as a whole (R26.4)";
    match expected_endpoints(m) {
        Ok((expected, bytes)) => out.require(whole, crate::image_v::endpoint_image_is(&img.bytes, &expected, bytes), "the encoding of the Endpoint table the Task_Model calls for", "another image (the items that follow name the fields)"),
        Err(why) => out.require(whole, false, "an Endpoint table that the Task_Model's values fit", why),
    }
    let computed = image::crc32(&img.bytes);
    out.mismatch("RSK_ENDPOINT_CHECKSUM (CRC-32 of the extracted image)", format!("0x{computed:08x}"), format!("0x{:08x}", img.stored_checksum));
    out.mismatch("ENDPOINTS.count", m.endpoints.len(), table.len());
    let mut offset: u64 = 0;
    for (i, e) in m.endpoints.iter().enumerate() {
        let item = |f: &str| format!("ENDPOINTS[{i}].{f} ({})", e.id);
        let Some(c) = table.get(i) else { continue };
        out.mismatch(item("capacity"), e.capacity, c.capacity);
        out.mismatch(item("payload"), e.payload_bytes, c.payload);
        out.require(item("payload % 4"), e.payload_bytes % 4 == 0 && e.payload_bytes >= 4, "a multiple of 4, at least 4", e.payload_bytes);
        out.mismatch(item("storage"), offset, c.storage);
        // Task 21.7: two to four roles; the slots beyond them are 0xFF / false.
        out.mismatch(item("roles"), e.roles.len() as u8, c.roles);
        out.require(item("roles in range"), (2..=4).contains(&e.roles.len()), "2 to 4", e.roles.len());
        for r in 0..4 {
            match e.roles.get(r) {
                Some((task, release)) => {
                    let ti = m.task_index(task);
                    out.mismatch(item(&format!("tasks[{r}]")), ti.map_or(255, |t| t as u8), c.tasks[r]);
                    out.mismatch(item(&format!("partitions[{r}]")), ti.and_then(|t| m.partition_index(&m.tasks[t].partition)).map_or(255, |p| p as u8), c.partitions[r]);
                    out.mismatch(item(&format!("release[{r}]")), *release, c.release[r]);
                }
                None => {
                    out.mismatch(item(&format!("tasks[{r}]")), 255u8, c.tasks[r]);
                    out.mismatch(item(&format!("partitions[{r}]")), 255u8, c.partitions[r]);
                    out.mismatch(item(&format!("release[{r}]")), false, c.release[r]);
                }
            }
        }
        // R42.4: the Kernel accepts a rejection report of role r against
        // role f exactly on the edges of `validation_edges`.
        match validation_edges(m, e) {
            Ok(edges) => {
                for r in 0..4 {
                    for f in 0..4 {
                        out.mismatch(item(&format!("validates[{r}][{f}]")), edges[r][f], c.validates[r][f]);
                    }
                }
            }
            Err(why) => out.require(item("validates"), false, "validation edges the Task_Model's values give", why),
        }
        // Checked (the audit of 2026-12-05, finding 56; until 2026-12-06 a
        // capacity and a payload whose product exceeds 64 bits made this
        // sum panic or wrap): the offsets after such an Endpoint are not
        // recomputed, and the discrepancy says why.
        let roles = e.roles.len() as u64;
        match roles.checked_mul(roles).and_then(|n| n.checked_mul(e.capacity)).and_then(|n| n.checked_mul(e.payload_bytes)).and_then(|n| offset.checked_add(n)) {
            Some(next) => offset = next,
            None => {
                out.require(item("storage bytes"), false, "a size within 64 bits", format!("{roles} roles squared, capacity {} and payload {} bytes", e.capacity, e.payload_bytes));
                break;
            }
        }
    }
    out.mismatch("ENDPOINT_STORAGE_BYTES", offset, storage_bytes);
}

/// R14.5 (2026-11-29): the linker's zero table against the layout. A
/// Partition's restart zeroes the range of entry `p + 1`
/// (`hw::partition_reinit`), so entry 0 is to lie in the Kernel's RAM and
/// entry `p + 1` in Partition `p`'s RAM above its stack, one entry per
/// region and no more than the Kernel walks (`tables_v::init_table_check`,
/// verified). `table` is `image::init_table`'s; `None` (no symbol) is a
/// discrepancy: a Kernel that restarts Partitions walks the table.
pub fn check_init_table(m: &Model, table: Option<&[(u32, u32)]>, out: &mut Outcome) {
    let Some(table) = table else {
        out.require("__rsk_bss_table", false, "present in the binary", "absent");
        return;
    };
    // `within`: the bytes of the region that count, from its base. For a
    // Partition they are the usable bytes of its RAM (finding 55 of the
    // audit of 2026-12-05: until 2026-12-06 the whole power-of-two size,
    // so that an entry in the subregions the MPU view disables passed).
    let span_of = |base: u64, size_log2: u8, within: Option<u64>, skip: u64| match derive_v::size_of(size_log2).map(|size| within.map_or(size, |w| w.min(size))) {
        Some(len) if skip <= len => crate::tables_v::Span { base: base.saturating_add(skip), len: len - skip },
        _ => crate::tables_v::Span { base, len: 0 },
    };
    let mut spans = vec![span_of(m.kernel_ram.base, m.kernel_ram.size_log2, None, 0)];
    spans.extend(m.partitions.iter().map(|p| span_of(p.ram.base, p.ram.size_log2, Some(p.ram_usable), p.stack)));
    let entries: Vec<crate::tables_v::InitEntry> = table.iter().map(|(start, end)| crate::tables_v::InitEntry { start: *start, end: *end }).collect();
    match crate::tables_v::init_table_check(&entries, &spans) {
        None => out.checked += entries.len(),
        Some(i) => {
            let whose = |i: usize| if i == 0 { "the Kernel's RAM".to_string() } else { format!("the RAM of Partition `{}` above its stack", m.partitions[i - 1].id) };
            match (table.get(i), spans.get(i)) {
                (Some((start, end)), Some(s)) => out.require(
                    format!("__rsk_bss_table[{i}] (R14.5)"),
                    false,
                    format!("a range of whole words in 0x{:08x}..0x{:08x}, {}", s.base, s.base.saturating_add(s.len), whose(i)),
                    format!("0x{start:08x}..0x{end:08x}"),
                ),
                _ => out.require(
                    "__rsk_bss_table (R14.5)",
                    false,
                    format!("{} entries (the Kernel and {} Partitions), at most {}", spans.len(), m.partitions.len(), crate::tables_v::INIT_RANGES),
                    format!("{} entries", table.len()),
                ),
            }
        }
    }
}

/// The audit's low finding 29 (2026-12-05): the reset handler copies the
/// Kernel's initialized data from flash to RAM by the linker's copy table
/// (`__rsk_data_table`), before any check of the boot runs. Until this
/// date no tool read the table. It must hold one entry, as the Generator
/// writes it: a range of whole words inside the Kernel's RAM, loaded from
/// a range of the same length inside the Kernel's flash. `table` is
/// `image::data_table`'s; `None` (no symbol) is a discrepancy. Plain Rust
/// with checked arithmetic, not a verified function.
pub fn check_data_table(m: &Model, table: Option<&[(u32, u32, u32)]>, out: &mut Outcome) {
    let Some(table) = table else {
        out.require("__rsk_data_table", false, "present in the binary", "absent");
        return;
    };
    if table.len() != 1 {
        out.require("__rsk_data_table (R16.1)", false, "1 entry (the Kernel's initialized data)", format!("{} entries", table.len()));
        return;
    }
    let (start, end, load) = (table[0].0 as u64, table[0].1 as u64, table[0].2 as u64);
    let inside = |r: &crate::model::Region, lo: u64, hi: u64| match derive_v::size_of(r.size_log2).and_then(|size| r.base.checked_add(size)) {
        Some(top) => r.base <= lo && hi <= top,
        None => false,
    };
    let whole = start <= end && start % 4 == 0 && end % 4 == 0 && load % 4 == 0;
    let ok = whole && inside(&m.kernel_ram, start, end) && inside(&m.kernel_flash, load, load + (end - start));
    if ok {
        out.checked += 1;
    } else {
        out.require(
            "__rsk_data_table[0] (R16.1)",
            false,
            "a range of whole words inside the Kernel's RAM, loaded from a range of that length inside the Kernel's flash",
            format!("0x{start:08x}..0x{end:08x} loaded from 0x{load:08x}"),
        );
    }
}

/// R16.1 for the Endpoint storage (2026-11-21): the Kernel's statements
/// about whole messages (`send_message_ok`, `recv_message_ok`) hold under
/// `storage_placed`, a fact of the linked configuration that no Kernel
/// code tests. It is established here, of each binary: the storage static
/// has the size the Endpoint image states, starts at a word, holds every
/// Endpoint's slots at a word-aligned offset, and shares no byte with any
/// Partition's RAM interval of the `LAYOUT` image, none of which reaches
/// the last byte of the address space (`image_v::storage_placed_ok`,
/// proven). The items after the verdict name the parts for the reader.
/// A binary without Endpoints has no operation the fact is needed for.
pub fn check_storage_placement(layout: &LayoutImg, table: &[image::EndpointCfg], storage_bytes: u32, symbol: Option<(u32, u32)>, out: &mut Outcome) {
    if table.is_empty() {
        out.notes.push("binary: no Endpoints, the Endpoint storage's placement is not needed (R16.1)".to_string());
        return;
    }
    let whole = "Endpoint storage placement as a whole (R16.1)";
    let Some((base, size)) = symbol else {
        out.require(whole, false, "the symbol rsk_system::ENDPOINT_STORAGE", "absent from the binary");
        return;
    };
    out.notes.push(format!("binary: rsk_system::ENDPOINT_STORAGE {size} bytes at 0x{base:08x}"));
    out.mismatch("ENDPOINT_STORAGE symbol size against ENDPOINT_STORAGE_BYTES", storage_bytes, size);
    out.require(
        whole,
        crate::image_v::storage_placed_ok(layout, &table.to_vec(), base, storage_bytes),
        "word-aligned, every Endpoint's slots inside it, apart from every Partition's RAM",
        "not so (the items that follow name the part)",
    );
    // 2026-12-03: no two Endpoints share a byte of the storage (verified:
    // `image_v::storage_apart_ok`). Until this date each Endpoint's range
    // and the total were bounded, and that the ranges are apart rested on
    // the two running sums (the Generator's and this tool's).
    out.require(
        "Endpoint storage ranges (R39.2)",
        crate::image_v::storage_apart_ok(&table.to_vec()),
        "no two Endpoints' slots share a byte",
        "two Endpoints' ranges overlap",
    );
    out.require("ENDPOINT_STORAGE address % 4", base % 4 == 0, 0, base % 4);
    // 2026-11-22: inside the Kernel's RAM interval, which no Partition's
    // MPU view lets a Job write (the premise of the Kernel's statement that
    // the storage keeps its words between entries).
    let (klo, khi) = (u64::from(layout.kernel_ram.base), u64::from(layout.kernel_ram.base) + (1u64 << layout.kernel_ram.size_log2.min(63)));
    out.require(
        "ENDPOINT_STORAGE inside LAYOUT.kernel_ram",
        crate::image_v::storage_in_kernel_ram_ok(&layout.kernel_ram, base, storage_bytes),
        format!("inside [0x{klo:08x}, 0x{khi:08x})"),
        format!("[0x{base:08x}, 0x{:08x})", u64::from(base) + u64::from(storage_bytes)),
    );
    for (i, c) in table.iter().enumerate() {
        let bytes = u64::from(c.roles) * u64::from(c.roles) * u64::from(c.capacity) * u64::from(c.payload);
        out.require(format!("ENDPOINTS[{i}].storage % 4"), c.storage % 4 == 0, 0, c.storage % 4);
        out.require(format!("ENDPOINTS[{i}] slots end inside the storage"), u64::from(c.storage) + bytes <= u64::from(storage_bytes), format!("at most {storage_bytes}"), u64::from(c.storage) + bytes);
    }
    let (lo, hi) = (u64::from(base), u64::from(base) + u64::from(storage_bytes));
    for (p, pl) in layout.partitions.iter().enumerate() {
        let (rlo, rhi) = (u64::from(pl.ram.base), u64::from(pl.ram.base) + (1u64 << pl.ram.size_log2.min(63)));
        out.require(format!("LAYOUT.partitions[{p}].ram ends below 0xffffffff"), rhi <= 0xFFFF_FFFF, "at most 0xffffffff", format!("0x{rhi:x}"));
        out.require(
            format!("LAYOUT.partitions[{p}].ram apart from the Endpoint storage"),
            rhi <= lo || hi <= rlo,
            format!("no byte of [0x{lo:08x}, 0x{hi:08x})"),
            format!("[0x{rlo:08x}, 0x{rhi:08x})"),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEMO: &str = include_str!("../../../apps/p1-demo/gen/task_model.json");

    fn demo() -> Model {
        Model::parse(&serde_json::from_str(DEMO).unwrap()).unwrap()
    }

    /// R42.4 (2026-12-22; audit of 2026-12-20, M2): the receives of a
    /// local type are read from its text, and a rejection report is
    /// accepted only against a role that sends the validating role a
    /// message it validates. The demo's `triangle`: `ctl` validates `Ack`,
    /// which `sink` sends it, so the edge is `ctl` against `sink` and not
    /// against `mid`, which sends `ctl` nothing (the edge the rule had until
    /// this date).
    #[test]
    fn r42_4_validation_edges_follow_the_senders_of_validated_labels() {
        let got = |t: &str| receives_of(t).unwrap();
        let r = |from: &str, label: &str, payload: bool| (from.to_string(), label.to_string(), payload);
        assert_eq!(got("rec L.mid!{Req(u32).sink?{Ack(u32).L}, Stop().end}"), [r("sink", "Ack", true)]);
        assert_eq!(got("rec L.ctl?{Req(u32).sink!{Fwd(u32).L}, Stop().sink!{Done().end}}"), [r("ctl", "Req", true), r("ctl", "Stop", false)]);
        assert_eq!(got("a?{M((u8, [u16; 2])).b?{N().end}}"), [r("a", "M", true), r("b", "N", false)]);
        assert_eq!(got("end"), []);
        for bad in ["", "a?{M(u8.end}", "a?{M(u8).end", "a?{M(u8).end} x", "a?{(u8).end}", "rec .end", "a?{M(u8).end,N().end}"] {
            assert!(receives_of(bad).is_err(), "`{bad}` was read");
        }
        let m = demo();
        let edges = |id: &str| {
            let e = m.endpoints.iter().find(|e| e.id == id).expect("the Endpoint");
            let v = validation_edges(&m, e).unwrap();
            let mut set = Vec::new();
            for (r, row) in v.iter().enumerate() {
                for (f, on) in row.iter().enumerate() {
                    if *on {
                        set.push((e.role_names[r].clone(), e.role_names[f].clone()));
                    }
                }
            }
            set
        };
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        // `sink` validates `Fwd`, which `mid` sends it.
        assert_eq!(edges("triangle"), [pair("ctl", "sink"), pair("sink", "mid")]);
        assert_eq!(edges("pingpong"), [pair("ctl", "sink")]);
        // The plain form: the one receiver that validates, against its peer.
        assert_eq!(edges("telemetry").len(), 1);
        // A label the role does not receive gives no edge; a local type
        // that is absent or not read is a refusal.
        let mut other = m.clone();
        let t = other.endpoints.iter_mut().find(|e| e.id == "triangle").unwrap();
        t.validated[0] = vec![Some("Fwd".to_string())];
        assert!(validation_edges(&other, &other.endpoints.iter().find(|e| e.id == "triangle").unwrap().clone()).unwrap()[0].iter().all(|on| !on));
        let mut absent = m.clone();
        let t = absent.endpoints.iter_mut().find(|e| e.id == "triangle").unwrap();
        t.projections.clear();
        assert!(expected_endpoints(&absent).is_err());
        let mut broken = m.clone();
        let t = broken.endpoints.iter_mut().find(|e| e.id == "triangle").unwrap();
        t.projections[0].1 = "rec L.mid!{Req(u32).sink?{Ack(u32).L}".to_string();
        assert!(expected_endpoints(&broken).is_err());
    }

    /// The generated demo Task_Model's derived values are what this
    /// independent recomputation gives (R26.2 against the Generator).
    #[test]
    fn the_demo_task_model_recomputes_without_discrepancy() {
        let mut out = Outcome::default();
        check_model(&demo(), &mut out);
        assert!(out.discrepancies.is_empty(), "{:?}", out.discrepancies);
        assert!(out.checked > 40);
    }

    /// R14.10, R24.1 (2026-12-04): a stop and restart bound that is not the
    /// one the model's own Tasks, Resources, windows and Endpoint roles give
    /// is a discrepancy, each count by its name.
    /// R24.1, R26.4: the binary's record of the stop and restart counts is
    /// compared byte for byte and by its checksum.
    #[test]
    fn r24_1_the_binarys_stop_work_image_is_compared_with_the_models() {
        let m = demo();
        let bytes = expected_stop_work(&m).expect("counts fit");
        assert_eq!(bytes.len(), m.partitions.len() * 8);
        let good = Image { address: 0, stored_checksum: image::crc32(&bytes), bytes: bytes.clone() };
        let mut out = Outcome::default();
        check_stop_work_binary(&m, &good, &mut out);
        assert!(out.discrepancies.is_empty(), "{:?}", out.discrepancies);
        for at in 0..bytes.len() {
            let mut other = bytes.clone();
            other[at] ^= 1;
            let img = Image { address: 0, stored_checksum: image::crc32(&other), bytes: other };
            let mut out = Outcome::default();
            check_stop_work_binary(&m, &img, &mut out);
            assert!(out.discrepancies.iter().any(|d| d.item.starts_with("STOP_WORK image as a whole")), "byte {at} does not matter");
        }
        let stale = Image { address: 0, stored_checksum: image::crc32(&bytes) ^ 1, bytes };
        let mut out = Outcome::default();
        check_stop_work_binary(&m, &stale, &mut out);
        assert!(out.discrepancies.iter().any(|d| d.item.starts_with("RSK_STOP_WORK_CHECKSUM")), "{:?}", out.discrepancies);
    }

    #[test]
    fn r14_10_a_stop_work_count_that_is_not_the_models_is_reported() {
        let mut m = demo();
        let truth = m.partitions[0].stop_work;
        assert_eq!(truth, stop_work(&m, &m.partitions[0]));
        assert!(truth[0] > 0 && truth[3] > 0, "{truth:?}");
        for (k, name) in ["tasks", "resources", "dma_channels", "endpoint_roles"].iter().enumerate() {
            m.partitions[0].stop_work = truth;
            m.partitions[0].stop_work[k] += 1;
            let mut out = Outcome::default();
            check_model(&m, &mut out);
            let item = format!("{}.stop_work.{name}", m.partitions[0].id);
            assert!(out.discrepancies.iter().any(|d| d.item == item), "{:?}", out.discrepancies);
            assert_eq!(out.discrepancies.len(), 1, "{:?}", out.discrepancies);
        }
        // The QEMU Target's EasyDMA stand-in has one channel.
        assert_eq!(dma_channels("qemu-mps2-an386", "CMSDK_GPIO0"), 1);
        assert_eq!(dma_channels("nrf52840", "SPIM0"), 2);
        assert_eq!(dma_channels("nrf52840", "UARTE0"), 0);
    }

    /// docs/pacemaker PM33.6: the Task_Model of a declaration whose
    /// Partition owns TIMER3 and whose Sporadic_Task binds it (the fixture
    /// is the Generator's output, kept equal by rsk-gen's test
    /// `pm33_6_timer3_can_be_owned_bound_and_connected`) recomputes without
    /// discrepancy: the window, the interrupt line and the layout.
    #[test]
    fn the_timer3_task_model_recomputes_without_discrepancy() {
        assert!(TIMER3.contains("\"TIMER3\""));
        let m = Model::parse(&serde_json::from_str(TIMER3).unwrap()).unwrap();
        let mut out = Outcome::default();
        check_model(&m, &mut out);
        assert!(out.discrepancies.is_empty(), "{:?}", out.discrepancies);
        assert!(out.checked > 40);
        expected_layout(&m).unwrap();
        expected_tables(&m).unwrap();
        // The window (0x4001_A000) placed on the Kernel's PPI window
        // (0x4001_F000) is a discrepancy (R16.2).
        let moved = TIMER3.replace("\"base\": 1073848320", "\"base\": 1073868800");
        assert!(moved != TIMER3);
        let m = Model::parse(&serde_json::from_str(&moved).unwrap()).unwrap();
        let mut out = Outcome::default();
        check_model(&m, &mut out);
        assert!(!out.discrepancies.is_empty());
    }

    const TIMER3: &str = include_str!("../fixtures/pm33_6_timer3_task_model.json");

    /// R15.8 (2026-12-29; the audit of 2026-12-22, H7): the pins a
    /// Task_Model gives its Partitions are pins of the Target, each of one
    /// Partition. The checker's table of the Target's pins is its own.
    #[test]
    fn a_pin_the_target_has_not_or_a_pin_of_two_partitions_is_reported() {
        for (name, pin) in [("P0_00", true), ("P0_31", true), ("P1_15", true), ("P1_16", false), ("P0_32", false), ("P2_00", false), ("P0_3", false), ("P0_003", false), ("p0_03", false), ("P0-03", false), ("LED1", false), ("", false)] {
            assert_eq!(pin_of("nrf52840", name), pin, "{name}");
            assert_eq!(pin_of("nrf52840_coverage", name), pin, "{name}");
            assert!(!pin_of("qemu-mps2-an386", name), "{name}");
        }
        let with = |pins: [&[&str]; 2], target: Option<&str>| {
            let mut m = Model::parse(&serde_json::from_str(TIMER3).unwrap()).unwrap();
            assert!(m.partitions.len() >= 2 && m.partitions.iter().all(|p| p.pins.is_empty()));
            for (p, list) in m.partitions.iter_mut().zip(pins) {
                p.pins = list.iter().map(|x| x.to_string()).collect();
            }
            if let Some(t) = target {
                m.target = t.to_string();
            }
            let mut out = Outcome::default();
            check_model(&m, &mut out);
            out.discrepancies.iter().filter(|d| d.item.contains(".pins (")).map(|d| format!("{}: expected {}, found {}", d.item, d.expected, d.found)).collect::<Vec<_>>()
        };
        assert!(with([&["P0_28", "P1_10"], &["P0_29"]], None).is_empty());
        let d = with([&["P0_28", "P1_16"], &[]], None);
        assert!(d.len() == 1 && d[0].contains(".pins (P1_16): expected a pin of the Target `nrf52840`"), "{d:?}");
        let d = with([&["P0_28"], &["P0_29", "P0_28"]], None);
        assert!(d.len() == 1 && d[0].contains(".pins (P0_28): expected declared by one Partition, found declared twice"), "{d:?}");
        let d = with([&["P0_28", "P0_28"], &[]], None);
        assert!(d.len() == 1 && d[0].contains("declared twice"), "{d:?}");
        let d = with([&["P0_28"], &[]], Some("qemu-mps2-an386"));
        assert!(d.iter().any(|x| x.contains(".pins (P0_28): expected a pin of the Target `qemu-mps2-an386`")), "{d:?}");
    }

    /// Audit of 2026-11-29 (R16.5, DD-07): a window lies on the registers
    /// of the peripherals it names. Until this date a window moved to a
    /// free address, a neighbour's registers among them, was no
    /// discrepancy: the checker had no table of the peripherals' addresses.
    #[test]
    fn a_window_that_is_not_on_its_peripherals_registers_is_reported() {
        let altered = |from: &str, to: &str| {
            let text = TIMER3.replace(from, to);
            assert_ne!(text, TIMER3, "`{from}` is not in the fixture");
            let mut out = Outcome::default();
            check_model(&Model::parse(&serde_json::from_str(&text).unwrap()).unwrap(), &mut out);
            out.discrepancies.iter().map(|d| format!("{}: expected {}, found {}", d.item, d.expected, d.found)).collect::<Vec<_>>()
        };
        // TIMER3's window (0x4001_A000) on TIMER4's block, which no table names.
        let moved = altered("\"base\": 1073848320", "\"base\": 1073852416");
        assert!(moved.iter().any(|d| d.contains("mpu.windows (0x4001b000) base (TIMER3): expected 0x4001a000, the register block of TIMER3, found 0x4001b000")), "{moved:?}");
        // A peripheral the Target does not have.
        let mut m = Model::parse(&serde_json::from_str(TIMER3).unwrap()).unwrap();
        let (pi, wi) = m.partitions.iter().enumerate().find_map(|(pi, p)| p.windows.iter().position(|w| w.peripherals.iter().any(|x| x == "TIMER3")).map(|wi| (pi, wi))).unwrap();
        m.partitions[pi].windows[wi].peripherals = vec!["TIMER9".to_string()];
        let mut out = Outcome::default();
        check_model(&m, &mut out);
        assert!(out.discrepancies.iter().any(|d| d.item.ends_with("base (TIMER9)") && d.expected.contains("a peripheral of the Target")), "{:?}", out.discrepancies);
        // A window that names no peripheral grants a block no one owns.
        m.partitions[pi].windows[wi].peripherals = vec![];
        let mut out = Outcome::default();
        check_model(&m, &mut out);
        assert!(out.discrepancies.iter().any(|d| d.item.ends_with("peripherals") && d.found == "none"), "{:?}", out.discrepancies);
    }

    /// The checker's table of register blocks and the Kernel's intervals
    /// name one address for each Kernel-owned peripheral.
    #[test]
    fn the_address_table_agrees_with_the_kernel_intervals() {
        for target in ["nrf52840", "nrf52840_coverage", "qemu-mps2-an386"] {
            let bases = peripheral_bases(target);
            assert!(!bases.is_empty());
            for (name, base, _) in kernel_windows(target).into_iter().filter(|w| w.0 != "PPB") {
                assert_eq!(bases.iter().find(|b| b.0 == name).map(|b| b.1), Some(base), "{target}: {name}");
            }
            let mut names: Vec<&str> = bases.iter().map(|b| b.0).collect();
            names.sort_unstable();
            names.dedup();
            assert_eq!(names.len(), bases.len(), "{target}: a peripheral twice");
        }
    }

    /// Audit of 2026-11-29 (R14.5): a Partition's restart zeroes the range
    /// of entry `p + 1` of the linker's zero table. Until this date
    /// nothing compared the table with the layout.
    #[test]
    fn r14_5_the_zero_table_is_compared_with_the_layout() {
        let m = demo();
        assert!(m.partitions.len() >= 2);
        let k = m.kernel_ram.base as u32;
        let above = |p: usize| (m.partitions[p].ram.base + m.partitions[p].stack) as u32;
        let mut good = vec![(k + 0x100, k + 0x400)];
        good.extend((0..m.partitions.len()).map(|p| (above(p), above(p) + 0x40)));
        let run = |table: Option<&[(u32, u32)]>| {
            let mut out = Outcome::default();
            check_init_table(&m, table, &mut out);
            out.discrepancies.iter().map(|d| format!("{}: {} / {}", d.item, d.expected, d.found)).collect::<Vec<_>>()
        };
        assert!(run(Some(&good)).is_empty(), "{:?}", run(Some(&good)));
        // An empty range is a range.
        let mut t = good.clone();
        t[1].1 = t[1].0;
        assert!(run(Some(&t)).is_empty());
        // Two Partitions' entries exchanged: each restart would zero the other's statics.
        let mut t = good.clone();
        t.swap(1, 2);
        assert!(run(Some(&t))[0].starts_with("__rsk_bss_table[1] (R14.5)"), "{:?}", run(Some(&t)));
        // The Kernel's entry in a Partition's place.
        let mut t = good.clone();
        t[1] = good[0];
        assert!(run(Some(&t))[0].contains(&format!("the RAM of Partition `{}` above its stack", m.partitions[0].id)));
        // A range that reaches down into the Partition's stack; one not of whole words.
        let mut t = good.clone();
        t[1].0 -= 4;
        assert_eq!(run(Some(&t)).len(), 1);
        let mut t = good.clone();
        t[2].1 += 2;
        assert!(run(Some(&t))[0].starts_with("__rsk_bss_table[2]"));
        // An entry short, an entry more, no table.
        assert!(run(Some(&good[..good.len() - 1]))[0].contains(&format!("{} entries", good.len() - 1)));
        let mut t = good.clone();
        t.push((k, k));
        assert!(run(Some(&t))[0].starts_with("__rsk_bss_table (R14.5)"));
        assert!(run(None)[0].contains("absent"));
    }

    /// The audit's low finding 29 (2026-12-05): the copy table of the
    /// reset handler is compared with the Kernel's RAM and flash.
    #[test]
    fn r16_1_the_copy_table_is_compared_with_the_layout() {
        let m = demo();
        let (r, f) = (m.kernel_ram.base as u32, m.kernel_flash.base as u32);
        let rsize = 1u32 << m.kernel_ram.size_log2;
        let fsize = 1u32 << m.kernel_flash.size_log2;
        let good = (r + 0x100, r + 0x140, f + 0x2000);
        let run = |table: Option<&[(u32, u32, u32)]>| {
            let mut out = Outcome::default();
            check_data_table(&m, table, &mut out);
            out.discrepancies.iter().map(|d| format!("{}: {} / {}", d.item, d.expected, d.found)).collect::<Vec<_>>()
        };
        assert!(run(Some(&[good])).is_empty(), "{:?}", run(Some(&[good])));
        // No initialized data: an empty range is a range.
        assert!(run(Some(&[(r + 0x100, r + 0x100, f + 0x2000)])).is_empty());
        // The whole of the Kernel's RAM, from the top of its flash down.
        assert!(run(Some(&[(r, r + 0x40, f + fsize - 0x40)])).is_empty());
        // A range that ends above the Kernel's RAM: the copy would write a Partition's.
        assert!(run(Some(&[(r + rsize - 0x20, r + rsize + 0x20, f)]))[0].starts_with("__rsk_data_table[0] (R16.1)"));
        // One that starts below it; one whose end is below its start.
        assert_eq!(run(Some(&[(r - 4, r + 0x40, f)])).len(), 1);
        assert_eq!(run(Some(&[(r + 0x40, r + 0x20, f)])).len(), 1);
        // Loaded from outside the Kernel's flash, or from a range that runs past its end.
        assert_eq!(run(Some(&[(r + 0x100, r + 0x140, r)])).len(), 1);
        assert_eq!(run(Some(&[(r + 0x100, r + 0x140, f + fsize - 0x20)])).len(), 1);
        // Not whole words.
        assert_eq!(run(Some(&[(r + 0x102, r + 0x140, f)])).len(), 1);
        assert_eq!(run(Some(&[(r + 0x100, r + 0x140, f + 2)])).len(), 1);
        // Two entries, none, no table.
        assert!(run(Some(&[good, good]))[0].contains("2 entries"));
        assert!(run(Some(&[]))[0].contains("0 entries"));
        assert!(run(None)[0].contains("absent"));
    }

    /// Audit of 2026-11-29: the vector table is compared with the
    /// exception numbers. Until this date nothing read its order.
    #[test]
    fn the_vector_table_is_in_the_order_of_the_exception_numbers() {
        let m = demo();
        let symbol = |n: &str| -> Option<u32> {
            ["Reset", "rsk_nmi_entry", "rsk_hardfault_entry", "rsk_memmanage_entry", "rsk_busfault_entry", "rsk_usagefault_entry", "rsk_svc_entry", "rsk_default_entry", "rsk_irq_entry"].iter().position(|x| *x == n).map(|i| 0x100 + 0x20 * i as u32)
        };
        let at = |n: &str| symbol(n).unwrap() | 1;
        let top = (m.kernel_ram.base + (1u64 << m.kernel_ram.size_log2)) as u32;
        let mut good = vec![top, at("Reset"), at("rsk_nmi_entry"), at("rsk_hardfault_entry"), at("rsk_memmanage_entry"), at("rsk_busfault_entry"), at("rsk_usagefault_entry"), 0, 0, 0, 0, at("rsk_svc_entry"), at("rsk_default_entry"), 0, at("rsk_default_entry"), at("rsk_default_entry")];
        good.extend(std::iter::repeat(at("rsk_irq_entry")).take(irq_lines(&m.target)));
        let base = m.kernel_flash.base as u32;
        let run = |address: u32, words: &[u32], symbol: &dyn Fn(&str) -> Option<u32>| {
            let mut out = Outcome::default();
            check_vectors(&m, address, words, symbol, &mut out);
            out.discrepancies.iter().map(|d| format!("{}: {} / {}", d.item, d.expected, d.found)).collect::<Vec<_>>()
        };
        assert!(run(base, &good, &symbol).is_empty(), "{:?}", run(base, &good, &symbol));
        // The HardFault and the MemManage handlers exchanged.
        let mut t = good.clone();
        t.swap(3, 4);
        assert!(run(base, &t, &symbol)[0].starts_with(".vector_table[3]: ") && run(base, &t, &symbol)[0].contains("`rsk_hardfault_entry`"), "{:?}", run(base, &t, &symbol));
        // A handler without the Thumb bit; a handler in a reserved word; a
        // line that does not go to the stub; a table one line short; the
        // stack pointer elsewhere; the table elsewhere; a missing handler.
        let mut t = good.clone();
        t[11] &= !1;
        assert!(run(base, &t, &symbol)[0].starts_with(".vector_table[11]"));
        let mut t = good.clone();
        t[7] = at("rsk_default_entry");
        assert!(run(base, &t, &symbol)[0].contains("reserved"));
        let mut t = good.clone();
        t[16 + 5] = at("rsk_default_entry");
        assert!(run(base, &t, &symbol)[0].starts_with(".vector_table[21]"));
        assert!(run(base, &good[..good.len() - 1], &symbol)[0].starts_with(".vector_table length"));
        // 2026-12-03: the stack pointer is a place inside the Kernel's RAM,
        // 8-byte aligned (until this date: its top, and nothing else).
        let mut t = good.clone();
        t[0] -= 8;
        assert!(run(base, &t, &symbol).is_empty());
        for bad in [top + 8, top - 4, m.kernel_ram.base as u32, 0] {
            t[0] = bad;
            assert!(run(base, &t, &symbol)[0].contains("the initial main stack pointer"), "{bad:#x}");
        }
        assert!(run(base + 0x100, &good, &symbol)[0].starts_with(".vector_table address"));
        let without = |n: &str| if n == "rsk_nmi_entry" { None } else { symbol(n) };
        assert!(run(base, &good, &without).iter().any(|d| d.starts_with("handler `rsk_nmi_entry`")));
    }

    const PPI: &str = include_str!("../fixtures/pm33_4_ppi_task_model.json");

    fn ppi_model(text: &str) -> Model {
        Model::parse(&serde_json::from_str(text).unwrap()).unwrap()
    }

    fn items(out: &Outcome) -> Vec<&str> {
        out.discrepancies.iter().map(|d| d.item.as_str()).collect()
    }

    /// docs/pacemaker PM33.4: the channel table is recomputed from the
    /// Task_Model (the fixture is the Generator's output for two channels,
    /// kept equal by rsk-gen's test `pm33_4_the_kernel_continues_the_same_checksum`),
    /// and a Task_Model altered in one channel is reported with the item.
    #[test]
    fn the_ppi_channels_recompute_and_altered_ones_are_reported() {
        let m = ppi_model(PPI);
        assert_eq!(m.ppi.len(), 2);
        let mut out = Outcome::default();
        check_model(&m, &mut out);
        assert!(out.discrepancies.is_empty(), "{:?}", out.discrepancies);
        let mut out = Outcome::default();
        let table = expected_ppi(&m, &mut out);
        assert_eq!(table, [[0x4000_9140, 0x4000_6030, 0], [0x4000_6100, 0x4000_9040, 0x4000_9008]]);
        assert!(out.discrepancies.is_empty() && out.checked >= 14);

        let altered = |from: &str, to: &str| {
            let text = PPI.replace(from, to);
            assert_ne!(text, PPI, "`{from}` is not in the fixture");
            let mut out = Outcome::default();
            check_model(&ppi_model(&text), &mut out);
            out
        };
        // An address that is not the peripheral's window base plus the offset.
        assert_eq!(items(&altered("\"address\": \"0x40009140\"", "\"address\": \"0x40009144\"")), ["ppi a.event.address"]);
        assert_eq!(items(&altered("\"address\": \"0x40009008\"", "\"address\": \"0x4000a008\"")), ["ppi b.fork.address"]);
        // An offset outside the event registers, and its address with it.
        assert_eq!(items(&altered("\"offset\": 320,\n        \"address\": \"0x40009140\"", "\"offset\": 64,\n        \"address\": \"0x40009040\"")), ["ppi a.event.offset"]);
        // A task in the event range; an offset that is not a word.
        assert_eq!(items(&altered("\"offset\": 48,\n        \"address\": \"0x40006030\"", "\"offset\": 256,\n        \"address\": \"0x40006100\"")), ["ppi a.task.offset"]);
        assert_eq!(items(&altered("\"offset\": 8,\n        \"address\": \"0x40009008\"", "\"offset\": 9,\n        \"address\": \"0x40009009\"")), ["ppi b.fork.offset"]);
        // A channel number that is not the position (a number used twice).
        assert_eq!(items(&altered("\"channel\": 1", "\"channel\": 0")), ["ppi b.channel"]);
        // A peripheral no Partition owns; the Kernel's own.
        assert_eq!(items(&altered("\"peripheral\": \"GPIOTE\",\n        \"offset\": 48", "\"peripheral\": \"TIMER2\",\n        \"offset\": 48")), ["ppi a.task.peripheral (TIMER2)"]);
        assert_eq!(items(&altered("\"peripheral\": \"GPIOTE\",\n        \"offset\": 48", "\"peripheral\": \"PPI\",\n        \"offset\": 48")), ["ppi a.task.peripheral (PPI)"]);
    }

    /// PM33.2, recomputed: a channel whose peripherals two Partitions own.
    /// The fixture's second Partition is given TIMER1 with its window.
    #[test]
    fn a_channel_across_two_partitions_is_reported() {
        let mut m = ppi_model(PPI);
        let p0 = m.partitions[0].clone();
        let i = p0.peripherals.iter().position(|p| p == "TIMER1").unwrap();
        let w = p0.windows.iter().position(|w| w.peripherals.iter().any(|p| p == "TIMER1")).unwrap();
        let moved = m.partitions[0].windows.remove(w);
        m.partitions[0].peripherals.remove(i);
        m.partitions[1].peripherals.push("TIMER1".into());
        m.partitions[1].windows.push(moved);
        let mut out = Outcome::default();
        let table = expected_ppi(&m, &mut out);
        assert_eq!(items(&out), ["ppi a (PM33.2): owner", "ppi b (PM33.2): owner"]);
        // The addresses are the same: only the owners differ.
        assert_eq!(table[0], [0x4000_9140, 0x4000_6030, 0]);
    }

    /// PM33.1: no channel on a Target without a PPI, and no more than it has.
    #[test]
    fn the_channel_count_is_the_targets() {
        let mut m = ppi_model(PPI);
        m.target = "qemu-mps2-an386".into();
        let mut out = Outcome::default();
        expected_ppi(&m, &mut out);
        assert!(items(&out).contains(&"ppi (PM33.1): channels"));
        let mut m = ppi_model(PPI);
        let mut out = Outcome::default();
        while m.ppi.len() < 21 {
            let mut c = m.ppi[0].clone();
            c.channel = m.ppi.len() as u64;
            m.ppi.push(c);
        }
        expected_ppi(&m, &mut out);
        assert_eq!(items(&out), ["ppi (PM33.1): channels"]);
    }

    /// PM33.4, the binary's side, on images built here: the configuration
    /// image ends in the channels' image and `RSK_PPI` is the table. Each
    /// alteration of one channel in either is reported (the configuration
    /// mutation of docs/pacemaker task 3.4; the register's mutations run on
    /// the P1 demo's binary, which has no channel).
    #[test]
    fn the_binarys_channels_are_compared_and_one_altered_channel_is_reported() {
        let table = [[0x4000_9140u32, 0x4000_6030, 0], [0x4000_6100, 0x4000_9040, 0x4000_9008]];
        #[rustfmt::skip]
        let tail = [
            2u8,
            0, 0x40, 0x91, 0x00, 0x40, 0x30, 0x60, 0x00, 0x40, 0, 0, 0, 0,
            1, 0x00, 0x61, 0x00, 0x40, 0x40, 0x90, 0x00, 0x40, 0x08, 0x90, 0x00, 0x40,
        ];
        assert_eq!(ppi_image(&table), tail);
        assert!(ppi_image(&[]).is_empty());
        let tables_part = [0xAAu8; 40];
        let image: Vec<u8> = tables_part.iter().chain(&tail).copied().collect();
        let symbol: Vec<u8> = table.iter().flatten().flat_map(|w| w.to_le_bytes()).collect();
        let run = |image: &[u8], symbol: Option<&[u8]>, table: &[[u32; 3]]| {
            let mut out = Outcome::default();
            let head = check_ppi_binary(table, image, symbol, &mut out);
            (head, out)
        };
        let (head, out) = run(&image, Some(&symbol), &table);
        assert_eq!(head, Some(40));
        assert!(out.discrepancies.is_empty(), "{:?}", out.discrepancies);
        // No channel: the whole image is the tables, and there is no symbol.
        let (head, out) = run(&tables_part, None, &[]);
        assert_eq!(head, Some(40));
        assert!(out.discrepancies.is_empty());

        // One byte of one channel changed in the image; in the table.
        for at in [41, 42, 45, 49, 53, 54, 66] {
            let mut bad = image.clone();
            bad[at] ^= 0x04;
            assert_eq!(items(&run(&bad, Some(&symbol), &table).1), ["CONFIG image: PPI channels (PM33.4)"], "byte {at}");
        }
        for at in 0..symbol.len() {
            let mut bad = symbol.clone();
            bad[at] ^= 0x04;
            assert_eq!(items(&run(&image, Some(&bad), &table).1), ["RSK_PPI (PM33.4): the table the Kernel writes"], "byte {at}");
        }
        // The table missing, short, or present without channels; the image without its tail.
        assert_eq!(items(&run(&image, None, &table).1), ["RSK_PPI"]);
        assert_eq!(items(&run(&image, Some(&symbol[..12]), &table).1), ["RSK_PPI (PM33.4): the table the Kernel writes"]);
        assert_eq!(items(&run(&tables_part, Some(&symbol), &[]).1), ["RSK_PPI", "RSK_PPI (PM33.4): the table the Kernel writes"]);
        assert_eq!(items(&run(&tables_part, Some(&symbol), &table).1), ["CONFIG image: PPI channels (PM33.4)"]);
        let (head, out) = run(&tail[..10], Some(&symbol), &table);
        assert_eq!((head, items(&out)), (None, vec!["CONFIG image: PPI channels (PM33.4)"]));
    }

    /// R27.2: a Task on a core other than 0, a Resource marked global, or
    /// an Endpoint spanning another core is rejected by the Config_Checker
    /// as unusable input, naming the item and citing NG-01.
    #[test]
    fn a_core_other_than_zero_is_rejected_citing_ng01_r27_2() {
        assert!(crate::check(DEMO, None).is_ok());
        let task = DEMO.replacen("\"core\": 0", "\"core\": 1", 1);
        let e = crate::check(&task, None).err().expect("rejected");
        assert!(e.starts_with("NG-01") && e.contains("part0.") && e.contains("core 1"), "{e}");
        // The first Resource's `core` field, after the Tasks' ones.
        let first_resource = DEMO.find("\"resources\"").unwrap();
        let (head, tail) = DEMO.split_at(first_resource);
        let global = format!("{head}{}", tail.replacen("\"core\": 0", "\"core\": \"global\"", 1));
        let e = crate::check(&global, None).err().expect("rejected");
        assert!(e.starts_with("NG-01") && e.contains("global"), "{e}");
    }

    /// R16.1: the Endpoint storage's placement is accepted for the demo's
    /// layout with the storage in the Kernel's RAM, and each way of
    /// breaking it is reported: an address that is not a word's, a storage
    /// inside a Partition's RAM, an Endpoint whose slots run past the
    /// storage, an offset that is not a word's, a Partition RAM interval
    /// that reaches the end of the address space, a size other than the
    /// image's, and no symbol at all.
    #[test]
    fn the_endpoint_storage_placement_is_checked_r16_1() {
        let m = demo();
        let layout = expected_layout(&m).unwrap();
        let (table, bytes) = expected_endpoints(&m).unwrap();
        assert!(!table.is_empty() && bytes > 0);
        let base = layout.kernel_ram.base;
        let run = |layout: &LayoutImg, table: &[image::EndpointCfg], symbol: Option<(u32, u32)>| {
            let mut out = Outcome::default();
            check_storage_placement(layout, table, bytes, symbol, &mut out);
            out.discrepancies.iter().map(|d| d.item.clone()).collect::<Vec<_>>()
        };
        assert!(run(&layout, &table, Some((base, bytes))).is_empty());
        let whole = |items: &[String]| items.iter().any(|i| i.contains("as a whole"));
        let odd = run(&layout, &table, Some((base + 2, bytes)));
        assert!(whole(&odd) && odd.iter().any(|i| i.contains("address % 4")), "{odd:?}");
        let inside = run(&layout, &table, Some((layout.partitions[0].ram.base + 64, bytes)));
        assert!(whole(&inside) && inside.iter().any(|i| i.contains("partitions[0].ram apart")), "{inside:?}");
        let mut long = table.clone();
        let last = long.len() - 1;
        long[last].capacity += 1;
        let past = run(&layout, &long, Some((base, bytes)));
        assert!(whole(&past) && past.iter().any(|i| i.contains("slots end inside")), "{past:?}");
        let mut skew = table.clone();
        skew[0].storage += 2;
        let off = run(&layout, &skew, Some((base, bytes)));
        assert!(whole(&off) && off.iter().any(|i| i.contains("ENDPOINTS[0].storage % 4")), "{off:?}");
        let mut top = layout.clone();
        top.partitions[0].ram = image::IntervalImg { base: 0xFFFF_F000, size_log2: 12, srd: 0 };
        let end = run(&top, &table, Some((base, bytes)));
        assert!(whole(&end) && end.iter().any(|i| i.contains("ends below")), "{end:?}");
        // Below the Kernel's RAM: apart from every Partition's RAM (the
        // check as a whole passes), but not in the interval no view grants.
        let below = base - 0x1000;
        assert!(layout.partitions.iter().all(|p| p.ram.base >= base));
        let outside = run(&layout, &table, Some((below, bytes)));
        assert!(outside.iter().any(|i| i.contains("inside LAYOUT.kernel_ram")) && !whole(&outside), "{outside:?}");
        let kend = base + (1u32 << layout.kernel_ram.size_log2);
        let straddle = run(&layout, &table, Some((kend - 4, bytes)));
        assert!(straddle.iter().any(|i| i.contains("inside LAYOUT.kernel_ram")), "{straddle:?}");
        let size = run(&layout, &table, Some((base, bytes + 4)));
        assert!(size.iter().any(|i| i.contains("symbol size")), "{size:?}");
        assert!(whole(&run(&layout, &table, None)));
        // Without Endpoints nothing is asked of the binary.
        assert!(run(&layout, &[], None).is_empty());
    }

    /// Altered derived values are reported with the item, the expected and
    /// the found value (R26.3): one case per value class.
    #[test]
    fn altered_derived_values_are_reported_per_class() {
        let cases: &[(&str, &str, &str)] = &[
            ("\"ceiling\": 7", "\"ceiling\": 5", "part0.state.ceiling"),
            ("\"nvic\": 32", "\"nvic\": 64", "priority_map"),
            ("\"nesting_depth\": 2,\n      \"slots\": {\n        \"release\": 0", "\"nesting_depth\": 3,\n      \"slots\": {\n        \"release\": 0", "part0.control.nesting_depth"),
            ("\"lock_stack\": 6", "\"lock_stack\": 7", "capacities.lock_stack"),
            ("\"timer_slots\": 23", "\"timer_slots\": 22", "capacities.timer_slots"),
            ("\"peripherals\": [\n        \"CMSDK_DUALTIMER\"\n      ],\n      \"pins\"", "\"peripherals\": [\n        \"CMSDK_DUALTIMER\",\n        \"CMSDK_TIMER0\"\n      ],\n      \"pins\"", "part1.peripherals (CMSDK_TIMER0)"),
            ("\"read_only\": false", "\"read_only\": true", "read_only"),
        ];
        for (from, to, item) in cases {
            assert!(DEMO.contains(from), "test fixture drifted: `{from}` not in the demo model");
            let altered = DEMO.replacen(from, to, 1);
            let model = Model::parse(&serde_json::from_str(&altered).unwrap()).unwrap();
            let mut out = Outcome::default();
            check_model(&model, &mut out);
            assert!(out.discrepancies.iter().any(|d| d.item.contains(item)), "{item}: {:?}", out.discrepancies);
        }
    }

    /// R9.4 (2026-11-29): a Sporadic_Task that discards has no release
    /// slot, the Tasks after it follow without a gap, and the capacity
    /// counts two for it: what the Generator derives
    /// (`rsk_gen::derive_v::slot_plan`). Three were expected for every
    /// Task before, and such a model was reported.
    #[test]
    fn r9_4_a_discarding_sporadic_task_has_no_release_slot() {
        let mut m = demo();
        let i = m.tasks.iter().position(|t| t.sporadic).expect("the demo has a Sporadic_Task");
        let before = crate::tables_v::slot_plan(&m).unwrap();
        assert_eq!(before.1 as usize, 3 * m.tasks.len() + 2);
        m.tasks[i].mit_policy = Some("discard".to_string());
        let (plan, count) = crate::tables_v::slot_plan(&m).unwrap();
        assert_eq!(count as usize, 3 * m.tasks.len() + 1);
        assert_eq!(plan[i].release, None);
        assert_eq!((plan[i].deadline, plan[i].budget), (3 * i as u64, 3 * i as u64 + 1));
        if let Some(next) = plan.get(i + 1) {
            assert_eq!(next.release.unwrap_or(next.deadline), 3 * i as u64 + 2);
        }
        // The model as the Generator would write it is accepted on its
        // slots; the old numbering is reported.
        let mut out = Outcome::default();
        check_model(&m, &mut out);
        assert!(out.discrepancies.iter().any(|d| d.item == "capacities.timer_slots"), "{:?}", out.discrepancies);
        m.timer_slots = count;
        for (t, s) in m.tasks.iter_mut().zip(plan.iter()) {
            t.slot_release = s.release.unwrap_or(image::NO_SLOT as u64);
            t.slot_deadline = s.deadline;
            t.slot_budget = s.budget;
        }
        let mut out = Outcome::default();
        check_model(&m, &mut out);
        assert!(!out.discrepancies.iter().any(|d| d.item.contains("slots") || d.item == "capacities.timer_slots"), "{:?}", out.discrepancies);
        assert_eq!(expected_tables(&m).unwrap().slot_count as u64, count);
    }

    /// The table builder as it was before `tables_v` (2026-11-26), kept as
    /// the reference the verified builder is compared with.
    fn reference_tables(m: &Model) -> Result<Tables, String> {
        fn narrow<T: TryFrom<u64>>(v: u64, what: &str) -> Result<T, String> {
            T::try_from(v).map_err(|_| format!("{what} = {v} does not fit the table's field"))
        }
        let partition_of = |id: &str, what: &str| m.partition_index(id).and_then(|p| u8::try_from(p).ok()).ok_or_else(|| format!("{what}: no Partition `{id}`"));
        let mut tasks = Vec::new();
        let mut access = Vec::new();
        let (mut slot_release, mut slot_deadline, mut slot_budget) = (Vec::new(), Vec::new(), Vec::new());
        for task in &m.tasks {
            tasks.push(image::TaskCfg {
                priority: narrow(task.priority, "priority")?,
                partition: partition_of(&task.partition, &task.id)?,
                kind: if task.sporadic { image::KIND_SPORADIC } else { image::KIND_PERIODIC },
                offset: task.offset_ticks,
                period: task.period_ticks,
                deadline: task.deadline_ticks,
                budget: narrow(task.budget_cycles, "budget")?,
                mit_policy: match task.mit_policy.as_deref() {
                    Some("discard") => image::MIT_DISCARD,
                    _ => image::MIT_DEFER,
                },
                fpu: task.fpu,
            });
            access.push(m.resources.iter().map(|res| res.accessors.contains(&task.id)).collect());
            slot_release.push(narrow(task.slot_release, "slot_release")?);
            slot_deadline.push(narrow(task.slot_deadline, "slot_deadline")?);
            slot_budget.push(narrow(task.slot_budget, "slot_budget")?);
        }
        let mut resources = Vec::new();
        for res in &m.resources {
            let ceiling = res.accessors.iter().filter_map(|a| m.task_index(a)).map(|i| m.tasks[i].priority).max().unwrap_or(0);
            resources.push(image::ResourceCfg { ceiling: narrow(ceiling, "ceiling")?, partition: partition_of(&res.partition, &res.id)? });
        }
        let mut partitions = Vec::new();
        for part in &m.partitions {
            let response = |name: &str| image::response_code(name).ok_or_else(|| format!("Partition `{}`: no response `{name}`", part.id));
            partitions.push(image::PartitionCfg {
                level: image::level_code(&part.level).ok_or_else(|| format!("Partition `{}`: no level `{}`", part.id, part.level))?,
                fault_response: response(&part.fault)?,
                overrun_response: response(&part.overrun)?,
                deadline_response: response(&part.deadline_miss)?,
                mit_threshold: narrow(part.mit_threshold, "mit_threshold")?,
            });
        }
        // R9.4 (2026-11-29; `3 * tasks + 2` before): a Sporadic_Task that
        // discards has no release event.
        let events: u64 = m.tasks.iter().map(|t| if t.sporadic && t.mit_policy.as_deref() == Some("discard") { 2 } else { 3 }).sum();
        let slot_count = narrow(events + 2, "slot_count")?;
        Ok(Tables { tasks, resources, access, partitions, operating_duration: m.operating_duration_ticks, slot_release, slot_deadline, slot_budget, slot_count })
    }

    /// R26.4: the verified table builder (`tables_v::build_tables`) gives,
    /// for every committed Task_Model and for each of them with one value
    /// changed to one that has no place in its table (or names nothing),
    /// exactly what the builder before it gave: the same tables, or the
    /// same words of refusal.
    #[test]
    fn the_verified_table_builder_agrees_with_the_builder_before_it() {
        let texts = [
            include_str!("../../../apps/p1-demo/gen/task_model.json"),
            include_str!("../../../apps/heart-sim/gen/task_model.json"),
            include_str!("../../../apps/hil-stimulus/gen/task_model.json"),
            include_str!("../../../apps/pacemaker/gen/task_model.json"),
            include_str!("../../../apps/ppi-probe/gen/task_model.json"),
            include_str!("../fixtures/pm33_4_ppi_task_model.json"),
            include_str!("../fixtures/pm33_6_timer3_task_model.json"),
        ];
        let changes: Vec<(&str, fn(&mut Model))> = vec![
            ("nothing", |_| {}),
            ("priority", |m| m.tasks[0].priority = 256),
            ("priority of the last Task", |m| m.tasks.last_mut().unwrap().priority = 9),
            ("budget", |m| m.tasks[0].budget_cycles = 1 << 32),
            ("slot_release", |m| m.tasks[0].slot_release = 256),
            ("slot_deadline", |m| m.tasks.last_mut().unwrap().slot_deadline = 1000),
            ("slot_budget", |m| m.tasks[0].slot_budget = u64::MAX),
            ("a Task's Partition", |m| m.tasks[0].partition = "absent".to_string()),
            ("kind", |m| m.tasks[0].sporadic = !m.tasks[0].sporadic),
            ("policy discard", |m| m.tasks[0].mit_policy = Some("discard".to_string())),
            ("policy defer", |m| m.tasks[0].mit_policy = Some("defer".to_string())),
            ("policy other", |m| m.tasks[0].mit_policy = Some("discards".to_string())),
            ("fpu", |m| m.tasks[0].fpu = !m.tasks[0].fpu),
            ("a second Task of one id", |m| {
                let t = m.tasks[0].clone();
                m.tasks.push(t);
            }),
            ("a Task id no Resource lists", |m| m.tasks[0].id = "renamed".to_string()),
            ("ninety Tasks", |m| {
                while m.tasks.len() < 90 {
                    let t = m.tasks[0].clone();
                    m.tasks.push(t);
                }
            }),
            ("a Resource's Partition", |m| {
                if let Some(r) = m.resources.first_mut() {
                    r.partition = "absent".to_string();
                }
            }),
            ("an accessor that names no Task", |m| {
                if let Some(r) = m.resources.first_mut() {
                    r.accessors.push("nobody".to_string());
                }
            }),
            ("no accessor", |m| {
                if let Some(r) = m.resources.first_mut() {
                    r.accessors.clear();
                }
            }),
            ("every Task an accessor", |m| {
                let ids: Vec<String> = m.tasks.iter().map(|t| t.id.clone()).collect();
                if let Some(r) = m.resources.last_mut() {
                    r.accessors = ids;
                }
            }),
            ("a Ceiling beyond the field", |m| {
                if let Some(a) = m.resources.first().and_then(|r| r.accessors.first().cloned()) {
                    let t = m.task_index(&a).unwrap();
                    m.tasks[t].priority = 70_000;
                    m.tasks[0].priority = m.tasks[0].priority.min(255);
                }
            }),
            ("level", |m| m.partitions[0].level = "F".to_string()),
            ("level E", |m| m.partitions[0].level = "E".to_string()),
            ("fault", |m| m.partitions[0].fault = "END".to_string()),
            ("fault SAFE_STATE", |m| m.partitions[0].fault = "SAFE_STATE".to_string()),
            ("overrun", |m| m.partitions[0].overrun = "".to_string()),
            ("overrun STOP_PARTITION", |m| m.partitions[0].overrun = "STOP_PARTITION".to_string()),
            ("deadline_miss", |m| m.partitions.last_mut().unwrap().deadline_miss = "end_job".to_string()),
            ("deadline_miss END_JOB", |m| m.partitions[0].deadline_miss = "END_JOB".to_string()),
            ("mit_threshold", |m| m.partitions[0].mit_threshold = 1 << 32),
            ("a second Partition of one id", |m| {
                let p = m.partitions[0].clone();
                m.partitions.insert(0, p);
            }),
            ("operating duration", |m| m.operating_duration_ticks = u64::MAX),
        ];
        let mut refusals = 0;
        for text in texts {
            let model = Model::parse(&serde_json::from_str(text).unwrap()).unwrap();
            for (what, change) in &changes {
                let mut m = model.clone();
                change(&mut m);
                let (new, old) = (expected_tables(&m), reference_tables(&m));
                assert_eq!(new, old, "{what}");
                refusals += usize::from(new.is_err());
            }
        }
        assert!(refusals >= 7 * 10, "the changes refuse too few models to compare the refusals: {refusals}");
    }

    /// The layout builder as it was before `tables_v` (2026-11-26).
    fn reference_layout(m: &Model) -> Result<LayoutImg, String> {
        let interval = |r: &Region, what: &str| -> Result<image::IntervalImg, String> {
            Ok(image::IntervalImg { base: u32::try_from(r.base).map_err(|_| format!("{what}: base 0x{:x} beyond 32 bits", r.base))?, size_log2: r.size_log2, srd: r.srd })
        };
        let count = |n: usize, max: usize, what: &str| -> Result<u8, String> {
            if n > max { Err(format!("{what}: {n} windows, the table has {max} slots")) } else { Ok(n as u8) }
        };
        let base = |w: &crate::model::Window, what: &str| u32::try_from(w.region.base).map_err(|_| format!("{what}: a window base beyond 32 bits"));
        let mut kernel_windows = Vec::new();
        for k in 0..image::MAX_KERNEL_WINDOWS {
            kernel_windows.push(match m.kernel_windows.get(k) {
                Some(w) => (base(w, "the Kernel")?, w.region.size_log2),
                None => (0, 5),
            });
        }
        let mut partitions = Vec::new();
        for part in &m.partitions {
            let mut windows = Vec::new();
            for w in 0..image::MAX_WINDOWS {
                windows.push(match part.windows.get(w) {
                    Some(win) => (base(win, &part.id)?, win.region.size_log2, win.read_only),
                    None => (0, 5, false),
                });
            }
            partitions.push(image::PartitionLayoutImg {
                code: interval(&part.code, &part.id)?,
                ram: interval(&part.ram, &part.id)?,
                stack_size: u32::try_from(part.stack).map_err(|_| format!("{}: stack size beyond 32 bits", part.id))?,
                window_count: count(part.windows.len(), image::MAX_WINDOWS, &part.id)?,
                windows,
            });
        }
        Ok(LayoutImg {
            kernel_flash: interval(&m.kernel_flash, "kernel_flash")?,
            shared_code: interval(&m.shared_code, "shared_code")?,
            kernel_ram: interval(&m.kernel_ram, "kernel_ram")?,
            kernel_window_count: count(m.kernel_windows.len(), image::MAX_KERNEL_WINDOWS, "the Kernel")?,
            kernel_windows,
            partitions,
        })
    }

    /// R16.7, R26.4: the verified layout builder (`tables_v::build_layout`)
    /// gives, for every committed Task_Model and for each of them with one
    /// value changed, exactly what the builder before it gave: the same
    /// layout, or the same words of refusal.
    #[test]
    fn the_verified_layout_builder_agrees_with_the_builder_before_it() {
        let texts = [
            include_str!("../../../apps/p1-demo/gen/task_model.json"),
            include_str!("../../../apps/heart-sim/gen/task_model.json"),
            include_str!("../../../apps/hil-stimulus/gen/task_model.json"),
            include_str!("../../../apps/pacemaker/gen/task_model.json"),
            include_str!("../../../apps/ppi-probe/gen/task_model.json"),
            include_str!("../fixtures/pm33_4_ppi_task_model.json"),
            include_str!("../fixtures/pm33_6_timer3_task_model.json"),
        ];
        let window = |base: u64| crate::model::Window { region: Region { base, size_log2: 12, srd: 0 }, peripherals: Vec::new(), read_only: true };
        let changes: Vec<(&str, Box<dyn Fn(&mut Model)>)> = vec![
            ("nothing", Box::new(|_| {})),
            ("kernel_flash base", Box::new(|m| m.kernel_flash.base = 1 << 32)),
            ("shared_code base", Box::new(|m| m.shared_code.base = u64::MAX)),
            ("kernel_ram base", Box::new(|m| m.kernel_ram.base = 1 << 40)),
            ("kernel_ram size and sub-regions", Box::new(|m| {
                m.kernel_ram.size_log2 = 31;
                m.kernel_ram.srd = 0xa5;
            })),
            ("a Kernel window's base", Box::new(|m| {
                if let Some(w) = m.kernel_windows.first_mut() {
                    w.region.base = 1 << 32;
                }
            })),
            ("no Kernel window", Box::new(|m| m.kernel_windows.clear())),
            ("a Kernel window more", Box::new(move |m| m.kernel_windows.push(window(0x4000_0000)))),
            ("nine Kernel windows", Box::new(move |m| {
                while m.kernel_windows.len() < 9 {
                    m.kernel_windows.push(window(0x4000_1000));
                }
            })),
            ("a ninth Kernel window beyond 32 bits", Box::new(move |m| {
                while m.kernel_windows.len() < 8 {
                    m.kernel_windows.push(window(0x4000_1000));
                }
                m.kernel_windows.push(window(1 << 33));
            })),
            ("code base", Box::new(|m| m.partitions[0].code.base = 1 << 32)),
            ("ram base", Box::new(|m| m.partitions.last_mut().unwrap().ram.base = 1 << 32)),
            ("stack", Box::new(|m| m.partitions[0].stack = 1 << 32)),
            ("a window's base", Box::new(move |m| m.partitions[0].windows.insert(0, window(1 << 32)))),
            ("a window more", Box::new(move |m| m.partitions[0].windows.push(window(0x4000_2000)))),
            ("a window not read-only", Box::new(move |m| {
                let mut w = window(0x4000_3000);
                w.read_only = false;
                m.partitions[0].windows.insert(0, w);
            })),
            ("six windows", Box::new(move |m| {
                while m.partitions[0].windows.len() < 6 {
                    m.partitions[0].windows.push(window(0x4000_4000));
                }
            })),
            ("a sixth window beyond 32 bits", Box::new(move |m| {
                while m.partitions[0].windows.len() < 5 {
                    m.partitions[0].windows.push(window(0x4000_4000));
                }
                m.partitions[0].windows.push(window(1 << 34));
            })),
            ("no Partition", Box::new(|m| m.partitions.clear())),
        ];
        let mut refusals = 0;
        for text in texts {
            let model = Model::parse(&serde_json::from_str(text).unwrap()).unwrap();
            for (what, change) in &changes {
                let mut m = model.clone();
                change(&mut m);
                let (new, old) = (expected_layout(&m), reference_layout(&m));
                assert_eq!(new, old, "{what}");
                refusals += usize::from(new.is_err());
            }
        }
        assert!(refusals >= 7 * 9, "the changes refuse too few models to compare the refusals: {refusals}");
    }
    /// The audit of 2026-12-05, finding 55 (R24.5, R16.5): each region is
    /// the one its declared bytes give, the stack lies within the usable
    /// bytes, and a zero-table entry in the subregions the MPU view
    /// disables is reported. Until 2026-12-06 each of the altered models
    /// below passed.
    #[test]
    fn r24_5_a_region_is_the_one_its_declared_bytes_give() {
        let run = |m: &Model| {
            let mut out = Outcome::default();
            check_model(m, &mut out);
            out.discrepancies.iter().map(|d| d.item.clone()).collect::<Vec<_>>()
        };
        let demo_model = demo();
        assert!(run(&demo_model).is_empty(), "{:?}", run(&demo_model));
        let id = demo_model.partitions[0].id.clone();
        let ram = demo_model.partitions[0].ram.clone();
        assert_eq!((ram.size_log2, ram.srd), (15, 0), "the fixture's first Partition has 32 KiB of RAM");
        // 20,000 declared bytes in a 32 KiB region: five eighths usable,
        // the upper three disabled. The Generator's plan for such a
        // declaration, and accepted.
        let mut part = demo_model.clone();
        part.partitions[0].ram_bytes = 20_000;
        part.partitions[0].ram_usable = 20_480;
        part.partitions[0].ram.srd = 0xE0;
        assert!(run(&part).is_empty(), "{:?}", run(&part));
        // A stack that fits the power-of-two size and not the usable bytes.
        let mut m = part.clone();
        m.partitions[0].stack = 24_576;
        assert_eq!(run(&m), [format!("{id}.regions.stack (R16.5: within the usable bytes of the RAM region)")]);
        // The subregion byte altered alone; the usable bytes altered alone.
        let mut m = demo_model.clone();
        m.partitions[0].ram.srd = 0xF0;
        assert_eq!(run(&m), [format!("{id}.mpu.ram (R24.5: the region of the declared 32768 bytes)")]);
        let mut m = part.clone();
        m.partitions[0].ram_usable = 24_576;
        assert_eq!(run(&m), [format!("{id}.mpu.ram (R24.5: the region of the declared 20000 bytes)")]);
        // A region smaller than the declared bytes need, and one larger
        // than they need.
        let mut m = demo_model.clone();
        m.partitions[0].ram_bytes = 40_000;
        assert_eq!(run(&m), [format!("{id}.mpu.ram (R24.5: the region of the declared 40000 bytes)")]);
        let mut m = demo_model.clone();
        m.partitions[0].code_bytes = 16_384;
        assert_eq!(run(&m), [format!("{id}.mpu.code (R24.5: the region of the declared 16384 bytes)")]);
        // A region the Target fixes with a subregion disabled, and with
        // more usable bytes than its size.
        let mut m = demo_model.clone();
        m.kernel_ram.srd = 0x80;
        assert_eq!(run(&m), ["layout.kernel_ram (R24.5: size, subregions and usable bytes)"]);
        let mut m = demo_model.clone();
        m.kernel_usable[0] = u64::MAX;
        assert_eq!(run(&m), ["layout.kernel_flash (R24.5: size, subregions and usable bytes)"]);
        // The zero table: an entry above the stack inside the usable bytes
        // is accepted, one in the disabled subregions reported.
        let table = |m: &Model, at: u64| {
            let k = m.kernel_ram.base as u32;
            let mut t = vec![(k + 0x100, k + 0x400)];
            t.extend(m.partitions.iter().map(|p| ((p.ram.base + p.stack) as u32, (p.ram.base + p.stack) as u32 + 0x40)));
            t[1] = ((m.partitions[0].ram.base + at) as u32, (m.partitions[0].ram.base + at) as u32 + 0x40);
            let mut out = Outcome::default();
            check_init_table(m, Some(&t), &mut out);
            out.discrepancies.iter().map(|d| d.item.clone()).collect::<Vec<_>>()
        };
        assert!(table(&part, 20_480 - 0x40).is_empty());
        assert_eq!(table(&part, 20_480), ["__rsk_bss_table[1] (R14.5)"]);
        assert!(table(&demo_model, 20_480).is_empty());
    }

    /// The audit of 2026-12-05, finding 56 (R26.3): a sum or product
    /// beyond 64 bits is a discrepancy with its item, not a panic. Until
    /// 2026-12-06 each case below panicked under overflow checks.
    #[test]
    fn r26_3_values_beyond_64_bits_are_discrepancies_not_panics() {
        let text = PPI.replace("\"offset\": 320,\n        \"address\": \"0x40009140\"", "\"offset\": 18446744073709551612,\n        \"address\": \"0x40009140\"");
        assert_ne!(text, PPI);
        let mut out = Outcome::default();
        check_model(&ppi_model(&text), &mut out);
        assert_eq!(items(&out), ["ppi a.event.offset", "ppi a.event.address"]);
        // An Endpoint whose storage exceeds 64 bits.
        let good = demo();
        assert!(!good.endpoints.is_empty());
        let (table, bytes) = expected_endpoints(&good).unwrap();
        let mut m = good.clone();
        m.endpoints[0].capacity = 1 << 33;
        m.endpoints[0].payload_bytes = 1 << 33;
        // (The expected table refuses such a capacity before any sum.)
        let e = expected_endpoints(&m).err().expect("refused");
        assert!(e.contains(&m.endpoints[0].id), "{e}");
        let img = Image { address: 0, bytes: Vec::new(), stored_checksum: 0 };
        let mut out = Outcome::default();
        check_endpoints(&m, &img, &table, bytes, &mut out);
        let storage = format!("ENDPOINTS[0].storage bytes ({})", m.endpoints[0].id);
        assert!(items(&out).contains(&storage.as_str()), "{:?}", items(&out));
        // The zero table's report of a span that ends beyond 64 bits.
        let mut m = good.clone();
        m.partitions[0].ram.base = u64::MAX - 8;
        let mut out = Outcome::default();
        check_init_table(&m, Some(&[(0, 4), (0, 4)]), &mut out);
        assert!(!out.discrepancies.is_empty());
    }

    /// The audit of 2026-12-05, finding 58 (R26.2): the Kernel main-stack
    /// bound is compared with the bytes available by this checker, and the
    /// bytes available with the Kernel's RAM of the Task_Model. Until
    /// 2026-12-06 the Link_Checker's `ok` flag was repeated.
    #[test]
    fn r26_2_the_kernel_stack_bound_is_compared_here() {
        let m = demo();
        let ram = 1u64 << m.kernel_ram.size_log2;
        let run = |msp: serde_json::Value| {
            let mut regions: Vec<serde_json::Value> = m.partitions.iter().map(|p| serde_json::json!({ "name": p.id, "kind": "partition", "bound": 64, "available": p.stack, "ok": true })).collect();
            regions.push(msp);
            let mut out = Outcome::default();
            check_stack_bounds(&m, &serde_json::json!({ "schema": "rsk-stack-bounds/1", "regions": regions }), None, &mut out).unwrap();
            out.discrepancies.iter().map(|d| d.item.clone()).collect::<Vec<_>>()
        };
        // Audit of 2026-12-20 (low): the bounds are of the binary given.
        let tied = |theirs: Option<&str>| {
            let mut regions: Vec<serde_json::Value> = m.partitions.iter().map(|p| serde_json::json!({ "name": p.id, "kind": "partition", "bound": 64, "available": p.stack, "ok": true })).collect();
            regions.push(serde_json::json!({ "name": "kernel", "kind": "msp", "bound": 1_000, "available": 2_000, "ok": true }));
            let mut file = serde_json::json!({ "schema": "rsk-stack-bounds/1", "regions": regions });
            if let Some(t) = theirs {
                file["binary"] = serde_json::json!(t);
            }
            let mut out = Outcome::default();
            check_stack_bounds(&m, &file, Some("sha256:aa"), &mut out).unwrap();
            out.discrepancies.iter().map(|d| d.item.clone()).collect::<Vec<_>>()
        };
        assert!(tied(Some("sha256:aa")).is_empty());
        assert_eq!(tied(Some("sha256:bb")), ["stack bounds: the binary they were computed from (R37.4)"]);
        assert_eq!(tied(None), ["stack bounds: the binary they were computed from (R37.4)"]);
        let msp = |bound: u64, available: u64, ok: bool| serde_json::json!({ "name": "kernel", "kind": "msp", "bound": bound, "available": available, "ok": ok });
        assert!(run(msp(1_000, 2_000, true)).is_empty());
        // The finding's scenario: a bound above the room with `ok: true`.
        assert_eq!(run(msp(40_000, ram, true)), ["kernel MSP (worst case 40000)", "kernel MSP (the Link_Checker's `ok` against its own numbers)"]);
        // A room larger than the Kernel's RAM.
        assert_eq!(run(msp(1_000, ram + 4, true)), ["kernel MSP (bytes available against layout.kernel_ram)"]);
        // A flag that contradicts the numbers the other way; numbers absent.
        assert_eq!(run(msp(1_000, 2_000, false)), ["kernel MSP (the Link_Checker's `ok` against its own numbers)"]);
        assert_eq!(run(serde_json::json!({ "name": "kernel", "kind": "msp", "ok": true })), ["kernel MSP"]);
    }

    /// The audit of 2026-12-05, finding 59 (R27.2): an Endpoint's `cores`
    /// is a list of zeros and nothing else. Until 2026-12-06 only the
    /// first of the altered lists below was rejected.
    #[test]
    fn r27_2_an_endpoint_is_on_core_0_alone() {
        let cores = "\"cores\": [\n        0,\n        0\n      ]";
        assert!(DEMO.contains(cores));
        for other in ["[0, 1]", "[0, -1]", "[0, 0.5]", "[\"1\", 0]", "[0, null]", "[]", "0", "null", "\"0\""] {
            let text = DEMO.replacen(cores, &format!("\"cores\": {other}"), 1);
            let e = crate::check(&text, None).err().unwrap_or_else(|| panic!("`cores`: {other} accepted"));
            assert!(e.starts_with("NG-01: Endpoint `"), "{other}: {e}");
        }
    }
}
