//! That the memory plan is a sound one for the declaration and the Target,
//! decided by a proven function on every run (2026-11-29; R16.2, R16.5,
//! R20.4, R24.5, DD-07). `layout::plan` (`src/layout.rs`) is ordinary
//! Rust; `plan_check` judges the plan it returned and answers `true`
//! exactly when `plan_ok` holds, and the Generator emits nothing when it
//! answers no. The sibling of `derives_v::derived_ok` for the part of the
//! derived configuration that function leaves out.
//!
//! | Part of `plan_ok` | Says |
//! |---|---|
//! | `kernel_ok` | the Kernel's flash, the shared code and the Kernel's RAM start where the Target's table puts them (the flash's base, after the Kernel's flash, the RAM's base), have the table's bytes as their usable bytes and the smallest power-of-two size of at least 32 bytes that holds them, are aligned to their size, and lie inside the Target's flash, flash and RAM; the Kernel peripheral intervals are the Private Peripheral Bus and then the Target's Kernel-owned peripherals in table order, each with the table's base and size and aligned (R16.2), at most `MAX_KERNEL_WINDOWS`; all of these are pairwise disjoint |
//! | `part_ok`: declaration | Partition `i` of the plan has the name of Partition `i` of the declaration; its code region is `region_from` the declared code bytes with at least 32 bytes, its RAM region `region_from` the declared RAM bytes with at least 256; its stack is the declared one, positive and within the usable bytes of the RAM region (R16.5); it has one window per declared peripheral, at most `MAX_WINDOWS`: each window names one peripheral the Partition declares, has the base of the Target's peripheral of that name, 4 KiB as that peripheral's block is, no subregion disabled, and is read-only exactly when the peripheral is EasyDMA-capable (DD-08); each declared peripheral is named by a window |
//! | `region_from` | the size is a power of two, the smallest of at least the minimum that holds the declared bytes (`derive_v::two_to`); below 256 bytes no subregion is disabled and all bytes are usable; from 256 bytes the usable bytes are whole subregions (eighths), the fewest that hold the declared bytes and at least one, and exactly the subregions above them are disabled (R24.5) |
//! | `part_ok`: placement | the code region is aligned to its size and inside the Target's flash, the RAM region aligned and inside the Target's RAM, each window aligned and below 2^32 (`rules`, `inside`) |
//! | `part_ok`: separation | the Partition's code, RAM and windows are pairwise disjoint, each disjoint from every Kernel interval (the three regions and the Kernel peripheral intervals), and each disjoint from every interval of every other Partition (`pair_apart`); no window holds the byte below the RAM region (R16.5) |
//!
//! These are the conditions of `rsk_logic::logic::mpu::Layout::wf` (which
//! the Kernel's boot validation decides again on the emitted table, R12.3),
//! stated on the plan before anything is emitted, with what that predicate
//! cannot say: where the Target's memories are and what was declared.
//!
//! Not covered: that `layout::plan` returns a plan for every declaration
//! that has one, and which one (the order of placement, largest first; the
//! order of a Partition's windows, by name); the names given to the
//! Private Peripheral Bus window; that the emitted text is this plan (the
//! read-back of `readback::check_layout`, tested) and the linker script's
//! use of the usable bytes.

use vstd::prelude::*;

use crate::decl::Declaration;
#[cfg(verus_keep_ghost)]
use crate::derive_v::two_to;
#[cfg(verus_keep_ghost)]
use crate::derives_v::tper_first;
use crate::layout::{PartitionRegions, Plan, Region, Window};
use crate::target::{MemoryRegion, Peripheral, Target};

verus! {

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExRegion(Region);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExWindow(Window);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExPartitionRegions(PartitionRegions);

/// The peripheral windows a Partition has at most, the Kernel peripheral
/// intervals a layout carries at most, and the Private Peripheral Bus
/// (Armv7-M ARM B3.1): this statement's own figures, equal to
/// `layout::MAX_WINDOWS`, `MAX_KERNEL_WINDOWS`, `PPB_BASE` and
/// `PPB_SIZE_LOG2` (a test compares them).
pub const MAX_WINDOWS: usize = 5;

pub const MAX_KERNEL_WINDOWS: usize = 8;

pub const PPB_BASE: u32 = 0xE000_0000;

pub const PPB_SIZE_LOG2: u8 = 20;

// ------------------------------------------------------------ intervals --

/// An aligned power-of-two interval of addresses: `[base, base + 2^k)`.
#[derive(Clone, Copy)]
pub struct Iv {
    pub base: u32,
    pub k: u8,
}

/// The bytes of an interval of exponent `k`; 2^32 for an exponent no
/// region has.
pub open spec fn span(k: u8) -> int {
    if k <= 31 {
        two_to(k as nat)
    } else {
        0x1_0000_0000
    }
}

fn span_x(k: u8) -> (r: u64)
    ensures r as int == span(k), 1 <= r <= 0x1_0000_0000,
{
    if k > 31 {
        return 0x1_0000_0000;
    }
    let mut i: u8 = 0;
    let mut s: u64 = 1;
    while i < k
        invariant i <= k, k <= 31, s as int == two_to(i as nat), 1 <= s <= 0x8000_0000,
        decreases k - i,
    {
        proof {
            crate::derive_v::lemma_two_to_bound(i as nat);
        }
        s = s * 2;
        i += 1;
    }
    s
}

/// 2^k is 256 times 2^(k - 8).
proof fn lemma_span_256(k: u8)
    requires 8 <= k <= 31,
    ensures span(k) == 256 * span((k - 8) as u8), span((k - 8) as u8) >= 1,
    decreases k,
{
    reveal_with_fuel(two_to, 9);
    if k > 8 {
        lemma_span_256((k - 1) as u8);
    }
}

/// The Armv7-M region rules (as `Interval::rules_ok` of the Kernel's
/// layout proof): a size of at least `2^min` bytes, the base aligned to
/// the size, the end within the address space.
pub open spec fn rules(a: Iv, min: u8) -> bool {
    &&& min <= a.k <= 31
    &&& a.base as int % span(a.k) == 0
    &&& a.base + span(a.k) <= 0x1_0000_0000
}

fn rules_x(a: Iv, min: u8) -> (ok: bool)
    ensures ok == rules(a, min),
{
    if a.k < min || a.k > 31 {
        return false;
    }
    let s = span_x(a.k);
    a.base as u64 % s == 0 && a.base as u64 + s <= 0x1_0000_0000
}

/// The interval lies inside the memory.
pub open spec fn inside(a: Iv, m: MemoryRegion) -> bool {
    m.base <= a.base && a.base + span(a.k) <= m.base + m.size
}

fn inside_x(a: Iv, m: &MemoryRegion) -> (ok: bool)
    ensures ok == inside(a, *m),
{
    m.base <= a.base && a.base as u64 + span_x(a.k) <= m.base as u64 + m.size as u64
}

/// The two intervals share no address.
pub open spec fn apart(a: Iv, b: Iv) -> bool {
    a.base + span(a.k) <= b.base || b.base + span(b.k) <= a.base
}

fn apart_x(a: Iv, b: Iv) -> (ok: bool)
    ensures ok == apart(a, b),
{
    a.base as u64 + span_x(a.k) <= b.base as u64 || b.base as u64 + span_x(b.k) <= a.base as u64
}

/// `x` is apart from every interval of `s` from index `from` on.
pub open spec fn apart_from(x: Iv, s: Seq<Iv>, from: int) -> bool {
    forall|j: int| from <= j < s.len() ==> apart(x, #[trigger] s[j])
}

fn apart_from_x(x: Iv, v: &Vec<Iv>, from: usize) -> (ok: bool)
    ensures ok == apart_from(x, v@, from as int),
{
    let mut j: usize = from;
    while j < v.len()
        invariant from <= j, forall|u: int| from <= u < j ==> apart(x, #[trigger] v@[u]),
        decreases v@.len() - j,
    {
        if !apart_x(x, v[j]) {
            return false;
        }
        j += 1;
    }
    true
}

/// Interval `i` of `s` is apart from every later one.
pub open spec fn row_apart(s: Seq<Iv>, i: int) -> bool {
    apart_from(s[i], s, i + 1)
}

/// The intervals of `s` are pairwise disjoint.
pub open spec fn disjoint_within(s: Seq<Iv>) -> bool {
    forall|i: int| 0 <= i < s.len() ==> #[trigger] row_apart(s, i)
}

fn within_x(v: &Vec<Iv>) -> (ok: bool)
    ensures ok == disjoint_within(v@),
{
    let mut i: usize = 0;
    while i < v.len()
        invariant i <= v@.len(), forall|u: int| 0 <= u < i ==> #[trigger] row_apart(v@, u),
        decreases v@.len() - i,
    {
        if !apart_from_x(v[i], v, i + 1) {
            assert(!row_apart(v@, i as int));
            return false;
        }
        assert(row_apart(v@, i as int));
        i += 1;
    }
    true
}

/// Every interval of `a` is apart from every interval of `b`.
pub open spec fn disjoint_across(a: Seq<Iv>, b: Seq<Iv>) -> bool {
    forall|i: int| 0 <= i < a.len() ==> apart_from(#[trigger] a[i], b, 0)
}

fn across_x(a: &Vec<Iv>, b: &Vec<Iv>) -> (ok: bool)
    ensures ok == disjoint_across(a@, b@),
{
    let mut i: usize = 0;
    while i < a.len()
        invariant i <= a@.len(), forall|u: int| 0 <= u < i ==> apart_from(#[trigger] a@[u], b@, 0),
        decreases a@.len() - i,
    {
        if !apart_from_x(a[i], b, 0) {
            return false;
        }
        i += 1;
    }
    true
}

pub open spec fn reg_iv(r: Region) -> Iv {
    Iv { base: r.base, k: r.size_log2 }
}

pub open spec fn win_iv(w: Window) -> Iv {
    Iv { base: w.base, k: w.size_log2 }
}

pub open spec fn win_ivs(ws: Seq<Window>) -> Seq<Iv> {
    Seq::new(ws.len(), |w: int| win_iv(ws[w]))
}

/// The intervals of a Partition: its code, its RAM, its windows.
pub open spec fn part_ivs(p: PartitionRegions) -> Seq<Iv> {
    seq![reg_iv(p.code), reg_iv(p.ram)] + win_ivs(p.windows@)
}

/// The Kernel's intervals: its flash, the shared code, its RAM, its
/// peripheral intervals.
pub open spec fn kernel_ivs(pl: Plan) -> Seq<Iv> {
    seq![reg_iv(pl.kernel_flash), reg_iv(pl.shared_code), reg_iv(pl.kernel_ram)] + win_ivs(pl.kernel_windows@)
}

fn reg_iv_x(r: &Region) -> (a: Iv)
    ensures a == reg_iv(*r),
{
    Iv { base: r.base, k: r.size_log2 }
}

fn win_iv_x(w: &Window) -> (a: Iv)
    ensures a == win_iv(*w),
{
    Iv { base: w.base, k: w.size_log2 }
}

fn push_wins(start: Vec<Iv>, ws: &Vec<Window>) -> (v: Vec<Iv>)
    ensures v@ == start@ + win_ivs(ws@),
{
    let ghost before = start@;
    let mut v = start;
    let mut w: usize = 0;
    while w < ws.len()
        invariant
            w <= ws@.len(),
            v@.len() == before.len() + w,
            forall|j: int| 0 <= j < before.len() ==> v@[j] == #[trigger] before[j],
            forall|j: int| 0 <= j < w ==> v@[before.len() + j] == win_iv(#[trigger] ws@[j]),
        decreases ws@.len() - w,
    {
        v.push(win_iv_x(&ws[w]));
        w += 1;
    }
    assert(v@ =~= before + win_ivs(ws@));
    v
}

fn part_ivs_x(p: &PartitionRegions) -> (v: Vec<Iv>)
    ensures v@ == part_ivs(*p),
{
    let mut v: Vec<Iv> = Vec::new();
    v.push(reg_iv_x(&p.code));
    v.push(reg_iv_x(&p.ram));
    assert(v@ =~= seq![reg_iv(p.code), reg_iv(p.ram)]);
    push_wins(v, &p.windows)
}

fn kernel_ivs_x(pl: &Plan) -> (v: Vec<Iv>)
    ensures v@ == kernel_ivs(*pl),
{
    let mut v: Vec<Iv> = Vec::new();
    v.push(reg_iv_x(&pl.kernel_flash));
    v.push(reg_iv_x(&pl.shared_code));
    v.push(reg_iv_x(&pl.kernel_ram));
    assert(v@ =~= seq![reg_iv(pl.kernel_flash), reg_iv(pl.shared_code), reg_iv(pl.kernel_ram)]);
    push_wins(v, &pl.kernel_windows)
}

// -------------------------------------------------- the Kernel's regions --

/// A region the Target's table fixes: at `base`, `bytes` usable, the
/// smallest power-of-two size of at least 32 bytes that holds them, no
/// subregion disabled.
pub open spec fn fixed_from(base: int, bytes: u32, r: Region) -> bool {
    &&& r.base as int == base
    &&& r.usable == bytes
    &&& r.srd == 0
    &&& 5 <= r.size_log2 <= 31
    &&& span(r.size_log2) >= bytes
    &&& (r.size_log2 > 5 ==> span((r.size_log2 - 1) as u8) < bytes)
}

fn fixed_x(base: u64, bytes: u32, r: &Region) -> (ok: bool)
    ensures ok == fixed_from(base as int, bytes, *r),
{
    if r.base as u64 != base || r.usable != bytes || r.srd != 0 {
        return false;
    }
    let k = r.size_log2;
    if k < 5 || k > 31 {
        return false;
    }
    if span_x(k) < bytes as u64 {
        return false;
    }
    !(k > 5 && span_x(k - 1) >= bytes as u64)
}

/// The number of Kernel-owned peripherals among the Target's first `q`.
pub open spec fn owned_upto(t: Target, q: int) -> int
    decreases q,
{
    if q <= 0 {
        0
    } else {
        owned_upto(t, q - 1) + (if t.peripherals@[q - 1].kernel_owned { 1int } else { 0int })
    }
}

/// The Kernel peripheral interval of a Kernel-owned peripheral: its
/// register block, named after it.
pub open spec fn kwin_is(per: Peripheral, w: Window) -> bool {
    &&& w.base == per.window_base
    &&& w.size_log2 <= 31
    &&& span(w.size_log2) == per.window_size
    &&& w.srd == 0
    &&& !w.read_only
    &&& w.peripherals@.len() == 1
    &&& w.peripherals@[0]@ == per.name@
}

fn kwin_is_x(per: &Peripheral, w: &Window) -> (ok: bool)
    ensures ok == kwin_is(*per, *w),
{
    if w.base != per.window_base || w.size_log2 > 31 || w.srd != 0 || w.read_only || w.peripherals.len() != 1 {
        return false;
    }
    if span_x(w.size_log2) != per.window_size as u64 {
        return false;
    }
    w.peripherals[0].as_str() == per.name
}

/// A Kernel-owned peripheral `q` of the Target has its interval, at the
/// position its place among the Kernel-owned ones gives (after the PPB).
pub open spec fn kwin_at(t: Target, kw: Seq<Window>, q: int) -> bool {
    t.peripherals@[q].kernel_owned ==> 1 + owned_upto(t, q) < kw.len() && kwin_is(t.peripherals@[q], kw[1 + owned_upto(t, q)])
}

/// R16.2: the Kernel peripheral intervals are the Private Peripheral Bus,
/// then the Target's Kernel-owned peripherals in table order, each
/// aligned to its size.
pub open spec fn kwins_ok(t: Target, kw: Seq<Window>) -> bool {
    &&& 1 <= kw.len() <= MAX_KERNEL_WINDOWS
    &&& kw[0].base == PPB_BASE && kw[0].size_log2 == PPB_SIZE_LOG2 && kw[0].srd == 0 && !kw[0].read_only
    &&& kw.len() == 1 + owned_upto(t, t.peripherals@.len() as int)
    &&& (forall|q: int| 0 <= q < t.peripherals@.len() ==> #[trigger] kwin_at(t, kw, q))
    &&& (forall|k: int| 0 <= k < kw.len() ==> rules(win_iv(#[trigger] kw[k]), 5))
}

fn kwins_x(t: &Target, kw: &Vec<Window>) -> (ok: bool)
    ensures ok == kwins_ok(*t, kw@),
{
    if kw.len() < 1 || kw.len() > MAX_KERNEL_WINDOWS {
        return false;
    }
    if kw[0].base != PPB_BASE || kw[0].size_log2 != PPB_SIZE_LOG2 || kw[0].srd != 0 || kw[0].read_only {
        return false;
    }
    let n = t.peripherals.len();
    let mut c: usize = 1;
    let mut q: usize = 0;
    while q < n
        invariant
            q <= n,
            n == t.peripherals@.len(),
            c as int == 1 + owned_upto(*t, q as int),
            c <= kw@.len(),
            forall|u: int| 0 <= u < q ==> #[trigger] kwin_at(*t, kw@, u),
        decreases n - q,
    {
        if t.peripherals[q].kernel_owned {
            if c >= kw.len() {
                assert(!kwin_at(*t, kw@, q as int));
                return false;
            }
            if !kwin_is_x(&t.peripherals[q], &kw[c]) {
                assert(!kwin_at(*t, kw@, q as int));
                return false;
            }
            c += 1;
        }
        q += 1;
    }
    if c != kw.len() {
        return false;
    }
    let mut k: usize = 0;
    while k < kw.len()
        invariant k <= kw@.len(), forall|u: int| 0 <= u < k ==> rules(win_iv(#[trigger] kw@[u]), 5),
        decreases kw@.len() - k,
    {
        if !rules_x(win_iv_x(&kw[k]), 5) {
            return false;
        }
        k += 1;
    }
    true
}

/// The Kernel's part of the plan.
pub open spec fn kernel_ok(t: Target, pl: Plan) -> bool {
    &&& fixed_from(t.flash.base as int, t.kernel_flash, pl.kernel_flash)
    &&& fixed_from(t.flash.base + t.kernel_flash, t.shared_code, pl.shared_code)
    &&& fixed_from(t.ram.base as int, t.kernel_ram, pl.kernel_ram)
    &&& rules(reg_iv(pl.kernel_flash), 5) && inside(reg_iv(pl.kernel_flash), t.flash)
    &&& rules(reg_iv(pl.shared_code), 5) && inside(reg_iv(pl.shared_code), t.flash)
    &&& rules(reg_iv(pl.kernel_ram), 5) && inside(reg_iv(pl.kernel_ram), t.ram)
    &&& kwins_ok(t, pl.kernel_windows@)
    &&& disjoint_within(kernel_ivs(pl))
}

fn kernel_x(t: &Target, pl: &Plan, kiv: &Vec<Iv>) -> (ok: bool)
    requires kiv@ == kernel_ivs(*pl),
    ensures ok == kernel_ok(*t, *pl),
{
    fixed_x(t.flash.base as u64, t.kernel_flash, &pl.kernel_flash)
        && fixed_x(t.flash.base as u64 + t.kernel_flash as u64, t.shared_code, &pl.shared_code)
        && fixed_x(t.ram.base as u64, t.kernel_ram, &pl.kernel_ram)
        && rules_x(reg_iv_x(&pl.kernel_flash), 5)
        && inside_x(reg_iv_x(&pl.kernel_flash), &t.flash)
        && rules_x(reg_iv_x(&pl.shared_code), 5)
        && inside_x(reg_iv_x(&pl.shared_code), &t.flash)
        && rules_x(reg_iv_x(&pl.kernel_ram), 5)
        && inside_x(reg_iv_x(&pl.kernel_ram), &t.ram)
        && kwins_x(t, &pl.kernel_windows)
        && within_x(kiv)
}

// ------------------------------------------------- a Partition's regions --

/// The subregion-disable byte with the first `used` subregions enabled:
/// bits `used` to 7 set.
pub open spec fn srd_of(used: int) -> int {
    256 - two_to(used as nat)
}

fn srd_x(used: u64) -> (b: u8)
    requires 1 <= used <= 8,
    ensures b as int == srd_of(used as int),
{
    proof {
        reveal_with_fuel(two_to, 9);
    }
    if used == 1 {
        0b1111_1110
    } else if used == 2 {
        0b1111_1100
    } else if used == 3 {
        0b1111_1000
    } else if used == 4 {
        0b1111_0000
    } else if used == 5 {
        0b1110_0000
    } else if used == 6 {
        0b1100_0000
    } else if used == 7 {
        0b1000_0000
    } else {
        0
    }
}

/// R24.5, DD-07: the region of a declared size. A power of two, the
/// smallest of at least `2^min` that holds the bytes; with subregions
/// (from 256 bytes) the usable bytes are the fewest whole subregions that
/// hold the declared bytes, at least one, and the subregions above them
/// are the disabled ones.
pub open spec fn region_from(bytes: u64, min: u8, r: Region) -> bool {
    let size = span(r.size_log2);
    let sub = size / 8;
    &&& min <= r.size_log2 <= 31
    &&& size >= bytes
    &&& (r.size_log2 > min ==> span((r.size_log2 - 1) as u8) < bytes)
    &&& if r.size_log2 < 8 {
        r.srd == 0 && r.usable == size
    } else {
        &&& r.usable as int % sub == 0
        &&& sub <= r.usable <= size
        &&& r.usable >= bytes
        &&& (r.usable > sub ==> r.usable - sub < bytes)
        &&& r.srd as int == srd_of(r.usable as int / sub)
    }
}

fn region_x(bytes: u64, min: u8, r: &Region) -> (ok: bool)
    ensures ok == region_from(bytes, min, *r),
{
    let k = r.size_log2;
    if k < min || k > 31 {
        return false;
    }
    let size = span_x(k);
    if size < bytes {
        return false;
    }
    if k > min && span_x(k - 1) >= bytes {
        return false;
    }
    let u = r.usable as u64;
    if k < 8 {
        return r.srd == 0 && u == size;
    }
    proof {
        lemma_span_256(k);
    }
    let sub = size / 8;
    if u % sub != 0 || u < sub || u > size || u < bytes {
        return false;
    }
    if u > sub && u - sub >= bytes {
        return false;
    }
    assert(1 <= u / sub <= 8) by (nonlinear_arith)
        requires sub > 0, sub <= u, u <= 8 * sub;
    r.srd == srd_x(u / sub)
}

/// The name is among the names.
pub open spec fn listed(names: Seq<String>, name: Seq<char>) -> bool {
    exists|a: int| 0 <= a < names.len() && (#[trigger] names[a])@ == name
}

fn listed_x(names: &Vec<String>, name: &String) -> (ok: bool)
    ensures ok == listed(names@, name@),
{
    let mut a: usize = 0;
    while a < names.len()
        invariant a <= names@.len(), forall|u: int| 0 <= u < a ==> (#[trigger] names@[u])@ != name@,
        decreases names@.len() - a,
    {
        if names[a] == *name {
            return true;
        }
        a += 1;
    }
    false
}

/// The Target's first peripheral of the name, none when it has none.
fn per_find(t: &Target, name: &String) -> (r: Option<usize>)
    ensures
        r matches Some(k) ==> tper_first(*t, name@, k as int),
        r is None ==> forall|k: int| !tper_first(*t, name@, k),
{
    let mut i: usize = 0;
    while i < t.peripherals.len()
        invariant i <= t.peripherals@.len(), forall|q: int| 0 <= q < i ==> (#[trigger] t.peripherals@[q]).name@ != name@,
        decreases t.peripherals@.len() - i,
    {
        if name.as_str() == t.peripherals[i].name {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// The window is the register block of one peripheral that the Partition
/// declares (`names`): 4 KiB at the base the Target's table gives the
/// peripheral, whole, read-only exactly for an EasyDMA-capable one (DD-08).
pub open spec fn window_from(names: Seq<String>, t: Target, w: Window) -> bool {
    &&& w.peripherals@.len() == 1
    &&& w.size_log2 == 12
    &&& w.srd == 0
    &&& listed(names, w.peripherals@[0]@)
    &&& exists|k: int|
        #[trigger] tper_first(t, w.peripherals@[0]@, k) && w.base == t.peripherals@[k].window_base && t.peripherals@[k].window_size == 4096 && w.read_only
            == t.peripherals@[k].easy_dma
    &&& rules(win_iv(w), 5)
}

fn window_x(names: &Vec<String>, t: &Target, w: &Window) -> (ok: bool)
    ensures ok == window_from(names@, *t, *w),
{
    if w.peripherals.len() != 1 || w.size_log2 != 12 || w.srd != 0 {
        return false;
    }
    let name = &w.peripherals[0];
    if !listed_x(names, name) {
        return false;
    }
    match per_find(t, name) {
        None => false,
        Some(k) => {
            let per = &t.peripherals[k];
            assert(forall|j: int| tper_first(*t, name@, j) ==> j == k);
            if w.base != per.window_base || per.window_size != 4096 || w.read_only != per.easy_dma {
                return false;
            }
            rules_x(win_iv_x(w), 5)
        },
    }
}

/// Every window is one of `window_from`.
pub open spec fn windows_from(names: Seq<String>, t: Target, ws: Seq<Window>) -> bool {
    forall|w: int| 0 <= w < ws.len() ==> window_from(names, t, #[trigger] ws[w])
}

fn windows_x(names: &Vec<String>, t: &Target, ws: &Vec<Window>) -> (ok: bool)
    ensures ok == windows_from(names@, *t, ws@),
{
    let mut w: usize = 0;
    while w < ws.len()
        invariant w <= ws@.len(), forall|u: int| 0 <= u < w ==> window_from(names@, *t, #[trigger] ws@[u]),
        decreases ws@.len() - w,
    {
        if !window_x(names, t, &ws[w]) {
            return false;
        }
        w += 1;
    }
    true
}

/// The window is the one of the peripheral of the name.
pub open spec fn names_it(w: Window, name: Seq<char>) -> bool {
    w.peripherals@.len() == 1 && w.peripherals@[0]@ == name
}

/// A window of `ws` is the one of the peripheral of the name.
pub open spec fn windowed(ws: Seq<Window>, name: Seq<char>) -> bool {
    exists|w: int| 0 <= w < ws.len() && #[trigger] names_it(ws[w], name)
}

fn windowed_x(ws: &Vec<Window>, name: &String) -> (ok: bool)
    ensures ok == windowed(ws@, name@),
{
    let mut w: usize = 0;
    while w < ws.len()
        invariant w <= ws@.len(), forall|u: int| 0 <= u < w ==> !#[trigger] names_it(ws@[u], name@),
        decreases ws@.len() - w,
    {
        if ws[w].peripherals.len() == 1 && ws[w].peripherals[0] == *name {
            assert(names_it(ws@[w as int], name@));
            return true;
        }
        w += 1;
    }
    false
}

/// Every declared peripheral has its window.
pub open spec fn all_windowed(names: Seq<String>, ws: Seq<Window>) -> bool {
    forall|a: int| 0 <= a < names.len() ==> windowed(ws, (#[trigger] names[a])@)
}

fn all_windowed_x(names: &Vec<String>, ws: &Vec<Window>) -> (ok: bool)
    ensures ok == all_windowed(names@, ws@),
{
    let mut a: usize = 0;
    while a < names.len()
        invariant a <= names@.len(), forall|u: int| 0 <= u < a ==> windowed(ws@, (#[trigger] names@[u])@),
        decreases names@.len() - a,
    {
        if !windowed_x(ws, &names[a]) {
            return false;
        }
        a += 1;
    }
    true
}

/// R16.5: no window lies below the RAM region, and so below the stack
/// (2026-12-04, with the Kernel's `PartitionLayout::wf`: until then only
/// the byte next to the region was kept free, which covers one address and
/// not a frame that reaches further down).
pub open spec fn below_stack_free(p: PartitionRegions) -> bool {
    forall|w: int| 0 <= w < p.windows@.len() ==> !lies_below(win_iv(#[trigger] p.windows@[w]), p.ram.base as int)
}

/// The interval ends at or before the address.
pub open spec fn lies_below(a: Iv, x: int) -> bool {
    a.base + span(a.k) <= x
}

/// The interval holds the address.
pub open spec fn holds(a: Iv, x: int) -> bool {
    a.base <= x < a.base + span(a.k)
}

fn below_stack_x(p: &PartitionRegions) -> (ok: bool)
    ensures ok == below_stack_free(*p),
{
    let mut w: usize = 0;
    while w < p.windows.len()
        invariant
            w <= p.windows@.len(),
            forall|u: int| 0 <= u < w ==> !lies_below(win_iv(#[trigger] p.windows@[u]), p.ram.base as int),
        decreases p.windows@.len() - w,
    {
        let x = &p.windows[w];
        if x.base as i64 + span_x(x.size_log2) as i64 <= p.ram.base as i64 {
            assert(lies_below(win_iv(p.windows@[w as int]), p.ram.base as int));
            return false;
        }
        w += 1;
    }
    true
}

/// Partitions `i` and `j` of the plan share no address.
pub open spec fn pair_apart(pl: Plan, i: int, j: int) -> bool {
    disjoint_across(part_ivs(pl.partitions@[i]), part_ivs(pl.partitions@[j]))
}

/// Partition `i` shares no address with a later Partition.
pub open spec fn later_apart(pl: Plan, i: int) -> bool {
    forall|j: int| i < j < pl.partitions@.len() ==> #[trigger] pair_apart(pl, i, j)
}

fn later_x(pl: &Plan, i: usize, ivs: &Vec<Iv>) -> (ok: bool)
    requires i < pl.partitions@.len(), ivs@ == part_ivs(pl.partitions@[i as int]),
    ensures ok == later_apart(*pl, i as int),
{
    let n = pl.partitions.len();
    let mut j: usize = i + 1;
    while j < n
        invariant
            i < j,
            n == pl.partitions@.len(),
            i < pl.partitions@.len(),
            ivs@ == part_ivs(pl.partitions@[i as int]),
            forall|u: int| i < u < j ==> #[trigger] pair_apart(*pl, i as int, u),
        decreases n - j,
    {
        let other = part_ivs_x(&pl.partitions[j]);
        if !across_x(ivs, &other) {
            assert(!pair_apart(*pl, i as int, j as int));
            return false;
        }
        assert(pair_apart(*pl, i as int, j as int));
        j += 1;
    }
    true
}

/// Partition `i` of the plan: what was declared, placed inside the
/// Target's memories, apart from everything else.
pub open spec fn part_ok(d: Declaration, t: Target, pl: Plan, i: int) -> bool {
    let pd = d.partitions@[i];
    let pr = pl.partitions@[i];
    &&& pr.name@ == pd.name@
    &&& region_from(pd.code, 5, pr.code)
    &&& rules(reg_iv(pr.code), 5)
    &&& inside(reg_iv(pr.code), t.flash)
    &&& region_from(pd.ram, 8, pr.ram)
    &&& rules(reg_iv(pr.ram), 8)
    &&& inside(reg_iv(pr.ram), t.ram)
    &&& pr.stack as int == pd.stack
    &&& 0 < pr.stack <= pr.ram.usable
    &&& pr.windows@.len() == pd.peripherals@.len()
    &&& pr.windows@.len() <= MAX_WINDOWS
    &&& windows_from(pd.peripherals@, t, pr.windows@)
    &&& all_windowed(pd.peripherals@, pr.windows@)
    &&& below_stack_free(pr)
    &&& disjoint_within(part_ivs(pr))
    &&& disjoint_across(part_ivs(pr), kernel_ivs(pl))
    &&& later_apart(pl, i)
}

fn part_x(d: &Declaration, t: &Target, pl: &Plan, i: usize, kiv: &Vec<Iv>) -> (ok: bool)
    requires i < d.partitions@.len(), i < pl.partitions@.len(), kiv@ == kernel_ivs(*pl),
    ensures ok == part_ok(*d, *t, *pl, i as int),
{
    let pd = &d.partitions[i];
    let pr = &pl.partitions[i];
    if !(pr.name == pd.name) {
        return false;
    }
    if !(region_x(pd.code, 5, &pr.code) && rules_x(reg_iv_x(&pr.code), 5) && inside_x(reg_iv_x(&pr.code), &t.flash)) {
        return false;
    }
    if !(region_x(pd.ram, 8, &pr.ram) && rules_x(reg_iv_x(&pr.ram), 8) && inside_x(reg_iv_x(&pr.ram), &t.ram)) {
        return false;
    }
    if pr.stack as u64 != pd.stack || pr.stack == 0 || pr.stack > pr.ram.usable {
        return false;
    }
    if pr.windows.len() != pd.peripherals.len() || pr.windows.len() > MAX_WINDOWS {
        return false;
    }
    if !(windows_x(&pd.peripherals, t, &pr.windows) && all_windowed_x(&pd.peripherals, &pr.windows) && below_stack_x(pr)) {
        return false;
    }
    let ivs = part_ivs_x(pr);
    within_x(&ivs) && across_x(&ivs, kiv) && later_x(pl, i, &ivs)
}

// ------------------------------------------------------------ the whole --

/// **The memory plan is one for the declaration on the Target:** every
/// region inside the Target's memory, aligned to its power-of-two size,
/// disjoint from every other Partition's and from the Kernel's, and of
/// the declared size, stack and peripherals.
pub open spec fn plan_ok(d: Declaration, t: Target, pl: Plan) -> bool {
    &&& kernel_ok(t, pl)
    &&& pl.partitions@.len() == d.partitions@.len()
    &&& forall|i: int| 0 <= i < pl.partitions@.len() ==> #[trigger] part_ok(d, t, pl, i)
}

/// Judges the plan `layout::plan` returned: `true` exactly when `plan_ok`.
/// It returns for every declaration, Target and plan.
pub fn plan_check(d: &Declaration, t: &Target, pl: &Plan) -> (ok: bool)
    ensures ok == plan_ok(*d, *t, *pl),
{
    let kiv = kernel_ivs_x(pl);
    if !kernel_x(t, pl, &kiv) {
        return false;
    }
    let n = pl.partitions.len();
    if n != d.partitions.len() {
        return false;
    }
    let mut i: usize = 0;
    while i < n
        invariant
            i <= n,
            n == pl.partitions@.len(),
            n == d.partitions@.len(),
            kiv@ == kernel_ivs(*pl),
            forall|u: int| 0 <= u < i ==> #[trigger] part_ok(*d, *t, *pl, u),
        decreases n - i,
    {
        if !part_x(d, t, pl, i, &kiv) {
            return false;
        }
        i += 1;
    }
    true
}

} // verus!

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout;

    /// The demo with peripherals: one plain and, in the other Partition, an
    /// EasyDMA-capable one and a second plain one.
    fn declared() -> Declaration {
        let mut d = crate::tests::demo();
        d.partitions[0].peripherals.push("CMSDK_DUALTIMER".into());
        d.partitions[1].peripherals.push("CMSDK_UART0".into());
        d.partitions[1].peripherals.push("CMSDK_GPIO0".into());
        d
    }

    fn planned() -> (Declaration, &'static Target, Plan) {
        let d = declared();
        let t = Target::by_name(&d.target).expect("the demo's Target");
        let plan = layout::plan(&d, t).expect("the demo has a plan");
        (d, t, plan)
    }

    /// The statement's own figures are the layout's.
    #[test]
    fn the_figures_are_the_layouts() {
        assert_eq!(MAX_WINDOWS, layout::MAX_WINDOWS);
        assert_eq!(MAX_KERNEL_WINDOWS, layout::MAX_KERNEL_WINDOWS);
        assert_eq!(PPB_BASE, layout::PPB_BASE);
        assert_eq!(PPB_SIZE_LOG2, layout::PPB_SIZE_LOG2);
    }

    /// R24.5: the plan `layout::plan` makes is accepted, on every Target,
    /// and with region sizes that are not powers of two (subregions).
    #[test]
    fn the_plan_of_the_layout_is_accepted() {
        let (d, t, plan) = planned();
        assert!(plan_check(&d, t, &plan));
        for t in crate::target::TARGETS {
            let mut d = crate::tests::demo();
            d.target = t.name.into();
            for (code, ram, stack) in [(100u64, 10u64, 8u64), (40 * 1024, 5 * 1024, 1024), (32 * 1024, 4096, 4096), (33, 257, 256), (3 * 4096, 7 * 512, 512)] {
                for p in d.partitions.iter_mut() {
                    p.code = code;
                    p.ram = ram;
                    p.stack = stack;
                }
                let plan = layout::plan(&d, t).expect("a plan");
                assert!(plan_check(&d, t, &plan), "{}: {code} {ram} {stack}", t.name);
            }
        }
    }

    /// The check refuses a plan broken in each of the ways `plan_ok` names.
    #[test]
    fn a_plan_broken_in_each_way_is_refused() {
        let (d, t, plan) = planned();
        let refused = |what: &str, f: &dyn Fn(&mut Plan)| {
            let mut altered = plan.clone();
            f(&mut altered);
            assert!(!plan_check(&d, t, &altered), "{what}");
        };
        let kept = |what: &str, f: &dyn Fn(&mut Plan)| {
            let mut altered = plan.clone();
            f(&mut altered);
            assert!(plan_check(&d, t, &altered), "{what}");
        };
        // The alterations below move regions to free, aligned places first,
        // so that what is refused afterwards is refused for its own reason.
        let code_size = 1u32 << plan.partitions[0].code.size_log2;
        let ram_size = 1u32 << plan.partitions[0].ram.size_log2;
        let free_code = t.flash.base + t.flash.size / 2;
        let free_ram = t.ram.base + t.ram.size / 2;
        assert_eq!(free_code % code_size, 0);
        assert_eq!(free_ram % ram_size, 0);
        kept("a code region at another free aligned place", &|p| p.partitions[0].code.base = free_code);
        kept("a RAM region at another free aligned place", &|p| p.partitions[0].ram.base = free_ram);

        // Inside the Target's memory.
        refused("a code region past the end of the flash", &|p| p.partitions[0].code.base = t.flash.base + t.flash.size);
        refused("a code region ending past the flash", &|p| p.partitions[0].code.base = t.flash.base + t.flash.size - code_size / 2);
        refused("a RAM region past the end of the RAM", &|p| p.partitions[0].ram.base = t.ram.base + t.ram.size);
        refused("a RAM region in the flash", &|p| p.partitions[0].ram.base = free_code);
        refused("a code region in the RAM", &|p| p.partitions[0].code.base = free_ram);
        refused("the Kernel's RAM elsewhere", &|p| p.kernel_ram.base = free_ram);

        // Aligned to the size.
        refused("a code region off its alignment", &|p| p.partitions[0].code.base = free_code + code_size / 2);
        refused("a RAM region off its alignment", &|p| p.partitions[0].ram.base = free_ram + 32);
        refused("a window off its alignment", &|p| p.partitions[0].windows[0].base += 0x800);

        // Power-of-two sized, the smallest that holds the declared bytes.
        refused("a code region twice the size", &|p| {
            p.partitions[0].code.base = free_code;
            p.partitions[0].code.size_log2 += 1;
        });
        refused("a code region half the size", &|p| p.partitions[0].code.size_log2 -= 1);
        refused("a RAM region half the size", &|p| p.partitions[0].ram.size_log2 -= 1);
        refused("a RAM region below the MPU's 256 bytes for subregions", &|p| p.partitions[0].ram.size_log2 = 7);
        refused("a region of no size the MPU has", &|p| p.partitions[0].code.size_log2 = 32);
        refused("a window of another size", &|p| p.partitions[0].windows[0].size_log2 = 13);

        // Disjoint from every other Partition's and from the Kernel's.
        refused("two Partitions' RAM at one place", &|p| p.partitions[1].ram.base = p.partitions[0].ram.base);
        refused("two Partitions' code at one place", &|p| p.partitions[0].code.base = p.partitions[1].code.base);
        refused("a Partition's code over the shared code", &|p| p.partitions[0].code.base = p.shared_code.base);
        refused("a Partition's code over the Kernel's flash", &|p| p.partitions[0].code.base = p.kernel_flash.base);
        refused("a Partition's RAM over the Kernel's", &|p| p.partitions[0].ram.base = p.kernel_ram.base);
        refused("a window on a Kernel-owned peripheral", &|p| p.partitions[0].windows[0].base = p.kernel_windows[1].base);
        refused("one window twice, in two Partitions", &|p| {
            let w = p.partitions[0].windows[0].clone();
            p.partitions[1].windows[0] = w;
        });

        // As declared.
        refused("another stack", &|p| p.partitions[0].stack += 8);
        refused("no stack", &|p| p.partitions[0].stack = 0);
        refused("a subregion too many disabled", &|p| p.partitions[0].ram.srd |= 1);
        refused("other usable bytes", &|p| p.partitions[0].ram.usable -= 8);
        refused("the Partitions in another order", &|p| p.partitions.swap(0, 1));
        refused("a Partition too few", &|p| {
            p.partitions.pop();
        });
        refused("a window too few", &|p| {
            p.partitions[1].windows.pop();
        });
        refused("a window of a peripheral that is not declared", &|p| {
            p.partitions[0].windows[0].peripherals[0] = "CMSDK_UART1".into();
            p.partitions[0].windows[0].base = 0x4000_5000;
        });
        refused("a window at another peripheral's base", &|p| p.partitions[0].windows[0].base = 0x4000_5000);
        refused("an EasyDMA window that can be written", &|p| {
            for w in p.partitions[1].windows.iter_mut() {
                w.read_only = false;
            }
        });
        refused("a plain window read-only", &|p| p.partitions[0].windows[0].read_only = true);
        refused("a window with subregions disabled", &|p| p.partitions[0].windows[0].srd = 1);
        refused("the Kernel's flash of another size", &|p| p.kernel_flash.usable += 1);
        refused("no Private Peripheral Bus interval", &|p| {
            p.kernel_windows.remove(0);
        });
        refused("a Kernel-owned peripheral without its interval", &|p| {
            p.kernel_windows.pop();
        });
        refused("the Kernel peripheral intervals in another order", &|p| p.kernel_windows.swap(1, 2));
    }

    /// A declaration whose plan would not be the declared one is refused by
    /// `plan_check` whatever the plan was made for.
    #[test]
    fn a_plan_made_for_another_declaration_is_refused() {
        let (d, t, plan) = planned();
        let mut other = d.clone();
        other.partitions[0].ram *= 2;
        assert!(!plan_check(&other, t, &plan));
        let mut other = d.clone();
        other.partitions[0].peripherals.clear();
        assert!(!plan_check(&other, t, &plan));
        let mut other = d.clone();
        other.partitions[1].stack += 8;
        assert!(!plan_check(&other, t, &plan));
        let nrf = Target::by_name("nrf52840").unwrap();
        assert!(!plan_check(&d, nrf, &plan));
    }
}
