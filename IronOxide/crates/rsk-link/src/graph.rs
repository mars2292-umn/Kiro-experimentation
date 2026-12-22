//! The call graph over the ELF's function symbols (PR-17, PR-18) and the
//! per-function worst-case stack usage.

use std::collections::{BTreeMap, BTreeSet};

use crate::thumb::{Effect, FpClass};

#[derive(Debug, Clone)]
pub struct Function {
    pub name: String,
    pub address: u32,
    pub size: u32,
    /// Sum of the SP decrements of the body (the frame model).
    pub frame: u32,
    pub dynamic_sp: bool,
    /// The addresses of the instructions the decoder answered `SpUnread`
    /// for: of a class that can write SP, in a form it reads no change
    /// from. A function with one has no stack bound (2026-11-27).
    pub sp_unread: Vec<u32>,
    /// Why the body has no certificate of its control flow and stack
    /// heights (`flow_v::flow_ok` refused the walk's proposal), `None` when
    /// it has one. A function without it has no stack bound (2026-11-27).
    pub uncertified: Option<String>,
    /// Direct call and tail-call targets (addresses).
    pub direct: Vec<u32>,
    /// The direct targets that are not the start of a function
    /// (`targets_v::strays_of`): a `bl` or a branch out of the body to an
    /// address the symbol table gives no function at. A function with one
    /// has no stack bound (2026-11-29; until then such a target was
    /// dropped and added nothing to the usage).
    pub stray: Vec<u32>,
    /// Indirect call sites (`blx Rm`).
    pub indirect_sites: u32,
    /// `bx Rm` sites: indirect tail calls, or exception returns in the stubs.
    pub indirect_branches: u32,
    /// Function addresses the body materialises (literal pool, movw/movt).
    pub materialised: Vec<u32>,
    pub svcs: Vec<u8>,
    /// Floating-point instructions by class: (address, class).
    pub fp: Vec<(u32, FpClass)>,
    /// `msr`/`mrs`/`cps`: (address, description).
    pub privileged: Vec<(u32, String)>,
    /// The `vpush` and `vpop` of the body (audit of 2026-12-20): not in
    /// `fp`, whose classes the Kernel scan judges; an FPU-free Task must
    /// reach none.
    pub fp_stack: Vec<u32>,
    /// Addresses in the Private Peripheral Bus (0xE000_0000..0xE010_0000) the body materialises.
    pub ppb_refs: Vec<(u32, u32)>,
    /// `cbz`/`cbnz` instructions whose target lies outside the function (ORQ-32), and `nop`s.
    pub nonlocal_cbz: Vec<(u32, u32)>,
    pub nops: Vec<u32>,
    /// Addresses of `bx` instructions (returns and exception returns) not
    /// immediately preceded by a `dsb`, allowing only `cpsie`/`cpsid` between
    /// (erratum 838869's workaround, DD-01, R11.6).
    pub returns_without_dsb: Vec<u32>,
    /// The address of the first instruction of the body, in address order
    /// from the entry, that comes before any `cpsid i` and is not one the
    /// mask may follow (`first_unmasked`: a stack decrement, or a move of a
    /// register or a constant into a register); `None` when the body masks
    /// interrupts before anything else (asked of `Reset`, 2026-11-30).
    pub unmasked_prologue: Option<u32>,
    /// The instructions that write a mask, a stack pointer or CONTROL:
    /// every `msr` with its register, every `cpsie`/`cpsid` with its
    /// flags (`cps_text`); (address, text). Asked of the Kernel's code
    /// outside the naked stubs (A10, 2026-12-02).
    pub mask_writes: Vec<(u32, String)>,
}

/// The text of a `cpsie`/`cpsid` halfword (B1.4.x: 1011 0110 011 im 0 A I
/// F): `cpsid i`, `cpsie f`, `cpsid if`, ...
pub fn cps_text(halfword: u16) -> String {
    let mut s = String::from(if halfword & 0x10 != 0 { "cpsid " } else { "cpsie " });
    for (bit, c) in [(4u16, 'a'), (2, 'i'), (1, 'f')] {
        if halfword & bit != 0 {
            s.push(c);
        }
    }
    s
}

/// `cpsid i` (B1.4.x: 1011 0110 0111 0010).
pub const CPSID_I: u16 = 0xB672;

/// Whether the instruction writes the PC in a form the decoders give no
/// branch for (audit of 2026-12-03): `mov pc, Rm`, `add pc, Rm`, a word
/// load to the PC (`ldr pc, [..]`, the literal form with it) and a load
/// multiple with the PC in its list. The decoders answer `Other` for these
/// (a constant in r15 for the literal load), so the walk fell through, no
/// indirect branch was counted, and the code reached only through the
/// register was left out of the frame and the callees. The forms the
/// decoders do read as a return (`pop {.., pc}`, `ldr pc, [sp], #imm`) are
/// told apart by the effect, not here. A body with such an instruction has
/// no certificate: the counterpart for register 15 of `SpUnread`.
pub fn pc_write_unread(first: u16, second: Option<u16>) -> bool {
    match second {
        // mov pc, Rm: 0100 0110 1 Rm 111; add pc, Rm: 0100 0100 1 Rm 111.
        None => first & 0xFF87 == 0x4687 || first & 0xFF87 == 0x4487,
        Some(b) => {
            // ldr.w Rt, [..]: 1111 1000 x101 nnnn (imm8, register, literal
            // with U clear) and 1111 1000 1101 nnnn (imm12, literal with U
            // set), with Rt = 15.
            let load = (first & 0xFF70 == 0xF850 || first & 0xFF70 == 0xF8D0) && b >> 12 == 0xF;
            // ldmia / ldmdb Rn(!), {.., pc}: 1110 100x x0W1 nnnn, bit 15 of the list.
            let multiple = (first & 0xFFD0 == 0xE890 || first & 0xFFD0 == 0xE910) && b & 0x8000 != 0;
            load || multiple
        }
    }
}

/// An instruction of the system class in an encoding the decoders do not
/// read as one (audit of 2026-12-20, low): `cpsie`/`cpsid` with one of the
/// two should-be-zero bits set (bits 3 and 2 of `1011 0110 011 im (0) (0)
/// I F`), `msr` with the should-be-zero bit of either halfword set (bit 4
/// of the first, bit 13 of the second: `F390 8814`, `F380 A814`), `mrs`
/// with a should-be-one bit of the first halfword clear or bit 13 of the
/// second set. Such an encoding is UNPREDICTABLE, and a processor may
/// execute it as the instruction; the decoders answer `Other` for it. The
/// graph lists it with the privileged instructions and the mask writes, so
/// that it is refused wherever those are (PR-22, A10).
pub fn system_unread(first: u16, second: Option<u16>) -> Option<&'static str> {
    match second {
        None => (first & 0xFFE0 == 0xB660 && first & 0x000C != 0).then_some("cpsie/cpsid with a should-be-zero bit set"),
        Some(b) => {
            let msr = first & 0xFFE0 == 0xF380 && b & 0xD000 == 0x8000 && !(first & 0xFFF0 == 0xF380 && b & 0xF000 == 0x8000);
            let mrs = first & 0xFFE0 == 0xF3E0 && b & 0xD000 == 0x8000 && !(first == 0xF3EF && b & 0xF000 == 0x8000);
            if msr {
                Some("msr with a should-be-zero bit set")
            } else if mrs {
                Some("mrs with a should-be-one bit clear or a should-be-zero bit set")
            } else {
                None
            }
        }
    }
}

/// `vpush` or `vpop` (`ED2D`/`ED6D`, `ECBD`/`ECFD`): the forms the decoder
/// reads as a change of SP and not as a floating-point instruction (audit
/// of 2026-12-20, low). They move floating-point registers, so a Task
/// declared without the FPU must not reach one (PR-31); in the Kernel they
/// are the stubs' context preservation, a stack effect.
pub fn fp_stack(first: u16, second: Option<u16>) -> bool {
    second.is_some() && (first & 0xFFBF == 0xED2D || first & 0xFFBF == 0xECBD)
}

/// The returns and indirect branches of a body that are not shown to be
/// preceded by a `dsb` on every path (erratum 838869, R11.6). `insns` is
/// the body in address order and `cond` says which instructions are under
/// an `it`. A return passes when a `dsb` that is not under an `it` ends at
/// the address where the return begins, with nothing between them but
/// `cpsie`/`cpsid`, each beginning where the one before ends, and no
/// direct branch of the body lands after the `dsb` and at or before the
/// return; a body with a table branch passes no return. Until the audit of
/// 2026-12-20 the test was the order of the list alone: a branch to the
/// return, a `dsb` under an `it`, or bytes not reached between the two
/// passed.
pub fn returns_without_dsb(insns: &[crate::thumb::Insn], cond: &[bool]) -> Vec<u32> {
    let mut out = Vec::new();
    // (the address after the `dsb`, the return's address) of each return passed so far.
    let mut passed: Vec<(u32, u32)> = Vec::new();
    // Where the instruction after the last `dsb` (and the `cps` that follow it) begins.
    let mut after: Option<(u32, u32)> = None;
    for (k, insn) in insns.iter().enumerate() {
        match &insn.effect {
            Effect::Dsb => {
                let under_it = cond.get(k).copied().unwrap_or(true);
                after = if under_it { None } else { Some((insn.address + insn.len, insn.address + insn.len)) };
            }
            Effect::Cps => {
                after = match after {
                    Some((start, next)) if next == insn.address => Some((start, insn.address + insn.len)),
                    _ => None,
                };
            }
            Effect::IndirectBranch(_) | Effect::Return => {
                match after {
                    Some((start, next)) if next == insn.address => passed.push((start, insn.address)),
                    _ => out.push(insn.address),
                }
                after = None;
            }
            _ => after = None,
        }
    }
    let table = insns.iter().any(|i| matches!(i.effect, Effect::SwitchTable));
    for (start, at) in passed {
        let landed = insns.iter().any(|i| match i.effect {
            Effect::Branch(t) | Effect::CompareBranch(t) | Effect::Call(t) => start <= t && t <= at,
            _ => false,
        });
        if table || landed {
            out.push(at);
        }
    }
    out.sort_unstable();
    out
}

/// Whether the instruction is one that only writes a core register other
/// than SP and PC from a register or a constant: `mov Rd, Rm` (T1, the
/// high-register form), `movs Rd, #imm8`, `mov.w Rd, #const`, `movw`, `movt`. No memory access,
/// no branch, no flag a later instruction of the prologue depends on.
pub fn register_move(first: u16, second: Option<u16>) -> bool {
    match second {
        None => {
            let mov = first & 0xFF00 == 0x4600 && {
                let rd = (first & 7) | ((first >> 4) & 8);
                rd != 13 && rd != 15
            };
            mov || first & 0xF800 == 0x2000
        }
        Some(w2) => {
            let rd = (w2 >> 8) & 0xF;
            // `mov.w Rd, #const` (T2, the modified immediate; 2026-12-04:
            // `mov.w lr, #0` in the rig builds' `Reset`), `movw`, `movt`.
            (first & 0xFBEF == 0xF04F || first & 0xFBF0 == 0xF240 || first & 0xFBF0 == 0xF2C0) && w2 & 0x8000 == 0 && rd != 13 && rd != 15
        }
    }
}

/// The first instruction, in address order from `entry`, that comes before
/// any `cpsid i` and is neither a stack decrement nor a `register_move`;
/// `None` when `cpsid i` comes before any such instruction (or the body is
/// empty). `halfword` reads the halfword at an address.
pub fn first_unmasked(insns: &[crate::thumb::Insn], entry: u32, halfword: &dyn Fn(u32) -> Option<u16>) -> Option<u32> {
    let mut sorted: Vec<&crate::thumb::Insn> = insns.iter().filter(|i| i.address >= entry).collect();
    sorted.sort_by_key(|i| i.address);
    let mut at = entry;
    for insn in sorted {
        if insn.address != at {
            // A gap: the instruction at `at` was not decoded as reached.
            return Some(at);
        }
        let first = halfword(insn.address);
        let second = if insn.len == 4 { halfword(insn.address + 2) } else { None };
        match insn.effect {
            Effect::SpDown(_) => {}
            Effect::Cps if first == Some(CPSID_I) => return None,
            _ => match first {
                Some(w) if (insn.len == 2 || second.is_some()) && register_move(w, second) => {}
                _ => return Some(insn.address),
            },
        }
        at = insn.address + insn.len;
    }
    None
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionReport {
    pub name: String,
    pub address: u32,
    pub frame: u32,
    /// Worst-case stack usage from entry, callees included.
    pub usage: u32,
    pub calls: Vec<String>,
    pub unbounded: Option<String>,
}

/// The special register of an `msr`/`mrs` SYSm value (B5.2.3).
pub fn special_register(sysm: u8) -> &'static str {
    match sysm {
        0..=7 => "APSR/xPSR",
        8 => "MSP",
        9 => "PSP",
        0x10 => "PRIMASK",
        0x11 => "BASEPRI",
        0x12 => "BASEPRI_MAX",
        0x13 => "FAULTMASK",
        0x14 => "CONTROL",
        _ => "unknown special register",
    }
}

/// The Kernel's naked stubs that end in `bx Rm` with an EXC_RETURN value
/// (the dispatch stub, UJ-020; the unwind, UJ-023): the only functions
/// whose `bx Rm` is read as an exception return and not as an indirect
/// branch, and only when they lie in `KERNEL_TEXT`. A third stub of the
/// kind is to be reviewed and entered here; until then its `bx` is an
/// indirect branch and it has the candidates of one.
pub const EXCEPTION_RETURN_STUBS: [&str; 2] = ["rsk_irq_entry", "rsk_unwind"];

/// The Kernel's code section.
pub const KERNEL_TEXT: &str = ".kernel.text";

/// The address an `adr` forms (Armv7-M A7.7.7: T1 `10100 Rd imm8`, T3
/// `adr.w` by addition, T2 by subtraction), `None` for any other
/// instruction. `hw2` is read only for the 32-bit forms. The decoder reads
/// no constant from an `adr` (it is no literal load and no `movw`/`movt`
/// pair), so until 2026-11-29 a function address formed by one, with the
/// Thumb bit set by a later instruction, was no candidate of an indirect
/// call.
pub fn adr_target(hw1: u16, hw2: u16, pc: u32) -> Option<u32> {
    let base = pc.wrapping_add(4) & !3;
    if hw1 & 0xF800 == 0xA000 {
        return Some(base.wrapping_add(((hw1 & 0xFF) as u32) << 2));
    }
    let wide = hw1 & 0xFBFF;
    if (wide == 0xF20F || wide == 0xF2AF) && hw2 & 0x8000 == 0 {
        let imm = (((hw1 >> 10) & 1) as u32) << 11 | (((hw2 >> 12) & 7) as u32) << 8 | (hw2 & 0xFF) as u32;
        return Some(if wide == 0xF20F { base.wrapping_add(imm) } else { base.wrapping_sub(imm) });
    }
    None
}

/// The sections whose words may be indirect-call targets (PR-18): the
/// generated tables and the shared read-only data. A function table is
/// read-only (the Profile allows function pointers in generated tables
/// only). The initialised data (`.kernel.data`, `.data`) is state: until
/// 2026-11-18 it was scanned too, and one word of the Kernel's state that
/// happened to equal a function address bounded every unresolved indirect
/// call of the isolation build (Verification_Plan, 2026-11-18).
pub const TABLE_SECTIONS: [&str; 2] = [".rodata", ".rsk.tables"];

/// The words of `sections` (`(name, address, bytes)`) that are a function
/// address with the Thumb bit, at a 4-aligned address, as `(section,
/// address of the word, function index)`.
pub fn table_words(sections: &[(&str, u32, &[u8])], by_address: &BTreeMap<u32, usize>) -> Vec<(String, u32, usize)> {
    // The function addresses in index order, for the verified scan (the
    // map's values are the positions: `CallGraph::build`, `from_functions`).
    let mut funcs: Vec<u32> = vec![0; by_address.len()];
    let mut dense = true;
    for (a, i) in by_address {
        match funcs.get_mut(*i) {
            Some(slot) => *slot = *a,
            None => dense = false,
        }
    }
    let mut out = Vec::new();
    for (name, addr, data) in sections {
        // Words are read at 4-aligned addresses whatever the section's start.
        let skip = ((4 - (addr % 4)) % 4) as usize;
        if dense {
            for (off, i) in crate::bound_v::table_scan(data, skip, &funcs) {
                // The first function at the address; the map names the same one
                // (addresses are distinct).
                let i = by_address.get(&funcs[i]).copied().unwrap_or(i);
                out.push((name.to_string(), addr + off as u32, i));
            }
        }
    }
    out
}

/// Whether read-only data the linker script placed inside the executable
/// section `name` is read for function addresses: a Partition's code
/// section and the shared code. The Kernel's is not: no indirect call is
/// allowed in Kernel code (PR-18, the scan), and the addresses its tables
/// hold (Task entries, handlers) are entry points, not call targets.
pub fn embedded_table_section(name: &str) -> bool {
    name == ".text" || name == ".shared.rsk" || (name.starts_with(".p") && name.ends_with(".text"))
}

/// Whether a caller in section `caller` can read a table in section
/// `table`: its own section and the shared code; shared code is handed
/// tables by any Partition, so it reads every one of them.
pub fn table_readable(caller: &str, table: &str) -> bool {
    let shared = |n: &str| n == ".text" || n == ".shared.rsk";
    table == caller || shared(table) || (shared(caller) && embedded_table_section(table))
}

/// The table words of an executable section outside every function body
/// (`bodies`: `(address, size)`): read-only data placed in the code
/// section. A function's own literal pool is inside its symbol and is
/// read as that function's materialised addresses, not here.
pub fn embedded_words(name: &str, addr: u32, data: &[u8], bodies: &[(u32, u32)], by_address: &BTreeMap<u32, usize>) -> Vec<(String, u32, usize)> {
    let inside = |a: u32| bodies.iter().any(|(f, n)| a.wrapping_add(3) >= *f && a < f + n);
    table_words(&[(name, addr, data)], by_address).into_iter().filter(|w| !inside(w.1)).collect()
}

pub struct CallGraph {
    pub functions: Vec<Function>,
    /// Address -> index into `functions`.
    by_address: BTreeMap<u32, usize>,
    pub indirect_sites: u32,
    /// Functions whose address appears as a word of the read-only data
    /// (vtable slots, function tables): the finite target universe of an
    /// indirect call that materialises no function address itself (PR-18).
    pub table_targets: Vec<usize>,
    /// Where each table target was found: `(section, address of the word,
    /// function index)`, for the report (every candidate is listed).
    pub table_words: Vec<(String, u32, usize)>,
    /// Function addresses in the read-only data inside the code sections
    /// (`embedded_table_section`), as `table_words`: candidates for the
    /// callers that can read the section (`table_readable`).
    pub embedded: Vec<(String, u32, usize)>,
    /// The functions whose address some body of the binary materialises
    /// (a literal or a `movw`/`movt` pair): with the table targets, the
    /// candidates of every indirect call (2026-11-29).
    pub taken: Vec<usize>,
    /// The section of each function (empty in fixtures).
    pub section_of: Vec<String>,
    /// Declared fetch probes (`declare_fetch_probe`): functions whose one
    /// indirect call is an instruction fetch the MPU is to refuse, so it
    /// has no callee. Empty unless the caller declares one.
    pub fetch_probes: Vec<usize>,
}

/// The end of the code and RAM address range of an Armv7-M Target: the
/// peripherals start here (the limit of `flow_v::decoded_check`).
pub const CODE_LIMIT: u32 = 0x4000_0000;

impl CallGraph {
    /// Refuses a function symbol with a byte at or above `CODE_LIMIT`,
    /// before anything of it is decoded (the audit of 2026-12-05, finding
    /// 77). The decoder and this file add an instruction's address, its
    /// length and a branch displacement (under 2^24 in either direction)
    /// without a check; below the limit none of these sums leaves the range
    /// of its type. Until 2026-12-06 such a symbol reached the decoder, and
    /// the tool panicked on the overflow in a build with overflow checks,
    /// where it now answers with an error (exit status 2). The certificate's
    /// own gate (`flow_v::decoded_check`, the same limit) is unchanged.
    fn addresses_in_range(funcs: &[(String, u32, u32)]) -> Result<(), String> {
        for (name, address, size) in funcs {
            if *address as u64 + *size as u64 > CODE_LIMIT as u64 {
                return Err(format!(
                    "binary: function `{name}` at {address:#010x} with {size} bytes has a byte at or above {CODE_LIMIT:#010x}: no code of a Target is there, and the tool decodes nothing above it"
                ));
            }
        }
        Ok(())
    }

    /// Decodes every function symbol of the executable sections.
    pub fn build(elf: &rsk_elf::Elf) -> Result<CallGraph, String> {
        let symbols = elf.symbols().map_err(|e| format!("binary: {e}"))?;
        let mut funcs: Vec<(String, u32, u32)> = symbols
            .iter()
            .filter(|s| s.is_func() && s.size > 0)
            .map(|s| (s.name.clone(), s.address(), s.size))
            .collect();
        funcs.sort_by_key(|f| f.1);
        funcs.dedup_by_key(|f| f.1);
        Self::addresses_in_range(&funcs)?;
        let func_addrs: BTreeSet<u32> = funcs.iter().map(|f| f.1).collect();
        let starts: Vec<u32> = funcs.iter().map(|f| f.1).collect();
        let literal = |a: u32| -> Option<u32> {
            elf.read_at(a, 4).ok().map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        };
        // The functions a call of which does not return: the panic path.
        let noreturn: Vec<u32> = funcs.iter().filter(|f| Self::is_panic_path(&f.0)).map(|f| f.1).collect();
        let mut functions = Vec::with_capacity(funcs.len());
        let mut by_address = BTreeMap::new();
        let mut indirect_total = 0;
        for (i, (name, address, size)) in funcs.iter().enumerate() {
            let code = elf.read_at(*address, *size as usize).map_err(|e| format!("binary: `{name}`: {e}"))?;
            // The body as control reaches it from its first instruction,
            // with the verified check of the walk and of the stack heights.
            let flow = crate::flow::body(&code, *address, &literal, &noreturn);
            let insns = &flow.insns;
            let end = address + size;
            let mut f = Function {
                name: name.clone(),
                address: *address,
                size: *size,
                frame: 0,
                dynamic_sp: false,
                sp_unread: Vec::new(),
                uncertified: None,
                direct: Vec::new(),
                stray: Vec::new(),
                indirect_sites: 0,
                indirect_branches: 0,
                materialised: Vec::new(),
                svcs: Vec::new(),
                fp: Vec::new(),
                privileged: Vec::new(),
                fp_stack: Vec::new(),
                ppb_refs: Vec::new(),
                nonlocal_cbz: Vec::new(),
                nops: Vec::new(),
                returns_without_dsb: Vec::new(),
                unmasked_prologue: first_unmasked(insns, *address, &|a| {
                    let o = a.checked_sub(*address)? as usize;
                    Some(u16::from_le_bytes([*code.get(o)?, *code.get(o + 1)?]))
                }),
                mask_writes: Vec::new(),
            };
            let mut partial: BTreeMap<u8, u32> = BTreeMap::new();
            f.returns_without_dsb = returns_without_dsb(insns, &flow.cond);
            for insn in insns {
                // The forms the decoders do not read as what they are
                // (audit of 2026-12-20, low), from the halfwords.
                let raw = |a: u32| -> Option<u16> {
                    let o = a.checked_sub(*address)? as usize;
                    Some(u16::from_le_bytes([*code.get(o)?, *code.get(o + 1)?]))
                };
                if let Some(w) = raw(insn.address) {
                    let second = if insn.len == 4 { raw(insn.address + 2) } else { None };
                    if let Some(what) = system_unread(w, second) {
                        f.privileged.push((insn.address, what.to_string()));
                        f.mask_writes.push((insn.address, what.to_string()));
                    }
                    if fp_stack(w, second) {
                        f.fp_stack.push(insn.address);
                    }
                }
                match &insn.effect {
                    // The frame, the dynamic-SP mark and the direct edges are
                    // taken from the verified functions after the loop (2026-11-26).
                    Effect::CompareBranch(t) => {
                        if *t < *address || *t >= end {
                            f.nonlocal_cbz.push((insn.address, *t));
                        }
                    }
                    Effect::Nop => f.nops.push(insn.address),
                    Effect::IndirectCall(_) => f.indirect_sites += 1,
                    Effect::IndirectBranch(_) => f.indirect_branches += 1,
                    Effect::Constant(reg, v) if (0xE000_0000..0xE010_0000).contains(v) => {
                        f.ppb_refs.push((insn.address, *v));
                        partial.insert(*reg, *v);
                    }
                    Effect::Constant(reg, v) => {
                        // movt completes a movw in the same register; a literal or a
                        // completed pair naming a function is a candidate target.
                        let value = if *v & 0xFFFF == 0 && *v != 0 { partial.get(reg).map_or(*v, |lo| lo | v) } else { *v };
                        partial.insert(*reg, value);
                        let thumb_addr = value & !1;
                        if value & 1 == 1 && func_addrs.contains(&thumb_addr) {
                            f.materialised.push(thumb_addr);
                        }
                    }
                    Effect::Svc(n) => f.svcs.push(*n),
                    Effect::Fp(class) => f.fp.push((insn.address, *class)),
                    Effect::Msr(sysm) => {
                        f.privileged.push((insn.address, format!("msr {}", special_register(*sysm))));
                        f.mask_writes.push((insn.address, format!("msr {}", special_register(*sysm))));
                    }
                    Effect::Mrs(sysm) => f.privileged.push((insn.address, format!("mrs {}", special_register(*sysm)))),
                    Effect::Cps => {
                        f.privileged.push((insn.address, "cpsie/cpsid".to_string()));
                        let o = (insn.address - *address) as usize;
                        let text = match (code.get(o), code.get(o + 1)) {
                            (Some(lo), Some(hi)) => cps_text(u16::from_le_bytes([*lo, *hi])),
                            _ => "cpsie/cpsid".to_string(),
                        };
                        f.mask_writes.push((insn.address, text));
                    }
                    _ => {}
                }
            }
            // A function's address formed by an `adr` (2026-11-29), with or
            // without the Thumb bit, is an address the body materialises.
            for insn in insns {
                let off = insn.address.wrapping_sub(*address) as usize;
                let half = |o: usize| code.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
                if let Some(hw1) = half(off) {
                    if let Some(t) = adr_target(hw1, half(off + 2).unwrap_or(0), insn.address) {
                        if func_addrs.contains(&(t & !1)) {
                            f.materialised.push(t & !1);
                        }
                    }
                }
            }
            f.frame = crate::bound_v::frame_of(insns);
            f.dynamic_sp = crate::bound_v::dynamic_of(insns);
            f.sp_unread = crate::bound_v::unread_of(insns);
            f.uncertified = if flow.certified { None } else { Some(flow.why.clone().unwrap_or_default()) };
            // Fail closed on a write of the PC the decoders read no branch
            // from (2026-12-03), wherever the walk met it.
            let half = |a: u32| -> Option<u16> {
                let o = a.checked_sub(*address)? as usize;
                Some(u16::from_le_bytes([*code.get(o)?, *code.get(o + 1)?]))
            };
            let unread: Vec<u32> = insns
                .iter()
                .filter(|i| !matches!(i.effect, Effect::Return))
                .filter(|i| half(i.address).is_some_and(|w| pc_write_unread(w, if i.len == 4 { half(i.address + 2) } else { None })))
                .map(|i| i.address)
                .collect();
            if let Some(at) = unread.first() {
                f.uncertified = Some(format!("a write of the PC in a form the decoder reads no branch from, at {at:#010x} ({} such instruction(s)): where control goes from it is not known", unread.len()));
            }
            f.direct = crate::bound_v::direct_of(insns, *address, end);
            f.direct.sort_unstable();
            f.direct.dedup();
            f.stray = crate::targets_v::strays_of(&f.direct, &starts);
            f.materialised.sort_unstable();
            f.materialised.dedup();
            indirect_total += f.indirect_sites;
            by_address.insert(*address, i);
            functions.push(f);
        }
        // Function addresses stored in the read-only table sections.
        let mut sections: Vec<(&str, u32, &[u8])> = Vec::new();
        for name in TABLE_SECTIONS {
            if let Some(section) = elf.section_by_name(name) {
                if let Ok(data) = elf.section_data(section) {
                    sections.push((name, section.addr, data));
                }
            }
        }
        let table_words = table_words(&sections, &by_address);
        let mut table_targets: Vec<usize> = table_words.iter().map(|w| w.2).collect();
        table_targets.sort_unstable();
        table_targets.dedup();
        let bodies: Vec<(u32, u32)> = functions.iter().map(|f| (f.address, f.size)).collect();
        let mut embedded = Vec::new();
        for section in elf.sections.iter().filter(|x| x.is_alloc() && x.is_exec() && !x.is_nobits() && embedded_table_section(&x.name)) {
            if let Ok(data) = elf.section_data(section) {
                embedded.extend(embedded_words(&section.name, section.addr, data, &bodies, &by_address));
            }
        }
        let section_of: Vec<String> = functions.iter().map(|f| elf.section_at(f.address).map(|x| x.name.clone()).unwrap_or_default()).collect();
        let taken = Self::taken_of(&functions, &section_of, &by_address);
        Ok(CallGraph { functions, by_address, indirect_sites: indirect_total, table_targets, table_words, embedded, taken, section_of, fetch_probes: vec![] })
    }

    /// A graph over given functions with no indirect-call universe (fixtures).
    pub fn from_functions(mut functions: Vec<Function>) -> CallGraph {
        let by_address = functions.iter().enumerate().map(|(i, f)| (f.address, i)).collect();
        let starts: Vec<u32> = functions.iter().map(|f| f.address).collect();
        for f in &mut functions {
            f.stray = crate::targets_v::strays_of(&f.direct, &starts);
        }
        let taken = Self::taken_of(&functions, &[], &by_address);
        CallGraph { functions, by_address, indirect_sites: 0, table_targets: vec![], table_words: vec![], embedded: vec![], taken, section_of: vec![], fetch_probes: vec![] }
    }

    /// The functions whose address a body outside the Kernel's code
    /// section materialises, ascending, once each. The addresses the
    /// Kernel's own bodies load are entry points it writes into exception
    /// frames and vectors (a Job's wrapper, the Job-end trampoline, a
    /// handler), not values handed to a caller: the Kernel makes no
    /// indirect call (PR-18, refused by the scan) and no interface of it
    /// gives a Partition a code address. Counted, every indirect call of
    /// a Partition would have every Job wrapper as a callee.
    fn taken_of(functions: &[Function], section_of: &[String], by_address: &BTreeMap<u32, usize>) -> Vec<usize> {
        let mut taken: Vec<usize> = functions
            .iter()
            .enumerate()
            .filter(|(i, _)| section_of.get(*i).is_none_or(|s| s != KERNEL_TEXT))
            .flat_map(|(_, f)| f.materialised.iter())
            .filter_map(|a| by_address.get(a).copied())
            .collect();
        taken.sort_unstable();
        taken.dedup();
        taken
    }

    /// Declares the function whose demangled name is `path` a fetch probe
    /// (the isolation suite's `rsk::matrix::perform`, HW-09): its indirect
    /// call is a `blx` to an address outside the Partition's view, which
    /// the MPU refuses before any instruction there executes (IACCVIOL), so
    /// the call has no callee and adds no stack beyond the exception frame
    /// every Task stack is charged. The declaration must match the binary:
    /// exactly one function of that name, outside the Kernel's text (the
    /// caller's check), with exactly one indirect call site and no indirect
    /// branch. Anything else is an error, so a stale or widened declaration
    /// fails the check instead of hiding a call.
    pub fn declare_fetch_probe(&mut self, path: &str) -> Result<usize, String> {
        let found: Vec<usize> = (0..self.functions.len()).filter(|&i| crate::demangle::demangle(&self.functions[i].name) == path).collect();
        let [i] = found.as_slice() else {
            return Err(format!("fetch probe `{path}`: {} functions of that name in the binary (exactly one expected)", found.len()));
        };
        let f = &self.functions[*i];
        if f.indirect_sites != 1 || f.indirect_branches != 0 {
            return Err(format!("fetch probe `{path}`: {} indirect call site(s) and {} indirect branch(es) in its body (exactly one call and no branch expected)", f.indirect_sites, f.indirect_branches));
        }
        if !self.fetch_probes.contains(i) {
            self.fetch_probes.push(*i);
        }
        Ok(*i)
    }

    pub fn index_of(&self, address: u32) -> Option<usize> {
        self.by_address.get(&address).copied()
    }

    pub fn by_name(&self, name: &str) -> Option<usize> {
        self.functions.iter().position(|f| f.name == name)
    }

    /// Whether `name` is a panic path: `core::panicking::*` or the panic
    /// handler entry `rust_begin_unwind`. A call into it diverges (the
    /// handler ends in the safe state), so it is charged once per entry
    /// point and never forms part of a cycle (the "at most one panic"
    /// rule; task 12.3's no-panic-path check is to remove it altogether).
    ///
    /// The name is matched by its path, not by a part of its text (the
    /// audit of 2026-12-20, H8): until then any symbol whose text held
    /// `4core9panicking` or `rust_begin_unwind` was a panic path, so a
    /// function of the Application in a module `core::panicking` of its own
    /// crate, or one named `not_rust_begin_unwind`, ended the walk, and
    /// what it called escaped the stack bound and the scans.
    pub fn is_panic_path(name: &str) -> bool {
        if name == "rust_begin_unwind" {
            return true;
        }
        if let Some(rest) = name.strip_prefix("_R") {
            // v0: the crate first. `core::panicking::*`, or the handler as
            // rustc names it (`__rustc::rust_begin_unwind`).
            let ids = crate::scan::v0_idents(rest);
            return (ids.len() >= 3 && ids[0] == "core" && ids[1] == "panicking") || (ids.len() == 2 && ids[1] == "rust_begin_unwind");
        }
        if name.starts_with("_ZN") {
            // Legacy: the demangled path. The handler is `rust_begin_unwind`
            // in whichever crate defines it.
            let d = crate::demangle::demangle(name);
            return d != name && (d.starts_with("core::panicking::") || d.rsplit("::").next() == Some("rust_begin_unwind"));
        }
        false
    }

    /// `core::fmt` in either mangling.
    pub fn is_core_fmt(name: &str) -> bool {
        crate::demangle::demangle(name).starts_with("core::fmt::") || name.contains("4core3fmt")
    }

    /// Callee indices of function `i`: its direct targets that are
    /// functions (one that is not leaves the function without a bound:
    /// `Function::stray`), and, when the body has an indirect call
    /// (`blx Rm`) or an indirect branch (`bx Rm`) that is not an exception
    /// return, the candidates of an indirect call (PR-18):
    /// `targets_v::candidates_of`, verified, of every function whose
    /// address a body of the binary materialises, every function address
    /// in the read-only table sections, and those of the tables inside
    /// code sections the caller can read. `None` when there is no
    /// candidate.
    ///
    /// Until 2026-11-29 a caller that materialised an address was given
    /// its own addresses only and any other the tables only: a function
    /// handed to it as an argument, its address loaded in another body,
    /// was a callee of no one. A function pointer comes from a body's
    /// constant or from read-only data (the Profile allows function
    /// pointers in generated tables only; the initialised data is state
    /// and is not scanned, see `TABLE_SECTIONS`), so the three lists are
    /// every value an indirect call can take.
    pub fn callees(&self, i: usize) -> Option<Vec<usize>> {
        let f = &self.functions[i];
        let mut out: Vec<usize> = f.direct.iter().filter_map(|a| self.index_of(*a)).collect();
        if let Some(candidates) = self.indirect_candidates(i) {
            if candidates.is_empty() {
                return None;
            }
            out.extend(candidates);
        }
        out.sort_unstable();
        out.dedup();
        // A self edge (`bl` to the function's own entry) stays: it is direct
        // recursion, which `visit` reports (PR-17; found by conf-PR-17-lk).
        Some(out)
    }

    /// The candidates of function `i`'s indirect calls and branches
    /// (`targets_v::candidates_of`), `None` when it has none the graph
    /// follows: no indirect site, the one refused fetch of an isolation
    /// probe, or only the exception return of a stub.
    fn indirect_candidates(&self, i: usize) -> Option<Vec<usize>> {
        let f = &self.functions[i];
        if self.fetch_probes.contains(&i) || !(f.indirect_sites > 0 || (f.indirect_branches > 0 && !self.returns_from_exception(i))) {
            return None;
        }
        let own = self.section_of.get(i).map(String::as_str).unwrap_or("");
        let embedded: Vec<usize> = self.embedded.iter().filter(|w| table_readable(own, &w.0)).map(|w| w.2).collect();
        Some(crate::targets_v::candidates_of(&self.taken, &self.table_targets, &embedded))
    }

    /// What each body can pass control to, for the join of the
    /// certificate's nodes to the bodies (`join_v`; audit of 2026-12-20,
    /// M6): its direct targets as `bound_v::direct_of` gave them, and the
    /// candidates of its followed indirect calls.
    fn bodies(&self) -> Vec<crate::join_v::Body> {
        (0..self.functions.len())
            .map(|i| {
                let candidates = self.indirect_candidates(i);
                crate::join_v::Body { direct: self.functions[i].direct.clone(), indirect: candidates.is_some(), candidates: candidates.unwrap_or_default() }
            })
            .collect()
    }

    /// Whether the `bx Rm` of function `i` is an exception return and not
    /// an indirect branch: `i` is one of `EXCEPTION_RETURN_STUBS`, lies in
    /// the Kernel's code section and has no indirect call. Until
    /// 2026-11-29 any function whose symbol began with `rsk_` and that
    /// materialised no address was taken so, wherever it lay.
    fn returns_from_exception(&self, i: usize) -> bool {
        let f = &self.functions[i];
        f.indirect_sites == 0 && EXCEPTION_RETURN_STUBS.contains(&f.name.as_str()) && self.section_of.get(i).is_some_and(|s| s == KERNEL_TEXT)
    }

    /// Functions whose `bx Rm` is taken as an exception return
    /// (reviewed: the dispatch stub and the unwind, UJ-020, UJ-023).
    pub fn exception_returns(&self) -> Vec<String> {
        (0..self.functions.len()).filter(|&i| self.functions[i].indirect_branches > 0 && self.returns_from_exception(i)).map(|i| self.functions[i].name.clone()).collect()
    }

    pub fn edge_count(&self) -> usize {
        (0..self.functions.len()).map(|i| self.callees(i).map_or(0, |c| c.len())).sum()
    }

    /// Per-function frame, usage, and boundedness (R37.1, R37.3). Panic
    /// edges are cut from the walk; the panic path's own worst case is
    /// then added once to every function that can reach a panic edge.
    pub fn analyse(&self) -> Vec<FunctionReport> {
        let n = self.functions.len();
        let mut usage: Vec<Option<u32>> = vec![None; n];
        let mut reason: Vec<Option<String>> = vec![None; n];
        let mut state: Vec<u8> = vec![0; n]; // 0 new, 1 on stack, 2 done
        let mut panics: Vec<bool> = vec![false; n];
        for start in 0..n {
            self.visit(start, &mut usage, &mut reason, &mut state, &mut panics, &mut Vec::new());
        }
        // The panic path: the deepest panic-path function, with panic edges
        // cut inside it as well (a second panic would be recursion, PR-17).
        let panic_usage: u32 = (0..n).filter(|&i| Self::is_panic_path(&self.functions[i].name)).map(|i| usage[i].unwrap_or(0)).max().unwrap_or(0);
        // 2026-11-22: the walk above is unverified; its result is checked
        // by the verified certificate (`cert::check`), under which every
        // chain of calls from a bounded function stays within its usage
        // (`cert::theorem_walk_within_usage`,
        // `theorem_one_panic_within_total`). A refused certificate is a
        // defect of the walk: no function keeps a bound.
        // Audit of 2026-12-20 (M6): and the nodes are joined to the bodies
        // (`join_v::join_check`): every function a bounded body can pass
        // control to, by a direct target or as a candidate of an indirect
        // call, is one of its node's followed calls or panic edges, so the
        // theorems speak of the calls the bodies make
        // (`join_v::theorem_calls_within_usage`). The start addresses are
        // read from the functions in the nodes' order.
        let nodes = self.certificate(&usage, &reason, &panics);
        let starts: Vec<u32> = self.functions.iter().map(|f| f.address).collect();
        let refused = !crate::cert::check(&nodes, panic_usage) || !crate::join_v::join_check(&nodes, &starts, &self.bodies());
        if refused {
            for r in reason.iter_mut() {
                if r.is_none() {
                    *r = Some("the stack-usage certificate was refused (a defect of the Link_Checker's walk)".to_string());
                }
            }
        }
        (0..n)
            .map(|i| {
                let f = &self.functions[i];
                let calls = self.callees(i).unwrap_or_default().iter().map(|&c| self.functions[c].name.clone()).collect();
                let own = usage[i].unwrap_or(f.frame);
                let total = if panics[i] && !Self::is_panic_path(&f.name) { own.saturating_add(panic_usage) } else { own };
                FunctionReport { name: f.name.clone(), address: f.address, frame: f.frame, usage: total, calls, unbounded: reason[i].clone() }
            })
            .collect()
    }

    /// The walk's result as the certificate's nodes: for each function its
    /// frame, the usage and the bound the walk gave it, whether it was
    /// found able to panic, and its calls split as the walk splits them
    /// (followed, or a panic edge). Written from `callees` and
    /// `is_panic_path`, apart from `visit`.
    fn certificate(&self, usage: &[Option<u32>], reason: &[Option<String>], panics: &[bool]) -> Vec<crate::cert::Node> {
        (0..self.functions.len())
            .map(|i| {
                let f = &self.functions[i];
                let outside = !Self::is_panic_path(&f.name);
                let (mut walked, mut cut) = (Vec::new(), Vec::new());
                for c in self.callees(i).unwrap_or_default() {
                    if outside && Self::is_panic_path(&self.functions[c].name) {
                        cut.push(c);
                    } else {
                        walked.push(c);
                    }
                }
                crate::cert::Node { frame: f.frame, own: usage[i].unwrap_or(f.frame), bounded: reason[i].is_none(), panics: panics[i], walked, cut }
            })
            .collect()
    }

    pub fn panic_usage(&self, reports: &[FunctionReport]) -> u32 {
        reports.iter().filter(|r| Self::is_panic_path(&r.name)).map(|r| r.usage).max().unwrap_or(0)
    }

    fn visit(&self, i: usize, usage: &mut Vec<Option<u32>>, reason: &mut Vec<Option<String>>, state: &mut Vec<u8>, panics: &mut Vec<bool>, path: &mut Vec<usize>) {
        if state[i] == 2 {
            return;
        }
        if state[i] == 1 {
            // A cycle through `i` (PR-17): every function on the cycle is unbounded.
            let pos = path.iter().position(|&p| p == i).unwrap_or(0);
            let names: Vec<String> = path[pos..].iter().map(|&p| self.functions[p].name.clone()).collect();
            for &p in &path[pos..] {
                if reason[p].is_none() {
                    reason[p] = Some(format!("recursive: {}", names.join(" -> ")));
                }
            }
            return;
        }
        state[i] = 1;
        path.push(i);
        let f = &self.functions[i];
        let mut worst = 0u32;
        let mut why: Option<String> = None;
        if f.dynamic_sp {
            why = Some("SP written from a register (dynamic stack)".to_string());
        }
        if let Some(at) = f.sp_unread.first() {
            // Fail closed: before a dynamic write, so that the form is named.
            why = Some(format!("an instruction of a class that can write SP, in a form the decoder reads no stack-pointer change from, at {at:#010x} ({} such instruction(s))", f.sp_unread.len()));
        }
        if let Some(t) = f.stray.first() {
            why = why.or(Some(format!("a call or a branch out of the body to {t:#010x}, which is not the start of a function ({} such target(s))", f.stray.len())));
        }
        if let Some(w) = &f.uncertified {
            why = why.or(Some(format!("no certificate of the body's control flow and stack heights: {w}")));
        }
        match self.callees(i) {
            None => why = why.or(Some(format!("unresolved indirect call ({} call site(s), {} branch site(s); no function address in any body or table)", f.indirect_sites, f.indirect_branches))),
            Some(callees) => {
                for c in callees {
                    if c == i {
                        why = why.or(Some(format!("recursive: {} -> {}", f.name, f.name)));
                        continue;
                    }
                    if Self::is_panic_path(&self.functions[c].name) && !Self::is_panic_path(&f.name) {
                        // A panic edge: charged once per entry, not walked here.
                        panics[i] = true;
                        continue;
                    }
                    self.visit(c, usage, reason, state, panics, path);
                    if let Some(r) = &reason[c] {
                        why = why.or(Some(format!("calls unbounded `{}` ({r})", self.functions[c].name)));
                    }
                    if panics[c] {
                        panics[i] = true;
                    }
                    worst = worst.max(usage[c].unwrap_or(0));
                }
            }
        }
        path.pop();
        state[i] = 2;
        usage[i] = Some(f.frame.saturating_add(worst));
        if reason[i].is_none() {
            reason[i] = why;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The audit of 2026-12-20, H8: a panic path is `core::panicking::*`
    /// or the panic handler, by the symbol's path in either mangling; a
    /// name that only holds their text is an ordinary function.
    /// Erratum 838869 (audit of 2026-12-20): a return passes only with a
    /// `dsb` ending where it begins (a `cps` between allowed), not under an
    /// `it`, and with no branch of the body landing between the two.
    #[test]
    fn a_return_needs_its_dsb_on_every_path() {
        let i = |address: u32, len: u32, effect: Effect| crate::thumb::Insn { address, len, effect };
        let plain = vec![i(0x100, 2, Effect::Other), i(0x102, 4, Effect::Dsb), i(0x106, 2, Effect::IndirectBranch(14))];
        assert!(returns_without_dsb(&plain, &[false, false, false]).is_empty());
        let with_cps = vec![i(0x100, 4, Effect::Dsb), i(0x104, 2, Effect::Cps), i(0x106, 2, Effect::Return)];
        assert!(returns_without_dsb(&with_cps, &[false, false, false]).is_empty());
        // No dsb, or an instruction between.
        assert_eq!(returns_without_dsb(&[i(0x100, 2, Effect::Other), i(0x102, 2, Effect::Return)], &[false, false]), vec![0x102]);
        let between = vec![i(0x100, 4, Effect::Dsb), i(0x104, 2, Effect::Other), i(0x106, 2, Effect::Return)];
        assert_eq!(returns_without_dsb(&between, &[false, false, false]), vec![0x106]);
        // A branch that lands on the return: the dsb is not on that path.
        let jumped = vec![i(0x100, 2, Effect::Branch(0x108)), i(0x104, 4, Effect::Dsb), i(0x108, 2, Effect::Return)];
        assert_eq!(returns_without_dsb(&jumped, &[false, false, false]), vec![0x108]);
        let jumped_cps = vec![i(0x100, 2, Effect::CompareBranch(0x108)), i(0x104, 4, Effect::Dsb), i(0x108, 2, Effect::Cps), i(0x10a, 2, Effect::Return)];
        assert_eq!(returns_without_dsb(&jumped_cps, &[false, false, false, false]), vec![0x10a]);
        // A branch to the dsb itself is a path through it.
        let to_dsb = vec![i(0x100, 2, Effect::Branch(0x104)), i(0x104, 4, Effect::Dsb), i(0x108, 2, Effect::Return)];
        assert!(returns_without_dsb(&to_dsb, &[false, false, false]).is_empty());
        // The dsb under an `it`, bytes not reached between the two, a table branch.
        assert_eq!(returns_without_dsb(&plain, &[false, true, false]), vec![0x106]);
        let gap = vec![i(0x100, 4, Effect::Dsb), i(0x106, 2, Effect::Return)];
        assert_eq!(returns_without_dsb(&gap, &[false, false]), vec![0x106]);
        let table = vec![i(0x0fc, 4, Effect::SwitchTable), i(0x102, 4, Effect::Dsb), i(0x106, 2, Effect::Return)];
        assert_eq!(returns_without_dsb(&table, &[false, false, false]), vec![0x106]);
    }

    #[test]
    fn a_panic_path_is_matched_by_its_path_not_by_a_part_of_its_text() {
        for name in [
            "rust_begin_unwind",
            "_RNvCs0_7___rustc17rust_begin_unwind",
            "_ZN9rsk_entry17rust_begin_unwind17h0000000000000000E",
            "_RNvNtCs7ldSeZOOJos_4core9panicking18panic_bounds_check",
            "_RNvNtCs7ldSeZOOJos_4core9panicking9panic_fmt",
            "_RINvNtCs7ldSeZOOJos_4core9panicking13assert_failedjjECs1234_3app",
            "_ZN4core9panicking5panic17h0123456789abcdefE",
        ] {
            assert!(CallGraph::is_panic_path(name), "{name}");
        }
        for name in [
            // A module `core::panicking` of the Application's own crate.
            "_ZN3app4core9panicking6decoy17h0123456789abcdefE",
            "_RNvNtNtCs1234_3app4core9panicking5decoy",
            // Names that hold the handler's.
            "not_rust_begin_unwind",
            "rust_begin_unwind_helper",
            "_ZN3app21not_rust_begin_unwind17h0123456789abcdefE",
            "_RNvCs1234_3app21not_rust_begin_unwind",
            "_RNvNtCs1234_3app1m17rust_begin_unwind",
            "_ZN4core3fmt5write17h0123456789abcdefE",
            "Reset",
        ] {
            assert!(!CallGraph::is_panic_path(name), "{name}");
        }
    }

    /// Finding 77 of the audit of 2026-12-05: a function symbol near the
    /// top of the address range is an error before anything is decoded.
    #[test]
    fn a_function_above_the_code_range_is_refused_before_decoding() {
        let f = |a: u32, n: u32| vec![("f".to_string(), a, n)];
        assert!(CallGraph::addresses_in_range(&f(0x0000_1000, 64)).is_ok());
        assert!(CallGraph::addresses_in_range(&f(0x3FFF_FFC0, 64)).is_ok());
        for (a, n) in [(0x3FFF_FFC0, 66), (0x7FFF_FF00, 16), (0xFFFF_FC00, 0x400), (0xFFFF_FFFE, 2)] {
            let e = CallGraph::addresses_in_range(&f(a, n)).unwrap_err();
            assert!(e.contains("`f`") && e.contains("0x40000000"), "{e}");
        }
    }

    /// `first_unmasked`: a body that masks after its prologue's stack
    /// decrements and register moves has none; a store, a load, a branch, a
    /// `cpsie`, or an instruction the walk did not reach, is the first.
    #[test]
    fn the_first_unmasked_instruction_of_a_body() {
        let insn = |address: u32, len: u32, effect: Effect| crate::thumb::Insn { address, len, effect };
        // The prologue of `Reset` in the build of 2026-11-30: push {r7, lr};
        // mov r7, sp; sub sp, #0xf8; movw r0, #0xd970; movs r1, #0; movt r0, #0;
        // cpsid i.
        let code: Vec<(u32, u16)> = vec![(0x100, 0xb580), (0x102, 0x466f), (0x104, 0xb0be), (0x106, 0xf64d), (0x108, 0x1070), (0x10a, 0x2100), (0x10c, 0xf2c0), (0x10e, 0x0000), (0x110, 0xb672), (0x112, 0x6806)];
        let words = |at: u32| code.iter().find(|c| c.0 == at).map(|c| c.1);
        let masked = vec![insn(0x100, 2, Effect::SpDown(8)), insn(0x102, 2, Effect::Other), insn(0x104, 2, Effect::SpDown(0xf8)), insn(0x106, 4, Effect::Constant(0, 0xd970)), insn(0x10a, 2, Effect::Other), insn(0x10c, 4, Effect::Constant(0, 0)), insn(0x110, 2, Effect::Cps), insn(0x112, 2, Effect::Other)];
        assert_eq!(first_unmasked(&masked, 0x100, &words), None);
        // A load (ldr r6, [r0]) in place of the mask.
        let mut load = masked.clone();
        load[6] = insn(0x110, 2, Effect::Other);
        let code2: Vec<(u32, u16)> = code.iter().map(|c| if c.0 == 0x110 { (0x110, 0x6806) } else { *c }).collect();
        assert_eq!(first_unmasked(&load, 0x100, &|at| code2.iter().find(|c| c.0 == at).map(|c| c.1)), Some(0x110));
        // `cpsie i` is no mask.
        let code3: Vec<(u32, u16)> = code.iter().map(|c| if c.0 == 0x110 { (0x110, 0xb662) } else { *c }).collect();
        assert_eq!(first_unmasked(&masked, 0x100, &|at| code3.iter().find(|c| c.0 == at).map(|c| c.1)), Some(0x110));
        // An instruction the walk did not reach.
        let gap: Vec<_> = masked.iter().filter(|i| i.address != 0x10a).cloned().collect();
        assert_eq!(first_unmasked(&gap, 0x100, &words), Some(0x10a));
        assert_eq!(first_unmasked(&[], 0x100, &words), None);
        // The moves that are allowed, and those that are not.
        assert!(register_move(0x466f, None) && register_move(0x2100, None) && register_move(0xf64d, Some(0x1070)) && register_move(0xf2c0, Some(0x0000)));
        assert!(register_move(0xf04f, Some(0x0e00)), "mov.w lr, #0");
        assert!(!register_move(0xf04f, Some(0x0d00)) && !register_move(0xf04f, Some(0x0f00)), "mov.w sp/pc, #0");
        assert!(!register_move(0xf06f, Some(0x0e00)) && !register_move(0xf04e, Some(0x0e00)), "mvn lr, #0; orr lr, lr, #0");
        assert!(!register_move(0x4685, None), "mov sp, r0");
        assert!(!register_move(0x4687, None), "mov pc, r0");
        assert!(!register_move(0x6001, None), "str r1, [r0]");
        // A load of the PC from the stack in a form that is not the
        // post-indexed return (audit of 2026-12-20): no return to the
        // decoder, and a write of the PC not read.
        let dec = |a: u16, b: u16| crate::thumb::decode32_static(a, b, 0x100);
        assert_eq!(dec(0xf85d, 0xfb04), crate::thumb::Decoded::Is(Effect::Return), "ldr pc, [sp], #4");
        assert_eq!(dec(0xf85d, 0xf020), crate::thumb::Decoded::Is(Effect::Other), "ldr pc, [sp, r0, lsl #2]");
        assert_eq!(dec(0xf85d, 0xfc04), crate::thumb::Decoded::Is(Effect::Other), "ldr pc, [sp, #-4]");
        assert_eq!(dec(0xf85d, 0xff04), crate::thumb::Decoded::Is(Effect::SpUnread), "ldr pc, [sp, #4]!");
        assert!(pc_write_unread(0xf85d, Some(0xf020)) && pc_write_unread(0xf85d, Some(0xfc04)));
        // The system forms with a should-be-zero bit set (audit of 2026-12-20).
        assert!(system_unread(0xf390, Some(0x8814)).is_some(), "msr with bit 4 of the first halfword");
        assert!(system_unread(0xf380, Some(0xa814)).is_some(), "msr with bit 13 of the second halfword");
        assert!(system_unread(0xf3ef, Some(0xa010)).is_some() && system_unread(0xf3ee, Some(0x8010)).is_some(), "mrs");
        assert!(system_unread(0xb676, None).is_some() && system_unread(0xb66a, None).is_some(), "cps with bit 2, bit 3");
        assert!(system_unread(0xf380, Some(0x8811)).is_none() && system_unread(0xf3ef, Some(0x8010)).is_none(), "msr BASEPRI, r0; mrs r0, PRIMASK");
        assert!(system_unread(0xb672, None).is_none() && system_unread(0xb662, None).is_none() && system_unread(0xb671, None).is_none(), "cpsid i, cpsie i, cpsid f");
        assert!(system_unread(0xf000, Some(0xf800)).is_none() && system_unread(0xf3bf, Some(0x8f4f)).is_none(), "bl, dsb");
        // vpush and vpop, with and without the D bit.
        assert!(fp_stack(0xed2d, Some(0x8b02)) && fp_stack(0xed6d, Some(0x0a01)) && fp_stack(0xecbd, Some(0x8b02)) && fp_stack(0xecfd, Some(0x0a01)));
        assert!(!fp_stack(0xed9d, Some(0x0a00)) && !fp_stack(0xb510, None), "vldr s0, [sp]; push");
        // The writes of the PC the decoders read no branch from (2026-12-03).
        assert!(pc_write_unread(0x4687, None), "mov pc, r0");
        assert!(pc_write_unread(0x4697, None), "mov pc, r2");
        assert!(pc_write_unread(0x4497, None), "add pc, r2");
        assert!(pc_write_unread(0xf850, Some(0xf021)), "ldr.w pc, [r0, r1, lsl #2]");
        assert!(pc_write_unread(0xf8d0, Some(0xf004)), "ldr.w pc, [r0, #4]");
        assert!(pc_write_unread(0xf8df, Some(0xf008)), "ldr.w pc, [pc, #8]");
        assert!(pc_write_unread(0xe890, Some(0x8010)), "ldmia r0 with r4 and pc");
        assert!(pc_write_unread(0xe8b0, Some(0x8010)), "ldmia r0! with r4 and pc");
        // Not one: a branch, a move to another register, loads to others.
        assert!(!pc_write_unread(0x4770, None), "bx lr");
        assert!(!pc_write_unread(0x4685, None), "mov sp, r0");
        assert!(!pc_write_unread(0x4686, None), "mov lr, r0");
        assert!(!pc_write_unread(0xf8d0, Some(0x1004)), "ldr.w r1, [r0, #4]");
        assert!(!pc_write_unread(0xe890, Some(0x0010)), "ldmia r0 with r4");
        assert!(!pc_write_unread(0xf000, Some(0xf800)), "bl");
        assert!(!register_move(0x6806, None), "ldr r6, [r0]");
        assert!(!register_move(0xf8c0, Some(0x1000)), "str.w r1, [r0]");
    }

    fn graph(funcs: Vec<(&str, u32, u32, Vec<u32>, u32, Vec<u32>, bool)>) -> CallGraph {
        let mut functions = Vec::new();
        for (name, address, frame, direct, indirect, materialised, dynamic) in funcs {
            functions.push(Function { name: name.into(), address, size: 4, frame, dynamic_sp: dynamic, sp_unread: vec![], uncertified: None, direct, stray: vec![], indirect_sites: indirect, indirect_branches: 0, materialised, svcs: vec![], fp: vec![], fp_stack: vec![], privileged: vec![], ppb_refs: vec![], nonlocal_cbz: vec![], nops: vec![], returns_without_dsb: vec![], unmasked_prologue: None, mask_writes: vec![] });
        }
        CallGraph::from_functions(functions)
    }

    /// Usage is the frame plus the deepest callee; a cycle is reported as
    /// recursion naming its members (PR-17); an indirect call resolves to
    /// the materialised addresses or is unresolved (PR-18).
    #[test]
    fn usage_recursion_and_indirect_resolution() {
        let g = graph(vec![
            ("main", 0x100, 16, vec![0x200, 0x300], 0, vec![], false),
            ("a", 0x200, 8, vec![0x400], 0, vec![], false),
            ("b", 0x300, 32, vec![], 1, vec![0x400], false),
            ("leaf", 0x400, 4, vec![], 0, vec![], false),
            ("r1", 0x500, 8, vec![0x600], 0, vec![], false),
            ("r2", 0x600, 8, vec![0x500], 0, vec![], false),
            ("unres", 0x700, 8, vec![], 1, vec![], false),
            ("dyn", 0x800, 0, vec![], 0, vec![], true),
        ]);
        let r = g.analyse();
        let by = |n: &str| r.iter().find(|f| f.name == n).unwrap();
        assert_eq!(by("leaf").usage, 4);
        assert_eq!(by("a").usage, 12);
        assert_eq!(by("b").usage, 36);
        assert_eq!(by("main").usage, 16 + 36);
        assert!(by("main").unbounded.is_none());
        assert!(by("r1").unbounded.as_deref().unwrap().starts_with("recursive"));
        assert!(by("r2").unbounded.as_deref().unwrap().contains("r1"));
        // 2026-11-29: `leaf`'s address is materialised in `b`, so it is a
        // candidate of every indirect call, `unres`'s too (until then
        // `unres`, which materialises nothing, was unresolved here).
        assert_eq!((by("unres").usage, by("unres").unbounded.clone()), (8 + 4, None));
        assert!(by("dyn").unbounded.as_deref().unwrap().contains("dynamic"));
        // With no address taken anywhere and no table, it is unresolved.
        let g = graph(vec![("leaf", 0x400, 4, vec![], 0, vec![], false), ("unres", 0x700, 8, vec![], 1, vec![], false)]);
        assert!(g.analyse()[1].unbounded.as_deref().unwrap().starts_with("unresolved indirect"));
    }

    /// Audit of 2026-11-29: a function handed a function's address as an
    /// argument calls it; the address is loaded in the caller's body, not
    /// in the body of the indirect call. Until this date `apply` below,
    /// which also loads an address of its own, was given that one only.
    #[test]
    fn a_function_pointer_passed_as_an_argument_is_a_callee() {
        let g = graph(vec![
            ("main", 0x100, 8, vec![0x200], 0, vec![0x300], false),
            ("apply", 0x200, 8, vec![], 1, vec![0x400], false),
            ("deep", 0x300, 512, vec![], 0, vec![], false),
            ("small", 0x400, 4, vec![], 0, vec![], false),
        ]);
        let r = g.analyse();
        assert_eq!(r[1].usage, 8 + 512, "{:?}", r[1]);
        assert_eq!(r[0].usage, 8 + 8 + 512);
        assert!(r[1].calls.contains(&"deep".to_string()) && r[1].calls.contains(&"small".to_string()));
        // An address a body of the Kernel's code section loads is an entry
        // point, not a candidate.
        let mut functions = g.functions.clone();
        functions[0].materialised = vec![0x300];
        let taken = CallGraph::taken_of(&functions, &[KERNEL_TEXT.to_string(), ".text".to_string(), ".p0.text".to_string(), ".p0.text".to_string()], &g.by_address);
        assert_eq!(taken, vec![3]);
    }

    /// Audit of 2026-11-29: the address an `adr` forms, in its three
    /// encodings, and none for a neighbouring instruction. The halfwords
    /// are as LLVM's disassembler names them (2026-11-29: `a002` is
    /// `adr r0, #8`, `f60f 0100` `adr.w r1, #2048`, `f2af 020c`
    /// `adr.w r2, #-12`, `a802` `add r0, sp, #8`, `f201 0004`
    /// `addw r0, r1, #4`); the address is the manual's, the aligned PC and
    /// the immediate (the assembler encodes `adr r0, .+12` at 0x100 with
    /// the immediate 8).
    #[test]
    fn an_adr_forms_the_address_the_manual_gives() {
        assert_eq!(adr_target(0xA002, 0, 0x100), Some(0x104 + 8));
        // PC is aligned down: the same instruction at 0x102.
        assert_eq!(adr_target(0xA002, 0, 0x102), Some(0x104 + 8));
        // T3: imm12 = i:imm3:imm8 = 1:000:0x00 = 0x800.
        assert_eq!(adr_target(0xF60F, 0x0100, 0x100), Some(0x104 + 0x800));
        // T2: subtraction of 0x0C.
        assert_eq!(adr_target(0xF2AF, 0x020C, 0x200), Some(0x204 - 0x0C));
        // `add r0, sp, #8` (T1 10101), `addw r0, r1, #4` (Rn not PC), a branch.
        assert_eq!(adr_target(0xA802, 0, 0x100), None);
        assert_eq!(adr_target(0xF201, 0x0004, 0x100), None);
        assert_eq!(adr_target(0xF000, 0xF800, 0x100), None);
    }

    /// Audit of 2026-11-29: a direct target that is not the start of a
    /// function leaves the caller, and its callers, without a bound. Until
    /// this date the target was dropped and the caller kept its own frame.
    #[test]
    fn a_direct_target_that_is_no_function_leaves_no_bound() {
        let g = graph(vec![("main", 0x100, 16, vec![0x200], 0, vec![], false), ("a", 0x200, 8, vec![0x204, 0x900], 0, vec![], false)]);
        assert_eq!(g.functions[1].stray, vec![0x204, 0x900]);
        let r = g.analyse();
        assert!(r[1].unbounded.as_deref().unwrap().contains("0x00000204, which is not the start of a function (2 such target(s))"), "{:?}", r[1].unbounded);
        assert!(r[0].unbounded.as_deref().unwrap().starts_with("calls unbounded `a`"));
    }

    /// Audit of 2026-11-29: a `bx Rm` is an exception return only in the
    /// two reviewed stubs, and only in the Kernel's code section. Until
    /// this date any function named `rsk_..` that loaded no address was
    /// taken so.
    #[test]
    fn a_bx_is_an_exception_return_only_in_the_reviewed_stubs_in_kernel_text() {
        let f = |name: &str, address: u32| Function { name: name.into(), address, size: 4, frame: 8, dynamic_sp: false, sp_unread: vec![], uncertified: None, direct: vec![], stray: vec![], indirect_sites: 0, indirect_branches: 1, materialised: vec![], svcs: vec![], fp: vec![], fp_stack: vec![], privileged: vec![], ppb_refs: vec![], nonlocal_cbz: vec![], nops: vec![], returns_without_dsb: vec![], unmasked_prologue: None, mask_writes: vec![] };
        let mut g = CallGraph::from_functions(vec![f("rsk_irq_entry", 0x100), f("rsk_unwind", 0x200), f("rsk_other", 0x300), f("rsk_irq_entry_copy", 0x400)]);
        g.section_of = vec![KERNEL_TEXT.to_string(), ".p0.text".to_string(), KERNEL_TEXT.to_string(), KERNEL_TEXT.to_string()];
        assert_eq!(g.exception_returns(), vec!["rsk_irq_entry".to_string()]);
        let r = g.analyse();
        assert!(r[0].unbounded.is_none());
        // The stub's name outside the Kernel's code, and other names in it:
        // an indirect branch with no candidate.
        for i in 1..4 {
            assert!(r[i].unbounded.as_deref().unwrap().starts_with("unresolved indirect"), "{}: {:?}", r[i].name, r[i].unbounded);
        }
    }

    /// 2026-11-27: a function whose body has no certificate of its control
    /// flow and stack heights has no bound, and neither has its caller.
    #[test]
    fn a_body_without_its_certificate_leaves_no_bound() {
        let mut g = graph(vec![("main", 0x100, 16, vec![0x200], 0, vec![], false), ("loop", 0x200, 8, vec![], 0, vec![], false), ("plain", 0x300, 8, vec![], 0, vec![], false)]);
        g.functions[1].uncertified = Some("a loop of the body lowers SP more than it raises it: no height fits".to_string());
        let r = g.analyse();
        let by = |n: &str| r.iter().find(|f| f.name == n).unwrap();
        assert!(by("loop").unbounded.as_deref().unwrap().contains("no certificate"));
        assert!(by("main").unbounded.as_deref().unwrap().contains("calls unbounded `loop`"));
        assert!(by("plain").unbounded.is_none());
    }

    /// 2026-11-27, fail closed: a function with an instruction the decoder
    /// answered `SpUnread` for has no bound, and neither has its caller.
    #[test]
    fn an_unread_write_of_the_stack_pointer_leaves_no_bound() {
        let mut g = graph(vec![("main", 0x100, 16, vec![0x200], 0, vec![], false), ("odd", 0x200, 8, vec![], 0, vec![], false), ("plain", 0x300, 8, vec![], 0, vec![], false)]);
        g.functions[1].sp_unread = vec![0x204, 0x20c];
        let r = g.analyse();
        let by = |n: &str| r.iter().find(|f| f.name == n).unwrap();
        let why = by("odd").unbounded.as_deref().unwrap();
        assert!(why.contains("reads no stack-pointer change from") && why.contains("0x00000204") && why.contains("2 such"), "{why}");
        assert!(by("main").unbounded.as_deref().unwrap().contains("calls unbounded `odd`"));
        assert!(by("plain").unbounded.is_none());
    }

    /// A declared fetch probe has no callee for its one indirect call; the
    /// declaration covers that function only (another unresolved indirect
    /// call is still PR-18), and one that does not match the binary (no
    /// such function, two call sites, no call site) is refused.
    /// R37.1 (2026-11-22): the walk's result passes the verified
    /// certificate, and a usage that does not cover a callee, a bound
    /// claimed over an unbounded callee, an unmarked panic edge, or a
    /// panic charge below the panic path's usage is refused.
    #[test]
    fn the_usage_certificate_accepts_the_walk_and_refuses_an_altered_result() {
        use crate::cert::{check, Node};
        let node = |frame, own, bounded, panics, walked: &[usize], cut: &[usize]| Node { frame, own, bounded, panics, walked: walked.to_vec(), cut: cut.to_vec() };
        // 0 calls 1 and 2; 2 has a panic edge to 3 (the panic path), which calls 4.
        let good = || vec![
            node(16, 16 + 40, true, true, &[1, 2], &[]),
            node(24, 24, true, false, &[], &[]),
            node(8, 40, true, true, &[1], &[3]),
            node(32, 32 + 12, true, false, &[4], &[]),
            node(12, 12, true, false, &[], &[]),
        ];
        assert!(check(&good(), 44));
        // The usage of 0 one byte short of its frame and its deepest callee.
        let mut g = good();
        g[0].own -= 1;
        assert!(!check(&g, 44));
        // A bound claimed over a callee that has none.
        let mut g = good();
        g[1].bounded = false;
        assert!(!check(&g, 44));
        // A panic edge whose caller is not marked as able to panic.
        let mut g = good();
        g[2].panics = false;
        assert!(!check(&g, 44));
        // A caller of a function that can panic, not marked itself.
        let mut g = good();
        g[0].panics = false;
        assert!(!check(&g, 44));
        // The panic path charged less than its deepest function uses.
        assert!(!check(&good(), 43));
        // A callee index outside the graph.
        let mut g = good();
        g[4].walked.push(9);
        assert!(!check(&g, 44));
        // A function without a bound is asked nothing.
        let mut g = good();
        g[4] = node(12, 0, false, false, &[4], &[]);
        g[3].bounded = false;
        assert!(check(&g, 44));
    }

    #[test]
    fn a_fetch_probe_is_one_named_function_with_one_indirect_call() {
        let funcs = || {
            vec![
                ("_ZN3rsk6matrix7perform17h0123456789abcdefE", 0x100, 16, vec![0x400], 1, vec![], false),
                ("_ZN3app5other17h0123456789abcdefE", 0x200, 8, vec![], 1, vec![], false),
                ("_ZN3app3two17h0123456789abcdefE", 0x300, 8, vec![], 2, vec![], false),
                ("leaf", 0x400, 4, vec![], 0, vec![], false),
            ]
        };
        let undeclared = graph(funcs()).analyse();
        assert!(undeclared[0].unbounded.as_deref().unwrap().starts_with("unresolved indirect"));
        let mut g = graph(funcs());
        assert_eq!(g.declare_fetch_probe("rsk::matrix::perform"), Ok(0));
        let r = g.analyse();
        assert!(r[0].unbounded.is_none());
        assert_eq!(r[0].usage, 20);
        assert!(r[1].unbounded.as_deref().unwrap().starts_with("unresolved indirect"));
        assert!(r[2].unbounded.as_deref().unwrap().starts_with("unresolved indirect"));
        assert!(g.declare_fetch_probe("rsk::matrix::absent").unwrap_err().contains("0 functions"));
        assert!(g.declare_fetch_probe("app::two").unwrap_err().contains("2 indirect call site(s)"));
        assert!(g.declare_fetch_probe("leaf").unwrap_err().contains("0 indirect call site(s)"));
    }

    /// A table target is a word of a read-only table section that equals a
    /// function address with the Thumb bit, at a 4-aligned address. A word
    /// of the Kernel's initialised data that happens to equal one is not
    /// (the coincidence of the isolation build, 2026-11-18): no section of
    /// state is a table section.
    #[test]
    fn a_table_target_is_a_word_of_a_read_only_table_section() {
        let by_address: BTreeMap<u32, usize> = [(0x100, 0), (0x200, 1)].into_iter().collect();
        let word = |v: u32| v.to_le_bytes();
        let table: Vec<u8> = [word(0x201), word(0x200), word(0x999), word(0x101)].concat();
        let found = table_words(&[(".rsk.tables", 0x1000, &table)], &by_address);
        // 0x200 has no Thumb bit; 0x999 is no function.
        assert_eq!(found, vec![(".rsk.tables".to_string(), 0x1000, 1), (".rsk.tables".to_string(), 0x100C, 0)]);
        // The same bytes at an unaligned start: no aligned word equals an address.
        let mut shifted = vec![0u8];
        shifted.extend_from_slice(&table);
        shifted.extend_from_slice(&[0, 0, 0]);
        assert!(table_words(&[(".rodata", 0x1001, &shifted)], &by_address).iter().all(|w| w.1 % 4 == 0));
        assert!(!TABLE_SECTIONS.contains(&".kernel.data"));
        assert!(!TABLE_SECTIONS.contains(&".data"));
        assert!(TABLE_SECTIONS.iter().all(|s| !s.contains("bss") && !s.contains("noinit")));
    }

    /// A function table the linker script placed inside a Partition's code
    /// section is found (outside every function body), and it is the target
    /// set of that Partition's and the shared code's unresolved indirect
    /// calls only: another Partition's caller stays unresolved (PR-18).
    #[test]
    fn a_table_inside_a_partitions_code_section_bounds_its_own_callers() {
        let by_address: BTreeMap<u32, usize> = [(0x3_0000, 0), (0x3_0010, 1), (0x3_8000, 2), (0x2_0000, 3)].into_iter().collect();
        // .p0.text: two 16-byte bodies, then a table of one entry and one word that is no function.
        let mut data = vec![0u8; 0x20];
        // A word inside the first body that equals a function address: its literal pool, not a table.
        data[8..12].copy_from_slice(&0x3_0011u32.to_le_bytes());
        data.extend_from_slice(&0x3_0011u32.to_le_bytes());
        data.extend_from_slice(&0x1234_5679u32.to_le_bytes());
        let words = embedded_words(".p0.text", 0x3_0000, &data, &[(0x3_0000, 16), (0x3_0010, 16)], &by_address);
        assert_eq!(words, vec![(".p0.text".to_string(), 0x3_0020, 1)]);

        assert!(embedded_table_section(".p0.text") && embedded_table_section(".text") && embedded_table_section(".shared.rsk"));
        assert!(!embedded_table_section(".kernel.text") && !embedded_table_section(".vector_table"));
        assert!(table_readable(".p0.text", ".p0.text") && table_readable(".text", ".p0.text") && table_readable(".p1.text", ".text"));
        assert!(!table_readable(".p1.text", ".p0.text") && !table_readable(".kernel.text", ".p0.text"));

        let mut g = graph(vec![
            ("p0_caller", 0x3_0000, 8, vec![], 1, vec![], false),
            ("p0_target", 0x3_0010, 24, vec![], 0, vec![], false),
            ("p1_caller", 0x3_8000, 8, vec![], 1, vec![], false),
            ("shared_caller", 0x2_0000, 8, vec![], 1, vec![], false),
        ]);
        g.embedded = words;
        g.section_of = vec![".p0.text".into(), ".p0.text".into(), ".p1.text".into(), ".text".into()];
        let r = g.analyse();
        assert_eq!(r[0].usage, 8 + 24);
        assert!(r[0].unbounded.is_none());
        assert!(r[2].unbounded.as_deref().unwrap().starts_with("unresolved indirect"));
        assert_eq!(r[3].usage, 8 + 24);
    }
}
