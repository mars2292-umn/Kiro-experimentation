//! The byte images of the Generator, verified (2026-12-15).
//!
//! | Function | Proven |
//! |---|---|
//! | `tables_bytes` | the bytes are `tables_image(g)`: the three counts, every Task, every Resource, the access matrix, every Partition, the operating duration, the three slot tables and the slot count, in the order the Kernel hashes |
//! | `ppi_bytes` | the bytes are `ppi_image(g)`: nothing without channels, else the count and every channel |
//! | `config_bytes`, `config_checksum` | the two images one after the other, and the CRC-32 of them |
//! | `tables_checksum` | the CRC-32 of the first alone |
//! | `layout_bytes`, `layout_checksum` | the bytes are `layout_image(g)`, every unused window slot included, and the CRC-32 of them |
//! | `endpoint_bytes` | the bytes are `endpoint_image(g)`, every unused role slot included; `None` exactly when a role names a Task that does not exist |
//! | `stop_work_bytes` | the bytes are the rows' counts, each as 16 bits, the largest value for a count that does not fit |
//!
//! The statements speak of `derive::Generated` itself, so no copy stands
//! between the derived configuration and the bytes; `derive.rs` and
//! `emit.rs` call these functions. The order and the widths are restated
//! from the Config_Checker's `image_v.rs` (`spec_image`,
//! `spec_layout_image`, `spec_endpoint_image`): the two crates share no
//! code (R26.1), so that the two texts say the same is read, and shown by
//! the Config_Checker's runs on linked binaries.
//!
//! A value wider than its field keeps its low bits, as a Rust cast does
//! (the Partition of a Task, the number of slots, an Endpoint's capacity
//! and payload, the counts). The statements say so (`as u8`, `as u16`,
//! `as u32`); that the values fit is `work_v.rs`'s (`lemma_values_fit`).
//!
//! The counts `stop_work_bytes` is given are `work_v.rs`'s (`stop_work`).
//! What stays ordinary Rust: the rendering of the bytes as Rust text.

use vstd::prelude::*;

use crate::decl::MitPolicy;
#[cfg(verus_keep_ghost)]
use crate::derive::GenPpi;
use crate::derive::{GenEndpoint, GenPartition, GenResource, GenTask, Generated, Kind};
#[cfg(verus_keep_ghost)]
use crate::image_v::{crc32_of, level_code, response_code};
use crate::image_v::{crc32, level_of_x, response_of_x};
#[cfg(verus_keep_ghost)]
use crate::layout::Window;
use crate::layout::{PartitionRegions, Region};

verus! {

// ------------------------------------------------------- the encoding --

/// A `u16`, least significant byte first.
pub open spec fn enc_u16(v: u16) -> Seq<u8> {
    seq![(v & 0xff) as u8, (v >> 8) as u8]
}

/// A `u32`, least significant byte first.
pub open spec fn enc_u32(v: u32) -> Seq<u8> {
    seq![(v & 0xff) as u8, ((v >> 8) & 0xff) as u8, ((v >> 16) & 0xff) as u8, ((v >> 24) & 0xff) as u8]
}

/// A `u64`: its low half, then its high half.
pub open spec fn enc_u64(v: u64) -> Seq<u8> {
    enc_u32((v & 0xffff_ffff) as u32) + enc_u32((v >> 32) as u32)
}

pub open spec fn enc_flag(b: bool) -> Seq<u8> {
    seq![if b { 1u8 } else { 0u8 }]
}

/// The first `n` rows, one after the other.
pub open spec fn rows(row: spec_fn(int) -> Seq<u8>, n: int) -> Seq<u8>
    decreases n,
{
    if n <= 0 { Seq::empty() } else { rows(row, n - 1) + row(n - 1) }
}

/// The low bits of a value wider than its field.
fn low_8(v: usize) -> (r: u8)
    ensures r == v as u8,
{
    let w = v as u64;
    assert(w & 0xff <= 0xff && (w & 0xff) as u8 == w as u8) by (bit_vector);
    (w & 0xff) as u8
}

fn low_16(v: usize) -> (r: u16)
    ensures r == v as u16,
{
    let w = v as u64;
    assert(w & 0xffff <= 0xffff && (w & 0xffff) as u16 == w as u16) by (bit_vector);
    (w & 0xffff) as u16
}

fn low_32(v: usize) -> (r: u32)
    ensures r == v as u32,
{
    let w = v as u64;
    assert(w & 0xffff_ffff <= 0xffff_ffff && (w & 0xffff_ffff) as u32 == w as u32) by (bit_vector);
    (w & 0xffff_ffff) as u32
}

fn put_u8(out: &mut Vec<u8>, v: u8)
    ensures final(out)@ == old(out)@ + seq![v],
{
    out.push(v);
    assert(out@ =~= old(out)@ + seq![v]);
}

fn put_flag(out: &mut Vec<u8>, b: bool)
    ensures final(out)@ == old(out)@ + enc_flag(b),
{
    put_u8(out, if b { 1 } else { 0 });
}

fn put_u16(out: &mut Vec<u8>, v: u16)
    ensures final(out)@ == old(out)@ + enc_u16(v),
{
    assert(v >> 8 <= 0xff) by (bit_vector);
    assert(v & 0xff <= 0xff) by (bit_vector);
    out.push((v & 0xff) as u8);
    out.push((v >> 8) as u8);
    assert(out@ =~= old(out)@ + enc_u16(v));
}

fn put_u32(out: &mut Vec<u8>, v: u32)
    ensures final(out)@ == old(out)@ + enc_u32(v),
{
    assert(v & 0xff <= 0xff && (v >> 8) & 0xff <= 0xff && (v >> 16) & 0xff <= 0xff && (v >> 24) & 0xff <= 0xff) by (bit_vector);
    out.push((v & 0xff) as u8);
    out.push(((v >> 8) & 0xff) as u8);
    out.push(((v >> 16) & 0xff) as u8);
    out.push(((v >> 24) & 0xff) as u8);
    assert(out@ =~= old(out)@ + enc_u32(v));
}

fn put_u64(out: &mut Vec<u8>, v: u64)
    ensures final(out)@ == old(out)@ + enc_u64(v),
{
    assert(v & 0xffff_ffff <= 0xffff_ffff && v >> 32 <= 0xffff_ffff) by (bit_vector);
    put_u32(out, (v & 0xffff_ffff) as u32);
    put_u32(out, (v >> 32) as u32);
    assert(out@ =~= old(out)@ + enc_u64(v));
}

// --------------------------------------------------------- the tables --

pub open spec fn kind_code(k: Kind) -> u8 {
    match k {
        Kind::Periodic => 0,
        Kind::Sporadic => 1,
    }
}

pub open spec fn mit_code(p: MitPolicy) -> u8 {
    match p {
        MitPolicy::Defer => 0,
        MitPolicy::Discard => 1,
    }
}

pub open spec fn enc_task(t: GenTask) -> Seq<u8> {
    seq![t.priority] + seq![t.partition as u8] + seq![kind_code(t.kind)] + enc_u64(t.offset_ticks) + enc_u64(t.period_ticks) + enc_u64(t.deadline_ticks)
        + enc_u32(t.budget_cycles) + seq![mit_code(t.mit_policy)] + enc_flag(t.fpu)
}

pub open spec fn enc_resource(r: GenResource) -> Seq<u8> {
    seq![r.ceiling] + seq![r.partition as u8]
}

/// One byte per Resource: whether the Task accesses it.
pub open spec fn enc_access(t: GenTask, resources: int) -> Seq<u8> {
    rows(|r: int| enc_flag(t.resources@.contains(r as usize)), resources)
}

pub open spec fn enc_partition(p: GenPartition) -> Seq<u8> {
    seq![level_code(p.level)] + seq![response_code(p.fault)] + seq![response_code(p.overrun)] + seq![response_code(p.deadline_miss)] + enc_u32(p.mit_threshold)
}

pub open spec fn task_rows(g: Generated, n: int) -> Seq<u8> {
    rows(|i: int| enc_task(g.tasks@[i]), n)
}

pub open spec fn resource_rows(g: Generated, n: int) -> Seq<u8> {
    rows(|i: int| enc_resource(g.resources@[i]), n)
}

pub open spec fn access_rows(g: Generated, n: int) -> Seq<u8> {
    rows(|i: int| enc_access(g.tasks@[i], g.resources@.len() as int), n)
}

pub open spec fn partition_rows(g: Generated, n: int) -> Seq<u8> {
    rows(|i: int| enc_partition(g.partitions@[i]), n)
}

pub open spec fn release_rows(g: Generated, n: int) -> Seq<u8> {
    rows(|i: int| seq![g.tasks@[i].slot_release], n)
}

pub open spec fn deadline_rows(g: Generated, n: int) -> Seq<u8> {
    rows(|i: int| seq![g.tasks@[i].slot_deadline], n)
}

pub open spec fn budget_rows(g: Generated, n: int) -> Seq<u8> {
    rows(|i: int| seq![g.tasks@[i].slot_budget], n)
}

/// The image of the tables the Kernel holds: what
/// `rsk_kernel::arch::bound::config_crc` hashes at boot and the
/// Config_Checker's `spec_image` describes.
pub open spec fn tables_image(g: Generated) -> Seq<u8> {
    enc_u32(g.tasks@.len() as u32) + enc_u32(g.resources@.len() as u32) + enc_u32(g.partitions@.len() as u32)
        + task_rows(g, g.tasks@.len() as int) + resource_rows(g, g.resources@.len() as int) + access_rows(g, g.tasks@.len() as int)
        + partition_rows(g, g.partitions@.len() as int) + enc_u64(g.operating_duration_ticks)
        + release_rows(g, g.tasks@.len() as int) + deadline_rows(g, g.tasks@.len() as int) + budget_rows(g, g.tasks@.len() as int)
        + seq![g.slot_count as u8]
}

fn put_task(out: &mut Vec<u8>, t: &GenTask)
    ensures final(out)@ == old(out)@ + enc_task(*t),
{
    put_u8(out, t.priority);
    put_u8(out, low_8(t.partition));
    put_u8(out, match t.kind { Kind::Periodic => 0, Kind::Sporadic => 1 });
    put_u64(out, t.offset_ticks);
    put_u64(out, t.period_ticks);
    put_u64(out, t.deadline_ticks);
    put_u32(out, t.budget_cycles);
    put_u8(out, match t.mit_policy { MitPolicy::Defer => 0, MitPolicy::Discard => 1 });
    put_flag(out, t.fpu);
    assert(out@ =~= old(out)@ + enc_task(*t));
}

fn put_resource(out: &mut Vec<u8>, r: &GenResource)
    ensures final(out)@ == old(out)@ + enc_resource(*r),
{
    put_u8(out, r.ceiling);
    put_u8(out, low_8(r.partition));
    assert(out@ =~= old(out)@ + enc_resource(*r));
}

fn listed(v: &Vec<usize>, r: usize) -> (b: bool)
    ensures b == v@.contains(r),
{
    let mut i: usize = 0;
    while i < v.len()
        invariant i <= v@.len(), forall|j: int| 0 <= j < i ==> v@[j] != r,
        decreases v@.len() - i,
    {
        if v[i] == r {
            assert(v@[i as int] == r);
            return true;
        }
        i += 1;
    }
    false
}

fn put_access(out: &mut Vec<u8>, t: &GenTask, resources: usize)
    ensures final(out)@ == old(out)@ + enc_access(*t, resources as int),
{
    let ghost row = |r: int| enc_flag(t.resources@.contains(r as usize));
    let mut r: usize = 0;
    assert(out@ =~= old(out)@ + rows(row, 0));
    while r < resources
        invariant r <= resources, row == (|r: int| enc_flag(t.resources@.contains(r as usize))), out@ == old(out)@ + rows(row, r as int),
        decreases resources - r,
    {
        let ghost before = out@;
        put_flag(out, listed(&t.resources, r));
        assert(rows(row, r + 1) == rows(row, r as int) + row(r as int));
        assert(out@ =~= old(out)@ + rows(row, r + 1));
        r += 1;
    }
}

fn put_partition(out: &mut Vec<u8>, p: &GenPartition)
    ensures final(out)@ == old(out)@ + enc_partition(*p),
{
    put_u8(out, level_of_x(&p.level));
    put_u8(out, response_of_x(&p.fault));
    put_u8(out, response_of_x(&p.overrun));
    put_u8(out, response_of_x(&p.deadline_miss));
    put_u32(out, p.mit_threshold);
    assert(out@ =~= old(out)@ + enc_partition(*p));
}

/// **The image of the tables is `tables_image`.**
pub fn tables_bytes(g: &Generated) -> (out: Vec<u8>)
    ensures out@ == tables_image(*g),
{
    let mut out: Vec<u8> = Vec::new();
    let nt = g.tasks.len();
    let nr = g.resources.len();
    let np = g.partitions.len();
    put_u32(&mut out, low_32(nt));
    put_u32(&mut out, low_32(nr));
    put_u32(&mut out, low_32(np));
    let ghost base = enc_u32(nt as u32) + enc_u32(nr as u32) + enc_u32(np as u32);
    assert(out@ =~= base + task_rows(*g, 0));
    let mut i: usize = 0;
    while i < nt
        invariant i <= nt, nt == g.tasks@.len(), out@ == base + task_rows(*g, i as int),
        decreases nt - i,
    {
        put_task(&mut out, &g.tasks[i]);
        assert(out@ =~= base + task_rows(*g, i + 1));
        i += 1;
    }
    let ghost base = out@;
    assert(out@ =~= base + resource_rows(*g, 0));
    i = 0;
    while i < nr
        invariant i <= nr, nr == g.resources@.len(), out@ == base + resource_rows(*g, i as int),
        decreases nr - i,
    {
        put_resource(&mut out, &g.resources[i]);
        assert(out@ =~= base + resource_rows(*g, i + 1));
        i += 1;
    }
    let ghost base = out@;
    assert(out@ =~= base + access_rows(*g, 0));
    i = 0;
    while i < nt
        invariant i <= nt, nt == g.tasks@.len(), nr == g.resources@.len(), out@ == base + access_rows(*g, i as int),
        decreases nt - i,
    {
        put_access(&mut out, &g.tasks[i], nr);
        assert(out@ =~= base + access_rows(*g, i + 1));
        i += 1;
    }
    let ghost base = out@;
    assert(out@ =~= base + partition_rows(*g, 0));
    i = 0;
    while i < np
        invariant i <= np, np == g.partitions@.len(), out@ == base + partition_rows(*g, i as int),
        decreases np - i,
    {
        put_partition(&mut out, &g.partitions[i]);
        assert(out@ =~= base + partition_rows(*g, i + 1));
        i += 1;
    }
    put_u64(&mut out, g.operating_duration_ticks);
    let ghost base = out@;
    assert(out@ =~= base + release_rows(*g, 0));
    i = 0;
    while i < nt
        invariant i <= nt, nt == g.tasks@.len(), out@ == base + release_rows(*g, i as int),
        decreases nt - i,
    {
        put_u8(&mut out, g.tasks[i].slot_release);
        assert(out@ =~= base + release_rows(*g, i + 1));
        i += 1;
    }
    let ghost base = out@;
    assert(out@ =~= base + deadline_rows(*g, 0));
    i = 0;
    while i < nt
        invariant i <= nt, nt == g.tasks@.len(), out@ == base + deadline_rows(*g, i as int),
        decreases nt - i,
    {
        put_u8(&mut out, g.tasks[i].slot_deadline);
        assert(out@ =~= base + deadline_rows(*g, i + 1));
        i += 1;
    }
    let ghost base = out@;
    assert(out@ =~= base + budget_rows(*g, 0));
    i = 0;
    while i < nt
        invariant i <= nt, nt == g.tasks@.len(), out@ == base + budget_rows(*g, i as int),
        decreases nt - i,
    {
        put_u8(&mut out, g.tasks[i].slot_budget);
        assert(out@ =~= base + budget_rows(*g, i + 1));
        i += 1;
    }
    put_u8(&mut out, low_8(g.slot_count));
    out
}

// ------------------------------------------------------- the channels --

/// The address of a channel's fork, 0 for none.
pub open spec fn fork_address(c: GenPpi) -> u32 {
    match c.fork {
        Some(f) => f.address,
        None => 0,
    }
}

pub open spec fn enc_channel(c: GenPpi) -> Seq<u8> {
    seq![c.channel] + enc_u32(c.event.address) + enc_u32(c.task.address) + enc_u32(fork_address(c))
}

pub open spec fn channel_rows(g: Generated, n: int) -> Seq<u8> {
    rows(|i: int| enc_channel(g.ppi@[i]), n)
}

/// The image of the fixed PPI channels (docs/pacemaker PM33.4): the bytes
/// `rsk_kernel::arch::cm4::ppi::ppi_image` describes when every channel's
/// number is its index.
pub open spec fn ppi_image(g: Generated) -> Seq<u8> {
    if g.ppi@.len() == 0 { Seq::empty() } else { seq![g.ppi@.len() as u8] + channel_rows(g, g.ppi@.len() as int) }
}

/// **The image of the channels is `ppi_image`.**
pub fn ppi_bytes(g: &Generated) -> (out: Vec<u8>)
    ensures out@ == ppi_image(*g),
{
    let mut out: Vec<u8> = Vec::new();
    let n = g.ppi.len();
    if n == 0 {
        assert(out@ =~= ppi_image(*g));
        return out;
    }
    put_u8(&mut out, low_8(n));
    let ghost base = seq![n as u8];
    assert(out@ =~= base + channel_rows(*g, 0));
    let mut i: usize = 0;
    while i < n
        invariant i <= n, n == g.ppi@.len(), out@ == base + channel_rows(*g, i as int),
        decreases n - i,
    {
        let c = &g.ppi[i];
        put_u8(&mut out, c.channel);
        put_u32(&mut out, c.event.address);
        put_u32(&mut out, c.task.address);
        put_u32(&mut out, match &c.fork { Some(f) => f.address, None => 0 });
        assert(out@ =~= base + channel_rows(*g, i + 1));
        i += 1;
    }
    out
}

/// The image the configuration checksum covers (R24.1, R12.3).
pub open spec fn config_image(g: Generated) -> Seq<u8> {
    tables_image(g) + ppi_image(g)
}

pub fn config_bytes(g: &Generated) -> (out: Vec<u8>)
    ensures out@ == config_image(*g),
{
    let mut out = tables_bytes(g);
    let mut tail = ppi_bytes(g);
    out.append(&mut tail);
    out
}

/// **The configuration checksum is the CRC-32 of `config_image`.**
pub fn config_checksum(g: &Generated) -> (c: u32)
    ensures c == crc32_of(config_image(*g)),
{
    let bytes = config_bytes(g);
    crc32(bytes.as_slice())
}

/// **The tables' checksum is the CRC-32 of `tables_image`**: what the
/// Kernel's boot check compares with (R12.3).
pub fn tables_checksum(g: &Generated) -> (c: u32)
    ensures c == crc32_of(tables_image(*g)),
{
    let bytes = tables_bytes(g);
    crc32(bytes.as_slice())
}

// --------------------------------------------------------- the layout --

/// `layout::MAX_WINDOWS` and `layout::MAX_KERNEL_WINDOWS`.
pub const WINDOWS: usize = 5;
pub const KERNEL_WINDOWS: usize = 8;

pub open spec fn enc_region(r: Region) -> Seq<u8> {
    enc_u32(r.base) + seq![r.size_log2] + seq![r.srd]
}

/// Slot `k` of the Kernel's windows: the window, or base 0 and size 2^5.
pub open spec fn enc_kernel_window(w: Seq<Window>, k: int) -> Seq<u8> {
    if k < w.len() { enc_u32(w[k].base) + seq![w[k].size_log2] } else { enc_u32(0) + seq![5u8] }
}

/// Slot `k` of a Partition's windows: the window and whether it is
/// read-only (DD-08), or base 0, size 2^5, not read-only.
pub open spec fn enc_window(w: Seq<Window>, k: int) -> Seq<u8> {
    if k < w.len() { enc_u32(w[k].base) + seq![w[k].size_log2] + enc_flag(w[k].read_only) } else { enc_u32(0) + seq![5u8] + enc_flag(false) }
}

pub open spec fn kernel_window_rows(w: Seq<Window>, n: int) -> Seq<u8> {
    rows(|k: int| enc_kernel_window(w, k), n)
}

pub open spec fn window_rows(w: Seq<Window>, n: int) -> Seq<u8> {
    rows(|k: int| enc_window(w, k), n)
}

pub open spec fn enc_regions(p: PartitionRegions) -> Seq<u8> {
    enc_region(p.code) + enc_region(p.ram) + enc_u32(p.stack) + seq![p.windows@.len() as u8] + window_rows(p.windows@, WINDOWS as int)
}

pub open spec fn regions_rows(g: Generated, n: int) -> Seq<u8> {
    rows(|i: int| enc_regions(g.plan.partitions@[i]), n)
}

/// The `LAYOUT` image: the Config_Checker's `spec_layout_image`.
pub open spec fn layout_image(g: Generated) -> Seq<u8> {
    enc_region(g.plan.kernel_flash) + enc_region(g.plan.shared_code) + enc_region(g.plan.kernel_ram) + seq![g.plan.kernel_windows@.len() as u8]
        + kernel_window_rows(g.plan.kernel_windows@, KERNEL_WINDOWS as int) + enc_u32(g.plan.partitions@.len() as u32)
        + regions_rows(g, g.plan.partitions@.len() as int)
}

fn put_region(out: &mut Vec<u8>, r: &Region)
    ensures final(out)@ == old(out)@ + enc_region(*r),
{
    put_u32(out, r.base);
    put_u8(out, r.size_log2);
    put_u8(out, r.srd);
    assert(out@ =~= old(out)@ + enc_region(*r));
}

fn put_regions(out: &mut Vec<u8>, p: &PartitionRegions)
    ensures final(out)@ == old(out)@ + enc_regions(*p),
{
    put_region(out, &p.code);
    put_region(out, &p.ram);
    put_u32(out, p.stack);
    let n = p.windows.len();
    put_u8(out, low_8(n));
    let ghost base = out@;
    assert(out@ =~= base + window_rows(p.windows@, 0));
    let mut k: usize = 0;
    while k < WINDOWS
        invariant k <= WINDOWS, n == p.windows@.len(), out@ == base + window_rows(p.windows@, k as int),
        decreases WINDOWS - k,
    {
        if k < n {
            put_u32(out, p.windows[k].base);
            put_u8(out, p.windows[k].size_log2);
            put_flag(out, p.windows[k].read_only);
        } else {
            put_u32(out, 0);
            put_u8(out, 5);
            put_flag(out, false);
        }
        assert(out@ =~= base + window_rows(p.windows@, k + 1));
        k += 1;
    }
    assert(out@ =~= old(out)@ + enc_regions(*p));
}

/// **The image of the layout is `layout_image`.**
pub fn layout_bytes(g: &Generated) -> (out: Vec<u8>)
    ensures out@ == layout_image(*g),
{
    let mut out: Vec<u8> = Vec::new();
    put_region(&mut out, &g.plan.kernel_flash);
    put_region(&mut out, &g.plan.shared_code);
    put_region(&mut out, &g.plan.kernel_ram);
    let n = g.plan.kernel_windows.len();
    put_u8(&mut out, low_8(n));
    let ghost base = enc_region(g.plan.kernel_flash) + enc_region(g.plan.shared_code) + enc_region(g.plan.kernel_ram) + seq![n as u8];
    assert(out@ =~= base + kernel_window_rows(g.plan.kernel_windows@, 0));
    let mut k: usize = 0;
    while k < KERNEL_WINDOWS
        invariant k <= KERNEL_WINDOWS, n == g.plan.kernel_windows@.len(), out@ == base + kernel_window_rows(g.plan.kernel_windows@, k as int),
        decreases KERNEL_WINDOWS - k,
    {
        if k < n {
            put_u32(&mut out, g.plan.kernel_windows[k].base);
            put_u8(&mut out, g.plan.kernel_windows[k].size_log2);
        } else {
            put_u32(&mut out, 0);
            put_u8(&mut out, 5);
        }
        assert(out@ =~= base + kernel_window_rows(g.plan.kernel_windows@, k + 1));
        k += 1;
    }
    let np = g.plan.partitions.len();
    put_u32(&mut out, low_32(np));
    let ghost base = out@;
    assert(out@ =~= base + regions_rows(*g, 0));
    let mut i: usize = 0;
    while i < np
        invariant i <= np, np == g.plan.partitions@.len(), out@ == base + regions_rows(*g, i as int),
        decreases np - i,
    {
        put_regions(&mut out, &g.plan.partitions[i]);
        assert(out@ =~= base + regions_rows(*g, i + 1));
        i += 1;
    }
    out
}

/// **The layout's checksum is the CRC-32 of `layout_image`.**
pub fn layout_checksum(g: &Generated) -> (c: u32)
    ensures c == crc32_of(layout_image(*g)),
{
    let bytes = layout_bytes(g);
    crc32(bytes.as_slice())
}

// ------------------------------------------------------ the Endpoints --

/// `validate::MAX_ROLES`.
pub const ROLES: usize = 4;

/// Role slot `r`: the Task of the role, 0xFF beyond the roles.
pub open spec fn role_task(e: GenEndpoint, r: int) -> u8 {
    if r < e.roles@.len() { e.roles@[r].1 as u8 } else { 0xFF }
}

/// Role slot `r`: the Partition of the role's Task, 0xFF beyond the roles.
pub open spec fn role_partition(g: Generated, e: GenEndpoint, r: int) -> u8 {
    if r < e.roles@.len() { g.tasks@[e.roles@[r].1 as int].partition as u8 } else { 0xFF }
}

pub open spec fn role_release(e: GenEndpoint, r: int) -> bool {
    r < e.release@.len() && e.release@[r]
}

/// R42.4: whether the Kernel accepts a rejection report of role `r`
/// against role `f`.
pub open spec fn role_validates(e: GenEndpoint, r: int, f: int) -> bool {
    r < e.validates@.len() && f < e.validates@[r]@.len() && e.validates@[r]@[f]
}

pub open spec fn validates_row(e: GenEndpoint, r: int, n: int) -> Seq<u8> {
    rows(|f: int| enc_flag(role_validates(e, r, f)), n)
}

pub open spec fn enc_endpoint(g: Generated, e: GenEndpoint) -> Seq<u8> {
    seq![e.capacity as u8] + enc_u16(e.payload as u16) + seq![e.roles@.len() as u8]
        + rows(|r: int| seq![role_task(e, r)], ROLES as int) + rows(|r: int| seq![role_partition(g, e, r)], ROLES as int)
        + rows(|r: int| enc_flag(role_release(e, r)), ROLES as int) + enc_u32(e.storage)
        + rows(|r: int| validates_row(e, r, ROLES as int), ROLES as int)
}

pub open spec fn endpoint_rows(g: Generated, n: int) -> Seq<u8> {
    rows(|i: int| enc_endpoint(g, g.endpoints@[i]), n)
}

/// The Endpoint image: the Config_Checker's `spec_endpoint_image`.
pub open spec fn endpoint_image(g: Generated) -> Seq<u8> {
    enc_u32(g.endpoints@.len() as u32) + endpoint_rows(g, g.endpoints@.len() as int) + enc_u32(g.endpoint_storage_bytes)
}

/// Every role within the table's slots is a declared Task.
pub open spec fn roles_exist(g: Generated, e: GenEndpoint) -> bool {
    forall|r: int| 0 <= r < e.roles@.len() && r < ROLES ==> (#[trigger] e.roles@[r]).1 < g.tasks@.len()
}

fn put_endpoint(out: &mut Vec<u8>, g: &Generated, e: &GenEndpoint) -> (ok: bool)
    ensures ok == roles_exist(*g, *e), ok ==> final(out)@ == old(out)@ + enc_endpoint(*g, *e),
{
    let n = e.roles.len();
    let mut r: usize = 0;
    while r < ROLES && r < n
        invariant r <= ROLES, r <= n, n == e.roles@.len(), forall|j: int| 0 <= j < r ==> (#[trigger] e.roles@[j]).1 < g.tasks@.len(),
        decreases ROLES - r,
    {
        if e.roles[r].1 >= g.tasks.len() {
            assert(!(e.roles@[r as int].1 < g.tasks@.len()));
            return false;
        }
        r += 1;
    }
    assert(roles_exist(*g, *e));
    put_u8(out, low_8(e.capacity as usize));
    put_u16(out, low_16(e.payload as usize));
    put_u8(out, low_8(n));
    let ghost start = out@;
    let ghost f1 = |r: int| seq![role_task(*e, r)];
    assert(out@ =~= start + rows(f1, 0));
    r = 0;
    while r < ROLES
        invariant r <= ROLES, n == e.roles@.len(), f1 == (|r: int| seq![role_task(*e, r)]), out@ == start + rows(f1, r as int),
        decreases ROLES - r,
    {
        put_u8(out, if r < n { low_8(e.roles[r].1) } else { 0xFF });
        assert(rows(f1, r + 1) == rows(f1, r as int) + f1(r as int));
        assert(out@ =~= start + rows(f1, r + 1));
        r += 1;
    }
    let ghost s2 = out@;
    let ghost f2 = |r: int| seq![role_partition(*g, *e, r)];
    assert(out@ =~= s2 + rows(f2, 0));
    r = 0;
    while r < ROLES
        invariant r <= ROLES, n == e.roles@.len(), roles_exist(*g, *e), f2 == (|r: int| seq![role_partition(*g, *e, r)]), out@ == s2 + rows(f2, r as int),
        decreases ROLES - r,
    {
        if r < n {
            assert(e.roles@[r as int].1 < g.tasks@.len());
            put_u8(out, low_8(g.tasks[e.roles[r].1].partition));
        } else {
            put_u8(out, 0xFF);
        }
        assert(rows(f2, r + 1) == rows(f2, r as int) + f2(r as int));
        assert(out@ =~= s2 + rows(f2, r + 1));
        r += 1;
    }
    let ghost s3 = out@;
    let ghost f3 = |r: int| enc_flag(role_release(*e, r));
    assert(out@ =~= s3 + rows(f3, 0));
    r = 0;
    while r < ROLES
        invariant r <= ROLES, f3 == (|r: int| enc_flag(role_release(*e, r))), out@ == s3 + rows(f3, r as int),
        decreases ROLES - r,
    {
        put_flag(out, r < e.release.len() && e.release[r]);
        assert(rows(f3, r + 1) == rows(f3, r as int) + f3(r as int));
        assert(out@ =~= s3 + rows(f3, r + 1));
        r += 1;
    }
    put_u32(out, e.storage);
    let ghost s4 = out@;
    let ghost f4 = |r: int| validates_row(*e, r, ROLES as int);
    assert(out@ =~= s4 + rows(f4, 0));
    r = 0;
    while r < ROLES
        invariant r <= ROLES, f4 == (|r: int| validates_row(*e, r, ROLES as int)), out@ == s4 + rows(f4, r as int),
        decreases ROLES - r,
    {
        let ghost s5 = out@;
        let ghost f5 = |f: int| enc_flag(role_validates(*e, r as int, f));
        assert(out@ =~= s5 + rows(f5, 0));
        let mut f: usize = 0;
        while f < ROLES
            invariant f <= ROLES, f5 == (|f: int| enc_flag(role_validates(*e, r as int, f))), out@ == s5 + rows(f5, f as int),
            decreases ROLES - f,
        {
            put_flag(out, r < e.validates.len() && f < e.validates[r].len() && e.validates[r][f]);
            assert(rows(f5, f + 1) == rows(f5, f as int) + f5(f as int));
            assert(out@ =~= s5 + rows(f5, f + 1));
            f += 1;
        }
        assert(rows(f4, r + 1) == rows(f4, r as int) + f4(r as int));
        assert(out@ =~= s4 + rows(f4, r + 1));
        r += 1;
    }
    assert(out@ =~= old(out)@ + enc_endpoint(*g, *e));
    true
}

/// **The image of the Endpoints is `endpoint_image`**; `None` exactly
/// when a role names a Task that does not exist.
pub fn endpoint_bytes(g: &Generated) -> (r: Option<Vec<u8>>)
    ensures
        r is Some <==> forall|i: int| 0 <= i < g.endpoints@.len() ==> roles_exist(*g, #[trigger] g.endpoints@[i]),
        r matches Some(out) ==> out@ == endpoint_image(*g),
{
    let mut out: Vec<u8> = Vec::new();
    let n = g.endpoints.len();
    put_u32(&mut out, low_32(n));
    let ghost base = enc_u32(n as u32);
    assert(out@ =~= base + endpoint_rows(*g, 0));
    let mut i: usize = 0;
    while i < n
        invariant
            i <= n, n == g.endpoints@.len(), out@ == base + endpoint_rows(*g, i as int),
            forall|j: int| 0 <= j < i ==> roles_exist(*g, #[trigger] g.endpoints@[j]),
        decreases n - i,
    {
        if !put_endpoint(&mut out, g, &g.endpoints[i]) {
            assert(!roles_exist(*g, g.endpoints@[i as int]));
            return None;
        }
        assert(out@ =~= base + endpoint_rows(*g, i + 1));
        i += 1;
    }
    put_u32(&mut out, g.endpoint_storage_bytes);
    Some(out)
}

// ------------------------------------------- the stop and restart counts --

/// A count as 16 bits, the largest value when it does not fit.
pub open spec fn count_u16(c: usize) -> u16 {
    if c <= 0xFFFF { c as u16 } else { 0xFFFF }
}

pub open spec fn work_rows(w: Seq<[usize; 4]>, n: int) -> Seq<u8> {
    rows(|i: int| enc_u16(count_u16(w[i]@[0])) + enc_u16(count_u16(w[i]@[1])) + enc_u16(count_u16(w[i]@[2])) + enc_u16(count_u16(w[i]@[3])), n)
}

fn put_count(out: &mut Vec<u8>, c: usize)
    ensures final(out)@ == old(out)@ + enc_u16(count_u16(c)),
{
    put_u16(out, if c <= 0xFFFF { c as u16 } else { 0xFFFF });
}

/// **The image of the stop and restart counts** (R14.10,
/// `RSK_STOP_WORK_IMAGE`): per Partition its four counts.
pub fn stop_work_bytes(w: &Vec<[usize; 4]>) -> (out: Vec<u8>)
    ensures out@ == work_rows(w@, w@.len() as int),
{
    let mut out: Vec<u8> = Vec::new();
    assert(out@ =~= work_rows(w@, 0));
    let mut i: usize = 0;
    while i < w.len()
        invariant i <= w@.len(), out@ == work_rows(w@, i as int),
        decreases w@.len() - i,
    {
        let c = w[i];
        put_count(&mut out, c[0]);
        put_count(&mut out, c[1]);
        put_count(&mut out, c[2]);
        put_count(&mut out, c[3]);
        assert(out@ =~= work_rows(w@, i + 1));
        i += 1;
    }
    out
}

} // verus!

/// The slot counts above are the layout's and the validator's.
const _: () = assert!(WINDOWS == crate::layout::MAX_WINDOWS && KERNEL_WINDOWS == crate::layout::MAX_KERNEL_WINDOWS && ROLES == crate::validate::MAX_ROLES);
