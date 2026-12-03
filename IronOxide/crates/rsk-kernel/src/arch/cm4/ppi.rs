//! Fixed PPI channels (docs/pacemaker Requirement 33; 2026-11-22).
//!
//! The PPI of the nRF52840 is Kernel-owned (DD-08): `boot_core` disables
//! every channel and its checks read the enable register back as zero. An
//! Application may declare fixed channels, each from one event register to
//! one task register with an optional fork, all of peripherals of one
//! Partition (PM33.2, the Generator's rule). The Generator records them in
//! Generated_Config (`System::PPI`) under the configuration checksum, which
//! for a configuration with channels is the CRC-32 of the Kernel's tables
//! continued over the channel table (`System::PPI_CHECKSUM`,
//! `rsk_gen::derive::ppi_bytes`).
//!
//! [`ppi_boot`] is the whole of the Kernel's dealing with them: once, after
//! the boot checks have passed and before the first Task is released, it
//! recomputes that checksum over the tables and the channel table in
//! memory (PM33.4, R12.3) and, only if it is the recorded one, writes each
//! channel's end-point registers and then the enable bits (PM33.3). It
//! takes the register file it writes (`drivers::Regs`), so the contract
//! below is proven against the register file's specification and the same
//! code runs on the memory-mapped registers.
//!
//! The Kernel's boot core (`entry::boot_core`) is not changed by this: a
//! configuration without channels boots exactly as before.
#![forbid(unsafe_code)]

use super::drivers::Regs;
#[cfg(verus_keep_ghost)]
use super::drivers::{with_mem, write_step, RegState};
use crate::arch::bound::Crc32;
#[cfg(verus_keep_ghost)]
use crate::arch::bound::{crc32_of, crc_bytes, le32, lemma_crc_concat, lemma_crc_push};
use vstd::prelude::*;

verus! {

/// PPI.CHENSET (nRF52840 PS 6.19): a written 1 enables its channel.
pub const CHENSET: u32 = 0x4001_F504;
/// PPI.CH[0].EEP; channel `i`'s is 8 bytes further per channel.
pub const CH0_EEP: u32 = 0x4001_F510;
/// PPI.CH[0].TEP.
pub const CH0_TEP: u32 = 0x4001_F514;
/// PPI.FORK[0].TEP; channel `i`'s is 4 bytes further per channel.
pub const FORK0_TEP: u32 = 0x4001_F910;
/// The programmable channels of the nRF52840: CH[0] to CH[19].
pub const MAX_CHANNELS: usize = 20;

/// The address of channel `i`'s event end-point register.
pub open spec fn eep(i: int) -> u32 {
    (CH0_EEP + 8 * i) as u32
}

/// The address of channel `i`'s task end-point register.
pub open spec fn tep(i: int) -> u32 {
    (CH0_TEP + 8 * i) as u32
}

/// The address of channel `i`'s fork task end-point register.
pub open spec fn fork(i: int) -> u32 {
    (FORK0_TEP + 4 * i) as u32
}

/// The enable bits of channels 0 to `n` - 1.
pub open spec fn enable_bits(n: int) -> u32 {
    if n <= 0 {
        0
    } else {
        0xFFFF_FFFFu32 >> ((32 - n) as u32)
    }
}

/// The register file with the first `n` channels of `t` connected: each
/// channel's event, task and fork end-point registers hold the table's
/// row, and nothing else has changed.
pub open spec fn connected(s: RegState, t: Seq<[u32; 3]>, n: int) -> RegState
    decreases n,
{
    if n <= 0 {
        s
    } else {
        with_mem(with_mem(with_mem(connected(s, t, n - 1), eep(n - 1), t[n - 1][0]), tep(n - 1), t[n - 1][1]), fork(n - 1), t[n - 1][2])
    }
}

/// **The Init write (PM33.3).** The register file after it: every channel
/// of the table connected, then the enable bits of exactly those channels
/// written to CHENSET.
pub open spec fn written(s: RegState, t: Seq<[u32; 3]>) -> RegState {
    with_mem(connected(s, t, t.len() as int), CHENSET, enable_bits(t.len() as int))
}

/// A write to a register of the PPI's window keeps the value and touches
/// nothing else: the window is none of the registers `write_step` treats
/// as set or clear registers.
proof fn lemma_ppi_write(s: RegState, a: u32, v: u32)
    requires 0x4001_F000 <= a < 0x4002_0000,
    ensures write_step(s, a, v) == with_mem(s, a, v),
{
}

/// Writes the channels of `table` and enables them.
pub fn ppi_write<R: Regs>(r: &mut R, table: &[[u32; 3]])
    requires table@.len() <= MAX_CHANNELS,
    ensures final(r).st() == written(old(r).st(), table@),
{
    let n = table.len();
    let mut i: usize = 0;
    while i < n
        invariant
            i <= n, n == table@.len(), n <= MAX_CHANNELS,
            r.st() == connected(old(r).st(), table@, i as int),
        decreases n - i,
    {
        let row = table[i];
        let step = i as u32;
        proof {
            lemma_ppi_write(r.st(), eep(i as int), row[0]);
            lemma_ppi_write(with_mem(r.st(), eep(i as int), row[0]), tep(i as int), row[1]);
            lemma_ppi_write(with_mem(with_mem(r.st(), eep(i as int), row[0]), tep(i as int), row[1]), fork(i as int), row[2]);
        }
        r.write(CH0_EEP + 8 * step, row[0]);
        r.write(CH0_TEP + 8 * step, row[1]);
        r.write(FORK0_TEP + 4 * step, row[2]);
        i += 1;
    }
    let bits: u32 = if n == 0 { 0 } else { 0xFFFF_FFFFu32 >> (32 - n as u32) };
    proof {
        lemma_ppi_write(r.st(), CHENSET, bits);
    }
    r.write(CHENSET, bits);
}

/// The image of the first `n` channels of the table: per channel its
/// number as one byte and its three register addresses, each as four
/// bytes, least significant first.
pub open spec fn ppi_rows(t: Seq<[u32; 3]>, n: int) -> Seq<u8>
    decreases n,
{
    if n <= 0 {
        Seq::empty()
    } else {
        ppi_rows(t, n - 1).push((n - 1) as u8) + le32(t[n - 1][0]) + le32(t[n - 1][1]) + le32(t[n - 1][2])
    }
}

/// **The channel table's image** (`rsk_gen::derive::ppi_bytes` for a
/// table with channels): the count as one byte, then every channel.
pub open spec fn ppi_image(t: Seq<[u32; 3]>) -> Seq<u8> {
    seq![t.len() as u8] + ppi_rows(t, t.len() as int)
}

/// **The checksum with channels is the CRC-32 of the tables' bytes
/// followed by the channel table's image** (PM33.4, R12.3): when
/// `tables_sum` is the CRC-32 of `tables`, what `ppi_checksum` returns
/// (its `ensures`) is the CRC-32 of `tables + ppi_image(table)`.
pub proof fn lemma_ppi_checksum_continues(tables: Seq<u8>, t: Seq<[u32; 3]>)
    ensures !crc_bytes(!crc32_of(tables), ppi_image(t)) == crc32_of(tables + ppi_image(t)),
{
    let x = crc_bytes(0xFFFF_FFFFu32, tables);
    assert(!!x == x) by (bit_vector);
    lemma_crc_concat(0xFFFF_FFFFu32, tables, ppi_image(t));
}

/// The configuration checksum of a configuration with channels: the CRC-32
/// of the Kernel's tables (`tables_sum`, finished) continued over the
/// channel table's image, which is the count as one byte and then per
/// channel its number as one byte and its three register addresses, each
/// as four bytes, least significant first (`rsk_gen::derive::ppi_bytes`).
/// Proven since 2026-12-02: the result is the complement of the CRC
/// register run from the complement of `tables_sum` over `ppi_image`, every
/// byte once and in order (`lemma_ppi_checksum_continues` reads it as the
/// CRC-32 of the whole image).
pub fn ppi_checksum(tables_sum: u32, table: &[[u32; 3]]) -> (sum: u32)
    requires table@.len() <= MAX_CHANNELS,
    ensures sum == !crc_bytes(!tables_sum, ppi_image(table@)),
{
    let n = table.len();
    // A finished CRC-32 is the complement of the running value.
    let mut c = Crc32(!tables_sum).byte(n as u8);
    let ghost start: u32 = !tables_sum;
    let ghost mut img: Seq<u8> = seq![n as u8];
    proof {
        assert(crc_bytes(start, Seq::<u8>::empty()) == start);
        lemma_crc_push(start, Seq::<u8>::empty(), n as u8);
        assert(img =~= Seq::<u8>::empty().push(n as u8));
    }
    let mut i: usize = 0;
    while i < n
        invariant
            i <= n, n == table@.len(), n <= MAX_CHANNELS,
            c.0 == crc_bytes(start, img),
            img == seq![n as u8] + ppi_rows(table@, i as int),
        decreases n - i,
    {
        let row = table[i];
        c = c.byte(i as u8).u32(row[0]).u32(row[1]).u32(row[2]);
        proof {
            let a1 = img.push(i as u8);
            let a2 = a1 + le32(row[0]);
            let a3 = a2 + le32(row[1]);
            let a4 = a3 + le32(row[2]);
            lemma_crc_push(start, img, i as u8);
            lemma_crc_concat(start, a1, le32(row[0]));
            lemma_crc_concat(start, a2, le32(row[1]));
            lemma_crc_concat(start, a3, le32(row[2]));
            assert(a4 =~= seq![n as u8] + ppi_rows(table@, i as int + 1));
            img = a4;
        }
        i += 1;
    }
    c.finish()
}

/// **The whole of the Kernel's use of the PPI after the boot checks.**
/// With no channel declared, nothing is read or written. Otherwise the
/// table is written exactly when it has no more rows than the PPI has
/// channels and the checksum over the Kernel's tables and the table is the
/// recorded one; if not, no register is written and the answer is no (the
/// caller records a failed boot check and enters the safe state).
pub fn ppi_boot<R: Regs>(r: &mut R, table: &[[u32; 3]], tables_sum: u32, recorded: u32) -> (ok: bool)
    ensures
        table@.len() == 0 ==> ok,
        ok && table@.len() > 0 ==> table@.len() <= MAX_CHANNELS && final(r).st() == written(old(r).st(), table@),
        !ok || table@.len() == 0 ==> final(r).st() == old(r).st(),
{
    let n = table.len();
    if n == 0 {
        return true;
    }
    if n > MAX_CHANNELS {
        return false;
    }
    if ppi_checksum(tables_sum, table) != recorded {
        return false;
    }
    ppi_write(r, table);
    true
}

} // verus!
