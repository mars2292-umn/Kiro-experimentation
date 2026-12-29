//! The register drivers of Kernel_Arch as functions of a register file
//! (2026-11-18): the bodies behind the `Action`s whose step changes a
//! state the hardware keeps (the NVIC's enabled and pending lines and
//! priority bytes, the nRF52840's TIMER0 compare, the boot configuration
//! bits). Each takes the register file it reads and writes (`Regs`), so
//! that the same code runs on the Target, where the file is the
//! memory-mapped registers (`Mmio`, whose three methods are the volatile
//! accesses of UJ-001, UJ-002 and UJ-009), is proven here against the
//! register file's specification (`RegState`, `write_step`), and is read
//! by Aeneas as a function of a register model (`proofs/aeneas/lean/Hw`),
//! where the same statements are proven on the code as compiled. The
//! functions of `unsafe_module::hw` that the Kernel calls are these
//! applied to `Mmio`.
//!
//! No `unsafe`, no assembly: the barriers and the system-register
//! instructions stay in `unsafe_module::hw`.
#![forbid(unsafe_code)]

use vstd::prelude::*;

/// The addresses of the registers the drivers write (re-exported by
/// `unsafe_module::hw::addr`, the Kernel's whole register list).
pub mod addr {
    use vstd::prelude::*;

    verus! {

    pub const ACTLR: u32 = 0xE000_E008;
    pub const NVIC_ISER: u32 = 0xE000_E100;
    pub const NVIC_ICER: u32 = 0xE000_E180;
    pub const NVIC_ISPR: u32 = 0xE000_E200;
    pub const NVIC_ICPR: u32 = 0xE000_E280;
    pub const NVIC_IPR: u32 = 0xE000_E400;
    pub const AIRCR: u32 = 0xE000_ED0C;
    pub const CCR: u32 = 0xE000_ED14;
    pub const SHPR1: u32 = 0xE000_ED18;
    pub const SHPR2: u32 = 0xE000_ED1C;
    pub const SHPR3: u32 = 0xE000_ED20;
    pub const SHCSR: u32 = 0xE000_ED24;
    /// Configurable Fault Status Register (MemManage byte in bits 7:0).
    pub const CFSR: u32 = 0xE000_ED28;
    pub const CPACR: u32 = 0xE000_ED88;
    pub const MPU_CTRL: u32 = 0xE000_ED94;
    pub const DEMCR: u32 = 0xE000_EDFC;
    pub const FPCCR: u32 = 0xE000_EF34;
    pub const FPDSCR: u32 = 0xE000_EF3C;
    pub const DWT_CTRL: u32 = 0xE000_1000;
    pub const DWT_CYCCNT: u32 = 0xE000_1004;
    /// nRF52840 TIMER0 (PS 6.30).
    pub const NRF_TIMER0: u32 = 0x4000_8000;
    /// The NVIC lines the Armv7-M register arrays hold (B3.4.3).
    pub const NVIC_LINES: u32 = 496;

    } // verus!
}

verus! {

/// What the register file holds: the last value written to each plain
/// register, the NVIC's enabled and pending lines by word of 32 lines, the
/// time base's interrupt enable, and the NVIC's priority bytes.
pub struct RegState {
    pub mem: Map<u32, u32>,
    pub enabled: Map<int, u32>,
    pub pending: Map<int, u32>,
    pub inten: u32,
    pub prio: Map<u32, u8>,
}

/// The word of lines a set or clear register at `a` addresses, for the 16
/// registers from `base`.
pub open spec fn nvic_word(a: u32, base: u32) -> Option<int> {
    if base <= a && a < base + 64 && (a - base) % 4 == 0 {
        Some((a - base) / 4)
    } else {
        None
    }
}

/// A word write (HW-05; nRF52840 PS 6.30): the NVIC's set registers set
/// the written bits of their word and its clear registers clear them, for
/// the enabled and for the pending lines; TIMER0's INTENSET and INTENCLR do
/// the same for its interrupt enable; any other register keeps the value.
pub open spec fn write_step(s: RegState, a: u32, v: u32) -> RegState {
    if let Some(w) = nvic_word(a, addr::NVIC_ISER) {
        RegState { enabled: s.enabled.insert(w, s.enabled[w] | v), ..s }
    } else if let Some(w) = nvic_word(a, addr::NVIC_ICER) {
        RegState { enabled: s.enabled.insert(w, s.enabled[w] & !v), ..s }
    } else if let Some(w) = nvic_word(a, addr::NVIC_ISPR) {
        RegState { pending: s.pending.insert(w, s.pending[w] | v), ..s }
    } else if let Some(w) = nvic_word(a, addr::NVIC_ICPR) {
        RegState { pending: s.pending.insert(w, s.pending[w] & !v), ..s }
    } else if a == addr::NRF_TIMER0 + timer0::INTENSET {
        RegState { inten: s.inten | v, ..s }
    } else if a == addr::NRF_TIMER0 + timer0::INTENCLR {
        RegState { inten: s.inten & !v, ..s }
    } else if a == addr::CFSR {
        // Audit of 2026-12-20 (low): the Configurable Fault Status
        // Register is write-one-to-clear (Armv7-M B3.2.15). It was a
        // plain register here, so `stacking_fault_discard` was stated to
        // leave the MemManage byte alone in it, the opposite of the
        // hardware's answer to that write.
        RegState { mem: s.mem.insert(a, s.mem[a] & !v), ..s }
    } else {
        RegState { mem: s.mem.insert(a, v), ..s }
    }
}

/// A word read (audit of 2026-12-20, low): a set-pending register reads
/// as the pending lines of its word (Armv7-M B3.4.5), the state its
/// writes and the clear-pending registers' act on; any other register
/// reads as the value kept. Until 2026-12-22 every read was of the value
/// kept, which no write to a pending register changes, so the reading of
/// a pending bit (`line_reading`) was related to no `Pend` and no
/// `ClearPending`. The Lean model has the same rule (`Hw.modelR`,
/// `Hw/IsPending.lean`).
pub open spec fn read_step(s: RegState, a: u32) -> u32 {
    if let Some(w) = nvic_word(a, addr::NVIC_ISPR) {
        s.pending[w]
    } else {
        s.mem[a]
    }
}

/// A read of a register that is no set-pending register is of the value
/// kept: every read of the drivers but `nvic_is_pending`'s.
pub proof fn lemma_read_kept(s: RegState, a: u32)
    requires a < addr::NVIC_ISPR || a >= addr::NVIC_ISPR + 64,
    ensures read_step(s, a) == s.mem[a],
{
}

/// A register file: word reads and writes, and the byte write of the
/// NVIC's priority array.
pub trait Regs {
    spec fn st(&self) -> RegState;

    fn read(&mut self, a: u32) -> (v: u32)
        ensures final(self).st() == old(self).st(), v == read_step(old(self).st(), a);

    fn write(&mut self, a: u32, v: u32)
        ensures final(self).st() == write_step(old(self).st(), a, v);

    fn write_u8(&mut self, a: u32, v: u8)
        ensures final(self).st() == (RegState { prio: old(self).st().prio.insert(a, v), ..old(self).st() });
}

/// The extension of the 32-bit counter to the 64-bit time base (DD-05):
/// the Kernel_Arch state that counts the counter's wraps.
///
/// What an extension returns for a counter reading and the state it
/// leaves are the two specification functions (2026-11-25), so that the
/// drivers below can say which reading they extended, as the Lean proofs
/// of the same functions do (`Hw/Model.lean`, `now_spec`): nothing is said
/// of the functions themselves here (the rule behind `Clock`'s is proven
/// on `ArchState::extend`, plan.rs).
pub trait Extend: Sized {
    spec fn reads(&self, low: u32) -> u64;

    spec fn then(&self, low: u32) -> Self;

    fn extend(&mut self, low: u32) -> (t: u64)
        ensures t == old(self).reads(low), *final(self) == old(self).then(low);
}

/// The memory-mapped registers as a register file. Trusted
/// (docs/proof_assumptions.toml): its three methods are the volatile
/// accesses of UJ-001, UJ-002 and UJ-009, and that the registers behave as
/// `write_step` says is the Hardware_Model's HW-05 and HW-12, tested on
/// the rig.
pub struct Mmio {
    pub model: Ghost<RegState>,
}

impl Mmio {
    pub fn new() -> Mmio {
        Mmio { model: Ghost(arbitrary()) }
    }
}

impl Regs for Mmio {
    open spec fn st(&self) -> RegState {
        self.model@
    }

    #[verifier::external_body]
    #[inline(always)]
    fn read(&mut self, a: u32) -> u32 {
        super::unsafe_module::hw::mmio_read(a)
    }

    #[verifier::external_body]
    #[inline(always)]
    fn write(&mut self, a: u32, v: u32) {
        super::unsafe_module::hw::mmio_write(a, v)
    }

    #[verifier::external_body]
    #[inline(always)]
    fn write_u8(&mut self, a: u32, v: u8) {
        super::unsafe_module::hw::mmio_write_u8(a, v)
    }
}

/// The Kernel_Arch state's count of the counter's wraps
/// (`unsafe_module::extend`).
/// Its two specification functions are uninterpreted functions of a ghost
/// value standing for that state: no property of them is assumed.
pub struct Clock {
    pub model: Ghost<int>,
}

pub uninterp spec fn clock_reads(m: int, low: u32) -> u64;

pub uninterp spec fn clock_then(m: int, low: u32) -> int;

impl Clock {
    pub fn new() -> Clock {
        Clock { model: Ghost(arbitrary()) }
    }
}

impl Extend for Clock {
    open spec fn reads(&self, low: u32) -> u64 {
        clock_reads(self.model@, low)
    }

    open spec fn then(&self, low: u32) -> Self {
        Clock { model: Ghost(clock_then(self.model@, low)) }
    }

    #[verifier::external_body]
    #[inline(always)]
    fn extend(&mut self, low: u32) -> u64 {
        super::unsafe_module::extend(low)
    }
}

/// The NVIC line of an exception number; none for the system exceptions
/// (below 16) and for numbers past the implemented lines.
pub open spec fn spec_irq_of(n: u16) -> Option<u32> {
    if n < 16 || n - 16 >= addr::NVIC_LINES {
        None
    } else {
        Some((n - 16) as u32)
    }
}

#[inline]
pub fn irq_of(n: u16) -> (r: Option<u32>)
    ensures r == spec_irq_of(n),
{
    if n < 16 || n as u32 - 16 >= addr::NVIC_LINES {
        None
    } else {
        Some(n as u32 - 16)
    }
}

/// The bit of a line in its word.
pub open spec fn line_mask(irq: u32) -> u32 {
    1u32 << (irq % 32)
}

/// The lines with line `irq` set, and with it cleared.
pub open spec fn set_line(m: Map<int, u32>, irq: u32) -> Map<int, u32> {
    m.insert((irq / 32) as int, m[(irq / 32) as int] | line_mask(irq))
}

pub open spec fn clear_line(m: Map<int, u32>, irq: u32) -> Map<int, u32> {
    m.insert((irq / 32) as int, m[(irq / 32) as int] & !line_mask(irq))
}

/// `Action::Enable`: a number that names a line sets that line's bit in
/// the enabled lines and changes nothing else; any other number changes
/// nothing.
#[inline]
pub fn nvic_enable<R: Regs>(r: &mut R, n: u16)
    ensures final(r).st() == match spec_irq_of(n) {
        None => old(r).st(),
        Some(irq) => RegState { enabled: set_line(old(r).st().enabled, irq), ..old(r).st() },
    },
{
    if let Some(irq) = irq_of(n) {
        r.write(addr::NVIC_ISER + 4 * (irq / 32), 1 << (irq % 32));
    }
}

/// `Action::Disable`.
#[inline]
pub fn nvic_disable<R: Regs>(r: &mut R, n: u16)
    ensures final(r).st() == match spec_irq_of(n) {
        None => old(r).st(),
        Some(irq) => RegState { enabled: clear_line(old(r).st().enabled, irq), ..old(r).st() },
    },
{
    if let Some(irq) = irq_of(n) {
        r.write(addr::NVIC_ICER + 4 * (irq / 32), 1 << (irq % 32));
    }
}

/// `Action::Pend`.
#[inline]
pub fn nvic_set_pending<R: Regs>(r: &mut R, n: u16)
    ensures final(r).st() == match spec_irq_of(n) {
        None => old(r).st(),
        Some(irq) => RegState { pending: set_line(old(r).st().pending, irq), ..old(r).st() },
    },
{
    if let Some(irq) = irq_of(n) {
        r.write(addr::NVIC_ISPR + 4 * (irq / 32), 1 << (irq % 32));
    }
}

/// What the pending bit of exception `n` reads in state `s`: the line's bit
/// of the pending lines of its word (`read_step` of its ISPR word; until
/// 2026-12-22 a bit of the value kept at that address, which nothing
/// writes); a number that names no line reads as not pending.
pub open spec fn line_reading(s: RegState, n: u16) -> bool {
    match spec_irq_of(n) {
        None => false,
        Some(irq) => s.pending[(irq / 32) as int] & (1u32 << (irq % 32)) != 0,
    }
}

/// Audit of 2026-12-20 (low): the reading follows the writes. After
/// `nvic_set_pending` of a line it reads as pending, after
/// `nvic_clear_pending` as not pending (`set_line`, `clear_line`).
pub proof fn lemma_line_reading_set(s: RegState, n: u16)
    requires spec_irq_of(n).is_some(),
    ensures line_reading(RegState { pending: set_line(s.pending, spec_irq_of(n).unwrap()), ..s }, n),
{
    let irq = spec_irq_of(n).unwrap();
    let w = s.pending[(irq / 32) as int];
    let sh = (irq % 32) as u32;
    assert(sh < 32 ==> (w | (1u32 << sh)) & (1u32 << sh) != 0) by (bit_vector);
}

pub proof fn lemma_line_reading_clear(s: RegState, n: u16)
    requires spec_irq_of(n).is_some(),
    ensures !line_reading(RegState { pending: clear_line(s.pending, spec_irq_of(n).unwrap()), ..s }, n),
{
    let irq = spec_irq_of(n).unwrap();
    let w = s.pending[(irq / 32) as int];
    let sh = (irq % 32) as u32;
    assert(sh < 32 ==> (w & !(1u32 << sh)) & (1u32 << sh) == 0) by (bit_vector);
}

/// `entry::PendRead::pending` (2026-12-16): one read of the line's ISPR word.
#[inline]
pub fn nvic_is_pending<R: Regs>(r: &mut R, n: u16) -> (p: bool)
    ensures final(r).st() == old(r).st(), p == line_reading(old(r).st(), n),
{
    match irq_of(n) {
        Some(irq) => r.read(addr::NVIC_ISPR + 4 * (irq / 32)) & (1 << (irq % 32)) != 0,
        None => false,
    }
}

/// `Action::ClearPending`.
#[inline]
pub fn nvic_clear_pending<R: Regs>(r: &mut R, n: u16)
    ensures final(r).st() == match spec_irq_of(n) {
        None => old(r).st(),
        Some(irq) => RegState { pending: clear_line(old(r).st().pending, irq), ..old(r).st() },
    },
{
    if let Some(irq) = irq_of(n) {
        r.write(addr::NVIC_ICPR + 4 * (irq / 32), 1 << (irq % 32));
    }
}

/// `Action::SetPriority`: the line's priority byte and nothing else.
#[inline]
pub fn nvic_set_priority<R: Regs>(r: &mut R, n: u16, encoded: u8)
    ensures final(r).st() == match spec_irq_of(n) {
        None => old(r).st(),
        Some(irq) => RegState { prio: old(r).st().prio.insert((addr::NVIC_IPR + irq) as u32, encoded), ..old(r).st() },
    },
{
    if let Some(irq) = irq_of(n) {
        r.write_u8(addr::NVIC_IPR + irq, encoded);
    }
}

/// The state with one plain register written.
pub open spec fn with_mem(s: RegState, a: u32, v: u32) -> RegState {
    RegState { mem: s.mem.insert(a, v), ..s }
}

/// AIRCR.PRIGROUP = 4: with 3 implemented bits (7:5) every bit is a group
/// bit (HW-01). VECTKEY 0x05FA is required for the write.
#[inline]
pub fn set_prigroup_all_preempt<R: Regs>(r: &mut R)
    ensures final(r).st() == with_mem(old(r).st(), addr::AIRCR,
        (0x05FAu32 << 16) | (old(r).st().mem[addr::AIRCR] & 0x0000_F8FF) | (4u32 << 8)),
{
    let v = r.read(addr::AIRCR) & 0x0000_F8FF;
    r.write(addr::AIRCR, (0x05FA << 16) | v | (4 << 8));
}

/// CCR.NONBASETHRDENA (HW-07). The Kernel keeps it 0: no Job executes
/// with an exception active (DD-01 as revised by the P1 spike).
#[inline]
pub fn set_nonbasethrdena<R: Regs>(r: &mut R, on: bool)
    ensures final(r).st() == with_mem(old(r).st(), addr::CCR,
        if on { old(r).st().mem[addr::CCR] | 1 } else { old(r).st().mem[addr::CCR] & !1u32 }),
{
    let v = r.read(addr::CCR);
    r.write(addr::CCR, if on { v | 1 } else { v & !1 });
}

/// ACTLR.DISDEFWBUF (HW-11, DD-12).
#[inline]
pub fn set_disdefwbuf<R: Regs>(r: &mut R, on: bool)
    ensures final(r).st() == with_mem(old(r).st(), addr::ACTLR,
        if on { old(r).st().mem[addr::ACTLR] | 2 } else { old(r).st().mem[addr::ACTLR] & !2u32 }),
{
    let v = r.read(addr::ACTLR);
    r.write(addr::ACTLR, if on { v | 2 } else { v & !2 });
}

/// MemManage, BusFault, UsageFault, and SVCall at the Kernel level (priority
/// 0) and enabled (SHCSR bits 16 to 18).
#[inline]
pub fn set_kernel_exception_priorities<R: Regs>(r: &mut R)
    ensures final(r).st() == with_mem(with_mem(with_mem(with_mem(old(r).st(), addr::SHPR1, 0), addr::SHPR2, 0), addr::SHPR3, 0),
        addr::SHCSR, old(r).st().mem[addr::SHCSR] | (1u32 << 16) | (1u32 << 17) | (1u32 << 18)),
{
    r.write(addr::SHPR1, 0);
    r.write(addr::SHPR2, 0);
    r.write(addr::SHPR3, 0);
    let v = r.read(addr::SHCSR);
    r.write(addr::SHCSR, v | (1 << 16) | (1 << 17) | (1 << 18));
}

/// Clears a pending SVCall (SHCSR.SVCALLPENDED, bit 15; Armv7-M B3.2.13):
/// one read of SHCSR and, when the bit is set, one write of the value
/// read without it. The use is `unsafe_module::hw::svc_clear_pending`'s
/// (audit finding 4, 2026-11-13). A register driver since 2026-12-02 (it
/// was two volatile accesses inside the Kernel_Unsafe_Module), so that the
/// statement below is proven here and, of the compiled function, on the
/// register model (`proofs/aeneas/lean/Hw/Shcsr.lean`).
#[inline(always)]
pub fn svc_clear_pending<R: Regs>(r: &mut R)
    ensures final(r).st() == (if old(r).st().mem[addr::SHCSR] & (1u32 << 15) != 0 {
            with_mem(old(r).st(), addr::SHCSR, old(r).st().mem[addr::SHCSR] & !(1u32 << 15))
        } else {
            old(r).st()
        }),
{
    let v = r.read(addr::SHCSR);
    if v & (1 << 15) != 0 {
        r.write(addr::SHCSR, v & !(1 << 15));
    }
}

/// The pending bits of the three configurable faults in SHCSR
/// (USGFAULTPENDED, MEMFAULTPENDED, BUSFAULTPENDED: bits 12, 13 and 14;
/// Armv7-M B3.2.13).
pub const FAULTS_PENDED: u32 = 0x7000;

/// What `stacking_fault_discard` leaves of a register state: SHCSR without
/// the three pending bits and CFSR empty, each written only when it has
/// something to clear.
pub open spec fn faults_discarded(s: RegState) -> RegState {
    let t = if s.mem[addr::SHCSR] & FAULTS_PENDED != 0 { with_mem(s, addr::SHCSR, s.mem[addr::SHCSR] & !FAULTS_PENDED) } else { s };
    if s.mem[addr::CFSR] != 0 { with_mem(t, addr::CFSR, 0) } else { t }
}

/// Discards the faults pending behind a Kernel entry that has ended the
/// Job that raised them: a pending UsageFault, MemManage and BusFault are
/// cleared in one write of SHCSR, the other bits written back as read, and
/// then the fault status (the value read from CFSR is written back, and
/// CFSR clears the bits written, `write_step`). A register with nothing to
/// clear is not written. Whatever the two registers held, no configurable
/// fault is pending afterwards and no status is left (the last two
/// clauses). The use is `unsafe_module::hw::stacking_fault_discard`'s
/// (audit finding 9, 2026-11-13). A register driver since 2026-12-02, as
/// `svc_clear_pending`.
///
/// Until the audit of 2026-12-22 (H3) the driver cleared the pending
/// MemManage alone, and only where it found CFSR.MSTKERR (bit 4) set. A
/// Job that faults where its exception frame does not fit raises two
/// faults at once, its own and the MemManage fault of the entry; the
/// processor enters one handler and leaves the other fault pending. The
/// fault handlers clear CFSR before their core, so the driver, called
/// after it, found the bit clear and wrote nothing; and where the fault
/// left pending was the UsageFault or the BusFault (QEMU enters MemManage
/// first), nothing cleared it at all. It was then taken on the context
/// that ran next: another Partition's Job, or, with none, the Kernel (the
/// safe state). The driver no longer asks what the status says.
#[inline(always)]
pub fn stacking_fault_discard<R: Regs>(r: &mut R)
    ensures
        final(r).st() == faults_discarded(old(r).st()),
        // Whatever the two registers held: bits 12, 13 and 14 of SHCSR are
        // clear (the bits written out here, not by the constant's name),
        // and CFSR is empty.
        final(r).st().mem[addr::SHCSR] & (7u32 << 12) == 0,
        final(r).st().mem[addr::CFSR] == 0,
{
    let v = r.read(addr::SHCSR);
    if v & FAULTS_PENDED != 0 {
        r.write(addr::SHCSR, v & !FAULTS_PENDED);
    }
    let cfsr = r.read(addr::CFSR);
    if cfsr != 0 {
        r.write(addr::CFSR, cfsr);
    }
    proof {
        assert(0x7000u32 == 7u32 << 12) by (bit_vector);
        assert((v & !0x7000u32) & 0x7000u32 == 0) by (bit_vector);
        assert(cfsr & !cfsr == 0) by (bit_vector);
    }
}

/// The register writes of the eager FP configuration (HW-10, DD-04):
/// FPCCR.ASPEN = 1, LSPEN = 0; FPDSCR, the FPSCR every new FP context
/// starts from, with FZ (bit 24) when the declaration asks for it
/// (erratum 839676's workaround, task 3.4); CP10 and CP11 enabled for
/// every privilege level. The barrier after them is the caller's.
#[inline]
pub fn fpu_configure_eager<R: Regs>(r: &mut R, flush_to_zero: bool)
    ensures final(r).st() == with_mem(with_mem(with_mem(old(r).st(),
            addr::FPCCR, (old(r).st().mem[addr::FPCCR] | (1u32 << 31)) & !(1u32 << 30)),
            addr::FPDSCR, if flush_to_zero { 1u32 << 24 } else { 0 }),
            addr::CPACR, old(r).st().mem[addr::CPACR] | (0xFu32 << 20)),
{
    let v = r.read(addr::FPCCR);
    r.write(addr::FPCCR, (v | (1 << 31)) & !(1 << 30));
    r.write(addr::FPDSCR, if flush_to_zero { 1 << 24 } else { 0 });
    let c = r.read(addr::CPACR) | (0xF << 20);
    r.write(addr::CPACR, c);
}

/// MPU_CTRL: ENABLE and PRIVDEFENA (HW-09). The barrier is the caller's.
#[inline]
pub fn mpu_enable_background<R: Regs>(r: &mut R)
    ensures final(r).st() == with_mem(old(r).st(), addr::MPU_CTRL, (1u32 << 2) | 1),
{
    r.write(addr::MPU_CTRL, (1 << 2) | 1);
}

/// DEMCR.TRCENA, the cycle counter cleared and enabled (HW-13).
#[inline]
pub fn dwt_enable<R: Regs>(r: &mut R)
    ensures final(r).st() == with_mem(with_mem(with_mem(old(r).st(),
            addr::DEMCR, old(r).st().mem[addr::DEMCR] | (1u32 << 24)),
            addr::DWT_CYCCNT, 0),
            addr::DWT_CTRL, old(r).st().mem[addr::DWT_CTRL] | 1),
{
    let v = r.read(addr::DEMCR);
    r.write(addr::DEMCR, v | (1 << 24));
    r.write(addr::DWT_CYCCNT, 0);
    let c = r.read(addr::DWT_CTRL);
    r.write(addr::DWT_CTRL, c | 1);
}

} // verus!

/// nRF52840 TIMER0 (PS 6.30): 32-bit mode at 16 MHz (prescaler 0), CC[0]
/// for the compare event, CAPTURE[1]/CC[1] to read the counter.
pub mod timer0 {
    use super::{addr, Extend, Regs};
    #[cfg(verus_keep_ghost)]
    use super::{clear_line, set_line, with_mem, RegState};
    use vstd::prelude::*;

    verus! {

    pub const TASKS_CAPTURE1: u32 = 0x044;
    pub const EVENTS_COMPARE0: u32 = 0x140;
    pub const INTENSET: u32 = 0x304;
    pub const INTENCLR: u32 = 0x308;
    pub const CC0: u32 = 0x540;
    pub const CC1: u32 = 0x544;
    /// TIMER0's interrupt line (nRF52840 IRQ 8), for a compare already due.
    pub const TIMER0_VECTOR: u16 = 16 + 8;
    /// The compare interrupt's bit in the interrupt-enable registers.
    pub open spec fn compare_int() -> u32 {
        1u32 << 16
    }

    /// The 64-bit time base: the counter captured and extended.
    #[inline]
    pub fn now<R: Regs, E: Extend>(r: &mut R, e: &mut E) -> (t: u64)
        ensures final(r).st() == with_mem(old(r).st(), (addr::NRF_TIMER0 + TASKS_CAPTURE1) as u32, 1),
            // The reading extended is the capture register's (2026-11-25).
            t == old(e).reads(old(r).st().mem[(addr::NRF_TIMER0 + CC1) as u32]),
            *final(e) == old(e).then(old(r).st().mem[(addr::NRF_TIMER0 + CC1) as u32]),
    {
        let t = addr::NRF_TIMER0;
        r.write(t + TASKS_CAPTURE1, 1);
        let low = r.read(t + CC1);
        e.extend(low)
    }

    /// The state after the writes of an arm, before its pending decision.
    pub open spec fn armed(s: RegState, at: u64) -> RegState {
        with_mem(
            RegState { inten: s.inten | compare_int(), ..with_mem(s, (addr::NRF_TIMER0 + CC0) as u32, at as u32) },
            (addr::NRF_TIMER0 + TASKS_CAPTURE1) as u32,
            1,
        )
    }

    /// Arms the compare for `at` and returns the time base captured after
    /// the write. The compare is absolute: an instant the counter has
    /// already passed matches only after the 32-bit wrap (268 s at 16 MHz),
    /// so a due or past instant pends the time-base interrupt instead; the
    /// handler serves every due slot by `now`, not by the event. Seen on
    /// the DK on 2026-10-29: the first release (instant 0) was armed after
    /// the counter started and no tick ever came, so the watchdog reset the
    /// chip. One capture after the write decides (HW-12, ASM-19).
    ///
    /// Proven: the compare register holds the instant's low word, the
    /// compare interrupt is enabled, and the time base's line is set
    /// pending exactly when the reading has reached the instant: armed, or
    /// pending.
    #[inline]
    pub fn arm<R: Regs, E: Extend>(r: &mut R, e: &mut E, at: u64) -> (post: u64)
        ensures final(r).st() == if post >= at {
            RegState { pending: set_line(old(r).st().pending, 8), ..armed(old(r).st(), at) }
        } else {
            armed(old(r).st(), at)
        },
            // The reading that decides is the capture register's, read once
            // after the writes and extended (2026-11-25).
            post == old(e).reads(old(r).st().mem[(addr::NRF_TIMER0 + CC1) as u32]),
            *final(e) == old(e).then(old(r).st().mem[(addr::NRF_TIMER0 + CC1) as u32]),
    {
        let t = addr::NRF_TIMER0;
        r.write(t + CC0, at as u32);
        r.write(t + INTENSET, 1 << 16);
        let post = now(r, e);
        if post >= at {
            super::nvic_set_pending(r, TIMER0_VECTOR);
        }
        post
    }

    #[inline]
    pub fn ack<R: Regs>(r: &mut R)
        ensures final(r).st() == with_mem(old(r).st(), (addr::NRF_TIMER0 + EVENTS_COMPARE0) as u32, 0),
    {
        let t = addr::NRF_TIMER0;
        r.write(t + EVENTS_COMPARE0, 0);
    }

    /// The state after a cancel.
    pub open spec fn cancelled(s: RegState) -> RegState {
        RegState {
            pending: clear_line(s.pending, 8),
            ..with_mem(RegState { inten: s.inten & !compare_int(), ..s }, (addr::NRF_TIMER0 + EVENTS_COMPARE0) as u32, 0)
        }
    }

    /// Cancels the compare that is armed or has matched (2026-11-15: the
    /// Budget event it was armed for is disarmed, Verification_Plan 7.3):
    /// the compare interrupt is disabled, its event cleared, and the
    /// pending state of TIMER0's line cleared in the NVIC. The event is
    /// read back before the NVIC write so that the line is low by then
    /// (the event register drives it).
    #[inline]
    pub fn cancel<R: Regs>(r: &mut R)
        ensures final(r).st() == cancelled(old(r).st()),
    {
        let t = addr::NRF_TIMER0;
        r.write(t + INTENCLR, 1 << 16);
        r.write(t + EVENTS_COMPARE0, 0);
        let _ = r.read(t + EVENTS_COMPARE0);
        super::nvic_clear_pending(r, TIMER0_VECTOR);
    }

    /// The state after the writes of a re-arm, before its pending decision.
    pub open spec fn rearmed(s: RegState, at: u64) -> RegState {
        let c = with_mem(
            with_mem(RegState { inten: s.inten & !compare_int(), ..s }, (addr::NRF_TIMER0 + CC0) as u32, at as u32),
            (addr::NRF_TIMER0 + EVENTS_COMPARE0) as u32,
            0,
        );
        with_mem(
            RegState { pending: clear_line(s.pending, 8), inten: (s.inten & !compare_int()) | compare_int(), ..c },
            (addr::NRF_TIMER0 + TASKS_CAPTURE1) as u32,
            1,
        )
    }

    /// Cancels the compare that is armed or has matched and arms it for
    /// `at`, returning the time base captured after the writes. The new
    /// compare value is written before the old event is cleared, so no
    /// match of the old value survives; a match of the new one that the
    /// clearing erased is caught by the last test, which pends the time
    /// base at once for an instant already reached (as `arm` does): no due
    /// event is lost.
    #[inline]
    pub fn rearm<R: Regs, E: Extend>(r: &mut R, e: &mut E, at: u64) -> (post: u64)
        ensures final(r).st() == if post >= at {
            RegState { pending: set_line(rearmed(old(r).st(), at).pending, 8), ..rearmed(old(r).st(), at) }
        } else {
            rearmed(old(r).st(), at)
        },
            post == old(e).reads(old(r).st().mem[(addr::NRF_TIMER0 + CC1) as u32]),
            *final(e) == old(e).then(old(r).st().mem[(addr::NRF_TIMER0 + CC1) as u32]),
    {
        let t = addr::NRF_TIMER0;
        r.write(t + INTENCLR, 1 << 16);
        r.write(t + CC0, at as u32);
        r.write(t + EVENTS_COMPARE0, 0);
        let _ = r.read(t + EVENTS_COMPARE0);
        super::nvic_clear_pending(r, TIMER0_VECTOR);
        r.write(t + INTENSET, 1 << 16);
        let post = now(r, e);
        if post >= at {
            super::nvic_set_pending(r, TIMER0_VECTOR);
        }
        post
    }

    } // verus!
}

/// The loading of a Partition view into the eight MPU regions (DD-07;
/// B3.5.7 to B3.5.9). Register drivers since 2026-12-15 (the three were
/// volatile accesses inside the Kernel_Unsafe_Module), so that what they
/// write is proven here, and on the register model of the Lean library
/// (`proofs/aeneas/lean/Sched/MpuHw.lean`) that the region registers then hold
/// the view. `unsafe_module::hw` re-exports the two encoders and calls
/// `mpu_load` with the barrier after it.
pub mod mpu {
    use super::Regs;
    #[cfg(verus_keep_ghost)]
    use super::{with_mem, RegState};
    use crate::logic::mpu::{Region, View, MPU_REGIONS};
    use vstd::prelude::*;

    verus! {

    pub const MPU_RNR: u32 = 0xE000_ED98;
    pub const MPU_RBAR: u32 = 0xE000_ED9C;
    pub const MPU_RASR: u32 = 0xE000_EDA0;

    /// MPU_RASR of a region, field by field.
    pub open spec fn spec_rasr(r: Region) -> u32 {
        if !r.enabled {
            0
        } else {
            let size = ((if r.interval.size_log2 >= 1 { (r.interval.size_log2 - 1) as u32 } else { 0 }) & 0x1F) << 1;
            let srd = (r.srd as u32) << 8;
            let attrs = if r.device { 0 } else { (1u32 << 17) | (1u32 << 16) };
            let ap = if r.write { 0b011u32 << 24 } else { 0b010u32 << 24 };
            let xn = if r.xn { 1u32 << 28 } else { 0 };
            1 | size | srd | attrs | ap | xn
        }
    }

    /// MPU_RBAR of region `number`.
    pub open spec fn spec_rbar(number: u32, r: Region) -> u32 {
        (r.interval.base & !0x1Fu32) | (1u32 << 4) | (number & 0xF)
    }

    /// The register file after the four writes for region `i`.
    pub open spec fn region_written(s: RegState, i: u32, r: Region) -> RegState {
        with_mem(with_mem(with_mem(with_mem(s, MPU_RNR, i), MPU_RASR, 0), MPU_RBAR, spec_rbar(i, r)), MPU_RASR, spec_rasr(r))
    }

    /// The register file after the first `n` regions.
    pub open spec fn regions_written(s: RegState, view: View, n: nat) -> RegState
        decreases n,
    {
        if n == 0 {
            s
        } else {
            region_written(regions_written(s, view, (n - 1) as nat), (n - 1) as u32, view.regions[n - 1])
        }
    }

    /// MPU_RASR encoding of a region (B3.5.9): ENABLE | SIZE | SRD | memory
    /// type (TEX/S/C/B) | AP | XN.
    pub fn rasr_encode(r: &Region) -> (v: u32)
        ensures v == spec_rasr(*r),
    {
        if !r.enabled {
            return 0;
        }
        let size = ((r.interval.size_log2 as u32).saturating_sub(1) & 0x1F) << 1;
        let srd = (r.srd as u32) << 8;
        // Normal memory, write-back (TEX=0, C=1, B=1) for RAM and code;
        // Strongly-ordered (TEX=0, C=0, B=0) for device windows (DD-12).
        let attrs = if r.device { 0 } else { (1 << 17) | (1 << 16) };
        // AP = 0b011 full access, 0b010 unprivileged read-only.
        let ap = if r.write { 0b011 << 24 } else { 0b010 << 24 };
        let xn = if r.xn { 1 << 28 } else { 0 };
        1 | size | srd | attrs | ap | xn
    }

    /// MPU_RBAR encoding with the VALID bit and the region number (B3.5.8).
    pub fn rbar_encode(number: u32, r: &Region) -> (v: u32)
        ensures v == spec_rbar(number, *r),
    {
        (r.interval.base & !0x1F) | (1 << 4) | (number & 0xF)
    }

    /// Loads a Partition view into the eight regions (DD-07). Each region is
    /// disabled (RNR, RASR = 0) before its base and attributes are written:
    /// rebasing an enabled region would, for the instant between the RBAR and
    /// RASR writes, apply the old size and attributes at the new base, and a
    /// Partition window region (device, execute-never) rebased to the disabled
    /// region's base 0 then covers the Kernel's own code while the Kernel
    /// executes it (found 2026-10-23 on QEMU when the first Partition window
    /// appeared: an IACCVIOL escalated to HardFault inside this function).
    /// The barrier after it is the caller's.
    #[inline(always)]
    pub fn mpu_load<R: Regs>(r: &mut R, view: &View)
        ensures final(r).st() == regions_written(old(r).st(), *view, MPU_REGIONS as nat),
    {
        let mut i = 0;
        while i < MPU_REGIONS
            invariant i <= MPU_REGIONS, r.st() == regions_written(old(r).st(), *view, i as nat),
            decreases MPU_REGIONS - i,
        {
            let region = &view.regions[i];
            r.write(MPU_RNR, i as u32);
            r.write(MPU_RASR, 0);
            r.write(MPU_RBAR, rbar_encode(i as u32, region));
            r.write(MPU_RASR, rasr_encode(region));
            i += 1;
        }
    }

    } // verus!
}
