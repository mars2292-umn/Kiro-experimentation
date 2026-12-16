//! What the byte images of `encode_v.rs` left open, verified (2026-12-15):
//! that every value fits its field, and that the stop and restart counts
//! are the numbers they are said to be.
//!
//! | Function | Proven |
//! |---|---|
//! | `stop_work` | per Partition: the number of Tasks of the Partition, of its Resources, of the EasyDMA channels of its windows' peripherals (the Target's first peripheral of each name), and of the Endpoint roles bound to its Tasks (`counts_of`); a number above the largest `usize` is that largest value |
//! | `fits_x` | `true` exactly when `fits(g)`: every value the images hold in a narrower field is one the field holds, no window, role, release flag or validation edge lies beyond the image's slots, and every stop and restart count is at most 65,535 |
//! | `lemma_values_fit` | under `fits(g)` every narrowing in `encode_v.rs` keeps its value, as an equation over the integers, and the counts in the stop-work image are the numbers themselves (`lemma_counts_exact`) |
//!
//! `generate` (`lib.rs`) emits nothing for a configuration `fits_x`
//! refuses, so the images of every generated configuration hold the
//! configuration's values and not their low bits.

use vstd::prelude::*;

use crate::derive::{GenEndpoint, Generated};
#[cfg(verus_keep_ghost)]
use crate::encode_v::count_u16;
use crate::encode_v::{KERNEL_WINDOWS, ROLES, WINDOWS};
use crate::layout::Window;
use crate::target::Target;

verus! {

// --------------------------------------------------------- the numbers --

/// How many of `0 .. n` have the property.
pub open spec fn count(has: spec_fn(int) -> bool, n: int) -> int
    decreases n,
{
    if n <= 0 { 0 } else { count(has, n - 1) + if has(n - 1) { 1int } else { 0 } }
}

/// The sum of the `n` first values.
pub open spec fn total(f: spec_fn(int) -> int, n: int) -> int
    decreases n,
{
    if n <= 0 { 0 } else { total(f, n - 1) + f(n - 1) }
}

/// The EasyDMA channels of the Target's first peripheral of the name, from
/// peripheral `k` on: 0 for a name the Target does not have, and for a
/// peripheral without EasyDMA.
pub open spec fn channels_from(t: Target, name: Seq<char>, k: int) -> int
    decreases t.peripherals@.len() - k,
{
    if k < 0 || k >= t.peripherals@.len() {
        0
    } else if t.peripherals@[k].name@ == name {
        match t.peripherals@[k].dma {
            Some(regs) => regs.channels@.len() as int,
            None => 0,
        }
    } else {
        channels_from(t, name, k + 1)
    }
}

pub open spec fn window_channels(t: Target, w: Window) -> int {
    total(|n: int| channels_from(t, w.peripherals@[n]@, 0), w.peripherals@.len() as int)
}

pub open spec fn tasks_of(g: Generated, p: int) -> int {
    count(|t: int| g.tasks@[t].partition == p, g.tasks@.len() as int)
}

pub open spec fn resources_of(g: Generated, p: int) -> int {
    count(|r: int| g.resources@[r].partition == p, g.resources@.len() as int)
}

pub open spec fn channels_of(g: Generated, p: int) -> int {
    if p < g.plan.partitions@.len() {
        total(|w: int| window_channels(*g.target, g.plan.partitions@[p].windows@[w]), g.plan.partitions@[p].windows@.len() as int)
    } else {
        0
    }
}

/// The roles of the Endpoint bound to a Task of the Partition.
pub open spec fn endpoint_roles(g: Generated, e: GenEndpoint, p: int) -> int {
    count(|r: int| e.roles@[r].1 < g.tasks@.len() && g.tasks@[e.roles@[r].1 as int].partition == p, e.roles@.len() as int)
}

pub open spec fn roles_of(g: Generated, p: int) -> int {
    total(|e: int| endpoint_roles(g, g.endpoints@[e], p), g.endpoints@.len() as int)
}

/// The largest `usize` for a number above it.
pub open spec fn capped(n: int) -> int {
    if n <= usize::MAX { n } else { usize::MAX as int }
}

/// R14.10: the items a stop or a restart of Partition `p` can act on: its
/// Tasks (a Job of each ended at most), its Resources (each released at
/// most), its EasyDMA channels (each stopped) and its Endpoint roles (each
/// re-initialized).
pub open spec fn counts_of(g: Generated, p: int, c: [usize; 4]) -> bool {
    &&& c@[0] == capped(tasks_of(g, p))
    &&& c@[1] == capped(resources_of(g, p))
    &&& c@[2] == capped(channels_of(g, p))
    &&& c@[3] == capped(roles_of(g, p))
}

proof fn lemma_count_bound(has: spec_fn(int) -> bool, n: int)
    requires n >= 0,
    ensures 0 <= count(has, n) <= n,
    decreases n,
{
    if n > 0 {
        lemma_count_bound(has, n - 1);
    }
}

proof fn lemma_total_grows(f: spec_fn(int) -> int, m: int, n: int)
    requires 0 <= m <= n, forall|i: int| 0 <= i < n ==> #[trigger] f(i) >= 0,
    ensures 0 <= total(f, m) <= total(f, n),
    decreases n,
{
    if m < n {
        lemma_total_grows(f, m, n - 1);
    } else if n > 0 {
        lemma_total_grows(f, m - 1, n - 1);
    }
}

proof fn lemma_channels_nonneg(t: Target, name: Seq<char>, k: int)
    ensures channels_from(t, name, k) >= 0,
    decreases t.peripherals@.len() - k,
{
    if 0 <= k < t.peripherals@.len() && t.peripherals@[k].name@ != name {
        lemma_channels_nonneg(t, name, k + 1);
    }
}

proof fn lemma_window_nonneg(t: Target, w: Window)
    ensures window_channels(t, w) >= 0,
{
    let f = |n: int| channels_from(t, w.peripherals@[n]@, 0);
    assert forall|i: int| 0 <= i < w.peripherals@.len() implies #[trigger] f(i) >= 0 by {
        lemma_channels_nonneg(t, w.peripherals@[i]@, 0);
    }
    lemma_total_grows(f, 0, w.peripherals@.len() as int);
}

/// `a + b`, or the largest value.
fn add(a: usize, b: usize) -> (r: usize)
    ensures r == capped(a + b),
{
    if a <= usize::MAX - b { a + b } else { usize::MAX }
}

fn channels_x(t: &Target, name: &String) -> (n: usize)
    ensures n == channels_from(*t, name@, 0),
{
    let mut k: usize = 0;
    while k < t.peripherals.len()
        invariant k <= t.peripherals@.len(), channels_from(*t, name@, 0) == channels_from(*t, name@, k as int),
        decreases t.peripherals@.len() - k,
    {
        if name.as_str() == t.peripherals[k].name {
            return match t.peripherals[k].dma {
                Some(regs) => regs.channels.len(),
                None => 0,
            };
        }
        k += 1;
    }
    0
}

fn window_channels_x(t: &Target, w: &Window) -> (n: usize)
    ensures n == capped(window_channels(*t, *w)),
{
    let ghost f = |n: int| channels_from(*t, w.peripherals@[n]@, 0);
    proof {
        assert forall|i: int| 0 <= i < w.peripherals@.len() implies #[trigger] f(i) >= 0 by {
            lemma_channels_nonneg(*t, w.peripherals@[i]@, 0);
        }
    }
    let mut n: usize = 0;
    let mut i: usize = 0;
    while i < w.peripherals.len()
        invariant
            i <= w.peripherals@.len(), f == (|n: int| channels_from(*t, w.peripherals@[n]@, 0)), n == capped(total(f, i as int)),
            forall|j: int| 0 <= j < w.peripherals@.len() ==> #[trigger] f(j) >= 0,
        decreases w.peripherals@.len() - i,
    {
        let c = channels_x(t, &w.peripherals[i]);
        assert(f(i as int) == c);
        proof { lemma_total_grows(f, 0, i as int); }
        n = add(n, c);
        i += 1;
    }
    n
}

fn channels_of_x(g: &Generated, p: usize) -> (n: usize)
    ensures n == capped(channels_of(*g, p as int)),
{
    if p >= g.plan.partitions.len() {
        return 0;
    }
    let ws = &g.plan.partitions[p].windows;
    let ghost f = |w: int| window_channels(*g.target, g.plan.partitions@[p as int].windows@[w]);
    proof {
        assert forall|i: int| 0 <= i < ws@.len() implies #[trigger] f(i) >= 0 by {
            lemma_window_nonneg(*g.target, ws@[i]);
        }
    }
    let mut n: usize = 0;
    let mut i: usize = 0;
    while i < ws.len()
        invariant
            i <= ws@.len(), p < g.plan.partitions@.len(), *ws == g.plan.partitions@[p as int].windows,
            f == (|w: int| window_channels(*g.target, g.plan.partitions@[p as int].windows@[w])), n == capped(total(f, i as int)),
            forall|j: int| 0 <= j < ws@.len() ==> #[trigger] f(j) >= 0,
        decreases ws@.len() - i,
    {
        let c = window_channels_x(g.target, &ws[i]);
        assert(c == capped(f(i as int)));
        proof { lemma_total_grows(f, 0, i as int); }
        n = add(n, c);
        i += 1;
    }
    n
}

fn tasks_of_x(g: &Generated, p: usize) -> (n: usize)
    ensures n == tasks_of(*g, p as int), n <= g.tasks@.len(),
{
    let ghost has = |t: int| g.tasks@[t].partition == p as int;
    let mut n: usize = 0;
    let mut i: usize = 0;
    while i < g.tasks.len()
        invariant i <= g.tasks@.len(), has == (|t: int| g.tasks@[t].partition == p as int), n == count(has, i as int), n <= i,
        decreases g.tasks@.len() - i,
    {
        assert(has(i as int) == (g.tasks@[i as int].partition == p));
        if g.tasks[i].partition == p {
            n += 1;
        }
        i += 1;
    }
    n
}

fn resources_of_x(g: &Generated, p: usize) -> (n: usize)
    ensures n == resources_of(*g, p as int), n <= g.resources@.len(),
{
    let ghost has = |r: int| g.resources@[r].partition == p as int;
    let mut n: usize = 0;
    let mut i: usize = 0;
    while i < g.resources.len()
        invariant i <= g.resources@.len(), has == (|r: int| g.resources@[r].partition == p as int), n == count(has, i as int), n <= i,
        decreases g.resources@.len() - i,
    {
        assert(has(i as int) == (g.resources@[i as int].partition == p));
        if g.resources[i].partition == p {
            n += 1;
        }
        i += 1;
    }
    n
}

fn endpoint_roles_x(g: &Generated, e: &GenEndpoint, p: usize) -> (n: usize)
    ensures n == endpoint_roles(*g, *e, p as int),
{
    let ghost has = |r: int| e.roles@[r].1 < g.tasks@.len() && g.tasks@[e.roles@[r].1 as int].partition == p as int;
    let mut n: usize = 0;
    let mut i: usize = 0;
    while i < e.roles.len()
        invariant
            i <= e.roles@.len(), has == (|r: int| e.roles@[r].1 < g.tasks@.len() && g.tasks@[e.roles@[r].1 as int].partition == p as int),
            n == count(has, i as int), n <= i,
        decreases e.roles@.len() - i,
    {
        let t = e.roles[i].1;
        assert(has(i as int) == (t < g.tasks@.len() && g.tasks@[t as int].partition == p));
        if t < g.tasks.len() && g.tasks[t].partition == p {
            n += 1;
        }
        i += 1;
    }
    n
}

fn roles_of_x(g: &Generated, p: usize) -> (n: usize)
    ensures n == capped(roles_of(*g, p as int)),
{
    let ghost f = |e: int| endpoint_roles(*g, g.endpoints@[e], p as int);
    proof {
        assert forall|i: int| 0 <= i < g.endpoints@.len() implies #[trigger] f(i) >= 0 by {
            let e = g.endpoints@[i];
            lemma_count_bound(|r: int| e.roles@[r].1 < g.tasks@.len() && g.tasks@[e.roles@[r].1 as int].partition == p as int, e.roles@.len() as int);
        }
    }
    let mut n: usize = 0;
    let mut i: usize = 0;
    while i < g.endpoints.len()
        invariant
            i <= g.endpoints@.len(), f == (|e: int| endpoint_roles(*g, g.endpoints@[e], p as int)), n == capped(total(f, i as int)),
            forall|j: int| 0 <= j < g.endpoints@.len() ==> #[trigger] f(j) >= 0,
        decreases g.endpoints@.len() - i,
    {
        let c = endpoint_roles_x(g, &g.endpoints[i], p);
        assert(f(i as int) == c);
        proof { lemma_total_grows(f, 0, i as int); }
        n = add(n, c);
        i += 1;
    }
    n
}

/// **The stop and restart counts are the numbers they are said to be**
/// (R14.10), one row per Partition in index order.
pub fn stop_work(g: &Generated) -> (w: Vec<[usize; 4]>)
    ensures
        w@.len() == g.partitions@.len(),
        forall|p: int| 0 <= p < w@.len() ==> counts_of(*g, p, #[trigger] w@[p]),
{
    let mut w: Vec<[usize; 4]> = Vec::new();
    let mut p: usize = 0;
    while p < g.partitions.len()
        invariant p <= g.partitions@.len(), w@.len() == p, forall|q: int| 0 <= q < p ==> counts_of(*g, q, #[trigger] w@[q]),
        decreases g.partitions@.len() - p,
    {
        let row = [tasks_of_x(g, p), resources_of_x(g, p), channels_of_x(g, p), roles_of_x(g, p)];
        assert(counts_of(*g, p as int, row));
        w.push(row);
        p += 1;
    }
    w
}

// ---------------------------------------------------------- the fields --

/// Every value of the Endpoint fits its field, and nothing lies beyond the
/// image's role slots. 0xFF in a role slot is "no role", so a role's Task
/// is below it.
pub open spec fn endpoint_fits(e: GenEndpoint) -> bool {
    &&& e.capacity <= 0xFF
    &&& e.payload <= 0xFFFF
    &&& e.roles@.len() <= ROLES
    &&& (forall|r: int| 0 <= r < e.roles@.len() ==> (#[trigger] e.roles@[r]).1 < 0xFF)
    &&& e.release@.len() <= ROLES
    &&& e.validates@.len() <= ROLES
    &&& (forall|r: int| 0 <= r < e.validates@.len() ==> (#[trigger] e.validates@[r])@.len() <= ROLES)
}

/// The stop and restart counts of Partition `p` fit 16 bits.
pub open spec fn counts_fit(g: Generated, p: int) -> bool {
    tasks_of(g, p) <= 0xFFFF && resources_of(g, p) <= 0xFFFF && channels_of(g, p) <= 0xFFFF && roles_of(g, p) <= 0xFFFF
}

/// **Every value fits the field the images hold it in**, and nothing lies
/// beyond the slots an image has. A Partition's index is below 0xFF, which
/// is "no role" in an Endpoint's row.
pub open spec fn fits(g: Generated) -> bool {
    &&& g.tasks@.len() <= u32::MAX && g.resources@.len() <= u32::MAX && g.partitions@.len() <= u32::MAX
    &&& g.plan.partitions@.len() <= u32::MAX && g.endpoints@.len() <= u32::MAX
    &&& g.slot_count <= 0xFF
    &&& g.ppi@.len() <= 0xFF
    &&& g.plan.kernel_windows@.len() <= KERNEL_WINDOWS
    &&& (forall|t: int| 0 <= t < g.tasks@.len() ==> (#[trigger] g.tasks@[t]).partition < 0xFF)
    &&& (forall|r: int| 0 <= r < g.resources@.len() ==> (#[trigger] g.resources@[r]).partition < 0xFF)
    &&& (forall|p: int| 0 <= p < g.plan.partitions@.len() ==> (#[trigger] g.plan.partitions@[p]).windows@.len() <= WINDOWS)
    &&& (forall|e: int| 0 <= e < g.endpoints@.len() ==> endpoint_fits(#[trigger] g.endpoints@[e]))
    &&& (forall|p: int| 0 <= p < g.partitions@.len() ==> #[trigger] counts_fit(g, p))
}

fn endpoint_fits_x(e: &GenEndpoint) -> (ok: bool)
    ensures ok == endpoint_fits(*e),
{
    if e.capacity > 0xFF || e.payload > 0xFFFF || e.roles.len() > ROLES || e.release.len() > ROLES || e.validates.len() > ROLES {
        return false;
    }
    let mut r: usize = 0;
    while r < e.roles.len()
        invariant r <= e.roles@.len(), forall|j: int| 0 <= j < r ==> (#[trigger] e.roles@[j]).1 < 0xFF,
        decreases e.roles@.len() - r,
    {
        if e.roles[r].1 >= 0xFF {
            assert(!(e.roles@[r as int].1 < 0xFF));
            return false;
        }
        r += 1;
    }
    r = 0;
    while r < e.validates.len()
        invariant r <= e.validates@.len(), forall|j: int| 0 <= j < r ==> (#[trigger] e.validates@[j])@.len() <= ROLES,
        decreases e.validates@.len() - r,
    {
        if e.validates[r].len() > ROLES {
            assert(!(e.validates@[r as int]@.len() <= ROLES));
            return false;
        }
        r += 1;
    }
    true
}

/// **Decides `fits`.** It returns for every configuration.
pub fn fits_x(g: &Generated) -> (ok: bool)
    ensures ok == fits(*g),
{
    let most = 0xFFFF_FFFFusize;
    if g.tasks.len() > most || g.resources.len() > most || g.partitions.len() > most || g.plan.partitions.len() > most || g.endpoints.len() > most {
        return false;
    }
    if g.slot_count > 0xFF || g.ppi.len() > 0xFF || g.plan.kernel_windows.len() > KERNEL_WINDOWS {
        return false;
    }
    let mut i: usize = 0;
    while i < g.tasks.len()
        invariant i <= g.tasks@.len(), forall|j: int| 0 <= j < i ==> (#[trigger] g.tasks@[j]).partition < 0xFF,
        decreases g.tasks@.len() - i,
    {
        if g.tasks[i].partition >= 0xFF {
            assert(!(g.tasks@[i as int].partition < 0xFF));
            return false;
        }
        i += 1;
    }
    i = 0;
    while i < g.resources.len()
        invariant i <= g.resources@.len(), forall|j: int| 0 <= j < i ==> (#[trigger] g.resources@[j]).partition < 0xFF,
        decreases g.resources@.len() - i,
    {
        if g.resources[i].partition >= 0xFF {
            assert(!(g.resources@[i as int].partition < 0xFF));
            return false;
        }
        i += 1;
    }
    i = 0;
    while i < g.plan.partitions.len()
        invariant i <= g.plan.partitions@.len(), forall|j: int| 0 <= j < i ==> (#[trigger] g.plan.partitions@[j]).windows@.len() <= WINDOWS,
        decreases g.plan.partitions@.len() - i,
    {
        if g.plan.partitions[i].windows.len() > WINDOWS {
            assert(!(g.plan.partitions@[i as int].windows@.len() <= WINDOWS));
            return false;
        }
        i += 1;
    }
    i = 0;
    while i < g.endpoints.len()
        invariant i <= g.endpoints@.len(), forall|j: int| 0 <= j < i ==> endpoint_fits(#[trigger] g.endpoints@[j]),
        decreases g.endpoints@.len() - i,
    {
        if !endpoint_fits_x(&g.endpoints[i]) {
            assert(!endpoint_fits(g.endpoints@[i as int]));
            return false;
        }
        i += 1;
    }
    let w = stop_work(g);
    i = 0;
    while i < w.len()
        invariant
            i <= w@.len(), w@.len() == g.partitions@.len(), forall|p: int| 0 <= p < w@.len() ==> counts_of(*g, p, #[trigger] w@[p]),
            forall|j: int| 0 <= j < i ==> #[trigger] counts_fit(*g, j),
        decreases w@.len() - i,
    {
        let c = w[i];
        assert(counts_of(*g, i as int, w@[i as int]));
        let ok = c[0] <= 0xFFFF && c[1] <= 0xFFFF && c[2] <= 0xFFFF && c[3] <= 0xFFFF;
        assert(ok == counts_fit(*g, i as int));
        if !ok {
            return false;
        }
        i += 1;
    }
    true
}

/// **Under `fits` every narrowing of the images keeps its value.** The
/// terms are those of `encode_v.rs`: `tables_image`, `ppi_image`,
/// `layout_image` and `endpoint_image`.
pub proof fn lemma_values_fit(g: Generated)
    requires fits(g),
    ensures
        g.tasks@.len() as u32 == g.tasks@.len(),
        g.resources@.len() as u32 == g.resources@.len(),
        g.partitions@.len() as u32 == g.partitions@.len(),
        g.plan.partitions@.len() as u32 == g.plan.partitions@.len(),
        g.endpoints@.len() as u32 == g.endpoints@.len(),
        g.slot_count as u8 == g.slot_count,
        g.ppi@.len() as u8 == g.ppi@.len(),
        g.plan.kernel_windows@.len() as u8 == g.plan.kernel_windows@.len(),
        forall|t: int| 0 <= t < g.tasks@.len() ==> (#[trigger] g.tasks@[t]).partition as u8 == g.tasks@[t].partition,
        forall|r: int| 0 <= r < g.resources@.len() ==> (#[trigger] g.resources@[r]).partition as u8 == g.resources@[r].partition,
        forall|p: int| 0 <= p < g.plan.partitions@.len() ==> (#[trigger] g.plan.partitions@[p]).windows@.len() as u8 == g.plan.partitions@[p].windows@.len(),
        forall|e: int| 0 <= e < g.endpoints@.len() ==> {
            let x = #[trigger] g.endpoints@[e];
            x.capacity as u8 == x.capacity && x.payload as u16 == x.payload && x.roles@.len() as u8 == x.roles@.len()
        },
        forall|e: int, r: int| 0 <= e < g.endpoints@.len() && 0 <= r < g.endpoints@[e].roles@.len() ==> (#[trigger] g.endpoints@[e].roles@[r]).1 as u8 == g.endpoints@[e].roles@[r].1,
{
    assert forall|e: int| 0 <= e < g.endpoints@.len() implies {
        let x = #[trigger] g.endpoints@[e];
        x.capacity as u8 == x.capacity && x.payload as u16 == x.payload && x.roles@.len() as u8 == x.roles@.len()
    } by {
        assert(endpoint_fits(g.endpoints@[e]));
    }
    assert forall|e: int, r: int| 0 <= e < g.endpoints@.len() && 0 <= r < g.endpoints@[e].roles@.len() implies (#[trigger] g.endpoints@[e].roles@[r]).1 as u8 == g.endpoints@[e].roles@[r].1 by {
        assert(endpoint_fits(g.endpoints@[e]));
    }
}

/// **Under `fits` the stop-work image holds the numbers themselves**: for
/// the counts `stop_work` returns, the 16-bit values `stop_work_bytes`
/// writes are the Partition's numbers of Tasks, Resources, EasyDMA
/// channels and Endpoint roles.
pub proof fn lemma_counts_exact(g: Generated, w: Seq<[usize; 4]>, p: int)
    requires fits(g), w.len() == g.partitions@.len(), 0 <= p < w.len(), counts_of(g, p, w[p]),
    ensures
        count_u16(w[p]@[0]) == tasks_of(g, p),
        count_u16(w[p]@[1]) == resources_of(g, p),
        count_u16(w[p]@[2]) == channels_of(g, p),
        count_u16(w[p]@[3]) == roles_of(g, p),
{
    assert(counts_fit(g, p));
}

} // verus!

#[cfg(test)]
mod tests {
    use super::*;

    fn generated() -> Vec<Generated> {
        crate::target::TARGETS
            .iter()
            .map(|t| {
                let mut d = crate::tests::demo();
                d.target = t.name.into();
                crate::generate(&d).unwrap_or_else(|e| panic!("{}: {e:?}", t.name))
            })
            .collect()
    }

    /// Each field's bound, from both sides: the largest value that fits is
    /// accepted by `fits_x`, the next is refused.
    #[test]
    fn a_value_wider_than_its_field_is_refused() {
        for g in generated() {
            assert!(fits_x(&g));
            let at = |f: &dyn Fn(&mut Generated)| {
                let mut x = g.clone();
                f(&mut x);
                fits_x(&x)
            };
            assert!(at(&|g| g.slot_count = 0xFF) && !at(&|g| g.slot_count = 0x100));
            assert!(at(&|g| g.tasks[0].partition = 0xFE) && !at(&|g| g.tasks[0].partition = 0xFF));
            assert!(at(&|g| g.resources[0].partition = 0xFE) && !at(&|g| g.resources[0].partition = 0xFF));
            if let Some(w) = g.plan.kernel_windows.first().cloned() {
                let kernel = |n: usize| at(&|g| g.plan.kernel_windows = vec![w.clone(); n]);
                assert!(kernel(KERNEL_WINDOWS) && !kernel(KERNEL_WINDOWS + 1));
                let own = |n: usize| at(&|g| g.plan.partitions[0].windows = vec![w.clone(); n]);
                assert!(own(WINDOWS) && !own(WINDOWS + 1));
            }
            if !g.endpoints.is_empty() {
                assert!(at(&|g| g.endpoints[0].capacity = 0xFF) && !at(&|g| g.endpoints[0].capacity = 0x100));
                assert!(at(&|g| g.endpoints[0].payload = 0xFFFF) && !at(&|g| g.endpoints[0].payload = 0x1_0000));
                assert!(!at(&|g| g.endpoints[0].roles[0].1 = 0xFF));
                let role = g.endpoints[0].roles[0].clone();
                let roles = |n: usize| at(&|g| g.endpoints[0].roles = vec![role.clone(); n]);
                assert!(roles(ROLES) && !roles(ROLES + 1));
            }
            let task = g.tasks[0].clone();
            let tasks = |n: usize| at(&|g| g.tasks = vec![task.clone(); n]);
            assert!(tasks(0xFFFF) && !tasks(0x1_0000), "a stop count");
        }
    }

    /// The counts by the Partition's own lists, as the summary gives them.
    #[test]
    fn the_counts_are_the_partitions_own_lists() {
        for g in generated() {
            let w = stop_work(&g);
            assert_eq!(w.len(), g.partitions.len());
            for (p, w) in g.partitions.iter().zip(&w) {
                assert_eq!((w[0], w[1]), (p.tasks.len(), p.resources.len()), "{}", p.name);
                assert_eq!(w[2], crate::emit::dma_channels_of(&g, p.index), "{}", p.name);
            }
        }
    }
}
