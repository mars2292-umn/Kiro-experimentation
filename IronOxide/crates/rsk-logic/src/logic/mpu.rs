//! Partition MPU views (Property 12; R16.1 to R16.3, R16.5, R16.6, R20.4;
//! DD-07).
//!
//! A `Layout` is what the Generator computes and the Config_Checker
//! re-derives (task 10.4, R26.2): for each Partition one code interval, one
//! RAM interval with the stack at its lowest addresses, and up to five
//! peripheral windows; plus the shared code interval, the Kernel's flash
//! and RAM, and the Kernel's peripheral intervals (R16.2: the Private
//! Peripheral Bus, where the core peripherals PR-22 reserves to the Kernel
//! live, and every Kernel-owned peripheral of the Target table, PR-29).
//! Every interval has a power-of-two size of at least 32 bytes and
//! a base aligned to its size, the Armv7-M region rules (Armv7-M ARM
//! B3.5.8, MPU_RBAR; B3.5.9, MPU_RASR). `view` turns a Partition's
//! intervals into its eight MPU regions; subregion-disable bits only remove
//! eighths of a region (B3.5.5), so a region never grants more than its
//! interval.
//!
//! The hardware decides an unprivileged access by the highest-numbered
//! enabled region that contains the address (B3.5.3); `hw_model` proves
//! that whatever the hardware grants, some enabled region of the view
//! covers the address with that permission. Property 12 is then the three
//! lemmas at the end: an access granted by Partition p's view lies in one
//! of p's intervals; two Partitions' views never grant conflicting access
//! to one address, and no view grants access to Kernel memory
//! (`layout.wf()` makes the intervals disjoint); no view grants an address
//! of a Kernel peripheral interval (R16.2, `lemma_view_no_kernel_window`);
//! and the word below a Partition's stack is granted to no writable
//! region, so an overflow faults before any memory outside the stack
//! region changes (R16.5).
//! `hw_model::lemma_hw_partition_isolation` and `lemma_hw_write_isolation`
//! compose these lemmas with the hardware decision, so Property 12 is also
//! stated for what the MPU itself grants.
#![forbid(unsafe_code)]

use vstd::prelude::*;

verus! {

/// PAR-07: MPU regions on the Target.
pub const MPU_REGIONS: usize = 8;
/// Peripheral windows per Partition (DD-07).
pub const MAX_WINDOWS: usize = 5;
/// Kernel peripheral intervals of a layout (R16.2): the PPB and the
/// Kernel-owned peripherals of the Target table (PR-29).
pub const MAX_KERNEL_WINDOWS: usize = 8;

/// 2^k as a mathematical integer.
pub open spec fn pow2(k: nat) -> nat
    decreases k,
{
    if k == 0 { 1 } else { 2 * pow2((k - 1) as nat) }
}

/// pow2 is monotone.
pub proof fn lemma_pow2_mono(a: nat, b: nat)
    requires a <= b,
    ensures pow2(a) <= pow2(b),
    decreases b,
{
    if a < b {
        lemma_pow2_mono(a, (b - 1) as nat);
    }
}

/// pow2(k) <= 2^30 for k <= 30, so doubling stays within u32.
pub proof fn lemma_pow2_bound(k: nat)
    requires k <= 30,
    ensures pow2(k) <= 0x4000_0000,
{
    lemma_pow2_mono(k, 30);
    assert(pow2(30) == 0x4000_0000) by (compute);
}

pub proof fn lemma_pow2_pos(k: nat)
    ensures pow2(k) >= 1,
    decreases k,
{
    if k > 0 {
        lemma_pow2_pos((k - 1) as nat);
    }
}

/// 2^k as a `u32`, by a bounded loop (PR-16).
pub const fn pow2_u32(k: u8) -> (r: u32)
    requires k <= 31,
    ensures r == pow2(k as nat),
{
    let mut r: u32 = 1;
    let mut i: u8 = 0;
    while i < k
        invariant i <= k, k <= 31, r == pow2(i as nat),
        decreases k - i,
    {
        proof {
            lemma_pow2_bound(i as nat);
        }
        r = r * 2;
        i = i + 1;
    }
    r
}

/// An aligned power-of-two interval: `[base, base + 2^size_log2)`.
#[derive(Clone, Copy)]
pub struct Interval {
    pub base: u32,
    /// 5 (32 bytes) to 31 (2 GiB).
    pub size_log2: u8,
}

impl Interval {
    pub open spec fn size(&self) -> int {
        pow2(self.size_log2 as nat) as int
    }

    pub open spec fn end(&self) -> int {
        self.base as int + self.size()
    }

    /// Armv7-M region rules: size at least 32 bytes, base aligned to the size.
    pub open spec fn rules_ok(&self) -> bool {
        &&& 5 <= self.size_log2 <= 31
        &&& (self.base as int) % self.size() == 0
        &&& self.end() <= 0x1_0000_0000
    }

    pub open spec fn contains(&self, a: int) -> bool {
        self.base as int <= a < self.end()
    }

    pub open spec fn disjoint(&self, other: &Interval) -> bool {
        self.end() <= other.base as int || other.end() <= self.base as int
    }

    /// Executable check of `rules_ok` (boot validation, R12.3).
    pub const fn check_rules(&self) -> (ok: bool)
        ensures ok == self.rules_ok(),
    {
        if !(5 <= self.size_log2 && self.size_log2 <= 31) {
            return false;
        }
        let size = pow2_u32(self.size_log2);
        proof {
            lemma_pow2_pos(self.size_log2 as nat);
        }
        let aligned = self.base % size == 0;
        let fits = (self.base as u64) + (size as u64) <= 0x1_0000_0000u64;
        aligned && fits
    }

    /// Executable check of disjointness.
    pub const fn check_disjoint(&self, other: &Interval) -> (d: bool)
        requires self.size_log2 <= 31, other.size_log2 <= 31,
        ensures d == self.disjoint(other),
    {
        let s = pow2_u32(self.size_log2) as u64;
        let o = pow2_u32(other.size_log2) as u64;
        (self.base as u64) + s <= other.base as u64 || (other.base as u64) + o <= self.base as u64
    }
}

/// One MPU region as the logic sees it; Kernel_Arch encodes it into
/// MPU_RBAR and MPU_RASR.
#[derive(Clone, Copy)]
pub struct Region {
    pub enabled: bool,
    pub interval: Interval,
    /// Subregion-disable bits, bit s for subregion s (meaningful only when
    /// the size is at least 256 bytes, B3.5.5).
    pub srd: u8,
    /// Unprivileged write permitted (AP = 3, full access) or not (AP = 2, read only).
    pub write: bool,
    /// Execute never.
    pub xn: bool,
    /// Strongly-ordered device memory (peripheral windows, DD-12).
    pub device: bool,
}

impl Region {
    pub open spec fn subregion_of(&self, a: int) -> int {
        (a - self.interval.base as int) / (self.interval.size() / 8)
    }

    pub open spec fn subregion_disabled(&self, s: int) -> bool {
        (self.srd >> (s as u8)) & 1 == 1
    }

    /// The region grants the address: enabled, in range, and (for regions
    /// of 256 bytes or more) its subregion is not disabled (B3.5.5).
    pub open spec fn covers(&self, a: int) -> bool {
        &&& self.enabled
        &&& self.interval.contains(a)
        &&& (self.interval.size_log2 < 8 || {
            let s = self.subregion_of(a);
            0 <= s < 8 && !self.subregion_disabled(s)
        })
    }

    pub open spec fn disabled_spec() -> Region {
        Region {
            enabled: false,
            interval: Interval { base: 0, size_log2: 5 },
            srd: 0,
            write: false,
            xn: true,
            device: false,
        }
    }

    pub fn disabled() -> (r: Region)
        ensures r == Region::disabled_spec(),
    {
        Region {
            enabled: false,
            interval: Interval { base: 0, size_log2: 5 },
            srd: 0,
            write: false,
            xn: true,
            device: false,
        }
    }
}

/// A Partition's eight MPU regions.
#[derive(Clone, Copy)]
pub struct View {
    pub regions: [Region; MPU_REGIONS],
}

impl View {
    /// Over-approximation of the hardware grant: some enabled region
    /// covers the address with the permission (`hw_model::lemma_mpu_grant_covered`).
    pub open spec fn readable(&self, a: int) -> bool {
        exists|r: int| 0 <= r < MPU_REGIONS && self.regions[r].covers(a)
    }

    pub open spec fn writable(&self, a: int) -> bool {
        exists|r: int| 0 <= r < MPU_REGIONS && self.regions[r].covers(a) && self.regions[r].write
    }

    pub open spec fn executable(&self, a: int) -> bool {
        exists|r: int| 0 <= r < MPU_REGIONS && self.regions[r].covers(a) && !self.regions[r].xn
    }
}

/// The memory assignment of one Partition (DD-07).
#[derive(Clone, Copy)]
pub struct PartitionLayout {
    pub code: Interval,
    pub code_srd: u8,
    pub ram: Interval,
    pub ram_srd: u8,
    /// Stack bytes at the bottom of `ram` (R16.5).
    pub stack_size: u32,
    pub windows: [Interval; MAX_WINDOWS],
    pub window_count: u8,
    /// Per window: read-only to unprivileged code (DD-08: the window of an
    /// EasyDMA-capable peripheral; its registers are written through the
    /// Kernel's `dma_request` and `dma_write` services only). Until
    /// 2026-11-13 the layout did not carry this and every window was mapped
    /// read-write (audit finding 1).
    pub windows_ro: [bool; MAX_WINDOWS],
}

/// Subregion-disable bit `s` of an SRD byte.
pub open spec fn srd_bit(srd: u8, s: int) -> u8 {
    (srd >> (s as u8)) & 1
}

impl PartitionLayout {
    /// R17.1 (DD-08): an EasyDMA buffer `[ptr, ptr + len)` is permitted when
    /// it lies in the Partition's RAM above its stack region and touches
    /// only enabled subregions (the RAM the Partition can address itself).
    /// Endpoint storage does not exist yet (P4).
    pub open spec fn dma_permitted(&self, ptr: int, len: int) -> bool {
        let base = self.ram.base as int;
        let size = self.ram.size();
        let sub = size / 8;
        &&& len > 0
        &&& ptr >= base + self.stack_size
        &&& ptr + len <= base + size
        &&& forall|s: int| 0 <= s < 8 && base + s * sub < ptr + len && ptr < base + (s + 1) * sub
            ==> #[trigger] srd_bit(self.ram_srd, s) == 0
    }

    /// R42.2 (task 21.2): a message buffer `[ptr, ptr + len)` a Job hands
    /// to an Endpoint operation is permitted when it lies in the Partition's
    /// RAM interval, stack included (a local is a valid message), and the
    /// Kernel copies from or into it under its own view. Subregions do not
    /// matter: the copy is the Kernel's, and the interval is the
    /// Partition's own memory.
    pub open spec fn message_permitted(&self, ptr: int, len: int) -> bool {
        &&& len > 0
        &&& ptr >= self.ram.base as int
        &&& ptr + len <= self.ram.base as int + self.ram.size()
    }

    pub fn message_permitted_exec(&self, ptr: u32, len: u32) -> (ok: bool)
        requires self.wf(),
        ensures ok == self.message_permitted(ptr as int, len as int),
    {
        if len == 0 {
            return false;
        }
        let size: u64 = pow2_u32(self.ram.size_log2) as u64;
        let base: u64 = self.ram.base as u64;
        let p: u64 = ptr as u64;
        let l: u64 = len as u64;
        p >= base && p + l <= base + size
    }

    /// The executable check of `dma_permitted` (task 5.5): the Kernel's
    /// DMA mediation service refuses a request unless this holds (R17.2).
    pub fn dma_permitted_exec(&self, ptr: u32, len: u32) -> (ok: bool)
        requires self.wf(),
        ensures ok == self.dma_permitted(ptr as int, len as int),
    {
        if len == 0 {
            return false;
        }
        let size: u64 = pow2_u32(self.ram.size_log2) as u64;
        let base: u64 = self.ram.base as u64;
        let p: u64 = ptr as u64;
        let l: u64 = len as u64;
        if p < base + self.stack_size as u64 || p + l > base + size {
            return false;
        }
        let sub: u64 = size / 8;
        let mut s: u8 = 0;
        let mut ok = true;
        // The current subregion's base, kept by addition (no multiplication
        // in the executable: Verus reasons about `s * sub` only on request).
        let mut lo: u64 = base;
        while s < 8
            invariant s <= 8, size == self.ram.size(), size <= 0xFFFF_FFFF, base <= 0xFFFF_FFFF, sub == size / 8, sub <= 0x2000_0000,
                base == self.ram.base as int, p == ptr as int, l == len as int,
                lo == base + (s as int) * (sub as int),
                ok == forall|q: int| 0 <= q < s && base + q * sub < p + l && p < base + (q + 1) * sub ==> #[trigger] srd_bit(self.ram_srd, q) == 0,
            decreases 8 - s,
        {
            proof {
                assert((s as int) * (sub as int) <= 8 * (sub as int)) by (nonlinear_arith)
                    requires s <= 8, sub >= 0 {}
                assert(base + ((s + 1) as int) * (sub as int) == lo + sub) by (nonlinear_arith)
                    requires lo == base + (s as int) * (sub as int) {}
            }
            let hi = lo + sub;
            let ghost ok0 = ok;
            let hit = lo < p + l && p < hi && (self.ram_srd >> s) & 1 == 1;
            if hit {
                ok = false;
            }
            proof {
                let s0 = s as int;
                let subi = sub as int;
                assert(base + s0 * subi == lo as int);
                assert(base + (s0 + 1) * subi == hi as int);
                assert(srd_bit(self.ram_srd, s0) == (self.ram_srd >> s) & 1);
                let srd = self.ram_srd;
                assert((srd >> s) & 1 == 0 || (srd >> s) & 1 == 1) by (bit_vector);
                if ok {
                    // Nothing failed so far, and subregion `s` is clear or untouched.
                    assert forall|q: int| 0 <= q < s0 + 1 && base + q * subi < p + l && p < base + (q + 1) * subi
                        implies #[trigger] srd_bit(self.ram_srd, q) == 0 by {
                        if q == s0 {
                            assert(!hit);
                        }
                    }
                } else if ok0 {
                    // Subregion `s` is the witness.
                    assert(hit);
                    assert(0 <= s0 < s0 + 1 && base + s0 * subi < p + l && p < base + (s0 + 1) * subi
                        && srd_bit(self.ram_srd, s0) != 0);
                } else {
                    // A witness below `s` remains one below `s + 1`.
                    let q = choose|q: int| 0 <= q < s0 && base + q * subi < p + l && p < base + (q + 1) * subi
                        && #[trigger] srd_bit(self.ram_srd, q) != 0;
                    assert(0 <= q < s0 + 1 && base + q * subi < p + l && p < base + (q + 1) * subi && srd_bit(self.ram_srd, q) != 0);
                }
            }
            lo = hi;
            s = s + 1;
        }
        ok
    }

    pub open spec fn in_window(&self, a: int) -> bool {
        exists|w: int| 0 <= w < self.window_count && self.windows[w].contains(a)
    }

    /// Whether `a` lies in a window that is read-only to the Partition (DD-08).
    pub open spec fn in_ro_window(&self, a: int) -> bool {
        exists|w: int| 0 <= w < self.window_count && self.windows_ro[w] && self.windows[w].contains(a)
    }

    /// Executable form of `in_ro_window` for one address: the boot check that
    /// every EasyDMA register the Kernel mediates lies in a read-only window
    /// of its Partition (R17.3).
    pub fn in_ro_window_exec(&self, a: u32) -> (ok: bool)
        requires (self.window_count as int) <= MAX_WINDOWS,
            forall|w: int| 0 <= w < self.window_count ==> self.windows[w].rules_ok(),
        ensures ok == self.in_ro_window(a as int),
    {
        let count = self.window_count as usize;
        let mut w: usize = 0;
        while w < count
            invariant w <= count, count <= MAX_WINDOWS, count == self.window_count as int,
                forall|i: int| 0 <= i < self.window_count ==> self.windows[i].rules_ok(),
                forall|i: int| 0 <= i < w ==> !(self.windows_ro[i] && self.windows[i].contains(a as int)),
            decreases count - w,
        {
            let win = self.windows[w];
            if self.windows_ro[w] {
                let size = pow2_u32(win.size_log2) as u64;
                if (win.base as u64) <= a as u64 && (a as u64) < win.base as u64 + size {
                    return true;
                }
            }
            w = w + 1;
        }
        false
    }

    pub open spec fn wf(&self) -> bool {
        &&& self.code.rules_ok()
        &&& self.ram.rules_ok()
        &&& self.ram.size_log2 >= 8
        &&& 0 < self.stack_size <= self.ram.size()
        &&& (self.window_count as int) <= MAX_WINDOWS
        &&& forall|w: int| 0 <= w < self.window_count ==> self.windows[w].rules_ok()
        &&& self.code.disjoint(&self.ram)
        &&& forall|w: int| 0 <= w < self.window_count ==> self.windows[w].disjoint(&self.ram) && self.windows[w].disjoint(&self.code)
        // R16.5: the word below the stack belongs to no writable interval of the Partition.
        &&& forall|w: int| 0 <= w < self.window_count ==> !self.windows[w].contains(self.ram.base as int - 1)
        // R16.5 (2026-12-04, the audit's finding): no window lies below
        // the RAM region, so that no address below the stack is writable,
        // whatever the size of the frame that overflows it.
        &&& forall|w: int| 0 <= w < self.window_count ==> self.ram.end() <= self.windows[w].base as int
        // A Partition's own windows are pairwise disjoint, so that a read-only
        // window (DD-08) is not also granted read-write by another region.
        &&& forall|v: int, w: int| 0 <= v < w < self.window_count ==> self.windows[v].disjoint(&self.windows[w])
    }
}

/// The whole memory assignment.
pub struct Layout<const NP: usize> {
    pub shared_code: Interval,
    pub kernel_flash: Interval,
    pub kernel_ram: Interval,
    /// The Kernel's peripheral intervals (R16.2): the Private Peripheral
    /// Bus and every Kernel-owned peripheral of the Target table (PR-29),
    /// `kernel_window_count` of them live. No Partition interval overlaps
    /// one, so no view grants an address of one.
    pub kernel_windows: [Interval; MAX_KERNEL_WINDOWS],
    pub kernel_window_count: u8,
    pub partitions: [PartitionLayout; NP],
}

impl<const NP: usize> Layout<NP> {
    /// Whether `a` lies in a Kernel peripheral interval (R16.2).
    pub open spec fn in_kernel_window(&self, a: int) -> bool {
        exists|k: int| 0 <= k < self.kernel_window_count && self.kernel_windows[k].contains(a)
    }

    /// Whether `i` is disjoint from every Kernel peripheral interval.
    pub open spec fn apart_from_kernel_windows(&self, i: &Interval) -> bool {
        forall|k: int| 0 <= k < self.kernel_window_count ==> i.disjoint(&self.kernel_windows[k])
    }

    pub open spec fn partition_ok(&self, p: int) -> bool {
        let pl = self.partitions[p];
        &&& pl.wf()
        &&& pl.code.disjoint(&self.kernel_flash) && pl.code.disjoint(&self.kernel_ram) && pl.code.disjoint(&self.shared_code)
        &&& pl.ram.disjoint(&self.kernel_flash) && pl.ram.disjoint(&self.kernel_ram) && pl.ram.disjoint(&self.shared_code)
        &&& forall|w: int| 0 <= w < pl.window_count ==> pl.windows[w].disjoint(&self.kernel_flash)
                && pl.windows[w].disjoint(&self.kernel_ram) && pl.windows[w].disjoint(&self.shared_code)
        // R16.2: nothing of the Partition overlaps a Kernel peripheral interval.
        &&& self.apart_from_kernel_windows(&pl.code) && self.apart_from_kernel_windows(&pl.ram)
        &&& forall|w: int| 0 <= w < pl.window_count ==> self.apart_from_kernel_windows(&pl.windows[w])
    }

    /// Two Partitions share nothing but the shared code (PR-28, PR-29).
    pub open spec fn pair_ok(&self, p: int, q: int) -> bool {
        let a = self.partitions[p];
        let b = self.partitions[q];
        &&& a.code.disjoint(&b.code) && a.code.disjoint(&b.ram) && a.ram.disjoint(&b.code) && a.ram.disjoint(&b.ram)
        &&& forall|w: int| 0 <= w < a.window_count ==> a.windows[w].disjoint(&b.ram) && a.windows[w].disjoint(&b.code)
        &&& forall|w: int| 0 <= w < b.window_count ==> b.windows[w].disjoint(&a.ram) && b.windows[w].disjoint(&a.code)
        &&& forall|v: int, w: int| 0 <= v < a.window_count && 0 <= w < b.window_count ==> a.windows[v].disjoint(&b.windows[w])
    }

    pub open spec fn wf(&self) -> bool {
        &&& self.shared_code.rules_ok() && self.kernel_flash.rules_ok() && self.kernel_ram.rules_ok()
        &&& self.shared_code.disjoint(&self.kernel_flash) && self.shared_code.disjoint(&self.kernel_ram)
        &&& self.kernel_flash.disjoint(&self.kernel_ram)
        &&& (self.kernel_window_count as int) <= MAX_KERNEL_WINDOWS
        &&& forall|k: int| 0 <= k < self.kernel_window_count ==> self.kernel_windows[k].rules_ok()
        &&& self.apart_from_kernel_windows(&self.shared_code)
        &&& forall|p: int| 0 <= p < NP ==> self.partition_ok(p)
        &&& forall|p: int, q: int| 0 <= p < NP && 0 <= q < NP && p != q ==> self.pair_ok(p, q)
    }

    /// Executable check of `wf` (boot validation of the layout, R12.3).
    ///
    /// The audit's low finding 10 (2026-12-05): the check is complete as
    /// well as sound. It refuses no well-formed layout, so a refusal at
    /// build time or at boot names a layout that is not well-formed.
    pub const fn validate(&self) -> (ok: bool)
        ensures ok == self.wf(),
    {
        if !(self.shared_code.check_rules() && self.kernel_flash.check_rules() && self.kernel_ram.check_rules()) {
            return false;
        }
        if !(self.shared_code.check_disjoint(&self.kernel_flash) && self.shared_code.check_disjoint(&self.kernel_ram)
            && self.kernel_flash.check_disjoint(&self.kernel_ram))
        {
            return false;
        }
        if !self.validate_kernel_windows() {
            return false;
        }
        // Written with a verdict flag and no `return` inside a loop, so that
        // the Lean translation of this function exists (2026-11-20).
        let mut good = true;
        let mut p: usize = 0;
        while p < NP && good
            invariant p <= NP,
                self.shared_code.rules_ok(), self.kernel_flash.rules_ok(), self.kernel_ram.rules_ok(),
                self.shared_code.disjoint(&self.kernel_flash), self.shared_code.disjoint(&self.kernel_ram),
                self.kernel_flash.disjoint(&self.kernel_ram),
                self.kernel_windows_ok(),
                good ==> forall|i: int| 0 <= i < p ==> self.partition_ok(i),
                good ==> forall|i: int, j: int| 0 <= i < p && 0 <= j < p && i != j ==> self.pair_ok(i, j),
                !good ==> !self.wf(),
            decreases NP - p,
        {
            if !self.validate_partition(p) {
                proof {
                    assert(!self.partition_ok(p as int));
                }
                good = false;
            } else {
                let mut fine = true;
                let mut q: usize = 0;
                while q < p && fine
                    invariant q <= p, p < NP, self.partition_ok(p as int),
                        forall|i: int| 0 <= i < p ==> self.partition_ok(i),
                        forall|i: int, j: int| 0 <= i < p && 0 <= j < p && i != j ==> self.pair_ok(i, j),
                        fine ==> forall|j: int| 0 <= j < q ==> self.pair_ok(p as int, j) && self.pair_ok(j, p as int),
                        !fine ==> !self.wf(),
                    decreases p - q,
                {
                    proof {
                        assert(self.partition_ok(q as int));
                    }
                    if !(self.validate_pair(p, q) && self.validate_pair(q, p)) {
                        proof {
                            assert(!(self.pair_ok(p as int, q as int) && self.pair_ok(q as int, p as int)));
                            assert(0 <= (p as int) < NP && 0 <= (q as int) < NP && p != q);
                            assert(!self.wf());
                        }
                        fine = false;
                    }
                    q = q + 1;
                }
                if !fine {
                    good = false;
                }
            }
            p = p + 1;
        }
        good
    }

    /// The Kernel peripheral intervals' part of `wf` (R16.2).
    pub open spec fn kernel_windows_ok(&self) -> bool {
        &&& (self.kernel_window_count as int) <= MAX_KERNEL_WINDOWS
        &&& forall|k: int| 0 <= k < self.kernel_window_count ==> self.kernel_windows[k].rules_ok()
        &&& self.apart_from_kernel_windows(&self.shared_code)
    }

    const fn validate_kernel_windows(&self) -> (ok: bool)
        requires self.shared_code.rules_ok(),
        ensures ok == self.kernel_windows_ok(),
    {
        let count = self.kernel_window_count as usize;
        if count > MAX_KERNEL_WINDOWS {
            return false;
        }
        // The shared code interval by value: with it read through `self`
        // inside the loop, Aeneas cannot join the two branches (2026-11-20).
        let shared = self.shared_code;
        let mut good = true;
        let mut k: usize = 0;
        while k < count && good
            invariant k <= count, count <= MAX_KERNEL_WINDOWS, count == self.kernel_window_count as int,
                shared == self.shared_code, self.shared_code.rules_ok(),
                good ==> forall|i: int| 0 <= i < k ==> self.kernel_windows[i].rules_ok() && self.shared_code.disjoint(&self.kernel_windows[i]),
                !good ==> !self.kernel_windows_ok(),
            decreases count - k,
        {
            let win = self.kernel_windows[k];
            if !win.check_rules() {
                proof {
                    assert(!self.kernel_windows[k as int].rules_ok());
                }
                good = false;
            } else if !shared.check_disjoint(&win) {
                proof {
                    assert(!self.shared_code.disjoint(&self.kernel_windows[k as int]));
                    assert(!self.apart_from_kernel_windows(&self.shared_code));
                }
                good = false;
            }
            k = k + 1;
        }
        good
    }

    /// Executable check of `apart_from_kernel_windows` (R16.2).
    const fn check_apart(&self, i: &Interval) -> (ok: bool)
        requires self.kernel_windows_ok(), i.size_log2 <= 31,
        ensures ok == self.apart_from_kernel_windows(i),
    {
        let count = self.kernel_window_count as usize;
        let mut good = true;
        let mut k: usize = 0;
        while k < count && good
            invariant k <= count, count == self.kernel_window_count as int, self.kernel_windows_ok(), i.size_log2 <= 31,
                good ==> forall|j: int| 0 <= j < k ==> i.disjoint(&self.kernel_windows[j]),
                !good ==> !self.apart_from_kernel_windows(i),
            decreases count - k,
        {
            let win = self.kernel_windows[k];
            if !i.check_disjoint(&win) {
                proof {
                    assert(!i.disjoint(&self.kernel_windows[k as int]));
                }
                good = false;
            }
            k = k + 1;
        }
        good
    }

    const fn validate_partition(&self, p: usize) -> (ok: bool)
        requires p < NP, self.shared_code.rules_ok(), self.kernel_flash.rules_ok(), self.kernel_ram.rules_ok(),
            self.kernel_windows_ok(),
        ensures ok == self.partition_ok(p as int),
    {
        let pl = self.partitions[p];
        if !(pl.code.check_rules() && pl.ram.check_rules() && pl.ram.size_log2 >= 8) {
            return false;
        }
        let ram_size = pow2_u32(pl.ram.size_log2);
        if !(0 < pl.stack_size && pl.stack_size <= ram_size) {
            return false;
        }
        if (pl.window_count as usize) > MAX_WINDOWS {
            return false;
        }
        if !pl.code.check_disjoint(&pl.ram) {
            return false;
        }
        if !(pl.code.check_disjoint(&self.kernel_flash) && pl.code.check_disjoint(&self.kernel_ram) && pl.code.check_disjoint(&self.shared_code)
            && pl.ram.check_disjoint(&self.kernel_flash) && pl.ram.check_disjoint(&self.kernel_ram) && pl.ram.check_disjoint(&self.shared_code))
        {
            return false;
        }
        // R16.2: the code and RAM against the Kernel peripheral intervals.
        if !(self.check_apart(&pl.code) && self.check_apart(&pl.ram)) {
            return false;
        }
        let count = pl.window_count as usize;
        let mut good = true;
        let mut w: usize = 0;
        while w < count && good
            invariant w <= count, count <= MAX_WINDOWS, count == pl.window_count as int, pl == self.partitions[p as int], p < NP,
                pl.ram.rules_ok(), pl.ram.size_log2 >= 8, pl.code.rules_ok(),
                self.shared_code.rules_ok(), self.kernel_flash.rules_ok(), self.kernel_ram.rules_ok(), self.kernel_windows_ok(),
                good ==> forall|i: int| 0 <= i < w ==> pl.windows[i].rules_ok() && pl.windows[i].disjoint(&pl.ram) && pl.windows[i].disjoint(&pl.code)
                    && !pl.windows[i].contains(pl.ram.base as int - 1)
                    && pl.ram.end() <= pl.windows[i].base as int
                    && pl.windows[i].disjoint(&self.kernel_flash) && pl.windows[i].disjoint(&self.kernel_ram) && pl.windows[i].disjoint(&self.shared_code)
                    && self.apart_from_kernel_windows(&pl.windows[i]),
                good ==> forall|i: int, j: int| 0 <= i < j < w ==> pl.windows[i].disjoint(&pl.windows[j]),
                !good ==> !self.partition_ok(p as int),
            decreases count - w,
        {
            let win = pl.windows[w];
            if !win.check_rules() {
                proof {
                    assert(!pl.windows[w as int].rules_ok());
                    assert(!pl.wf());
                }
                good = false;
            } else {
                // The Partition's own windows are pairwise disjoint (DD-08).
                let mut fine = true;
                let mut u: usize = 0;
                while u < w && fine
                    invariant u <= w, w < count, count <= MAX_WINDOWS, count == pl.window_count as int,
                        win == pl.windows[w as int], win.rules_ok(),
                        forall|i: int| 0 <= i < w ==> pl.windows[i].rules_ok(),
                        fine ==> forall|i: int| 0 <= i < u ==> pl.windows[i].disjoint(&win),
                        !fine ==> exists|i: int| 0 <= i < w && !(#[trigger] pl.windows[i]).disjoint(&win),
                    decreases w - u,
                {
                    let other = pl.windows[u];
                    if !other.check_disjoint(&win) {
                        proof {
                            assert(!pl.windows[u as int].disjoint(&win));
                        }
                        fine = false;
                    }
                    u = u + 1;
                }
                if !fine {
                    proof {
                        let i = choose|i: int| 0 <= i < w && !(#[trigger] pl.windows[i]).disjoint(&win);
                        assert(0 <= i < w < pl.window_count && !pl.windows[i].disjoint(&pl.windows[w as int]));
                        assert(!pl.wf());
                    }
                    good = false;
                } else if !(win.check_disjoint(&pl.ram) && win.check_disjoint(&pl.code) && win.check_disjoint(&self.kernel_flash)
                    && win.check_disjoint(&self.kernel_ram) && win.check_disjoint(&self.shared_code))
                {
                    proof {
                        let x = pl.windows[w as int];
                        assert(!(x.disjoint(&pl.ram) && x.disjoint(&pl.code) && x.disjoint(&self.kernel_flash)
                            && x.disjoint(&self.kernel_ram) && x.disjoint(&self.shared_code)));
                        assert(!self.partition_ok(p as int));
                    }
                    good = false;
                } else if !self.check_apart(&win) {
                    // R16.2: the window against the Kernel peripheral intervals.
                    good = false;
                    proof {
                        assert(!self.apart_from_kernel_windows(&pl.windows[w as int]));
                        assert(!self.partition_ok(p as int));
                    }
                } else {
                    // No window below the stack (R16.5; 2026-12-04: until
                    // then only a window ending exactly at the RAM base was
                    // refused, which kept one address below the stack and
                    // not a frame that reaches further down): with the
                    // window disjoint from RAM, it is below RAM exactly
                    // when it ends at or before the RAM base.
                    let wsize = pow2_u32(win.size_log2) as u64;
                    if (win.base as u64) + wsize <= pl.ram.base as u64 {
                        proof {
                            // The window ends at or before the RAM base, and
                            // the RAM region is not empty: it does not start
                            // at or after the RAM's end.
                            lemma_pow2_pos(pl.ram.size_log2 as nat);
                            lemma_pow2_pos(win.size_log2 as nat);
                            assert(!(pl.ram.end() <= pl.windows[w as int].base as int));
                            assert(!pl.wf());
                        }
                        good = false;
                    } else {
                        proof {
                            assert(!win.contains(pl.ram.base as int - 1));
                            assert(pl.ram.end() <= win.base as int);
                        }
                    }
                }
            }
            w = w + 1;
        }
        good
    }

    const fn validate_pair(&self, p: usize, q: usize) -> (ok: bool)
        requires p < NP, q < NP,
        ensures ok ==> self.pair_ok(p as int, q as int),
            // 2026-12-05: complete for two Partitions that are each in
            // order (the check refuses a size exponent above 31, which
            // `pair_ok` alone does not exclude and `partition_ok` does).
            self.partition_ok(p as int) && self.partition_ok(q as int) ==> ok == self.pair_ok(p as int, q as int),
    {
        let ghost pre = self.partition_ok(p as int) && self.partition_ok(q as int);
        let a = self.partitions[p];
        let b = self.partitions[q];
        if !(a.code.size_log2 <= 31 && a.ram.size_log2 <= 31 && b.code.size_log2 <= 31 && b.ram.size_log2 <= 31) {
            return false;
        }
        if !(a.code.check_disjoint(&b.code) && a.code.check_disjoint(&b.ram) && a.ram.check_disjoint(&b.code) && a.ram.check_disjoint(&b.ram)) {
            return false;
        }
        let ca = a.window_count as usize;
        let cb = b.window_count as usize;
        if ca > MAX_WINDOWS || cb > MAX_WINDOWS {
            return false;
        }
        let mut good = true;
        let mut v: usize = 0;
        while v < ca && good
            invariant v <= ca, ca <= MAX_WINDOWS, cb <= MAX_WINDOWS, ca == a.window_count as int, cb == b.window_count as int,
                a == self.partitions[p as int], b == self.partitions[q as int], p < NP, q < NP,
                a.code.size_log2 <= 31, a.ram.size_log2 <= 31, b.code.size_log2 <= 31, b.ram.size_log2 <= 31,
                a.code.disjoint(&b.code), a.code.disjoint(&b.ram), a.ram.disjoint(&b.code), a.ram.disjoint(&b.ram),
                good ==> forall|i: int| 0 <= i < v ==> a.windows[i].disjoint(&b.ram) && a.windows[i].disjoint(&b.code)
                    && forall|j: int| 0 <= j < cb ==> a.windows[i].disjoint(&b.windows[j]),
                pre == (self.partition_ok(p as int) && self.partition_ok(q as int)),
                !good && pre ==> !self.pair_ok(p as int, q as int),
            decreases ca - v,
        {
            let win = a.windows[v];
            if win.size_log2 > 31 {
                proof {
                    if pre {
                        assert(a.windows[v as int].rules_ok());
                    }
                }
                good = false;
            } else if !(win.check_disjoint(&b.ram) && win.check_disjoint(&b.code)) {
                proof {
                    assert(!(a.windows[v as int].disjoint(&b.ram) && a.windows[v as int].disjoint(&b.code)));
                    assert(!self.pair_ok(p as int, q as int));
                }
                good = false;
            } else {
                let mut fine = true;
                let mut j: usize = 0;
                while j < cb && fine
                    invariant j <= cb, cb <= MAX_WINDOWS, cb == b.window_count as int, b == self.partitions[q as int], q < NP,
                        win == a.windows[v as int], win.size_log2 <= 31,
                        fine ==> forall|k: int| 0 <= k < j ==> win.disjoint(&b.windows[k]),
                        pre == (self.partition_ok(p as int) && self.partition_ok(q as int)),
                        !fine && pre ==> exists|k: int| 0 <= k < cb && !win.disjoint(&(#[trigger] b.windows[k])),
                    decreases cb - j,
                {
                    let other = b.windows[j];
                    if other.size_log2 > 31 {
                        proof {
                            if pre {
                                assert(b.windows[j as int].rules_ok());
                            }
                        }
                        fine = false;
                    } else if !win.check_disjoint(&other) {
                        proof {
                            assert(!win.disjoint(&b.windows[j as int]));
                        }
                        fine = false;
                    }
                    j = j + 1;
                }
                if !fine {
                    proof {
                        if pre {
                            let k = choose|k: int| 0 <= k < cb && !win.disjoint(&(#[trigger] b.windows[k]));
                            assert(0 <= (v as int) < a.window_count && 0 <= k < b.window_count
                                && !a.windows[v as int].disjoint(&b.windows[k]));
                            assert(!self.pair_ok(p as int, q as int));
                        }
                    }
                    good = false;
                }
            }
            v = v + 1;
        }
        // b's windows against a's RAM and code.
        let mut w: usize = 0;
        while w < cb && good
            invariant w <= cb, cb <= MAX_WINDOWS, ca <= MAX_WINDOWS, cb == b.window_count as int, ca == a.window_count as int,
                b == self.partitions[q as int], q < NP,
                a == self.partitions[p as int], p < NP, a.code.size_log2 <= 31, a.ram.size_log2 <= 31,
                a.code.disjoint(&b.code), a.code.disjoint(&b.ram), a.ram.disjoint(&b.code), a.ram.disjoint(&b.ram),
                good ==> forall|i: int| 0 <= i < ca ==> a.windows[i].disjoint(&b.ram) && a.windows[i].disjoint(&b.code)
                    && forall|j: int| 0 <= j < cb ==> a.windows[i].disjoint(&b.windows[j]),
                good ==> forall|j: int| 0 <= j < w ==> b.windows[j].disjoint(&a.ram) && b.windows[j].disjoint(&a.code),
                pre == (self.partition_ok(p as int) && self.partition_ok(q as int)),
                !good && pre ==> !self.pair_ok(p as int, q as int),
            decreases cb - w,
        {
            let win = b.windows[w];
            if win.size_log2 > 31 {
                proof {
                    if pre {
                        assert(b.windows[w as int].rules_ok());
                    }
                }
                good = false;
            } else if !(win.check_disjoint(&a.ram) && win.check_disjoint(&a.code)) {
                proof {
                    assert(!(b.windows[w as int].disjoint(&a.ram) && b.windows[w as int].disjoint(&a.code)));
                    assert(!self.pair_ok(p as int, q as int));
                }
                good = false;
            }
            w = w + 1;
        }
        good
    }

    /// Region `i` of Partition `p`'s view: region 0 shared code (R, X),
    /// region 1 its code (R, X), region 2 its RAM (RW, XN), regions 3 to 7
    /// its peripheral windows (RW, or read-only where the layout says so, DD-08;
    /// XN, device), unused regions disabled.
    pub open spec fn region_spec(&self, p: int, i: int) -> Region {
        let pl = self.partitions[p];
        if i == 0 {
            Region { enabled: true, interval: self.shared_code, srd: 0, write: false, xn: false, device: false }
        } else if i == 1 {
            Region { enabled: true, interval: pl.code, srd: pl.code_srd, write: false, xn: false, device: false }
        } else if i == 2 {
            Region { enabled: true, interval: pl.ram, srd: pl.ram_srd, write: true, xn: true, device: false }
        } else if i < 3 + pl.window_count {
            Region { enabled: true, interval: pl.windows[i - 3], srd: 0, write: !pl.windows_ro[i - 3], xn: true, device: true }
        } else {
            Region::disabled_spec()
        }
    }

    /// Whether `v` is the view of Partition `p`.
    pub open spec fn is_view_of(&self, p: int, v: &View) -> bool {
        forall|i: int| 0 <= i < MPU_REGIONS ==> v.regions[i] == self.region_spec(p, i)
    }

    /// Computes the MPU view of Partition `p` (R16.1 to R16.3).
    pub fn view(&self, p: usize) -> (v: View)
        requires p < NP, self.wf(),
        ensures self.is_view_of(p as int, &v),
    {
        let pl = self.partitions[p];
        let disabled = Region::disabled();
        let mut regions = [disabled; MPU_REGIONS];
        proof {
            // The array-fill axiom, applied explicitly (as in `Slots::new`).
            vstd::array::axiom_spec_array_fill_for_copy_type::<Region, MPU_REGIONS>(disabled);
            assert(regions == vstd::array::spec_array_fill_for_copy_type::<Region, MPU_REGIONS>(disabled));
            assert(forall|i: int| 0 <= i < MPU_REGIONS ==> regions[i] == disabled);
        }
        regions[0] = Region { enabled: true, interval: self.shared_code, srd: 0, write: false, xn: false, device: false };
        regions[1] = Region { enabled: true, interval: pl.code, srd: pl.code_srd, write: false, xn: false, device: false };
        regions[2] = Region { enabled: true, interval: pl.ram, srd: pl.ram_srd, write: true, xn: true, device: false };
        proof {
            assert(self.partition_ok(p as int));
        }
        let count = pl.window_count as usize;
        let mut w: usize = 0;
        while w < count
            invariant p < NP, self.wf(), w <= count, count <= MAX_WINDOWS,
                pl == self.partitions[p as int], count == pl.window_count as int,
                forall|i: int| 0 <= i < 3 ==> regions[i] == self.region_spec(p as int, i),
                forall|i: int| 3 <= i < 3 + w ==> regions[i] == self.region_spec(p as int, i),
                forall|i: int| 3 + w <= i < MPU_REGIONS ==> regions[i] == Region::disabled_spec(),
            decreases count - w,
        {
            regions[3 + w] = Region { enabled: true, interval: pl.windows[w], srd: 0, write: !pl.windows_ro[w], xn: true, device: true };
            w = w + 1;
        }
        View { regions }
    }

    /// Property 12 (a): an address granted by Partition `p`'s view lies in
    /// one of `p`'s intervals or the shared code; a writable one lies in its
    /// RAM or a peripheral window; an executable one in its code or the
    /// shared code.
    pub proof fn lemma_view_within_layout(&self, p: int, v: &View, a: int)
        requires self.wf(), 0 <= p < NP, self.is_view_of(p, v),
        ensures
            v.readable(a) ==> self.shared_code.contains(a) || self.partitions[p].code.contains(a)
                || self.partitions[p].ram.contains(a) || self.partitions[p].in_window(a),
            v.writable(a) ==> self.partitions[p].ram.contains(a) || self.partitions[p].in_window(a),
            v.executable(a) ==> self.shared_code.contains(a) || self.partitions[p].code.contains(a),
    {
        let pl = self.partitions[p];
        if v.readable(a) {
            let r = choose|r: int| 0 <= r < MPU_REGIONS && v.regions[r].covers(a);
            assert(v.regions[r] == self.region_spec(p, r));
            if r >= 3 && r < 3 + pl.window_count {
                assert(pl.windows[r - 3].contains(a));
            }
        }
        if v.writable(a) {
            let r = choose|r: int| 0 <= r < MPU_REGIONS && v.regions[r].covers(a) && v.regions[r].write;
            assert(v.regions[r] == self.region_spec(p, r));
            if r >= 3 && r < 3 + pl.window_count {
                assert(pl.windows[r - 3].contains(a));
            }
        }
        if v.executable(a) {
            let r = choose|r: int| 0 <= r < MPU_REGIONS && v.regions[r].covers(a) && !v.regions[r].xn;
            assert(v.regions[r] == self.region_spec(p, r));
        }
    }

    /// Property 12 (b): no address is writable in one Partition's view and
    /// accessible in another's, and no view grants Kernel memory (R16.1,
    /// R16.2, R16.6).
    pub proof fn lemma_views_disjoint(&self, p: int, q: int, vp: &View, vq: &View, a: int)
        requires self.wf(), 0 <= p < NP, 0 <= q < NP, p != q, self.is_view_of(p, vp), self.is_view_of(q, vq),
        ensures
            !(vp.writable(a) && vq.readable(a)),
            !(vp.readable(a) && (self.kernel_flash.contains(a) || self.kernel_ram.contains(a))),
    {
        self.lemma_view_within_layout(p, vp, a);
        self.lemma_view_within_layout(q, vq, a);
        let pl = self.partitions[p];
        let ql = self.partitions[q];
        assert(self.pair_ok(p, q));
        assert(self.partition_ok(p));
        if vp.writable(a) && vq.readable(a) {
            // Where a lies on q's side.
            let in_q_window = ql.in_window(a);
            if in_q_window {
                let w = choose|w: int| 0 <= w < ql.window_count && ql.windows[w].contains(a);
                assert(ql.windows[w].disjoint(&pl.ram));
                if !pl.ram.contains(a) {
                    let v = choose|v: int| 0 <= v < pl.window_count && pl.windows[v].contains(a);
                    assert(pl.windows[v].disjoint(&ql.windows[w]));
                }
            } else {
                // a is in the shared code, q's code, or q's RAM.
                if pl.ram.contains(a) {
                    assert(pl.ram.disjoint(&self.shared_code));
                    assert(pl.ram.disjoint(&ql.code));
                    assert(pl.ram.disjoint(&ql.ram));
                } else {
                    let v = choose|v: int| 0 <= v < pl.window_count && pl.windows[v].contains(a);
                    assert(pl.windows[v].disjoint(&self.shared_code));
                    assert(pl.windows[v].disjoint(&ql.code));
                    assert(pl.windows[v].disjoint(&ql.ram));
                }
            }
            assert(false);
        }
        if vp.readable(a) && (self.kernel_flash.contains(a) || self.kernel_ram.contains(a)) {
            assert(self.shared_code.disjoint(&self.kernel_flash) && self.shared_code.disjoint(&self.kernel_ram));
            assert(pl.code.disjoint(&self.kernel_flash) && pl.code.disjoint(&self.kernel_ram));
            assert(pl.ram.disjoint(&self.kernel_flash) && pl.ram.disjoint(&self.kernel_ram));
            if pl.in_window(a) {
                let w = choose|w: int| 0 <= w < pl.window_count && pl.windows[w].contains(a);
                assert(pl.windows[w].disjoint(&self.kernel_flash) && pl.windows[w].disjoint(&self.kernel_ram));
            }
            assert(false);
        }
    }

    /// Property 12 (d), R16.2: no view grants an address of a Kernel
    /// peripheral interval (the PPB, where the core peripherals PR-22
    /// reserves to the Kernel live, and the Kernel-owned peripherals of the
    /// Target table, PR-29): every interval the view is built from is
    /// disjoint from each of them.
    pub proof fn lemma_view_no_kernel_window(&self, p: int, v: &View, a: int)
        requires self.wf(), 0 <= p < NP, self.is_view_of(p, v),
        ensures !(v.readable(a) && self.in_kernel_window(a)),
    {
        self.lemma_view_within_layout(p, v, a);
        assert(self.partition_ok(p));
        let pl = self.partitions[p];
        if v.readable(a) && self.in_kernel_window(a) {
            let k = choose|k: int| 0 <= k < self.kernel_window_count && self.kernel_windows[k].contains(a);
            assert(self.shared_code.disjoint(&self.kernel_windows[k]));
            assert(pl.code.disjoint(&self.kernel_windows[k]));
            assert(pl.ram.disjoint(&self.kernel_windows[k]));
            if pl.in_window(a) {
                let w = choose|w: int| 0 <= w < pl.window_count && pl.windows[w].contains(a);
                assert(pl.windows[w].disjoint(&self.kernel_windows[k]));
            }
            assert(false);
        }
    }

    /// DD-08, R17.3 (audit finding 1, 2026-11-13): no Partition's view grants
    /// unprivileged write access to an address of a read-only window, the
    /// owner's included. The owner's view maps the window without write
    /// permission and none of its other regions covers the address (its RAM
    /// and its other windows are disjoint from the window); every other
    /// Partition's view does not grant the address at all (`lemma_views_disjoint`
    /// for the readable half is not needed: a writable address of `q` lies in
    /// `q`'s RAM or windows, each disjoint from `p`'s windows). The boot
    /// check `dma_windows_ok` establishes that every EasyDMA register the
    /// Kernel mediates lies in such a window.
    pub proof fn lemma_ro_window_not_writable(&self, p: int, q: int, vq: &View, a: int)
        requires self.wf(), 0 <= p < NP, 0 <= q < NP, self.is_view_of(q, vq), self.partitions[p].in_ro_window(a),
        ensures !vq.writable(a),
    {
        let pl = self.partitions[p];
        let ql = self.partitions[q];
        assert(self.partition_ok(p));
        assert(self.partition_ok(q));
        let w = choose|w: int| 0 <= w < pl.window_count && pl.windows_ro[w] && pl.windows[w].contains(a);
        if vq.writable(a) {
            let r = choose|r: int| 0 <= r < MPU_REGIONS && vq.regions[r].covers(a) && vq.regions[r].write;
            assert(vq.regions[r] == self.region_spec(q, r));
            if r == 2 {
                assert(ql.ram.contains(a));
                if p == q {
                    assert(pl.windows[w].disjoint(&pl.ram));
                } else {
                    assert(self.pair_ok(p, q));
                    assert(pl.windows[w].disjoint(&ql.ram));
                }
                assert(false);
            } else {
                assert(3 <= r < 3 + ql.window_count);
                assert(ql.windows[r - 3].contains(a));
                assert(!ql.windows_ro[r - 3]);
                if p == q {
                    assert(r - 3 != w);
                    if r - 3 < w {
                        assert(pl.windows[r - 3].disjoint(&pl.windows[w]));
                    } else {
                        assert(pl.windows[w].disjoint(&pl.windows[r - 3]));
                    }
                } else {
                    assert(self.pair_ok(p, q));
                    assert(pl.windows[w].disjoint(&ql.windows[r - 3]));
                }
                assert(false);
            }
        }
    }

    /// Property 12 (c), R16.5: the word below a Partition's stack is granted
    /// to no writable region of its view, so a stack overflow faults before
    /// it modifies memory outside the stack region.
    /// R16.5 (2026-12-04): no address below a Partition's RAM region, and
    /// so below its stack, is writable in its view: a frame that overflows
    /// the stack faults wherever below the region it writes, not only at
    /// the address next to it.
    pub proof fn lemma_below_stack_faults(&self, p: int, v: &View, a: int)
        requires self.wf(), 0 <= p < NP, self.is_view_of(p, v), a < self.partitions[p].ram.base,
        ensures !v.writable(a),
    {
        self.lemma_view_within_layout(p, v, a);
        assert(self.partition_ok(p));
        if v.writable(a) {
            assert(!self.partitions[p].ram.contains(a));
            let w = choose|w: int| 0 <= w < self.partitions[p].window_count && self.partitions[p].windows[w].contains(a);
            assert(self.partitions[p].ram.end() <= self.partitions[p].windows[w].base as int);
            assert(false);
        }
    }

    pub proof fn lemma_stack_overflow_faults(&self, p: int, v: &View)
        requires self.wf(), 0 <= p < NP, self.is_view_of(p, v),
        ensures !v.writable(self.partitions[p].ram.base as int - 1),
    {
        let a = self.partitions[p].ram.base as int - 1;
        self.lemma_view_within_layout(p, v, a);
        assert(self.partition_ok(p));
        if v.writable(a) {
            assert(!self.partitions[p].ram.contains(a));
            let w = choose|w: int| 0 <= w < self.partitions[p].window_count && self.partitions[p].windows[w].contains(a);
            assert(false);
        }
    }
}

} // verus!
