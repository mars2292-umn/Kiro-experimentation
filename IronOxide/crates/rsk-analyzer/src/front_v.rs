//! The Analyzer's front end, verified (R28.2 to R28.8, R13.2 to R13.4,
//! R33.5, R29.8, R40.2, R41.4; 2026-11-29): which inputs are refused, which
//! WCET_Record an item gets, and how the Task_Model's names are resolved
//! into the Task set, the Critical_Section sites and the chains that the
//! proven term derivation (`terms`) analyses.
//!
//! `inputs::prepare` has the structures of this module filled from its
//! inputs (`copy_v`), calls `run` and `judge`, and words what they return. Until
//! 2026-11-29 the checks and the resolution were ordinary Rust inside
//! `prepare`.
//!
//! | Function | Proven |
//! |---|---|
//! | `screen` | it returns for every input; it returns no finding exactly when `screen_ok`: the Profile version and variant are the Analyzer's, every Task, Resource and Endpoint is on core 0, the Build_Manifest's checksum is the model's, every WCET_Record is usable (`rec_usable`: its binary is the manifest's, or a HIL build's for a measured record; its clock and cache setting are the build's; not a placeholder unless allowed), no usable static record is below the observed maximum of the first usable measured record of its item, the Kernel_Timing_Parameters' binary, cache setting and clock are the build's, no parameter's observed maximum exceeds its bound, every required symbol has a parameter, and no parameter is a placeholder unless allowed; and every finding it returns is true of the input (`finding_true`) |
//! | `pick` | R28.7: the record it returns is a usable record of the item; the first of the designated method when a usable record of the item has it, otherwise the first of those with the largest WCET (`picked`, which names one record: `lemma_picked_unique`); it returns none exactly when the item has no usable record |
//! | `params` | each Kernel_Timing_Parameter the terms use is the bound of the first parameter of its symbol, 0 when the set has none |
//! | `resolve` | it returns for every input; when it returns a Task set, `resolved_ok`: Task `i` has the model's Priority and Budget, the index of the last Partition of the id it names, that Partition's overrun rule, its kind and MIT policy; its entry record is the item's (`picked`) and not above its Budget; its period or MIT and its deadline are the ticks times the clock ratio rounded down; its sites are, in order, one per Critical_Section site with the Ceiling of the first Resource of the Task's Partition whose id ends in `.` and the site's text after its last `:`, and the WCET of the site's record, then a send and a receive site per Endpoint role; its Endpoint cost is the roles' declared operations (1 for a role the model does not declare) times the larger of Δ_send and Δ_recv; the flat site list holds each Task's sites at `first[i]`; every site names a Task of the set (`terms::sites_ok`); and a refusal is true of the input (`refusal_true`) |
//! | `resolve_chains` | each chain has at least one hop; hop `h` runs from Task `tasks[h]` to Task `tasks[h + 1]`, each the first Task of the id the hop names, over the first Endpoint of the id it names, which has a role of each of the two Tasks; the deadline is the ticks times the clock ratio rounded down; a refusal is true of the input |
//! | `run` | the steps in their order, each given what the one before returned: `outcome_ok`, and for a finished analysis `analysed_ok` (the inputs pass the gate, the Task set is resolved from them and admissible, the terms and verdicts are `terms::analyse_all`'s for it, the rows and the chains are its) |
//! | `judge` | R29.5, R29.9, R41.4: the over-utilization answer is `terms::utilization_exceeds_one`'s on the rows; a Task's response is its verdict's (none when over-utilized); a chain's bound is Δ_stamp for a first Task released by an interrupt, then per Task its period (periodic) or MIT (released by the hop's Endpoint under `defer`) and its response, unbounded for a Task that discards or is not released by the hop's Endpoint, and it passes exactly when it is bounded, the sum fits, every Task of it is schedulable and the sum is within its deadline; the result is PASS exactly when not over-utilized, every Task schedulable and every chain passing |
//! | `rows` | given the terms `terms::analyse_all` returned, each Task's row is `terms::spec_interferer`: the intake and timed-event costs the report, the UPPAAL export and the chains state are the ones the verified recurrences used |
//!
//! Not proven here: what `inputs::prepare` reads from the Build_Manifest's
//! JSON; the JSON readers of `rsk-model` over `serde_json`; the wording of
//! a refusal and of the report. That the structures hold the parsed
//! inputs' values is `copy_v`'s.

use vstd::prelude::*;

use crate::terms::{self, Derived, Interferer, Params, Site, TaskIn, Window};

verus! {

// -------------------------------------------------------------- strings --

/// `a` ends in `b`.
pub open spec fn ends_with(a: Seq<char>, b: Seq<char>) -> bool {
    a.len() >= b.len() && a.subrange(a.len() - b.len(), a.len() as int) == b
}

/// The index after the last `c` of `s`, 0 when `s` has none: where the
/// text after the last `c` starts (`rsplit(c).next()`).
pub open spec fn after_last(s: Seq<char>, c: char) -> int
    decreases s.len(),
{
    if s.len() == 0 {
        0
    } else if s.last() == c {
        s.len() as int
    } else {
        after_last(s.drop_last(), c)
    }
}

/// What `after_last` is: within the text, just after a `c` unless it is 0,
/// and no `c` from there on.
pub proof fn lemma_after_last(s: Seq<char>, c: char)
    ensures
        0 <= after_last(s, c) <= s.len(),
        after_last(s, c) > 0 ==> s[after_last(s, c) - 1] == c,
        forall|j: int| after_last(s, c) <= j < s.len() ==> s[j] != c,
    decreases s.len(),
{
    if s.len() != 0 && s.last() != c {
        let d = s.drop_last();
        lemma_after_last(d, c);
        assert forall|j: int| after_last(s, c) <= j < s.len() implies s[j] != c by {
            if j < d.len() {
                assert(d[j] == s[j]);
            }
        }
        if after_last(s, c) > 0 {
            assert(d[after_last(d, c) - 1] == s[after_last(s, c) - 1]);
        }
    }
}

/// `k` is the first `c` of `s`.
pub open spec fn first_of(s: Seq<char>, c: char, k: int) -> bool {
    &&& 0 <= k < s.len()
    &&& s[k] == c
    &&& forall|j: int| 0 <= j < k ==> s[j] != c
}

/// A string against a literal.
pub fn text_is(s: &String, lit: &str) -> (r: bool)
    ensures r == (s@ == lit@),
{
    s.as_str() == lit
}

/// Where the text after the last `c` starts.
pub fn tail_start(s: &str, c: char) -> (k: usize)
    ensures k as int == after_last(s@, c), k <= s@.len(),
{
    let n = s.unicode_len();
    let mut k: usize = 0;
    let mut i: usize = 0;
    proof {
        assert(s@.subrange(0, 0).len() == 0);
    }
    while i < n
        invariant
            i <= n,
            n == s@.len(),
            k <= i,
            k as int == after_last(s@.subrange(0, i as int), c),
        decreases n - i,
    {
        let ch = s.get_char(i);
        proof {
            let p = s@.subrange(0, i as int + 1);
            assert(p.drop_last() =~= s@.subrange(0, i as int));
            assert(p.last() == s@[i as int]);
            assert(p.len() == i + 1);
        }
        if ch == c {
            k = i + 1;
        }
        i += 1;
    }
    proof {
        assert(s@.subrange(0, n as int) =~= s@);
    }
    k
}

/// The first `c` of `s`.
pub fn find_char(s: &str, c: char) -> (r: Option<usize>)
    ensures
        match r {
            Some(k) => first_of(s@, c, k as int),
            None => forall|j: int| 0 <= j < s@.len() ==> s@[j] != c,
        },
{
    let n = s.unicode_len();
    let mut i: usize = 0;
    while i < n
        invariant i <= n, n == s@.len(), forall|j: int| 0 <= j < i ==> s@[j] != c,
        decreases n - i,
    {
        if s.get_char(i) == c {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// The part `[from, to)` of `a` against `b`.
pub fn seg_eq(a: &str, from: usize, to: usize, b: &str) -> (r: bool)
    requires from <= to <= a@.len(),
    ensures r == (a@.subrange(from as int, to as int) == b@),
{
    let m = b.unicode_len();
    if to - from != m {
        proof {
            assert(a@.subrange(from as int, to as int).len() != b@.len());
        }
        return false;
    }
    let mut j: usize = 0;
    while j < m
        invariant
            j <= m,
            m == b@.len(),
            to - from == m,
            from <= to <= a@.len(),
            forall|x: int| 0 <= x < j ==> a@[from + x] == b@[x],
        decreases m - j,
    {
        if a.get_char(from + j) != b.get_char(j) {
            proof {
                assert(a@.subrange(from as int, to as int)[j as int] == a@[from + j]);
            }
            return false;
        }
        j += 1;
    }
    proof {
        assert(a@.subrange(from as int, to as int) =~= b@);
    }
    true
}

/// `id` ends in `.` and the text of `site` from `k`.
pub fn dot_suffix(id: &str, site: &str, k: usize) -> (r: bool)
    requires k <= site@.len(),
    ensures r == ends_with(id@, seq!['.'] + site@.subrange(k as int, site@.len() as int)),
{
    let n = id.unicode_len();
    let l = site.unicode_len();
    let m = l - k;
    let ghost b = seq!['.'] + site@.subrange(k as int, l as int);
    proof {
        assert(b.len() == m + 1);
        assert(b[0] == '.');
    }
    if n <= m {
        return false;
    }
    let st = n - m - 1;
    if id.get_char(st) != '.' {
        proof {
            assert(id@.subrange(n - b.len(), n as int)[0] == id@[st as int]);
        }
        return false;
    }
    let mut j: usize = 0;
    while j < m
        invariant
            j <= m,
            m == l - k,
            k <= l,
            l == site@.len(),
            n == id@.len(),
            st == n - m - 1,
            n > m,
            b == seq!['.'] + site@.subrange(k as int, l as int),
            b.len() == m + 1,
            id@[st as int] == '.',
            forall|x: int| 1 <= x <= j ==> id@[st + x] == #[trigger] b[x],
        decreases m - j,
    {
        proof {
            assert(b[j as int + 1] == site@[k + j]);
        }
        if id.get_char(st + 1 + j) != site.get_char(k + j) {
            proof {
                assert(id@.subrange(n - b.len(), n as int)[j as int + 1] == id@[st + 1 + j]);
            }
            return false;
        }
        j += 1;
    }
    proof {
        let tail = id@.subrange(n - b.len(), n as int);
        assert forall|x: int| 0 <= x < b.len() implies tail[x] == b[x] by {
            assert(tail[x] == id@[st + x]);
        }
        assert(tail =~= b);
    }
    true
}

/// `x` is among `xs`.
pub open spec fn among(xs: Seq<String>, x: Seq<char>) -> bool {
    exists|i: int| 0 <= i < xs.len() && (#[trigger] xs[i])@ == x
}

pub fn contains(xs: &Vec<String>, x: &String) -> (r: bool)
    ensures r == among(xs@, x@),
{
    let mut i: usize = 0;
    while i < xs.len()
        invariant i <= xs@.len(), forall|j: int| 0 <= j < i ==> (#[trigger] xs@[j])@ != x@,
        decreases xs@.len() - i,
    {
        if xs[i] == *x {
            return true;
        }
        i += 1;
    }
    false
}

// ------------------------------------------------------------ the inputs --

/// A WCET_Record: what the checks and the choice read of it.
pub struct Rec {
    pub item: String,
    pub wcet: u64,
    pub method: String,
    pub binary_hash: String,
    pub clock_hz: u64,
    pub icache: String,
    /// The observed maximum of a record that carries measurements.
    pub observed: Option<u64>,
    /// The margin stated with that maximum, in percent (0 with none).
    pub margin: u64,
}

/// A Kernel_Timing_Parameter.
pub struct Par {
    pub symbol: String,
    pub cycles: u64,
    pub method: String,
    pub observed: Option<u64>,
    /// The margin stated with that maximum, in percent (0 with none).
    pub margin: u64,
}

/// The Kernel_Timing_Parameter set's own fields.
pub struct Timing {
    pub binary_hash: String,
    pub clock_hz: u64,
    pub icache: String,
    pub parameters: Vec<Par>,
}

/// What the Build_Manifest says of the analysed build.
pub struct Build {
    /// The hashes of its `binaries`.
    pub hashes: Vec<String>,
    /// The hashes of its `hil_binaries`.
    pub hil_hashes: Vec<String>,
    pub icache: String,
    /// Its Generated_Config checksum, when it records one.
    pub checksum: Option<String>,
}

pub struct PartF {
    pub id: String,
    pub overrun: String,
}

pub struct ResF {
    pub id: String,
    pub partition: String,
    pub ceiling: u8,
    /// The Resource's core is 0.
    pub core0: bool,
}

pub struct RoleF {
    pub role: String,
    pub task: String,
    pub ops: u32,
}

/// A directed channel of a Protocol-governed Endpoint with the
/// Protocol_Checker's bound on the messages in transit (R41.1).
pub struct ChanF {
    pub from: String,
    pub to: String,
    pub k: u32,
}

pub struct EpF {
    pub id: String,
    pub cores: Vec<u8>,
    pub roles: Vec<RoleF>,
    /// Governed by a Protocol (otherwise the plain form, a channel each way).
    pub protocol: bool,
    /// The messages a channel of the Endpoint holds.
    pub capacity: u32,
    /// The directed channels the model lists (Protocol form only).
    pub channels: Vec<ChanF>,
}

pub struct TaskF {
    pub id: String,
    pub core: u8,
    pub partition: String,
    pub priority: u8,
    pub kind: String,
    pub period_ticks: Option<u64>,
    pub mit_ticks: Option<u64>,
    pub mit_policy: Option<String>,
    pub deadline_ticks: u64,
    pub budget_cycles: u32,
    pub fpu: bool,
    pub endpoint_roles: Vec<String>,
    pub cs_sites: Vec<String>,
    /// The ids of the Resources the Task accesses.
    pub resources: Vec<String>,
    /// The Release_Source is an interrupt; the Endpoint it is, when it is
    /// one (R41.4).
    pub source_interrupt: bool,
    pub source_endpoint: Option<String>,
}

pub struct HopF {
    pub from: String,
    pub to: String,
    pub endpoint: String,
}

pub struct ChainF {
    pub hops: Vec<HopF>,
    pub deadline_ticks: u64,
}

/// The Task_Model: what the Analyzer's checks and resolution read of it.
pub struct Front {
    pub profile_version: String,
    pub profile_variant: String,
    pub cpu_hz: u64,
    pub tick_hz: u64,
    pub config_checksum: String,
    pub partitions: Vec<PartF>,
    pub tasks: Vec<TaskF>,
    pub resources: Vec<ResF>,
    pub endpoints: Vec<EpF>,
    pub chains: Vec<ChainF>,
}

pub struct Opts {
    pub allow_placeholders: bool,
    /// R28.7: the designated method.
    pub prefer: Option<String>,
}

// ----------------------------------------------------- record usability --

/// The record's binary is the analysed build's, or, for a measured
/// record, a HIL build the manifest lists (R28.3, task 19.1).
pub open spec fn hash_ok(r: Rec, b: Build) -> bool {
    among(b.hashes@, r.binary_hash@) || (r.method@ == "measured"@ && among(b.hil_hashes@, r.binary_hash@))
}

/// R28.3, R33.4: the record can be used for this build.
pub open spec fn rec_usable(r: Rec, b: Build, cpu_hz: u64, allow: bool) -> bool {
    &&& hash_ok(r, b)
    &&& r.clock_hz == cpu_hz
    &&& r.icache@ == b.icache@
    &&& (r.method@ == "placeholder"@ ==> allow)
}

/// Why a record is not usable, and whether it is taken as a HIL build's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Why {
    pub hash: bool,
    pub clock: bool,
    pub icache: bool,
    pub placeholder: bool,
    pub via_hil: bool,
}

pub open spec fn why_of(r: Rec, b: Build, cpu_hz: u64, allow: bool) -> Why {
    Why {
        hash: !hash_ok(r, b),
        clock: r.clock_hz != cpu_hz,
        icache: r.icache@ != b.icache@,
        placeholder: r.method@ == "placeholder"@ && !allow,
        via_hil: !among(b.hashes@, r.binary_hash@) && r.method@ == "measured"@ && among(b.hil_hashes@, r.binary_hash@),
    }
}

pub open spec fn why_none(w: Why) -> bool {
    !w.hash && !w.clock && !w.icache && !w.placeholder
}

pub fn rec_why(r: &Rec, b: &Build, cpu_hz: u64, allow: bool) -> (w: Why)
    ensures w == why_of(*r, *b, cpu_hz, allow), why_none(w) == rec_usable(*r, *b, cpu_hz, allow),
{
    let listed = contains(&b.hashes, &r.binary_hash);
    let via_hil = !listed && text_is(&r.method, "measured") && contains(&b.hil_hashes, &r.binary_hash);
    Why {
        hash: !listed && !via_hil,
        clock: r.clock_hz != cpu_hz,
        icache: !(r.icache == b.icache),
        placeholder: text_is(&r.method, "placeholder") && !allow,
        via_hil,
    }
}

pub fn usable(r: &Rec, b: &Build, cpu_hz: u64, allow: bool) -> (u: bool)
    ensures u == rec_usable(*r, *b, cpu_hz, allow),
{
    let w = rec_why(r, b, cpu_hz, allow);
    !w.hash && !w.clock && !w.icache && !w.placeholder
}

// ------------------------------------------------- the record of an item --

/// Record `k` is a usable record of the item.
pub open spec fn cand(recs: Seq<Rec>, b: Build, cpu_hz: u64, allow: bool, item: Seq<char>, k: int) -> bool {
    0 <= k < recs.len() && rec_usable(recs[k], b, cpu_hz, allow) && recs[k].item@ == item
}

/// Record `k` is a usable record of the item with the designated method.
pub open spec fn preferred(recs: Seq<Rec>, b: Build, cpu_hz: u64, o: Opts, item: Seq<char>, k: int) -> bool {
    o.prefer is Some && cand(recs, b, cpu_hz, o.allow_placeholders, item, k) && recs[k].method@ == o.prefer.unwrap()@
}

/// R28.7: record `k` is the item's: the first usable record of the
/// designated method when there is one, otherwise the first of the usable
/// records with the largest WCET.
pub open spec fn picked(recs: Seq<Rec>, b: Build, cpu_hz: u64, o: Opts, item: Seq<char>, k: int) -> bool {
    &&& cand(recs, b, cpu_hz, o.allow_placeholders, item, k)
    &&& ({
        ||| preferred(recs, b, cpu_hz, o, item, k) && (forall|j: int| 0 <= j < k ==> !preferred(recs, b, cpu_hz, o, item, j))
        ||| {
            &&& forall|j: int| 0 <= j < recs.len() ==> !preferred(recs, b, cpu_hz, o, item, j)
            &&& forall|j: int| #[trigger] cand(recs, b, cpu_hz, o.allow_placeholders, item, j) ==> recs[j].wcet <= recs[k].wcet && (j < k ==> recs[j].wcet < recs[k].wcet)
        }
    })
}

/// `picked` names one record.
pub proof fn lemma_picked_unique(recs: Seq<Rec>, b: Build, cpu_hz: u64, o: Opts, item: Seq<char>, k: int, m: int)
    requires picked(recs, b, cpu_hz, o, item, k), picked(recs, b, cpu_hz, o, item, m),
    ensures k == m,
{
    if k < m {
        assert(cand(recs, b, cpu_hz, o.allow_placeholders, item, k));
    } else if m < k {
        assert(cand(recs, b, cpu_hz, o.allow_placeholders, item, m));
    }
}

/// R28.7: the record of an item.
pub fn pick(recs: &Vec<Rec>, b: &Build, cpu_hz: u64, o: &Opts, item: &String) -> (r: Option<usize>)
    ensures
        match r {
            Some(k) => picked(recs@, *b, cpu_hz, *o, item@, k as int),
            None => forall|j: int| !cand(recs@, *b, cpu_hz, o.allow_placeholders, item@, j),
        },
{
    let n = recs.len();
    if let Some(m) = &o.prefer {
        let mut i: usize = 0;
        while i < n
            invariant
                i <= n,
                n == recs@.len(),
                o.prefer == Some(*m),
                forall|j: int| 0 <= j < i ==> !preferred(recs@, *b, cpu_hz, *o, item@, j),
            decreases n - i,
        {
            if recs[i].item == *item && recs[i].method == *m && usable(&recs[i], b, cpu_hz, o.allow_placeholders) {
                return Some(i);
            }
            i += 1;
        }
    }
    let mut best: Option<usize> = None;
    let mut i: usize = 0;
    while i < n
        invariant
            i <= n,
            n == recs@.len(),
            forall|j: int| 0 <= j < recs@.len() ==> !preferred(recs@, *b, cpu_hz, *o, item@, j),
            match best {
                Some(k) => k < i && cand(recs@, *b, cpu_hz, o.allow_placeholders, item@, k as int)
                    && forall|j: int| 0 <= j < i && #[trigger] cand(recs@, *b, cpu_hz, o.allow_placeholders, item@, j) ==> recs@[j].wcet <= recs@[k as int].wcet && (j < k ==> recs@[j].wcet < recs@[k as int].wcet),
                None => forall|j: int| 0 <= j < i ==> !cand(recs@, *b, cpu_hz, o.allow_placeholders, item@, j),
            },
        decreases n - i,
    {
        if recs[i].item == *item && usable(&recs[i], b, cpu_hz, o.allow_placeholders) {
            match best {
                Some(k) => {
                    if recs[i].wcet > recs[k].wcet {
                        best = Some(i);
                    }
                }
                None => {
                    best = Some(i);
                }
            }
        }
        i += 1;
    }
    best
}

// ------------------------------------------ Kernel_Timing_Parameters used --

/// `k` is the first parameter of the symbol.
pub open spec fn par_first(ps: Seq<Par>, sym: Seq<char>, k: int) -> bool {
    &&& 0 <= k < ps.len()
    &&& ps[k].symbol@ == sym
    &&& forall|j: int| 0 <= j < k ==> (#[trigger] ps[j]).symbol@ != sym
}

/// The set has a parameter of the symbol.
pub open spec fn has_symbol(ps: Seq<Par>, sym: Seq<char>) -> bool {
    exists|k: int| 0 <= k < ps.len() && (#[trigger] ps[k]).symbol@ == sym
}

/// `v` is the bound of the first parameter of the symbol, 0 when the set
/// has none.
pub open spec fn value_of(ps: Seq<Par>, sym: Seq<char>, v: u64) -> bool {
    ||| exists|k: int| #[trigger] par_first(ps, sym, k) && ps[k].cycles == v
    ||| !has_symbol(ps, sym) && v == 0
}

pub fn lookup(ps: &Vec<Par>, sym: &str) -> (r: Option<usize>)
    ensures
        match r {
            Some(k) => par_first(ps@, sym@, k as int),
            None => !has_symbol(ps@, sym@),
        },
{
    let mut i: usize = 0;
    while i < ps.len()
        invariant i <= ps@.len(), forall|j: int| 0 <= j < i ==> (#[trigger] ps@[j]).symbol@ != sym@,
        decreases ps@.len() - i,
    {
        if ps[i].symbol.as_str() == sym {
            return Some(i);
        }
        i += 1;
    }
    None
}

pub fn value(ps: &Vec<Par>, sym: &str) -> (v: u64)
    ensures value_of(ps@, sym@, v),
{
    match lookup(ps, sym) {
        Some(k) => ps[k].cycles,
        None => 0,
    }
}

/// The Kernel_Timing_Parameters of Table 13-1 the terms use (R29.3), each
/// by its symbol.
pub open spec fn params_ok(ps: Seq<Par>, hk: u64, p: Params) -> bool {
    &&& value_of(ps, "delta_release"@, p.release)
    &&& value_of(ps, "delta_dispatch"@, p.dispatch)
    &&& value_of(ps, "delta_complete"@, p.complete)
    &&& value_of(ps, "delta_wake"@, p.wake)
    &&& value_of(ps, "delta_timer"@, p.timer)
    &&& value_of(ps, "delta_fp_save"@, p.fp_save)
    &&& value_of(ps, "delta_fp_restore"@, p.fp_restore)
    &&& value_of(ps, "delta_lock_in"@, p.lock_in)
    &&& value_of(ps, "delta_lock_out"@, p.lock_out)
    &&& value_of(ps, "delta_detect"@, p.detect)
    &&& value_of(ps, "delta_enforce"@, p.enforce)
    &&& value_of(ps, "delta_hm"@, p.hm)
    &&& value_of(ps, "delta_irq"@, p.irq)
    &&& value_of(ps, "delta_stamp"@, p.stamp)
    &&& value_of(ps, "delta_entry"@, p.entry)
    &&& value_of(ps, "l_kernel"@, p.l_kernel)
    &&& value_of(ps, "j_rel"@, p.j_rel)
    &&& value_of(ps, "delta_restart"@, p.restart)
    &&& value_of(ps, "delta_stop"@, p.stop)
    &&& value_of(ps, "delta_send"@, p.send)
    &&& value_of(ps, "delta_recv"@, p.recv)
    &&& p.hk_period == hk
}

pub fn params(ps: &Vec<Par>, hk: u64) -> (p: Params)
    ensures params_ok(ps@, hk, p),
{
    Params {
        release: value(ps, "delta_release"),
        dispatch: value(ps, "delta_dispatch"),
        complete: value(ps, "delta_complete"),
        wake: value(ps, "delta_wake"),
        timer: value(ps, "delta_timer"),
        fp_save: value(ps, "delta_fp_save"),
        fp_restore: value(ps, "delta_fp_restore"),
        lock_in: value(ps, "delta_lock_in"),
        lock_out: value(ps, "delta_lock_out"),
        detect: value(ps, "delta_detect"),
        enforce: value(ps, "delta_enforce"),
        hm: value(ps, "delta_hm"),
        irq: value(ps, "delta_irq"),
        stamp: value(ps, "delta_stamp"),
        entry: value(ps, "delta_entry"),
        l_kernel: value(ps, "l_kernel"),
        j_rel: value(ps, "j_rel"),
        restart: value(ps, "delta_restart"),
        stop: value(ps, "delta_stop"),
        send: value(ps, "delta_send"),
        recv: value(ps, "delta_recv"),
        hk_period: hk,
    }
}

// ------------------------------------------------ the whole Kernel entry --

/// What a Kernel entry takes outside the part its Kernel_Timing_Parameter
/// measures (R29.3 as amended on 2026-12-20; the audit of that day, H4).
/// A parameter of an entry kind is the largest execution of the entry's
/// Rust half, between its two charge points. The exception's stacking and
/// unstacking and the assembly stub on either side are Δ_entry, and, in a
/// set with an FPU-using Task, the stacking of the floating-point context
/// (Δ_fp_save + Δ_fp_restore). Where the entry interrupts a Job of the
/// analysed Priority or above, that time is on the Job's account; where it
/// interrupts a lower Job or the idle activity while the analysed Job
/// waits, nothing else counts it. It is charged with every entry.
pub open spec fn entry_overhead(raw: Params, any_fpu: bool) -> int {
    raw.entry as int + (if any_fpu { raw.fp_save as int + raw.fp_restore as int } else { 0 })
}

/// The parameters the analysis is made with: every parameter that is the
/// bound of one Kernel entry (a dispatch, a Job end, a timer entry, a lock,
/// an unlock, the entry that finds an Overrun, an intake, an Endpoint send
/// and receive, a stop, a restart, and the hold L_kernel) is the measured
/// one plus `entry_overhead`. The others are as measured: Δ_release,
/// Δ_wake, Δ_enforce, Δ_hm and Δ_stamp are work inside one of those
/// entries, and J_rel and the housekeeping period are not durations of an
/// entry.
pub open spec fn charged_ok(raw: Params, any_fpu: bool, p: Params) -> bool {
    let e = entry_overhead(raw, any_fpu);
    &&& p.dispatch as int == raw.dispatch as int + e
    &&& p.complete as int == raw.complete as int + e
    &&& p.timer as int == raw.timer as int + e
    &&& p.lock_in as int == raw.lock_in as int + e
    &&& p.lock_out as int == raw.lock_out as int + e
    &&& p.detect as int == raw.detect as int + e
    &&& p.irq as int == raw.irq as int + e
    &&& p.send as int == raw.send as int + e
    &&& p.recv as int == raw.recv as int + e
    &&& p.restart as int == raw.restart as int + e
    &&& p.stop as int == raw.stop as int + e
    &&& p.l_kernel as int == raw.l_kernel as int + e
    &&& p.release == raw.release
    &&& p.wake == raw.wake
    &&& p.fp_save == raw.fp_save
    &&& p.fp_restore == raw.fp_restore
    &&& p.enforce == raw.enforce
    &&& p.hm == raw.hm
    &&& p.stamp == raw.stamp
    &&& p.entry == raw.entry
    &&& p.j_rel == raw.j_rel
    &&& p.hk_period == raw.hk_period
}

/// Every charged parameter is within `u64`.
pub open spec fn charge_fits(raw: Params, any_fpu: bool) -> bool {
    let e = entry_overhead(raw, any_fpu);
    &&& raw.dispatch as int + e <= terms::u64_max()
    &&& raw.complete as int + e <= terms::u64_max()
    &&& raw.timer as int + e <= terms::u64_max()
    &&& raw.lock_in as int + e <= terms::u64_max()
    &&& raw.lock_out as int + e <= terms::u64_max()
    &&& raw.detect as int + e <= terms::u64_max()
    &&& raw.irq as int + e <= terms::u64_max()
    &&& raw.send as int + e <= terms::u64_max()
    &&& raw.recv as int + e <= terms::u64_max()
    &&& raw.restart as int + e <= terms::u64_max()
    &&& raw.stop as int + e <= terms::u64_max()
    &&& raw.l_kernel as int + e <= terms::u64_max()
}

/// `a + b`, or `None` above `u64`.
fn plus(a: u64, b: u64) -> (r: Option<u64>)
    ensures
        r is Some ==> r.unwrap() as int == a as int + b as int,
        r is None ==> a as int + b as int > terms::u64_max(),
{
    if a > u64::MAX - b { None } else { Some(a + b) }
}

/// The parameters with the whole entry charged (`charged_ok`), or `None`
/// when one of them exceeds `u64`.
pub fn charged(raw: Params, any_fpu: bool) -> (r: Option<Params>)
    ensures
        r is Some ==> charged_ok(raw, any_fpu, r.unwrap()),
        r is None ==> !charge_fits(raw, any_fpu),
{
    let fp = if any_fpu {
        match plus(raw.fp_save, raw.fp_restore) { Some(v) => v, None => return None }
    } else {
        0
    };
    let e = match plus(raw.entry, fp) { Some(v) => v, None => return None };
    let dispatch = match plus(raw.dispatch, e) { Some(v) => v, None => return None };
    let complete = match plus(raw.complete, e) { Some(v) => v, None => return None };
    let timer = match plus(raw.timer, e) { Some(v) => v, None => return None };
    let lock_in = match plus(raw.lock_in, e) { Some(v) => v, None => return None };
    let lock_out = match plus(raw.lock_out, e) { Some(v) => v, None => return None };
    let detect = match plus(raw.detect, e) { Some(v) => v, None => return None };
    let irq = match plus(raw.irq, e) { Some(v) => v, None => return None };
    let send = match plus(raw.send, e) { Some(v) => v, None => return None };
    let recv = match plus(raw.recv, e) { Some(v) => v, None => return None };
    let restart = match plus(raw.restart, e) { Some(v) => v, None => return None };
    let stop = match plus(raw.stop, e) { Some(v) => v, None => return None };
    let l_kernel = match plus(raw.l_kernel, e) { Some(v) => v, None => return None };
    Some(Params { dispatch, complete, timer, lock_in, lock_out, detect, irq, send, recv, restart, stop, l_kernel, ..raw })
}

/// Some Task of the model uses the FPU (what `resolve` returns as
/// `any_fpu`).
pub open spec fn fpu_spec(f: Front) -> bool {
    exists|j: int| 0 <= j < f.tasks@.len() && (#[trigger] f.tasks@[j]).fpu
}

pub fn any_fpu_of(f: &Front) -> (r: bool)
    ensures r == fpu_spec(*f),
{
    let mut i: usize = 0;
    while i < f.tasks.len()
        invariant
            i <= f.tasks@.len(),
            forall|j: int| 0 <= j < i ==> !(#[trigger] f.tasks@[j]).fpu,
        decreases f.tasks@.len() - i,
    {
        if f.tasks[i].fpu {
            return true;
        }
        i += 1;
    }
    false
}

} // verus!

verus! {

// ------------------------------------------------------- the first gate --

/// Every core of the list is 0.
pub open spec fn all_zero(cores: Seq<u8>) -> bool {
    forall|c: int| 0 <= c < cores.len() ==> cores[c] == 0
}

pub fn zeros(cores: &Vec<u8>) -> (r: bool)
    ensures r == all_zero(cores@),
{
    let mut i: usize = 0;
    while i < cores.len()
        invariant i <= cores@.len(), forall|c: int| 0 <= c < i ==> cores@[c] == 0,
        decreases cores@.len() - i,
    {
        if cores[i] != 0 {
            return false;
        }
        i += 1;
    }
    true
}

/// Record `m` is a usable measured record of record `i`'s item that
/// carries an observed maximum.
pub open spec fn witness(recs: Seq<Rec>, b: Build, cpu_hz: u64, allow: bool, i: int, m: int) -> bool {
    &&& 0 <= m < recs.len()
    &&& rec_usable(recs[m], b, cpu_hz, allow)
    &&& recs[m].item@ == recs[i].item@
    &&& recs[m].method@ == "measured"@
    &&& recs[m].observed is Some
}

pub open spec fn first_witness(recs: Seq<Rec>, b: Build, cpu_hz: u64, allow: bool, i: int, m: int) -> bool {
    witness(recs, b, cpu_hz, allow, i, m) && forall|j: int| 0 <= j < m ==> !witness(recs, b, cpu_hz, allow, i, j)
}

/// R33.5: the usable static record `i` is below the observed maximum of
/// the first usable measured record `m` of its item.
pub open spec fn inconsistent(recs: Seq<Rec>, b: Build, cpu_hz: u64, allow: bool, i: int, m: int) -> bool {
    &&& 0 <= i < recs.len()
    &&& rec_usable(recs[i], b, cpu_hz, allow)
    &&& recs[i].method@ == "static"@
    &&& first_witness(recs, b, cpu_hz, allow, i, m)
    &&& recs[m].observed.unwrap() > recs[i].wcet
}

pub fn first_measured(recs: &Vec<Rec>, b: &Build, cpu_hz: u64, allow: bool, i: usize) -> (r: Option<usize>)
    requires i < recs@.len(),
    ensures
        match r {
            Some(m) => first_witness(recs@, *b, cpu_hz, allow, i as int, m as int),
            None => forall|j: int| !witness(recs@, *b, cpu_hz, allow, i as int, j),
        },
{
    let mut m: usize = 0;
    while m < recs.len()
        invariant m <= recs@.len(), i < recs@.len(), forall|j: int| 0 <= j < m ==> !witness(recs@, *b, cpu_hz, allow, i as int, j),
        decreases recs@.len() - m,
    {
        if recs[m].item == recs[i].item && text_is(&recs[m].method, "measured") && recs[m].observed.is_some() && usable(&recs[m], b, cpu_hz, allow) {
            return Some(m);
        }
        m += 1;
    }
    None
}

/// Some required symbol has no parameter (R13.3).
pub open spec fn lacking(ps: Seq<Par>, required: Seq<String>) -> bool {
    exists|s: int| 0 <= s < required.len() && !has_symbol(ps, (#[trigger] required[s])@)
}

pub fn lacks(ps: &Vec<Par>, required: &Vec<String>) -> (r: bool)
    ensures r == lacking(ps@, required@),
{
    let mut s: usize = 0;
    while s < required.len()
        invariant s <= required@.len(), forall|x: int| 0 <= x < s ==> has_symbol(ps@, (#[trigger] required@[x])@),
        decreases required@.len() - s,
    {
        if lookup(ps, required[s].as_str()).is_none() {
            return true;
        }
        s += 1;
    }
    false
}

/// One reason the inputs are refused before anything is resolved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finding {
    /// R28.6: another Profile version.
    Version,
    /// R28.6: another Profile_Variant.
    Variant,
    /// R28.5, R27.2: the Task, Resource or Endpoint of this index is not
    /// on core 0.
    TaskCore(usize),
    ResourceCore(usize),
    EndpointCore(usize),
    /// R28.8.
    ChecksumDiffers,
    ChecksumAbsent,
    /// R28.3: the record of this index, and why.
    Record(usize, Why),
    /// R33.5: the static record and the measured one.
    Inconsistent(usize, usize),
    /// R28.4, R34.6 (2026-12-06): the record of this index states an
    /// observed maximum above its own bound.
    RecObserved(usize),
    /// R28.3: the Kernel_Timing_Parameters' binary, cache setting, clock.
    TimingBinary,
    TimingIcache,
    /// R13.4: the parameter of this index.
    Observed(usize),
    TimingClock,
    /// R13.3.
    Missing,
    /// R13.2: the parameter of this index.
    Placeholder(usize),
}

pub open spec fn ok_tasks(f: Front) -> bool {
    forall|i: int| 0 <= i < f.tasks@.len() ==> (#[trigger] f.tasks@[i]).core == 0
}

pub open spec fn ok_resources(f: Front) -> bool {
    forall|i: int| 0 <= i < f.resources@.len() ==> (#[trigger] f.resources@[i]).core0
}

pub open spec fn ok_endpoints(f: Front) -> bool {
    forall|i: int| 0 <= i < f.endpoints@.len() ==> all_zero((#[trigger] f.endpoints@[i]).cores@)
}

pub open spec fn ok_checksum(f: Front, b: Build) -> bool {
    b.checksum is Some && b.checksum.unwrap()@ == f.config_checksum@
}

pub open spec fn ok_records(recs: Seq<Rec>, b: Build, cpu_hz: u64, allow: bool) -> bool {
    forall|i: int| 0 <= i < recs.len() ==> rec_usable(#[trigger] recs[i], b, cpu_hz, allow)
}

pub open spec fn ok_consistent(recs: Seq<Rec>, b: Build, cpu_hz: u64, allow: bool) -> bool {
    forall|i: int, m: int| !inconsistent(recs, b, cpu_hz, allow, i, m)
}

pub open spec fn ok_binary(t: Timing, b: Build) -> bool {
    among(b.hashes@, t.binary_hash@) || among(b.hil_hashes@, t.binary_hash@)
}

/// R28.4, R34.6 (the audit of 2026-12-05, finding 64): a record that
/// carries an observed maximum states a bound of at least that maximum.
/// Until 2026-12-06 the gate asked this of the Kernel_Timing_Parameters
/// alone, and a measured record of 100 cycles with 30,000 observed was
/// compared with the Budget as 100.
///
/// 2026-12-21 (audit of 2026-12-20, M9; R34.6): and of at least that
/// maximum with the margin the record states, rounded up to a cycle
/// (`with_margin`). Until then the margin was read by nothing: a record
/// stating 25 % over an observed 1,000 cycles passed with a bound of 1,000.
pub open spec fn rec_bounded(r: Rec) -> bool {
    r.observed is Some ==> with_margin(r.observed.unwrap(), r.margin, r.wcet)
}

/// R34.6: `bound` is at least `max * (1 + margin / 100)` rounded up to a
/// whole cycle (a whole `bound` is at least the rounded value exactly when
/// it is at least the unrounded one).
pub open spec fn with_margin(max: u64, margin: u64, bound: u64) -> bool {
    max as int * (100 + margin as int) <= bound as int * 100
}

/// Decides `with_margin` without leaving 128 bits.
pub fn margin_ok(max: u64, margin: u64, bound: u64) -> (r: bool)
    ensures r == with_margin(max, margin, bound),
{
    if max > bound {
        assert(max as int * (100 + margin as int) > bound as int * 100) by (nonlinear_arith)
            requires max as int > bound as int, margin as int >= 0, bound as int >= 0;
        return false;
    }
    let room = bound - max;
    assert(max as int * margin as int <= 0xffff_ffff_ffff_ffff * 0xffff_ffff_ffff_ffff) by (nonlinear_arith)
        requires 0 <= max as int <= 0xffff_ffff_ffff_ffff, 0 <= margin as int <= 0xffff_ffff_ffff_ffff;
    let over = max as u128 * margin as u128;
    let have = room as u128 * 100;
    assert((max as int * (100 + margin as int) <= bound as int * 100) == (max as int * margin as int <= (bound as int - max as int) * 100)) by (nonlinear_arith);
    over <= have
}

pub open spec fn ok_rec_observed(recs: Seq<Rec>) -> bool {
    forall|i: int| 0 <= i < recs.len() ==> rec_bounded(#[trigger] recs[i])
}

/// R13.4: an observed maximum does not exceed the parameter's bound.
/// Since 2026-12-21 with the stated margin, as `rec_bounded`.
pub open spec fn par_bounded(p: Par) -> bool {
    p.observed is Some ==> with_margin(p.observed.unwrap(), p.margin, p.cycles)
}

pub open spec fn ok_observed(ps: Seq<Par>) -> bool {
    forall|i: int| 0 <= i < ps.len() ==> par_bounded(#[trigger] ps[i])
}

pub open spec fn ok_placeholders(ps: Seq<Par>, allow: bool) -> bool {
    forall|i: int| 0 <= i < ps.len() ==> ((#[trigger] ps[i]).method@ == "placeholder"@ ==> allow)
}

/// What the first gate asks of the inputs (R28.3, R28.5, R28.6, R28.8,
/// R13.2 to R13.4, R27.2, R33.5; since 2026-12-06 a record's own observed
/// maximum within its bound).
pub open spec fn screen_ok(f: Front, recs: Seq<Rec>, t: Timing, b: Build, o: Opts, required: Seq<String>, implemented: Seq<char>) -> bool {
    &&& f.profile_version@ == implemented
    &&& f.profile_variant@ == "Ravenscar"@
    &&& ok_tasks(f)
    &&& ok_resources(f)
    &&& ok_endpoints(f)
    &&& ok_checksum(f, b)
    &&& ok_records(recs, b, f.cpu_hz, o.allow_placeholders)
    &&& ok_consistent(recs, b, f.cpu_hz, o.allow_placeholders)
    &&& ok_rec_observed(recs)
    &&& ok_binary(t, b)
    &&& t.icache@ == b.icache@
    &&& ok_observed(t.parameters@)
    &&& t.clock_hz == f.cpu_hz
    &&& !lacking(t.parameters@, required)
    &&& ok_placeholders(t.parameters@, o.allow_placeholders)
}

/// The finding is true of the inputs.
pub open spec fn finding_true(x: Finding, f: Front, recs: Seq<Rec>, t: Timing, b: Build, o: Opts, required: Seq<String>, implemented: Seq<char>) -> bool {
    match x {
        Finding::Version => f.profile_version@ != implemented,
        Finding::Variant => f.profile_variant@ != "Ravenscar"@,
        Finding::TaskCore(i) => i < f.tasks@.len() && f.tasks@[i as int].core != 0,
        Finding::ResourceCore(i) => i < f.resources@.len() && !f.resources@[i as int].core0,
        Finding::EndpointCore(i) => i < f.endpoints@.len() && !all_zero(f.endpoints@[i as int].cores@),
        Finding::ChecksumDiffers => b.checksum is Some && b.checksum.unwrap()@ != f.config_checksum@,
        Finding::ChecksumAbsent => b.checksum is None,
        Finding::Record(i, w) => i < recs.len() && w == why_of(recs[i as int], b, f.cpu_hz, o.allow_placeholders) && !why_none(w),
        Finding::Inconsistent(i, m) => inconsistent(recs, b, f.cpu_hz, o.allow_placeholders, i as int, m as int),
        Finding::RecObserved(i) => i < recs.len() && !rec_bounded(recs[i as int]),
        Finding::TimingBinary => !ok_binary(t, b),
        Finding::TimingIcache => t.icache@ != b.icache@,
        Finding::Observed(i) => i < t.parameters@.len() && !par_bounded(t.parameters@[i as int]),
        Finding::TimingClock => t.clock_hz != f.cpu_hz,
        Finding::Missing => lacking(t.parameters@, required),
        Finding::Placeholder(i) => i < t.parameters@.len() && t.parameters@[i as int].method@ == "placeholder"@ && !o.allow_placeholders,
    }
}

pub open spec fn findings_true(out: Seq<Finding>, f: Front, recs: Seq<Rec>, t: Timing, b: Build, o: Opts, required: Seq<String>, implemented: Seq<char>) -> bool {
    forall|k: int| 0 <= k < out.len() ==> finding_true(#[trigger] out[k], f, recs, t, b, o, required, implemented)
}

/// The first gate (R28.3, R28.5, R28.6, R28.8, R13.2 to R13.4, R27.2,
/// R33.5): every reason the inputs are refused, in the order the report
/// lists them. None exactly when `screen_ok`.
pub fn screen(f: &Front, recs: &Vec<Rec>, t: &Timing, b: &Build, o: &Opts, required: &Vec<String>, implemented: &str) -> (out: Vec<Finding>)
    ensures
        (out@.len() == 0) == screen_ok(*f, recs@, *t, *b, *o, required@, implemented@),
        findings_true(out@, *f, recs@, *t, *b, *o, required@, implemented@),
{
    let mut out: Vec<Finding> = Vec::new();
    let allow = o.allow_placeholders;
    let cpu_hz = f.cpu_hz;
    if !(f.profile_version.as_str() == implemented) {
        out.push(Finding::Version);
    }
    if !text_is(&f.profile_variant, "Ravenscar") {
        out.push(Finding::Variant);
    }
    let ghost g0 = out@.len() == 0;
    assert(g0 == (f.profile_version@ == implemented@ && f.profile_variant@ == "Ravenscar"@));
    let mut i: usize = 0;
    while i < f.tasks.len()
        invariant
            i <= f.tasks@.len(),
            (out@.len() == 0) == (g0 && forall|x: int| 0 <= x < i ==> (#[trigger] f.tasks@[x]).core == 0),
            findings_true(out@, *f, recs@, *t, *b, *o, required@, implemented@),
        decreases f.tasks@.len() - i,
    {
        if f.tasks[i].core != 0 {
            out.push(Finding::TaskCore(i));
        }
        i += 1;
    }
    let ghost g1 = out@.len() == 0;
    assert(g1 == (g0 && ok_tasks(*f)));
    i = 0;
    while i < f.resources.len()
        invariant
            i <= f.resources@.len(),
            (out@.len() == 0) == (g1 && forall|x: int| 0 <= x < i ==> (#[trigger] f.resources@[x]).core0),
            findings_true(out@, *f, recs@, *t, *b, *o, required@, implemented@),
        decreases f.resources@.len() - i,
    {
        if !f.resources[i].core0 {
            out.push(Finding::ResourceCore(i));
        }
        i += 1;
    }
    let ghost g2 = out@.len() == 0;
    assert(g2 == (g1 && ok_resources(*f)));
    i = 0;
    while i < f.endpoints.len()
        invariant
            i <= f.endpoints@.len(),
            (out@.len() == 0) == (g2 && forall|x: int| 0 <= x < i ==> all_zero((#[trigger] f.endpoints@[x]).cores@)),
            findings_true(out@, *f, recs@, *t, *b, *o, required@, implemented@),
        decreases f.endpoints@.len() - i,
    {
        if !zeros(&f.endpoints[i].cores) {
            out.push(Finding::EndpointCore(i));
        }
        i += 1;
    }
    let ghost g3 = out@.len() == 0;
    assert(g3 == (g2 && ok_endpoints(*f)));
    match &b.checksum {
        Some(c) => {
            if !(*c == f.config_checksum) {
                out.push(Finding::ChecksumDiffers);
            }
        }
        None => {
            out.push(Finding::ChecksumAbsent);
        }
    }
    let ghost g4 = out@.len() == 0;
    assert(g4 == (g3 && ok_checksum(*f, *b)));
    i = 0;
    while i < recs.len()
        invariant
            i <= recs@.len(),
            allow == o.allow_placeholders,
            cpu_hz == f.cpu_hz,
            (out@.len() == 0) == (g4 && forall|x: int| 0 <= x < i ==> rec_usable(#[trigger] recs@[x], *b, cpu_hz, allow)),
            findings_true(out@, *f, recs@, *t, *b, *o, required@, implemented@),
        decreases recs@.len() - i,
    {
        let w = rec_why(&recs[i], b, cpu_hz, allow);
        if w.hash || w.clock || w.icache || w.placeholder {
            out.push(Finding::Record(i, w));
        }
        i += 1;
    }
    let ghost g5 = out@.len() == 0;
    assert(g5 == (g4 && ok_records(recs@, *b, cpu_hz, allow)));
    i = 0;
    while i < recs.len()
        invariant
            i <= recs@.len(),
            allow == o.allow_placeholders,
            cpu_hz == f.cpu_hz,
            (out@.len() == 0) == (g5 && forall|x: int, m: int| 0 <= x < i ==> !inconsistent(recs@, *b, cpu_hz, allow, x, m)),
            findings_true(out@, *f, recs@, *t, *b, *o, required@, implemented@),
        decreases recs@.len() - i,
    {
        let ghost before = out@.len() == 0;
        let ghost mut found = false;
        if text_is(&recs[i].method, "static") && usable(&recs[i], b, cpu_hz, allow) {
            match first_measured(recs, b, cpu_hz, allow, i) {
                Some(m) => {
                    let seen = recs[m].observed.unwrap();
                    if seen > recs[i].wcet {
                        out.push(Finding::Inconsistent(i, m));
                        proof {
                            found = true;
                            assert(inconsistent(recs@, *b, cpu_hz, allow, i as int, m as int));
                        }
                    } else {
                        proof {
                            assert forall|m2: int| !inconsistent(recs@, *b, cpu_hz, allow, i as int, m2) by {
                                if inconsistent(recs@, *b, cpu_hz, allow, i as int, m2) {
                                    assert(first_witness(recs@, *b, cpu_hz, allow, i as int, m2));
                                    assert(witness(recs@, *b, cpu_hz, allow, i as int, m as int));
                                    assert(witness(recs@, *b, cpu_hz, allow, i as int, m2));
                                    assert(m2 == m);
                                }
                            }
                        }
                    }
                }
                None => {
                    proof {
                        assert forall|m2: int| !inconsistent(recs@, *b, cpu_hz, allow, i as int, m2) by {
                            if inconsistent(recs@, *b, cpu_hz, allow, i as int, m2) {
                                assert(witness(recs@, *b, cpu_hz, allow, i as int, m2));
                            }
                        }
                    }
                }
            }
        }
        proof {
            assert(found == exists|m2: int| inconsistent(recs@, *b, cpu_hz, allow, i as int, m2));
            assert((out@.len() == 0) == (before && !found));
        }
        i += 1;
    }
    let ghost g6a = out@.len() == 0;
    assert(g6a == (g5 && ok_consistent(recs@, *b, cpu_hz, allow)));
    i = 0;
    while i < recs.len()
        invariant
            i <= recs@.len(),
            (out@.len() == 0) == (g6a && forall|x: int| 0 <= x < i ==> rec_bounded(#[trigger] recs@[x])),
            findings_true(out@, *f, recs@, *t, *b, *o, required@, implemented@),
        decreases recs@.len() - i,
    {
        match recs[i].observed {
            Some(seen) => {
                if !margin_ok(seen, recs[i].margin, recs[i].wcet) {
                    out.push(Finding::RecObserved(i));
                }
            }
            None => {}
        }
        i += 1;
    }
    let ghost g6 = out@.len() == 0;
    assert(g6 == (g6a && ok_rec_observed(recs@)));
    if !contains(&b.hashes, &t.binary_hash) && !contains(&b.hil_hashes, &t.binary_hash) {
        out.push(Finding::TimingBinary);
    }
    if !(t.icache == b.icache) {
        out.push(Finding::TimingIcache);
    }
    let ghost g7 = out@.len() == 0;
    assert(g7 == (g6 && ok_binary(*t, *b) && t.icache@ == b.icache@));
    i = 0;
    while i < t.parameters.len()
        invariant
            i <= t.parameters@.len(),
            (out@.len() == 0) == (g7 && forall|x: int| 0 <= x < i ==> par_bounded(#[trigger] t.parameters@[x])),
            findings_true(out@, *f, recs@, *t, *b, *o, required@, implemented@),
        decreases t.parameters@.len() - i,
    {
        match t.parameters[i].observed {
            Some(seen) => {
                if !margin_ok(seen, t.parameters[i].margin, t.parameters[i].cycles) {
                    out.push(Finding::Observed(i));
                }
            }
            None => {}
        }
        i += 1;
    }
    let ghost g8 = out@.len() == 0;
    assert(g8 == (g7 && ok_observed(t.parameters@)));
    if t.clock_hz != cpu_hz {
        out.push(Finding::TimingClock);
    }
    if lacks(&t.parameters, required) {
        out.push(Finding::Missing);
    }
    let ghost g9 = out@.len() == 0;
    assert(g9 == (g8 && t.clock_hz == f.cpu_hz && !lacking(t.parameters@, required@)));
    i = 0;
    while i < t.parameters.len()
        invariant
            i <= t.parameters@.len(),
            allow == o.allow_placeholders,
            (out@.len() == 0) == (g9 && forall|x: int| 0 <= x < i ==> ((#[trigger] t.parameters@[x]).method@ == "placeholder"@ ==> allow)),
            findings_true(out@, *f, recs@, *t, *b, *o, required@, implemented@),
        decreases t.parameters@.len() - i,
    {
        if text_is(&t.parameters[i].method, "placeholder") && !allow {
            out.push(Finding::Placeholder(i));
        }
        i += 1;
    }
    assert((out@.len() == 0) == (g9 && ok_placeholders(t.parameters@, allow)));
    out
}

} // verus!

verus! {

// ---------------------------------------------------- names to indices --

/// `p` is the last Partition of the id (the one a map from ids keeps).
pub open spec fn part_last(f: Front, id: Seq<char>, p: int) -> bool {
    &&& 0 <= p < f.partitions@.len()
    &&& f.partitions@[p].id@ == id
    &&& forall|q: int| p < q < f.partitions@.len() ==> (#[trigger] f.partitions@[q]).id@ != id
}

pub fn partition_of(f: &Front, id: &String) -> (r: Option<usize>)
    ensures
        match r {
            Some(p) => part_last(*f, id@, p as int),
            None => forall|q: int| 0 <= q < f.partitions@.len() ==> (#[trigger] f.partitions@[q]).id@ != id@,
        },
{
    let mut found: Option<usize> = None;
    let mut i: usize = 0;
    while i < f.partitions.len()
        invariant
            i <= f.partitions@.len(),
            match found {
                Some(p) => p < i && f.partitions@[p as int].id@ == id@ && forall|q: int| p < q < i ==> (#[trigger] f.partitions@[q]).id@ != id@,
                None => forall|q: int| 0 <= q < i ==> (#[trigger] f.partitions@[q]).id@ != id@,
            },
        decreases f.partitions@.len() - i,
    {
        if f.partitions[i].id == *id {
            found = Some(i);
        }
        i += 1;
    }
    found
}

/// `k` is the first Task of the id.
pub open spec fn task_first(f: Front, id: Seq<char>, k: int) -> bool {
    &&& 0 <= k < f.tasks@.len()
    &&& f.tasks@[k].id@ == id
    &&& forall|q: int| 0 <= q < k ==> (#[trigger] f.tasks@[q]).id@ != id
}

pub fn task_index(f: &Front, id: &String) -> (r: Option<usize>)
    ensures
        match r {
            Some(k) => task_first(*f, id@, k as int),
            None => forall|q: int| 0 <= q < f.tasks@.len() ==> (#[trigger] f.tasks@[q]).id@ != id@,
        },
{
    let mut i: usize = 0;
    while i < f.tasks.len()
        invariant i <= f.tasks@.len(), forall|q: int| 0 <= q < i ==> (#[trigger] f.tasks@[q]).id@ != id@,
        decreases f.tasks@.len() - i,
    {
        if f.tasks[i].id == *id {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// `x` is the first Endpoint of the id.
pub open spec fn ep_first(f: Front, e: Seq<char>, x: int) -> bool {
    &&& 0 <= x < f.endpoints@.len()
    &&& f.endpoints@[x].id@ == e
    &&& forall|q: int| 0 <= q < x ==> (#[trigger] f.endpoints@[q]).id@ != e
}

pub fn endpoint_index(f: &Front, id: &String) -> (r: Option<usize>)
    ensures
        match r {
            Some(x) => ep_first(*f, id@, x as int),
            None => forall|q: int| 0 <= q < f.endpoints@.len() ==> (#[trigger] f.endpoints@[q]).id@ != id@,
        },
{
    let mut i: usize = 0;
    while i < f.endpoints.len()
        invariant i <= f.endpoints@.len(), forall|q: int| 0 <= q < i ==> (#[trigger] f.endpoints@[q]).id@ != id@,
        decreases f.endpoints@.len() - i,
    {
        if f.endpoints[i].id == *id {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// The Resource name of a Critical_Section site: its text after the last
/// `:`.
pub open spec fn site_name(site: Seq<char>) -> Seq<char> {
    site.subrange(after_last(site, ':'), site.len() as int)
}

/// Resource `r` is one of the Partition whose id ends in `.` and the
/// site's Resource name.
pub open spec fn res_match(f: Front, part: Seq<char>, site: Seq<char>, r: int) -> bool {
    &&& 0 <= r < f.resources@.len()
    &&& f.resources@[r].partition@ == part
    &&& ends_with(f.resources@[r].id@, seq!['.'] + site_name(site))
}

pub open spec fn res_first(f: Front, part: Seq<char>, site: Seq<char>, r: int) -> bool {
    res_match(f, part, site, r) && forall|q: int| 0 <= q < r ==> !res_match(f, part, site, q)
}

pub fn resource_of(f: &Front, part: &String, site: &String) -> (r: Option<usize>)
    ensures
        match r {
            Some(x) => res_first(*f, part@, site@, x as int),
            None => forall|q: int| !res_match(*f, part@, site@, q),
        },
{
    let k = tail_start(site.as_str(), ':');
    let mut i: usize = 0;
    while i < f.resources.len()
        invariant
            i <= f.resources@.len(),
            k as int == after_last(site@, ':'),
            k <= site@.len(),
            forall|q: int| 0 <= q < i ==> !res_match(*f, part@, site@, q),
        decreases f.resources@.len() - i,
    {
        if f.resources[i].partition == *part && dot_suffix(f.resources[i].id.as_str(), site.as_str(), k) {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// An Endpoint role's name `endpoint.role` in its two parts
/// (`split_once('.')`; the whole text and nothing when it has no `.`).
pub open spec fn split_dot(er: Seq<char>, e: Seq<char>, r: Seq<char>) -> bool {
    ||| exists|k: int| #[trigger] first_of(er, '.', k) && e == er.subrange(0, k) && r == er.subrange(k + 1, er.len() as int)
    ||| (forall|j: int| 0 <= j < er.len() ==> er[j] != '.') && e == er && r.len() == 0
}

/// `y` is the Endpoint's first role of the name.
pub open spec fn role_first(ep: EpF, r: Seq<char>, y: int) -> bool {
    &&& 0 <= y < ep.roles@.len()
    &&& ep.roles@[y].role@ == r
    &&& forall|q: int| 0 <= q < y ==> (#[trigger] ep.roles@[q]).role@ != r
}

/// No role of the Endpoint has the name.
pub open spec fn no_role(ep: EpF, r: Seq<char>) -> bool {
    forall|y: int| 0 <= y < ep.roles@.len() ==> (#[trigger] ep.roles@[y]).role@ != r
}

/// The operations per Job of role `r` of Endpoint `e`: the declared count
/// of the first such role of the first such Endpoint, 1 when the model
/// declares none.
pub open spec fn declared_ops(f: Front, e: Seq<char>, r: Seq<char>, ops: u64) -> bool {
    ||| exists|x: int, y: int| #[trigger] ep_first(f, e, x) && #[trigger] role_first(f.endpoints@[x], r, y) && ops == f.endpoints@[x].roles@[y].ops
    ||| ops == 1 && forall|x: int| 0 <= x < f.endpoints@.len() ==> (#[trigger] f.endpoints@[x]).id@ != e
    ||| ops == 1 && exists|x: int| #[trigger] ep_first(f, e, x) && no_role(f.endpoints@[x], r)
}

/// The operations per Job of the role a Task names as `endpoint.role`.
pub open spec fn role_ops(f: Front, er: Seq<char>, ops: u64) -> bool {
    exists|e: Seq<char>, r: Seq<char>| #[trigger] split_dot(er, e, r) && declared_ops(f, e, r, ops)
}

pub fn ops_of(f: &Front, er: &String) -> (ops: u64)
    ensures role_ops(*f, er@, ops),
{
    let s = er.as_str();
    let n = s.unicode_len();
    let (to_e, from_r) = match find_char(s, '.') {
        Some(k) => (k, k + 1),
        None => (n, n),
    };
    let ghost e = er@.subrange(0, to_e as int);
    let ghost r = er@.subrange(from_r as int, n as int);
    proof {
        if to_e == n {
            assert(e =~= er@);
        } else {
            assert(first_of(er@, '.', to_e as int));
        }
        assert(split_dot(er@, e, r));
    }
    let mut x: usize = 0;
    while x < f.endpoints.len()
        invariant
            x <= f.endpoints@.len(),
            to_e <= n,
            from_r <= n,
            n == er@.len(),
            s@ == er@,
            e == er@.subrange(0, to_e as int),
            r == er@.subrange(from_r as int, n as int),
            split_dot(er@, e, r),
            forall|q: int| 0 <= q < x ==> (#[trigger] f.endpoints@[q]).id@ != e,
        decreases f.endpoints@.len() - x,
    {
        if seg_eq(s, 0, to_e, f.endpoints[x].id.as_str()) {
            proof {
                assert(ep_first(*f, e, x as int));
            }
            let mut y: usize = 0;
            while y < f.endpoints[x as usize].roles.len()
                invariant
                    x < f.endpoints@.len(),
                    y <= f.endpoints@[x as int].roles@.len(),
                    from_r <= n,
                    n == er@.len(),
                    s@ == er@,
                    r == er@.subrange(from_r as int, n as int),
                    ep_first(*f, e, x as int),
                    split_dot(er@, e, r),
                    forall|q: int| 0 <= q < y ==> (#[trigger] f.endpoints@[x as int].roles@[q]).role@ != r,
                decreases f.endpoints@[x as int].roles@.len() - y,
            {
                if seg_eq(s, from_r, n, f.endpoints[x].roles[y].role.as_str()) {
                    let ops = f.endpoints[x].roles[y].ops as u64;
                    proof {
                        assert(role_first(f.endpoints@[x as int], r, y as int));
                        assert(declared_ops(*f, e, r, ops));
                    }
                    return ops;
                }
                y += 1;
            }
            proof {
                assert(no_role(f.endpoints@[x as int], r));
                assert(declared_ops(*f, e, r, 1));
            }
            return 1;
        }
        x += 1;
    }
    proof {
        assert(declared_ops(*f, e, r, 1));
    }
    1
}

// ------------------------------------------------------------ one Task --

/// One Task resolved: its row of the Task set, its period and deadline,
/// its sites in order, and where each came from.
pub struct TaskOut {
    pub task: TaskIn,
    pub window: Window,
    /// One per Critical_Section site, then a send and a receive per
    /// Endpoint role.
    pub sites: Vec<Site>,
    /// The Task's Partition, by index.
    pub part: usize,
    /// The WCET_Record of the Task entry.
    pub entry: usize,
    /// The WCET_Record and the Resource of each Critical_Section site.
    pub site_rec: Vec<usize>,
    pub site_res: Vec<usize>,
    /// The operations per Job of each Endpoint role.
    pub ops: Vec<u64>,
}

pub open spec fn ops_sum(ops: Seq<u64>, n: int) -> int
    decreases n,
{
    if n <= 0 {
        0
    } else {
        ops_sum(ops, n - 1) + ops[n - 1] as int
    }
}

proof fn lemma_ops_sum_push(ops: Seq<u64>, v: u64, n: int)
    requires 0 <= n <= ops.len(),
    ensures ops_sum(ops.push(v), n) == ops_sum(ops, n),
    decreases n,
{
    if n > 0 {
        lemma_ops_sum_push(ops, v, n - 1);
        assert(ops.push(v)[n - 1] == ops[n - 1]);
    }
}

/// A Task's period or MIT in ticks (`Task::window_ticks`).
pub open spec fn window_ticks(t: TaskF) -> u64 {
    if t.period_ticks is Some {
        t.period_ticks.unwrap()
    } else if t.mit_ticks is Some {
        t.mit_ticks.unwrap()
    } else {
        0
    }
}

/// Site `s` of Task `i` (R28.2, R29.2): the WCET of the site's record with
/// the lock's two Kernel entries, and the Ceiling of its Resource.
///
/// 2026-12-20 (the audit of that day, H7; R29.2 amended): a site's record
/// is the execution from the lock's return to the unlock's entry. While
/// the Critical_Section blocks a higher Task, the unlock's entry is still
/// to come, and the lock's own entry may be in progress when that Task
/// arrives; the run of the timing proof spends both from the section's
/// allowance (`Sched/Run.lean`, `lock` and `unlock`). Until this date the
/// site's WCET was the record's alone. `p` holds the charged parameters,
/// so each of the two is a whole entry.
pub open spec fn cs_site_ok(f: Front, recs: Seq<Rec>, b: Build, o: Opts, p: Params, i: int, sites: Seq<Site>, site_rec: Seq<usize>, site_res: Seq<usize>, s: int) -> bool {
    let t = f.tasks@[i];
    &&& picked(recs, b, f.cpu_hz, o, t.cs_sites@[s]@, site_rec[s] as int)
    &&& res_first(f, t.partition@, t.cs_sites@[s]@, site_res[s] as int)
    &&& sites[s].task == i as usize
    &&& sites[s].ceiling == f.resources@[site_res[s] as int].ceiling
    &&& sites[s].wcet as int == recs[site_rec[s] as int].wcet as int + p.lock_in as int + p.lock_out as int
    &&& !sites[s].endpoint
}

/// Endpoint role `r` of Task `i` (R40.2): its operations per Job and its
/// two sites.
pub open spec fn role_ok(f: Front, p: Params, i: int, sites: Seq<Site>, ops: Seq<u64>, r: int) -> bool {
    let t = f.tasks@[i];
    let base = t.cs_sites@.len() + 2 * r;
    &&& role_ops(f, t.endpoint_roles@[r]@, ops[r])
    &&& sites[base] == terms::endpoint_site(i as usize, p.send)
    &&& sites[base + 1] == terms::endpoint_site(i as usize, p.recv)
}

/// `x` is Task `i` of the model, resolved.
pub open spec fn one_ok(f: Front, recs: Seq<Rec>, b: Build, o: Opts, p: Params, i: int, x: TaskOut) -> bool {
    let t = f.tasks@[i];
    &&& part_last(f, t.partition@, x.part as int)
    &&& x.task.priority == t.priority
    &&& x.task.partition == x.part as u32
    &&& x.task.budget == t.budget_cycles as u64
    &&& x.task.stops_overruns == (f.partitions@[x.part as int].overrun@ != "RECORD_AND_CONTINUE"@)
    &&& x.task.periodic == (t.kind@ == "periodic"@)
    &&& x.task.defer == (t.mit_policy is Some && t.mit_policy.unwrap()@ == "defer"@)
    &&& x.task.endpoint_cost as int == ops_sum(x.ops@, x.ops@.len() as int) * terms::endpoint_op(p)
    &&& picked(recs, b, f.cpu_hz, o, t.id@, x.entry as int)
    &&& recs[x.entry as int].wcet <= t.budget_cycles
    &&& f.tick_hz > 0
    &&& x.window.period as int == (window_ticks(t) as int * f.cpu_hz as int) / (f.tick_hz as int)
    &&& x.window.deadline as int == (t.deadline_ticks as int * f.cpu_hz as int) / (f.tick_hz as int)
    &&& x.site_rec@.len() == t.cs_sites@.len()
    &&& x.site_res@.len() == t.cs_sites@.len()
    &&& x.ops@.len() == t.endpoint_roles@.len()
    &&& x.sites@.len() == t.cs_sites@.len() + 2 * t.endpoint_roles@.len()
    &&& forall|s: int| 0 <= s < t.cs_sites@.len() ==> #[trigger] cs_site_ok(f, recs, b, o, p, i, x.sites@, x.site_rec@, x.site_res@, s)
    &&& forall|r: int| 0 <= r < t.endpoint_roles@.len() ==> #[trigger] role_ok(f, p, i, x.sites@, x.ops@, r)
    &&& forall|k: int| 0 <= k < x.sites@.len() ==> (#[trigger] x.sites@[k]).task == i
}

/// Why the Task set cannot be resolved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// R29.8: no clock ratio.
    TickZero,
    /// R28.1: the Task names no Partition of the model.
    Partition(usize),
    /// R28.2: the Task entry has no usable record.
    NoEntry(usize),
    /// R28.4: the Task's record (the second index) is above its Budget.
    OverBudget(usize, usize),
    /// R28.2: the Task's site (the second index) has no usable record.
    NoSiteRecord(usize, usize),
    /// R28.1: the Task's site names no Resource of its Partition.
    NoResource(usize, usize),
    /// R29.6: the Task's site (the second index) with the lock's two
    /// entries exceeds 64 bits.
    SiteCost(usize, usize),
    /// R29.6: the Task's Endpoint cost, its period, its deadline.
    EndpointCost(usize),
    Period(usize),
    Deadline(usize),
}

/// The Endpoint cost of the Task's first `m` roles does not fit 64 bits.
pub open spec fn cost_over(f: Front, p: Params, i: int, ops: Seq<u64>, m: int) -> bool {
    &&& 0 <= m <= f.tasks@[i].endpoint_roles@.len()
    &&& ops.len() == m
    &&& forall|r: int| 0 <= r < m ==> role_ops(f, (#[trigger] f.tasks@[i].endpoint_roles@[r])@, ops[r])
    &&& ops_sum(ops, m) * terms::endpoint_op(p) > terms::u64_max()
}

/// The refusal is true of the inputs.
pub open spec fn refusal_true(x: Refusal, f: Front, recs: Seq<Rec>, b: Build, o: Opts, p: Params) -> bool {
    let n = f.tasks@.len();
    match x {
        Refusal::TickZero => f.tick_hz == 0,
        Refusal::Partition(i) => i < n && forall|q: int| 0 <= q < f.partitions@.len() ==> (#[trigger] f.partitions@[q]).id@ != f.tasks@[i as int].partition@,
        Refusal::NoEntry(i) => i < n && forall|j: int| !cand(recs, b, f.cpu_hz, o.allow_placeholders, f.tasks@[i as int].id@, j),
        Refusal::OverBudget(i, k) => i < n && picked(recs, b, f.cpu_hz, o, f.tasks@[i as int].id@, k as int) && recs[k as int].wcet > f.tasks@[i as int].budget_cycles,
        Refusal::NoSiteRecord(i, s) => i < n && s < f.tasks@[i as int].cs_sites@.len()
            && forall|j: int| !cand(recs, b, f.cpu_hz, o.allow_placeholders, f.tasks@[i as int].cs_sites@[s as int]@, j),
        Refusal::NoResource(i, s) => i < n && s < f.tasks@[i as int].cs_sites@.len()
            && forall|q: int| !res_match(f, f.tasks@[i as int].partition@, f.tasks@[i as int].cs_sites@[s as int]@, q),
        Refusal::SiteCost(i, s) => i < n && s < f.tasks@[i as int].cs_sites@.len()
            && exists|k: int| #[trigger] picked(recs, b, f.cpu_hz, o, f.tasks@[i as int].cs_sites@[s as int]@, k)
                && recs[k].wcet as int + p.lock_in as int + p.lock_out as int > terms::u64_max(),
        Refusal::EndpointCost(i) => i < n && exists|ops: Seq<u64>, m: int| #[trigger] cost_over(f, p, i as int, ops, m),
        Refusal::Period(i) => i < n && f.tick_hz > 0 && (window_ticks(f.tasks@[i as int]) as int * f.cpu_hz as int) / (f.tick_hz as int) > terms::u64_max(),
        Refusal::Deadline(i) => i < n && f.tick_hz > 0 && (f.tasks@[i as int].deadline_ticks as int * f.cpu_hz as int) / (f.tick_hz as int) > terms::u64_max(),
    }
}

pub fn resolve_task(f: &Front, recs: &Vec<Rec>, b: &Build, o: &Opts, p: Params, i: usize) -> (r: Result<TaskOut, Refusal>)
    requires i < f.tasks@.len(), f.tick_hz > 0,
    ensures
        match r {
            Ok(x) => one_ok(*f, recs@, *b, *o, p, i as int, x),
            Err(e) => refusal_true(e, *f, recs@, *b, *o, p),
        },
{
    let ghost t = f.tasks@[i as int];
    let part = match partition_of(f, &f.tasks[i].partition) {
        Some(x) => x,
        None => return Err(Refusal::Partition(i)),
    };
    let stops = !text_is(&f.partitions[part].overrun, "RECORD_AND_CONTINUE");
    let entry = match pick(recs, b, f.cpu_hz, o, &f.tasks[i].id) {
        Some(k) => k,
        None => return Err(Refusal::NoEntry(i)),
    };
    if recs[entry].wcet > f.tasks[i].budget_cycles as u64 {
        return Err(Refusal::OverBudget(i, entry));
    }
    let mut sites: Vec<Site> = Vec::new();
    let mut site_rec: Vec<usize> = Vec::new();
    let mut site_res: Vec<usize> = Vec::new();
    let ncs = f.tasks[i].cs_sites.len();
    let mut s: usize = 0;
    while s < ncs
        invariant
            i < f.tasks@.len(),
            t == f.tasks@[i as int],
            ncs == t.cs_sites@.len(),
            s <= ncs,
            sites@.len() == s,
            site_rec@.len() == s,
            site_res@.len() == s,
            forall|q: int| 0 <= q < s ==> #[trigger] cs_site_ok(*f, recs@, *b, *o, p, i as int, sites@, site_rec@, site_res@, q),
            forall|k: int| 0 <= k < sites@.len() ==> (#[trigger] sites@[k]).task == i,
        decreases ncs - s,
    {
        let k = match pick(recs, b, f.cpu_hz, o, &f.tasks[i].cs_sites[s]) {
            Some(k) => k,
            None => return Err(Refusal::NoSiteRecord(i, s)),
        };
        let res = match resource_of(f, &f.tasks[i].partition, &f.tasks[i].cs_sites[s]) {
            Some(x) => x,
            None => return Err(Refusal::NoResource(i, s)),
        };
        let ghost old_sites = sites@;
        let ghost old_rec = site_rec@;
        let ghost old_res = site_res@;
        let wcet = match plus(recs[k].wcet, p.lock_in) {
            Some(v) => match plus(v, p.lock_out) {
                Some(w) => w,
                None => return Err(Refusal::SiteCost(i, s)),
            },
            None => return Err(Refusal::SiteCost(i, s)),
        };
        sites.push(Site { task: i, ceiling: f.resources[res].ceiling, wcet, endpoint: false });
        site_rec.push(k);
        site_res.push(res);
        proof {
            assert forall|q: int| 0 <= q < s + 1 implies #[trigger] cs_site_ok(*f, recs@, *b, *o, p, i as int, sites@, site_rec@, site_res@, q) by {
                if q < s {
                    assert(cs_site_ok(*f, recs@, *b, *o, p, i as int, old_sites, old_rec, old_res, q));
                }
            }
        }
        s += 1;
    }
    let nr = f.tasks[i].endpoint_roles.len();
    let mut ops: Vec<u64> = Vec::new();
    let mut cost: u64 = 0;
    let mut r: usize = 0;
    while r < nr
        invariant
            i < f.tasks@.len(),
            t == f.tasks@[i as int],
            ncs == t.cs_sites@.len(),
            nr == t.endpoint_roles@.len(),
            r <= nr,
            ops@.len() == r,
            sites@.len() == ncs + 2 * r,
            site_rec@.len() == ncs,
            site_res@.len() == ncs,
            cost as int == ops_sum(ops@, r as int) * terms::endpoint_op(p),
            forall|q: int| 0 <= q < ncs ==> #[trigger] cs_site_ok(*f, recs@, *b, *o, p, i as int, sites@, site_rec@, site_res@, q),
            forall|q: int| 0 <= q < r ==> #[trigger] role_ok(*f, p, i as int, sites@, ops@, q),
            forall|q: int| 0 <= q < r ==> role_ops(*f, (#[trigger] t.endpoint_roles@[q])@, ops@[q]),
            forall|k: int| 0 <= k < sites@.len() ==> (#[trigger] sites@[k]).task == i,
        decreases nr - r,
    {
        let n = ops_of(f, &f.tasks[i].endpoint_roles[r]);
        let (send_site, recv_site) = terms::endpoint_sites(i, p);
        let ghost old_sites = sites@;
        let ghost old_ops = ops@;
        sites.push(send_site);
        sites.push(recv_site);
        proof {
            lemma_ops_sum_push(old_ops, n, r as int);
            assert(old_ops.push(n)[r as int] == n);
            assert(ops_sum(old_ops.push(n), r as int + 1) == ops_sum(old_ops, r as int) + n as int);
            assert((ops_sum(old_ops, r as int) + n as int) * terms::endpoint_op(p) == ops_sum(old_ops, r as int) * terms::endpoint_op(p) + n as int * terms::endpoint_op(p)) by (nonlinear_arith);
        }
        cost = match terms::endpoint_cost_add(cost, n, p) {
            Some(v) => v,
            None => {
                proof {
                    let w = old_ops.push(n);
                    assert forall|q: int| 0 <= q < r + 1 implies role_ops(*f, (#[trigger] f.tasks@[i as int].endpoint_roles@[q])@, w[q]) by {
                        if q < r {
                            assert(w[q] == old_ops[q]);
                        }
                    }
                    assert(cost_over(*f, p, i as int, w, r as int + 1));
                }
                return Err(Refusal::EndpointCost(i));
            }
        };
        ops.push(n);
        proof {
            assert forall|q: int| 0 <= q < ncs implies #[trigger] cs_site_ok(*f, recs@, *b, *o, p, i as int, sites@, site_rec@, site_res@, q) by {
                assert(cs_site_ok(*f, recs@, *b, *o, p, i as int, old_sites, site_rec@, site_res@, q));
            }
            assert forall|q: int| 0 <= q < r + 1 implies #[trigger] role_ok(*f, p, i as int, sites@, ops@, q) by {
                if q < r {
                    assert(role_ok(*f, p, i as int, old_sites, old_ops, q));
                }
            }
        }
        r += 1;
    }
    let wt = match f.tasks[i].period_ticks {
        Some(v) => v,
        None => match f.tasks[i].mit_ticks {
            Some(v) => v,
            None => 0,
        },
    };
    let period = match terms::ticks_to_cycles_down(wt, f.tick_hz, f.cpu_hz) {
        Some(v) => v,
        None => return Err(Refusal::Period(i)),
    };
    let deadline = match terms::ticks_to_cycles_down(f.tasks[i].deadline_ticks, f.tick_hz, f.cpu_hz) {
        Some(v) => v,
        None => return Err(Refusal::Deadline(i)),
    };
    let defer = match &f.tasks[i].mit_policy {
        Some(m) => text_is(m, "defer"),
        None => false,
    };
    Ok(TaskOut {
        task: TaskIn {
            priority: f.tasks[i].priority,
            partition: part as u32,
            budget: f.tasks[i].budget_cycles as u64,
            stops_overruns: stops,
            periodic: text_is(&f.tasks[i].kind, "periodic"),
            defer,
            endpoint_cost: cost,
        },
        window: Window { period, deadline },
        sites,
        part,
        entry,
        site_rec,
        site_res,
        ops,
    })
}

// ---------------------------------------------------------- the Task set --

/// The resolved Task set: what `terms::check_inputs` and
/// `terms::analyse_all` are given.
pub struct Resolved {
    pub tasks: Vec<TaskIn>,
    /// Every Task's sites, Task after Task.
    pub sites: Vec<Site>,
    pub windows: Vec<Window>,
    /// `first[i]`: where Task `i`'s sites start in `sites`; one more entry
    /// than Tasks, the last the number of sites.
    pub first: Vec<usize>,
    pub per: Vec<TaskOut>,
    /// Some Task uses the FPU.
    pub any_fpu: bool,
}

/// Task `i` is resolved in `per[i]`, and its row, its window and its sites
/// stand at its place of the flat lists.
pub open spec fn placed(f: Front, recs: Seq<Rec>, b: Build, o: Opts, p: Params, tasks: Seq<TaskIn>, sites: Seq<Site>, windows: Seq<Window>, first: Seq<usize>, per: Seq<TaskOut>, i: int) -> bool {
    &&& one_ok(f, recs, b, o, p, i, per[i])
    &&& tasks[i] == per[i].task
    &&& windows[i] == per[i].window
    &&& first[i + 1] == first[i] + per[i].sites@.len()
    &&& first[i + 1] <= sites.len()
    &&& forall|s: int| 0 <= s < per[i].sites@.len() ==> sites[first[i] + s] == #[trigger] per[i].sites@[s]
}

pub open spec fn resolved_ok(f: Front, recs: Seq<Rec>, b: Build, o: Opts, p: Params, out: Resolved) -> bool {
    let n = f.tasks@.len() as int;
    &&& out.tasks@.len() == n
    &&& out.windows@.len() == n
    &&& out.per@.len() == n
    &&& out.first@.len() == n + 1
    &&& out.first@[0] == 0
    &&& out.first@[n] == out.sites@.len()
    &&& out.any_fpu == (exists|j: int| 0 <= j < n && (#[trigger] f.tasks@[j]).fpu)
    &&& forall|i: int| 0 <= i < n ==> #[trigger] placed(f, recs, b, o, p, out.tasks@, out.sites@, out.windows@, out.first@, out.per@, i)
    &&& terms::sites_ok(out.tasks@, out.sites@)
}

proof fn lemma_placed_stable(
    f: Front, recs: Seq<Rec>, b: Build, o: Opts, p: Params,
    t1: Seq<TaskIn>, s1: Seq<Site>, w1: Seq<Window>, f1: Seq<usize>, p1: Seq<TaskOut>,
    t2: Seq<TaskIn>, s2: Seq<Site>, w2: Seq<Window>, f2: Seq<usize>, p2: Seq<TaskOut>,
    i: int,
)
    requires
        placed(f, recs, b, o, p, t1, s1, w1, f1, p1, i),
        t2[i] == t1[i],
        w2[i] == w1[i],
        p2[i] == p1[i],
        f2[i] == f1[i],
        f2[i + 1] == f1[i + 1],
        s1.len() <= s2.len(),
        forall|k: int| 0 <= k < s1.len() ==> s2[k] == s1[k],
    ensures placed(f, recs, b, o, p, t2, s2, w2, f2, p2, i),
{
    assert forall|s: int| 0 <= s < p2[i].sites@.len() implies s2[f2[i] + s] == #[trigger] p2[i].sites@[s] by {
        assert(s1[f1[i] + s] == p1[i].sites@[s]);
    }
}

/// R28.1, R28.2, R28.4, R28.7, R29.2, R29.8, R40.2: the Task set, its
/// sites and its windows from the model's names, or the first reason
/// there is none.
pub fn resolve(f: &Front, recs: &Vec<Rec>, b: &Build, o: &Opts, p: Params) -> (r: Result<Resolved, Refusal>)
    ensures
        match r {
            Ok(out) => resolved_ok(*f, recs@, *b, *o, p, out),
            Err(e) => refusal_true(e, *f, recs@, *b, *o, p),
        },
{
    if f.tick_hz == 0 {
        return Err(Refusal::TickZero);
    }
    let n = f.tasks.len();
    let mut tasks: Vec<TaskIn> = Vec::new();
    let mut sites: Vec<Site> = Vec::new();
    let mut windows: Vec<Window> = Vec::new();
    let mut first: Vec<usize> = Vec::new();
    let mut per: Vec<TaskOut> = Vec::new();
    let mut any_fpu = false;
    first.push(0);
    let mut i: usize = 0;
    while i < n
        invariant
            i <= n,
            n == f.tasks@.len(),
            f.tick_hz > 0,
            tasks@.len() == i,
            windows@.len() == i,
            per@.len() == i,
            first@.len() == i + 1,
            first@[0] == 0,
            first@[i as int] == sites@.len(),
            any_fpu == (exists|j: int| 0 <= j < i && (#[trigger] f.tasks@[j]).fpu),
            forall|j: int| 0 <= j < i ==> #[trigger] placed(*f, recs@, *b, *o, p, tasks@, sites@, windows@, first@, per@, j),
            forall|k: int| 0 <= k < sites@.len() ==> (#[trigger] sites@[k]).task < i,
        decreases n - i,
    {
        let x = match resolve_task(f, recs, b, o, p, i) {
            Ok(x) => x,
            Err(e) => return Err(e),
        };
        let ghost t1 = tasks@;
        let ghost s1 = sites@;
        let ghost w1 = windows@;
        let ghost f1 = first@;
        let ghost p1 = per@;
        let ghost base = sites@.len();
        let m = x.sites.len();
        let mut s: usize = 0;
        while s < m
            invariant
                s <= m,
                m == x.sites@.len(),
                base == s1.len(),
                sites@.len() == base + s,
                forall|k: int| 0 <= k < base ==> sites@[k] == #[trigger] s1[k],
                forall|q: int| 0 <= q < s ==> sites@[base + q] == #[trigger] x.sites@[q],
            decreases m - s,
        {
            sites.push(x.sites[s]);
            s += 1;
        }
        if f.tasks[i].fpu {
            any_fpu = true;
        }
        tasks.push(x.task);
        windows.push(x.window);
        first.push(sites.len());
        per.push(x);
        proof {
            assert forall|j: int| 0 <= j < i + 1 implies #[trigger] placed(*f, recs@, *b, *o, p, tasks@, sites@, windows@, first@, per@, j) by {
                if j < i {
                    assert(placed(*f, recs@, *b, *o, p, t1, s1, w1, f1, p1, j));
                    lemma_placed_stable(*f, recs@, *b, *o, p, t1, s1, w1, f1, p1, tasks@, sites@, windows@, first@, per@, j);
                } else {
                    assert(per@[i as int] == x);
                    assert(one_ok(*f, recs@, *b, *o, p, i as int, x));
                }
            }
            assert forall|k: int| 0 <= k < sites@.len() implies (#[trigger] sites@[k]).task < i + 1 by {
                if k >= base {
                    assert(sites@[base + (k - base)] == x.sites@[k - base]);
                } else {
                    assert(s1[k].task < i);
                }
            }
            assert(f.tasks@[i as int].fpu ==> any_fpu);
        }
        i += 1;
    }
    Ok(Resolved { tasks, sites, windows, first, per, any_fpu })
}

// ------------------------------------- every record that is lacking --

/// R28.2, R28.4: the refusals the report is to list in full: an item
/// without a usable record, a Task whose record is above its Budget.
pub open spec fn shortfall(x: Refusal) -> bool {
    x is NoEntry || x is OverBudget || x is NoSiteRecord
}

/// The refusal is one of the three and true of the inputs (the clauses of
/// `refusal_true`, which take no Kernel_Timing_Parameter).
pub open spec fn shortfall_true(x: Refusal, f: Front, recs: Seq<Rec>, b: Build, o: Opts) -> bool {
    let n = f.tasks@.len();
    match x {
        Refusal::NoEntry(i) => i < n && forall|j: int| !cand(recs, b, f.cpu_hz, o.allow_placeholders, f.tasks@[i as int].id@, j),
        Refusal::OverBudget(i, k) => i < n && picked(recs, b, f.cpu_hz, o, f.tasks@[i as int].id@, k as int) && recs[k as int].wcet > f.tasks@[i as int].budget_cycles,
        Refusal::NoSiteRecord(i, s) => i < n && s < f.tasks@[i as int].cs_sites@.len()
            && forall|j: int| !cand(recs, b, f.cpu_hz, o.allow_placeholders, f.tasks@[i as int].cs_sites@[s as int]@, j),
        _ => false,
    }
}

/// A true shortfall is a true refusal, whatever the parameters.
pub proof fn lemma_shortfall_is_refusal(x: Refusal, f: Front, recs: Seq<Rec>, b: Build, o: Opts, p: Params)
    requires shortfall_true(x, f, recs, b, o),
    ensures shortfall(x), refusal_true(x, f, recs, b, o, p),
{
}

/// The list names Task `x`'s entry when it has no usable record, and the
/// Task when its record is above its Budget.
pub open spec fn entry_listed(f: Front, recs: Seq<Rec>, b: Build, o: Opts, out: Seq<Refusal>, x: int) -> bool {
    let t = f.tasks@[x];
    &&& (forall|j: int| !cand(recs, b, f.cpu_hz, o.allow_placeholders, t.id@, j)) ==> out.contains(Refusal::NoEntry(x as usize))
    &&& forall|k: int| #[trigger] picked(recs, b, f.cpu_hz, o, t.id@, k) && recs[k].wcet > t.budget_cycles ==> out.contains(Refusal::OverBudget(x as usize, k as usize))
}

/// The list names site `s` of Task `x` when it has no usable record.
pub open spec fn site_listed(f: Front, recs: Seq<Rec>, b: Build, o: Opts, out: Seq<Refusal>, x: int, s: int) -> bool {
    (forall|j: int| !cand(recs, b, f.cpu_hz, o.allow_placeholders, f.tasks@[x].cs_sites@[s]@, j)) ==> out.contains(Refusal::NoSiteRecord(x as usize, s as usize))
}

pub open spec fn task_listed(f: Front, recs: Seq<Rec>, b: Build, o: Opts, out: Seq<Refusal>, x: int) -> bool {
    &&& entry_listed(f, recs, b, o, out, x)
    &&& forall|s: int| 0 <= s < f.tasks@[x].cs_sites@.len() ==> #[trigger] site_listed(f, recs, b, o, out, x, s)
}

proof fn lemma_push_keeps(s: Seq<Refusal>, y: Refusal)
    ensures
        s.push(y).contains(y),
        forall|x: Refusal| s.contains(x) ==> #[trigger] s.push(y).contains(x),
{
    assert(s.push(y)[s.len() as int] == y);
    assert forall|x: Refusal| s.contains(x) implies #[trigger] s.push(y).contains(x) by {
        let i = choose|i: int| 0 <= i < s.len() && s[i] == x;
        assert(s.push(y)[i] == x);
    }
}

proof fn lemma_site_kept(f: Front, recs: Seq<Rec>, b: Build, o: Opts, out: Seq<Refusal>, y: Refusal, x: int, s: int)
    requires site_listed(f, recs, b, o, out, x, s),
    ensures site_listed(f, recs, b, o, out.push(y), x, s),
{
    lemma_push_keeps(out, y);
}

proof fn lemma_entry_kept(f: Front, recs: Seq<Rec>, b: Build, o: Opts, out: Seq<Refusal>, y: Refusal, x: int)
    requires entry_listed(f, recs, b, o, out, x),
    ensures entry_listed(f, recs, b, o, out.push(y), x),
{
    lemma_push_keeps(out, y);
}

proof fn lemma_tasks_kept(f: Front, recs: Seq<Rec>, b: Build, o: Opts, out: Seq<Refusal>, y: Refusal, n: int)
    requires forall|x: int| 0 <= x < n ==> #[trigger] task_listed(f, recs, b, o, out, x),
    ensures forall|x: int| 0 <= x < n ==> #[trigger] task_listed(f, recs, b, o, out.push(y), x),
{
    assert forall|x: int| 0 <= x < n implies #[trigger] task_listed(f, recs, b, o, out.push(y), x) by {
        assert(task_listed(f, recs, b, o, out, x));
        lemma_entry_kept(f, recs, b, o, out, y, x);
        assert forall|s: int| 0 <= s < f.tasks@[x].cs_sites@.len() implies #[trigger] site_listed(f, recs, b, o, out.push(y), x, s) by {
            assert(site_listed(f, recs, b, o, out, x, s));
            lemma_site_kept(f, recs, b, o, out, y, x, s);
        }
    }
}

/// R28.2, R28.4 (the audit of 2026-12-05, finding 66): every Task entry
/// and every Critical_Section site without a usable record, and every
/// Task whose record is above its Budget, in the model's order. Each
/// entry of the list is true of the inputs, and the list is complete:
/// an item without a usable record, and a Task whose record (R28.7) is
/// above its Budget, is in it. `resolve` stops at the first of them;
/// until 2026-12-06 the report named that one alone.
pub fn shortfalls(f: &Front, recs: &Vec<Rec>, b: &Build, o: &Opts) -> (out: Vec<Refusal>)
    ensures
        forall|k: int| 0 <= k < out@.len() ==> shortfall_true(#[trigger] out@[k], *f, recs@, *b, *o),
        forall|x: int| 0 <= x < f.tasks@.len() ==> #[trigger] task_listed(*f, recs@, *b, *o, out@, x),
{
    let mut out: Vec<Refusal> = Vec::new();
    let n = f.tasks.len();
    let mut i: usize = 0;
    while i < n
        invariant
            i <= n,
            n == f.tasks@.len(),
            forall|k: int| 0 <= k < out@.len() ==> shortfall_true(#[trigger] out@[k], *f, recs@, *b, *o),
            forall|x: int| 0 <= x < i ==> #[trigger] task_listed(*f, recs@, *b, *o, out@, x),
        decreases n - i,
    {
        let ghost t = f.tasks@[i as int];
        match pick(recs, b, f.cpu_hz, o, &f.tasks[i].id) {
            None => {
                proof {
                    lemma_tasks_kept(*f, recs@, *b, *o, out@, Refusal::NoEntry(i), i as int);
                    lemma_push_keeps(out@, Refusal::NoEntry(i));
                }
                out.push(Refusal::NoEntry(i));
            }
            Some(k) => {
                if recs[k].wcet > f.tasks[i].budget_cycles as u64 {
                    proof {
                        lemma_tasks_kept(*f, recs@, *b, *o, out@, Refusal::OverBudget(i, k), i as int);
                        lemma_push_keeps(out@, Refusal::OverBudget(i, k));
                    }
                    out.push(Refusal::OverBudget(i, k));
                }
                proof {
                    assert(cand(recs@, *b, f.cpu_hz, o.allow_placeholders, t.id@, k as int));
                    assert forall|k2: int| #[trigger] picked(recs@, *b, f.cpu_hz, *o, t.id@, k2) implies k2 == k by {
                        lemma_picked_unique(recs@, *b, f.cpu_hz, *o, t.id@, k as int, k2);
                    }
                }
            }
        }
        assert(entry_listed(*f, recs@, *b, *o, out@, i as int));
        let ncs = f.tasks[i].cs_sites.len();
        let mut s: usize = 0;
        while s < ncs
            invariant
                i < n,
                n == f.tasks@.len(),
                t == f.tasks@[i as int],
                ncs == t.cs_sites@.len(),
                s <= ncs,
                forall|k: int| 0 <= k < out@.len() ==> shortfall_true(#[trigger] out@[k], *f, recs@, *b, *o),
                forall|x: int| 0 <= x < i ==> #[trigger] task_listed(*f, recs@, *b, *o, out@, x),
                entry_listed(*f, recs@, *b, *o, out@, i as int),
                forall|q: int| 0 <= q < s ==> #[trigger] site_listed(*f, recs@, *b, *o, out@, i as int, q),
            decreases ncs - s,
        {
            match pick(recs, b, f.cpu_hz, o, &f.tasks[i].cs_sites[s]) {
                None => {
                    let ghost y = Refusal::NoSiteRecord(i, s);
                    proof {
                        lemma_tasks_kept(*f, recs@, *b, *o, out@, y, i as int);
                        lemma_entry_kept(*f, recs@, *b, *o, out@, y, i as int);
                        assert forall|q: int| 0 <= q < s implies #[trigger] site_listed(*f, recs@, *b, *o, out@.push(y), i as int, q) by {
                            lemma_site_kept(*f, recs@, *b, *o, out@, y, i as int, q);
                        }
                        lemma_push_keeps(out@, y);
                    }
                    out.push(Refusal::NoSiteRecord(i, s));
                }
                Some(k) => {
                    proof {
                        assert(cand(recs@, *b, f.cpu_hz, o.allow_placeholders, t.cs_sites@[s as int]@, k as int));
                    }
                }
            }
            assert(site_listed(*f, recs@, *b, *o, out@, i as int, s as int));
            s += 1;
        }
        assert(task_listed(*f, recs@, *b, *o, out@, i as int));
        i += 1;
    }
    out
}

// ------------------------------------------------------------ the chains --

/// The Endpoint has a role of the Task.
pub open spec fn has_role_of(ep: EpF, task: Seq<char>) -> bool {
    exists|r: int| 0 <= r < ep.roles@.len() && (#[trigger] ep.roles@[r]).task@ == task
}

pub fn role_of(ep: &EpF, task: &String) -> (r: bool)
    ensures r == has_role_of(*ep, task@),
{
    let mut i: usize = 0;
    while i < ep.roles.len()
        invariant i <= ep.roles@.len(), forall|q: int| 0 <= q < i ==> (#[trigger] ep.roles@[q]).task@ != task@,
        decreases ep.roles@.len() - i,
    {
        if ep.roles[i].task == *task {
            return true;
        }
        i += 1;
    }
    false
}

/// Channel `c` of the Endpoint runs from role `x` to role `y` and carries
/// a message (its bound is above zero).
pub open spec fn chan_carries(ep: EpF, c: int, x: int, y: int) -> bool {
    &&& 0 <= c < ep.channels@.len()
    &&& ep.channels@[c].from@ == ep.roles@[x].role@
    &&& ep.channels@[c].to@ == ep.roles@[y].role@
    &&& ep.channels@[c].k > 0
}

/// Role `x` is the first Task's, role `y` the second's, and a message
/// travels from `x` to `y`: always between two roles of the plain form,
/// for a Protocol when the model lists the directed channel with a bound
/// above zero.
pub open spec fn flow_f(ep: EpF, x: int, y: int, from: Seq<char>, to: Seq<char>) -> bool {
    &&& 0 <= x < ep.roles@.len()
    &&& 0 <= y < ep.roles@.len()
    &&& x != y
    &&& ep.roles@[x].task@ == from
    &&& ep.roles@[y].task@ == to
    &&& (!ep.protocol || exists|c: int| #[trigger] chan_carries(ep, c, x, y))
}

/// The Endpoint carries a message from the first Task to the second
/// (2026-12-05: the direction of a chain's hop, which the Generator
/// refuses to derive against; the Analyzer checks the model it is given).
pub open spec fn flows_f(ep: EpF, from: Seq<char>, to: Seq<char>) -> bool {
    exists|x: int, y: int| #[trigger] flow_f(ep, x, y, from, to)
}

fn chan_listed(ep: &EpF, x: usize, y: usize) -> (r: bool)
    requires x < ep.roles@.len(), y < ep.roles@.len(),
    ensures r == exists|c: int| #[trigger] chan_carries(*ep, c, x as int, y as int),
{
    let mut c: usize = 0;
    while c < ep.channels.len()
        invariant
            c <= ep.channels@.len(),
            x < ep.roles@.len(),
            y < ep.roles@.len(),
            forall|q: int| 0 <= q < c ==> !#[trigger] chan_carries(*ep, q, x as int, y as int),
        decreases ep.channels@.len() - c,
    {
        if ep.channels[c].from == ep.roles[x].role && ep.channels[c].to == ep.roles[y].role && ep.channels[c].k > 0 {
            assert(chan_carries(*ep, c as int, x as int, y as int));
            return true;
        }
        c += 1;
    }
    false
}

pub fn flows_fx(ep: &EpF, from: &String, to: &String) -> (r: bool)
    ensures r == flows_f(*ep, from@, to@),
{
    let n = ep.roles.len();
    let mut x: usize = 0;
    while x < n
        invariant
            x <= n,
            n == ep.roles@.len(),
            forall|p: int, q: int| 0 <= p < x ==> !#[trigger] flow_f(*ep, p, q, from@, to@),
        decreases n - x,
    {
        if ep.roles[x].task == *from {
            let mut y: usize = 0;
            while y < n
                invariant
                    y <= n,
                    x < n,
                    n == ep.roles@.len(),
                    ep.roles@[x as int].task@ == from@,
                    forall|q: int| 0 <= q < y ==> !#[trigger] flow_f(*ep, x as int, q, from@, to@),
                decreases n - y,
            {
                if x != y && ep.roles[y].task == *to && (!ep.protocol || chan_listed(ep, x, y)) {
                    assert(flow_f(*ep, x as int, y as int, from@, to@));
                    return true;
                }
                y += 1;
            }
        }
        x += 1;
    }
    false
}

/// The Endpoint has a role of that name held by the Task.
pub open spec fn named(ep: EpF, role: Seq<char>, task: Seq<char>) -> bool {
    exists|r: int| 0 <= r < ep.roles@.len() && (#[trigger] ep.roles@[r]).role@ == role && ep.roles@[r].task@ == task
}

fn named_x(ep: &EpF, role: &String, task: &String) -> (r: bool)
    ensures r == named(*ep, role@, task@),
{
    let mut i: usize = 0;
    while i < ep.roles.len()
        invariant i <= ep.roles@.len(), forall|q: int| 0 <= q < i ==> !((#[trigger] ep.roles@[q]).role@ == role@ && ep.roles@[q].task@ == task@),
        decreases ep.roles@.len() - i,
    {
        if ep.roles[i].role == *role && ep.roles[i].task == *task {
            return true;
        }
        i += 1;
    }
    false
}

/// The largest bound among the first `n` listed channels that run from a
/// role of the first Task to a role of the second.
pub open spec fn chan_max(ep: EpF, from: Seq<char>, to: Seq<char>, n: int) -> int
    decreases n,
{
    if n <= 0 {
        0
    } else {
        let m = chan_max(ep, from, to, n - 1);
        let ch = ep.channels@[n - 1];
        if named(ep, ch.from@, from) && named(ep, ch.to@, to) && ch.k as int > m { ch.k as int } else { m }
    }
}

/// The messages that can wait on a hop (audit of 2026-12-20, M9): for a
/// Protocol the largest bound of a channel from the first Task's roles to
/// the second's (R41.1), for the plain form the Endpoint's capacity.
pub open spec fn hop_k(ep: EpF, from: Seq<char>, to: Seq<char>) -> int {
    if ep.protocol { chan_max(ep, from, to, ep.channels@.len() as int) } else { ep.capacity as int }
}

/// The fewest operations per Job among the first `n` roles the Task holds;
/// below zero when it holds none of them.
pub open spec fn ops_min(ep: EpF, task: Seq<char>, n: int) -> int
    decreases n,
{
    if n <= 0 {
        -1
    } else {
        let m = ops_min(ep, task, n - 1);
        let r = ep.roles@[n - 1];
        if r.task@ == task && (m < 0 || (r.ops as int) < m) { r.ops as int } else { m }
    }
}

/// R41.4 as amended 2026-12-21: the Jobs of the receiving Task it takes
/// to empty the hop's channel. With k messages that can wait and r
/// operations per Job of the receiving role, ceil(k / r), and at least
/// one; zero when the role has no operation per Job (nothing is taken).
/// A Periodic_Task's period is taken that many times; a Sporadic_Task
/// has a bound only where the count is one (`gap`, 2026-12-29).
pub open spec fn hop_waits(ep: EpF, from: Seq<char>, to: Seq<char>) -> int {
    let k = hop_k(ep, from, to);
    let r = ops_min(ep, to, ep.roles@.len() as int);
    if r <= 0 { 0 } else if k <= r { 1 } else { (k + r - 1) / r }
}

pub fn hop_waits_x(ep: &EpF, from: &String, to: &String) -> (w: u64)
    ensures w as int == hop_waits(*ep, from@, to@),
{
    let mut k: u32 = ep.capacity;
    if ep.protocol {
        k = 0;
        let mut c: usize = 0;
        while c < ep.channels.len()
            invariant c <= ep.channels@.len(), k as int == chan_max(*ep, from@, to@, c as int),
            decreases ep.channels@.len() - c,
        {
            if named_x(ep, &ep.channels[c].from, from) && named_x(ep, &ep.channels[c].to, to) && ep.channels[c].k > k {
                k = ep.channels[c].k;
            }
            c += 1;
        }
    }
    let mut r: Option<u32> = None;
    let mut i: usize = 0;
    while i < ep.roles.len()
        invariant
            i <= ep.roles@.len(),
            match r {
                Some(v) => v as int == ops_min(*ep, to@, i as int),
                None => ops_min(*ep, to@, i as int) < 0,
            },
        decreases ep.roles@.len() - i,
    {
        if ep.roles[i].task == *to {
            let o = ep.roles[i].ops;
            r = match r {
                Some(v) => Some(if o < v { o } else { v }),
                None => Some(o),
            };
        }
        i += 1;
    }
    match r {
        None => 0,
        Some(0) => 0,
        Some(r) => if k <= r { 1 } else { (k as u64 + r as u64 - 1) / (r as u64) },
    }
}

/// One chain resolved (R41.4): its Tasks in order, by index, and its
/// deadline in cycles; since 2026-12-21, per hop, the periods or MITs of
/// the receiving Task a message can wait (`hop_waits`).
pub struct ChainOut {
    pub tasks: Vec<usize>,
    pub deadline: u64,
    pub waits: Vec<u64>,
}

/// The first Endpoint of the hop's id connects its two Tasks and carries
/// a message from the first to the second (the direction since 2026-12-05).
pub open spec fn connected(f: Front, hop: HopF, e: int) -> bool {
    ep_first(f, hop.endpoint@, e) && has_role_of(f.endpoints@[e], hop.from@) && has_role_of(f.endpoints@[e], hop.to@)
        && flows_f(f.endpoints@[e], hop.from@, hop.to@)
}

/// Hop `h` of chain `c` runs from Task `tasks[h]` to Task `tasks[h + 1]`
/// over an Endpoint that has a role of each and carries a message from
/// the first to the second.
pub open spec fn hop_ok(f: Front, c: int, tasks: Seq<usize>, h: int) -> bool {
    let hop = f.chains@[c].hops@[h];
    &&& task_first(f, hop.from@, tasks[h] as int)
    &&& task_first(f, hop.to@, tasks[h + 1] as int)
    &&& exists|e: int| #[trigger] connected(f, hop, e)
}

/// The hop's count of waits is `hop_waits` of the first Endpoint of the
/// hop's id.
pub open spec fn wait_ok(f: Front, c: int, waits: Seq<u64>, h: int) -> bool {
    let hop = f.chains@[c].hops@[h];
    exists|e: int| #[trigger] ep_first(f, hop.endpoint@, e) && waits[h] as int == hop_waits(f.endpoints@[e], hop.from@, hop.to@)
}

pub open spec fn chain_ok(f: Front, c: int, x: ChainOut) -> bool {
    let ch = f.chains@[c];
    &&& ch.hops@.len() >= 1
    &&& x.tasks@.len() == ch.hops@.len() + 1
    &&& forall|h: int| 0 <= h < ch.hops@.len() ==> #[trigger] hop_ok(f, c, x.tasks@, h)
    &&& x.waits@.len() == ch.hops@.len()
    &&& forall|h: int| 0 <= h < ch.hops@.len() ==> #[trigger] wait_ok(f, c, x.waits@, h)
    &&& f.tick_hz > 0
    &&& x.deadline as int == (ch.deadline_ticks as int * f.cpu_hz as int) / (f.tick_hz as int)
}

/// Why a chain cannot be resolved (R41.4): the chain, and the hop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChainRefusal {
    TickZero,
    /// The hop's first or second name is no Task of the model.
    From(usize, usize),
    To(usize, usize),
    /// The hop's Endpoint is not declared.
    Endpoint(usize, usize),
    /// The Endpoint has no role of one of the hop's Tasks.
    NotConnected(usize, usize),
    /// The Endpoint carries no message from the hop's first Task to its
    /// second (2026-12-05).
    Against(usize, usize),
    /// The hop does not start where the one before ends.
    Broken(usize, usize),
    NoHop(usize),
    /// R29.6.
    Deadline(usize),
}

/// The hop does not start at the Task the one before ends at.
pub open spec fn broken(f: Front, c: int, h: int, a: int, z: int) -> bool {
    task_first(f, f.chains@[c].hops@[h - 1].to@, a) && task_first(f, f.chains@[c].hops@[h].from@, z) && a != z
}

pub open spec fn chain_refusal_true(x: ChainRefusal, f: Front) -> bool {
    match x {
        ChainRefusal::TickZero => f.tick_hz == 0,
        ChainRefusal::From(c, h) => c < f.chains@.len() && h < f.chains@[c as int].hops@.len()
            && forall|q: int| 0 <= q < f.tasks@.len() ==> (#[trigger] f.tasks@[q]).id@ != f.chains@[c as int].hops@[h as int].from@,
        ChainRefusal::To(c, h) => c < f.chains@.len() && h < f.chains@[c as int].hops@.len()
            && forall|q: int| 0 <= q < f.tasks@.len() ==> (#[trigger] f.tasks@[q]).id@ != f.chains@[c as int].hops@[h as int].to@,
        ChainRefusal::Endpoint(c, h) => c < f.chains@.len() && h < f.chains@[c as int].hops@.len()
            && forall|q: int| 0 <= q < f.endpoints@.len() ==> (#[trigger] f.endpoints@[q]).id@ != f.chains@[c as int].hops@[h as int].endpoint@,
        ChainRefusal::NotConnected(c, h) => c < f.chains@.len() && h < f.chains@[c as int].hops@.len()
            && exists|e: int| #[trigger] ep_first(f, f.chains@[c as int].hops@[h as int].endpoint@, e) && !connected(f, f.chains@[c as int].hops@[h as int], e),
        ChainRefusal::Against(c, h) => c < f.chains@.len() && h < f.chains@[c as int].hops@.len()
            && exists|e: int| #[trigger] ep_first(f, f.chains@[c as int].hops@[h as int].endpoint@, e)
                && !flows_f(f.endpoints@[e], f.chains@[c as int].hops@[h as int].from@, f.chains@[c as int].hops@[h as int].to@),
        ChainRefusal::Broken(c, h) => c < f.chains@.len() && 1 <= h < f.chains@[c as int].hops@.len()
            && exists|a: int, z: int| #[trigger] broken(f, c as int, h as int, a, z),
        ChainRefusal::NoHop(c) => c < f.chains@.len() && f.chains@[c as int].hops@.len() == 0,
        ChainRefusal::Deadline(c) => c < f.chains@.len() && f.tick_hz > 0
            && (f.chains@[c as int].deadline_ticks as int * f.cpu_hz as int) / (f.tick_hz as int) > terms::u64_max(),
    }
}

/// R41.4: the declared chains resolved against the model, or the first
/// reason one cannot be.
pub fn resolve_chains(f: &Front) -> (r: Result<Vec<ChainOut>, ChainRefusal>)
    ensures
        match r {
            Ok(out) => out@.len() == f.chains@.len() && forall|c: int| 0 <= c < out@.len() ==> chain_ok(*f, c, #[trigger] out@[c]),
            Err(e) => chain_refusal_true(e, *f),
        },
{
    if f.tick_hz == 0 {
        return Err(ChainRefusal::TickZero);
    }
    let mut out: Vec<ChainOut> = Vec::new();
    let mut c: usize = 0;
    while c < f.chains.len()
        invariant
            c <= f.chains@.len(),
            f.tick_hz > 0,
            out@.len() == c,
            forall|q: int| 0 <= q < c ==> chain_ok(*f, q, #[trigger] out@[q]),
        decreases f.chains@.len() - c,
    {
        let nh = f.chains[c].hops.len();
        let mut tasks: Vec<usize> = Vec::new();
        let mut waits: Vec<u64> = Vec::new();
        let mut h: usize = 0;
        while h < nh
            invariant
                c < f.chains@.len(),
                nh == f.chains@[c as int].hops@.len(),
                h <= nh,
                h == 0 ==> tasks@.len() == 0,
                h > 0 ==> tasks@.len() == h + 1,
                forall|q: int| 0 <= q < h ==> #[trigger] hop_ok(*f, c as int, tasks@, q),
                waits@.len() == h,
                forall|q: int| 0 <= q < h ==> #[trigger] wait_ok(*f, c as int, waits@, q),
            decreases nh - h,
        {
            let ghost hop = f.chains@[c as int].hops@[h as int];
            let from = match task_index(f, &f.chains[c].hops[h].from) {
                Some(k) => k,
                None => return Err(ChainRefusal::From(c, h)),
            };
            let to = match task_index(f, &f.chains[c].hops[h].to) {
                Some(k) => k,
                None => return Err(ChainRefusal::To(c, h)),
            };
            let e = match endpoint_index(f, &f.chains[c].hops[h].endpoint) {
                Some(x) => x,
                None => return Err(ChainRefusal::Endpoint(c, h)),
            };
            if !(role_of(&f.endpoints[e], &f.chains[c].hops[h].from) && role_of(&f.endpoints[e], &f.chains[c].hops[h].to)) {
                proof {
                    assert(ep_first(*f, hop.endpoint@, e as int));
                    assert(!connected(*f, hop, e as int));
                    assert(chain_refusal_true(ChainRefusal::NotConnected(c, h), *f));
                }
                return Err(ChainRefusal::NotConnected(c, h));
            }
            if !flows_fx(&f.endpoints[e], &f.chains[c].hops[h].from, &f.chains[c].hops[h].to) {
                proof {
                    assert(ep_first(*f, hop.endpoint@, e as int));
                    assert(chain_refusal_true(ChainRefusal::Against(c, h), *f));
                }
                return Err(ChainRefusal::Against(c, h));
            }
            proof {
                assert(connected(*f, hop, e as int));
            }
            let ghost old_tasks = tasks@;
            if h == 0 {
                tasks.push(from);
            } else if tasks[h] != from {
                proof {
                    assert(hop_ok(*f, c as int, tasks@, h as int - 1));
                    assert(broken(*f, c as int, h as int, tasks@[h as int] as int, from as int));
                }
                return Err(ChainRefusal::Broken(c, h));
            }
            tasks.push(to);
            let ghost old_waits = waits@;
            waits.push(hop_waits_x(&f.endpoints[e], &f.chains[c].hops[h].from, &f.chains[c].hops[h].to));
            proof {
                assert forall|q: int| 0 <= q < h + 1 implies #[trigger] hop_ok(*f, c as int, tasks@, q) by {
                    if q < h {
                        assert(hop_ok(*f, c as int, old_tasks, q));
                        assert(tasks@[q] == old_tasks[q]);
                        assert(tasks@[q + 1] == old_tasks[q + 1]);
                    }
                }
                assert forall|q: int| 0 <= q < h + 1 implies #[trigger] wait_ok(*f, c as int, waits@, q) by {
                    if q < h {
                        assert(wait_ok(*f, c as int, old_waits, q));
                        assert(waits@[q] == old_waits[q]);
                    } else {
                        assert(ep_first(*f, hop.endpoint@, e as int));
                    }
                }
            }
            h += 1;
        }
        if nh == 0 {
            return Err(ChainRefusal::NoHop(c));
        }
        let deadline = match terms::ticks_to_cycles_down(f.chains[c].deadline_ticks, f.tick_hz, f.cpu_hz) {
            Some(v) => v,
            None => return Err(ChainRefusal::Deadline(c)),
        };
        out.push(ChainOut { tasks, deadline, waits });
        c += 1;
    }
    Ok(out)
}

// ---------------------------------------------- the rows of the report --

/// `terms::lower_events` of a Task, its deadline event left out when
/// `quiet`.
fn lower_count(t: TaskIn, quiet: bool) -> (k: u64)
    ensures k as int == terms::lower_events(t, !quiet), k <= 3,
{
    let base: u64 = if t.periodic { 0 } else if t.defer { 2 } else { 1 };
    if quiet { base } else { base + 1 }
}

/// The terms are those of the Task set (`terms::analyse_all`'s
/// postcondition on them).
pub open spec fn derived_all(tasks: Seq<TaskIn>, sites: Seq<Site>, p: Params, any_fpu: bool, windows: Seq<Window>, derived: Seq<Derived>, quiet: Seq<bool>) -> bool {
    &&& windows.len() == tasks.len()
    &&& derived.len() == tasks.len()
    &&& quiet.len() == tasks.len()
    &&& forall|i: int| 0 <= i < tasks.len() ==> terms::derived_ok(tasks, sites, p, any_fpu, i, #[trigger] derived[i])
}

/// Every Task as the report, the UPPAAL export and the chains state it:
/// with the terms `terms::analyse_all` returned, row `j` is
/// `terms::spec_interferer`, the interferer the verified recurrences
/// used. `None` only for lists that are not those of one analysis.
pub fn rows(tasks: &Vec<TaskIn>, sites: &Vec<Site>, p: Params, any_fpu: bool, windows: &Vec<Window>, derived: &Vec<Derived>, quiet: &Vec<bool>) -> (r: Option<Vec<Interferer>>)
    ensures
        derived_all(tasks@, sites@, p, any_fpu, windows@, derived@, quiet@) ==> r is Some
            && r.unwrap()@ == terms::spec_interferers(tasks@, sites@, p, any_fpu, windows@, quiet@),
{
    let n = tasks.len();
    if windows.len() != n || derived.len() != n || quiet.len() != n {
        return None;
    }
    let ghost good = derived_all(tasks@, sites@, p, any_fpu, windows@, derived@, quiet@);
    let ghost spec_its = terms::spec_interferers(tasks@, sites@, p, any_fpu, windows@, quiet@);
    let mut its: Vec<Interferer> = Vec::new();
    let mut j: usize = 0;
    while j < n
        invariant
            j <= n,
            n == tasks@.len(),
            n == windows@.len(),
            n == derived@.len(),
            n == quiet@.len(),
            its@.len() == j,
            good == derived_all(tasks@, sites@, p, any_fpu, windows@, derived@, quiet@),
            spec_its == terms::spec_interferers(tasks@, sites@, p, any_fpu, windows@, quiet@),
            good ==> forall|m: int| 0 <= m < j ==> (#[trigger] its@[m]) == spec_its[m],
        decreases n - j,
    {
        let t = tasks[j];
        let d = derived[j];
        let w = windows[j];
        let q = quiet[j];
        let period: u64 = if w.period == 0 { 1 } else { w.period };
        let intake: u64 = if t.periodic { p.timer } else { p.irq };
        let k: u64 = lower_count(t, q);
        assert((p.timer as int) * (k as int) <= 3 * 0xffff_ffff_ffff_ffff && (p.timer as int) * (k as int) >= 0) by (nonlinear_arith)
            requires 0 <= k <= 3, 0 <= p.timer <= 0xffff_ffff_ffff_ffff;
        let prod: u128 = (p.timer as u128) * (k as u128);
        proof {
            if good {
                assert(terms::derived_ok(tasks@, sites@, p, any_fpu, j as int, derived@[j as int]));
                // Δ_timer · lower_events is within O_j, which fits.
                terms::lemma_od_ge_o(tasks@, j as int, p, d.sites as int, any_fpu);
                assert(p.timer as int * k as int <= terms::spec_o(t, p, d.sites as int, any_fpu)) by (nonlinear_arith)
                    requires k as int == terms::lower_events(t, !q), terms::lower_events(t, !q) <= terms::timed_events(t), terms::timed_events(t) >= 0,
                        terms::spec_o(t, p, d.sites as int, any_fpu) >= p.timer as int * terms::timed_events(t);
                assert(prod <= u64::MAX);
            }
        }
        if prod > u64::MAX as u128 {
            return None;
        }
        let events: u64 = prod as u64;
        its.push(Interferer { priority: t.priority, jitter: d.j, period, bound: d.e, intake, events });
        j = j + 1;
    }
    proof {
        if good {
            assert(its@ =~= spec_its);
        }
    }
    Some(its)
}

} // verus!

#[cfg(test)]
mod tests {
    use super::*;

    const TEXTS: [&str; 12] = ["", ":", ".", "a", "a.b", "a.b.c", "t:cs:r", "p.t#cs:timing", "x:", ".x", "é.ü:é", "a..b::c"];

    /// The string functions against the library calls `prepare` made
    /// before 2026-11-29.
    #[test]
    fn the_string_functions_agree_with_the_library_calls_they_replace() {
        for s in TEXTS {
            let chars: Vec<char> = s.chars().collect();
            let tail: String = chars[tail_start(s, ':')..].iter().collect();
            assert_eq!(tail, s.rsplit(':').next().unwrap_or(""), "{s}");
            let split = match find_char(s, '.') {
                Some(k) => (chars[..k].iter().collect::<String>(), chars[k + 1..].iter().collect::<String>()),
                None => (s.to_string(), String::new()),
            };
            let (e, r) = s.split_once('.').unwrap_or((s, ""));
            assert_eq!(split, (e.to_string(), r.to_string()), "{s}");
            for id in TEXTS {
                assert_eq!(dot_suffix(id, s, tail_start(s, ':')), id.ends_with(&format!(".{}", s.rsplit(':').next().unwrap_or(""))), "{id} {s}");
                assert_eq!(seg_eq(s, 0, chars.len(), id), s == id, "{id} {s}");
            }
        }
    }

    fn rec(item: &str, wcet: u64, method: &str) -> Rec {
        Rec { item: item.into(), wcet, method: method.into(), binary_hash: "h".into(), clock_hz: 64, icache: "off".into(), observed: None, margin: 0 }
    }

    #[test]
    fn r28_7_the_first_of_the_largest_records_unless_a_method_is_designated() {
        let b = Build { hashes: vec!["h".into()], hil_hashes: vec![], icache: "off".into(), checksum: None };
        let recs = vec![rec("x", 5, "measured"), rec("t", 7, "static"), rec("t", 9, "measured"), rec("t", 9, "static"), rec("t", 8, "placeholder")];
        let o = |prefer: Option<&str>| Opts { allow_placeholders: false, prefer: prefer.map(str::to_string) };
        assert_eq!(pick(&recs, &b, 64, &o(None), &"t".to_string()), Some(2));
        assert_eq!(pick(&recs, &b, 64, &o(Some("static")), &"t".to_string()), Some(1));
        assert_eq!(pick(&recs, &b, 64, &o(Some("placeholder")), &"t".to_string()), Some(2), "a record that is not usable is not designated");
        assert_eq!(pick(&recs, &b, 64, &o(None), &"u".to_string()), None);
        assert_eq!(pick(&recs, &b, 32, &o(None), &"t".to_string()), None, "another clock");
    }

    #[test]
    fn a_task_takes_the_last_partition_of_its_id_and_a_role_the_first_endpoint_of_its_name() {
        let f = Front {
            profile_version: String::new(),
            profile_variant: String::new(),
            cpu_hz: 64,
            tick_hz: 16,
            config_checksum: String::new(),
            partitions: vec![PartF { id: "p".into(), overrun: "END_JOB".into() }, PartF { id: "q".into(), overrun: "END_JOB".into() }, PartF { id: "p".into(), overrun: "RECORD_AND_CONTINUE".into() }],
            tasks: vec![],
            resources: vec![],
            endpoints: vec![
                EpF { id: "e".into(), cores: vec![0, 0], roles: vec![RoleF { role: "tx".into(), task: "t".into(), ops: 3 }], protocol: false, capacity: 1, channels: vec![] },
                EpF { id: "e".into(), cores: vec![0, 0], roles: vec![RoleF { role: "rx".into(), task: "u".into(), ops: 5 }], protocol: false, capacity: 1, channels: vec![] },
            ],
            chains: vec![],
        };
        assert_eq!(partition_of(&f, &"p".to_string()), Some(2));
        assert_eq!(partition_of(&f, &"r".to_string()), None);
        assert_eq!(ops_of(&f, &"e.tx".to_string()), 3);
        assert_eq!(ops_of(&f, &"e.rx".to_string()), 1, "the first Endpoint of the name has no such role");
        assert_eq!(ops_of(&f, &"g.tx".to_string()), 1);
        assert_eq!(ops_of(&f, &"e".to_string()), 1);
    }
}

verus! {

// ------------------------------------------- what the report names beside --

/// The indices below `n` that `out` lists, in order: each one marked, none
/// missing.
pub open spec fn lists(out: Seq<usize>, marked: Seq<bool>) -> bool {
    &&& forall|k: int| 0 <= k < out.len() ==> (#[trigger] out[k]) < marked.len() && marked[out[k] as int]
    &&& forall|k: int, l: int| 0 <= k < l < out.len() ==> (#[trigger] out[k]) < (#[trigger] out[l])
    &&& forall|i: int| 0 <= i < marked.len() && #[trigger] marked[i] ==> exists|k: int| 0 <= k < out.len() && #[trigger] out[k] == i
}

/// The records of method `placeholder`, by index (the report names their
/// items).
pub fn placeholder_recs(recs: &Vec<Rec>) -> (out: Vec<usize>)
    ensures lists(out@, Seq::new(recs@.len(), |i: int| recs@[i].method@ == "placeholder"@)),
{
    let ghost marked = Seq::new(recs@.len(), |i: int| recs@[i].method@ == "placeholder"@);
    let mut out: Vec<usize> = Vec::new();
    let mut i: usize = 0;
    while i < recs.len()
        invariant
            i <= recs@.len(),
            marked == Seq::new(recs@.len(), |i: int| recs@[i].method@ == "placeholder"@),
            forall|k: int| 0 <= k < out@.len() ==> (#[trigger] out@[k]) < i && marked[out@[k] as int],
            forall|k: int, l: int| 0 <= k < l < out@.len() ==> (#[trigger] out@[k]) < (#[trigger] out@[l]),
            forall|j: int| 0 <= j < i && #[trigger] marked[j] ==> exists|k: int| 0 <= k < out@.len() && #[trigger] out@[k] == j,
        decreases recs@.len() - i,
    {
        if text_is(&recs[i].method, "placeholder") {
            let ghost old = out@;
            out.push(i);
            proof {
                assert forall|j: int| 0 <= j < i + 1 && #[trigger] marked[j] implies exists|k: int| 0 <= k < out@.len() && #[trigger] out@[k] == j by {
                    if j < i {
                        let k = choose|k: int| 0 <= k < old.len() && #[trigger] old[k] == j;
                        assert(out@[k] == j);
                    } else {
                        assert(out@[old.len() as int] == j);
                    }
                }
            }
        }
        i += 1;
    }
    out
}

/// The parameters of the given method, by index (the report names the
/// placeholders' symbols and the measured ones' provenance).
pub fn pars_of_method(ps: &Vec<Par>, method: &str) -> (out: Vec<usize>)
    ensures lists(out@, Seq::new(ps@.len(), |i: int| ps@[i].method@ == method@)),
{
    let ghost marked = Seq::new(ps@.len(), |i: int| ps@[i].method@ == method@);
    let mut out: Vec<usize> = Vec::new();
    let mut i: usize = 0;
    while i < ps.len()
        invariant
            i <= ps@.len(),
            marked == Seq::new(ps@.len(), |i: int| ps@[i].method@ == method@),
            forall|k: int| 0 <= k < out@.len() ==> (#[trigger] out@[k]) < i && marked[out@[k] as int],
            forall|k: int, l: int| 0 <= k < l < out@.len() ==> (#[trigger] out@[k]) < (#[trigger] out@[l]),
            forall|j: int| 0 <= j < i && #[trigger] marked[j] ==> exists|k: int| 0 <= k < out@.len() && #[trigger] out@[k] == j,
        decreases ps@.len() - i,
    {
        if text_is(&ps[i].method, method) {
            let ghost old = out@;
            out.push(i);
            proof {
                assert forall|j: int| 0 <= j < i + 1 && #[trigger] marked[j] implies exists|k: int| 0 <= k < out@.len() && #[trigger] out@[k] == j by {
                    if j < i {
                        let k = choose|k: int| 0 <= k < old.len() && #[trigger] old[k] == j;
                        assert(out@[k] == j);
                    } else {
                        assert(out@[old.len() as int] == j);
                    }
                }
            }
        }
        i += 1;
    }
    out
}

/// The first record taken as a HIL build's (the report names that build).
pub fn first_via_hil(recs: &Vec<Rec>, b: &Build, cpu_hz: u64, allow: bool) -> (r: Option<usize>)
    ensures
        match r {
            Some(k) => k < recs@.len() && why_of(recs@[k as int], *b, cpu_hz, allow).via_hil
                && forall|j: int| 0 <= j < k ==> !why_of(#[trigger] recs@[j], *b, cpu_hz, allow).via_hil,
            None => forall|j: int| 0 <= j < recs@.len() ==> !why_of(#[trigger] recs@[j], *b, cpu_hz, allow).via_hil,
        },
{
    let mut i: usize = 0;
    while i < recs.len()
        invariant i <= recs@.len(), forall|j: int| 0 <= j < i ==> !why_of(#[trigger] recs@[j], *b, cpu_hz, allow).via_hil,
        decreases recs@.len() - i,
    {
        if rec_why(&recs[i], b, cpu_hz, allow).via_hil {
            return Some(i);
        }
        i += 1;
    }
    None
}

// ------------------------------------------------------- the whole front --

/// A finished analysis: the parameters, the resolved Task set, what
/// `terms::analyse_all` returned for it, the report's rows and the chains.
pub struct Analysed {
    pub params: Params,
    pub resolved: Resolved,
    pub derived: Vec<Derived>,
    pub verdicts: Vec<terms::Verdict>,
    pub terms: Vec<Vec<terms::TermOf>>,
    pub quiet: Vec<bool>,
    pub rows: Vec<Interferer>,
    pub chains: Vec<ChainOut>,
}

// ------------------------------------------------ the model's own ties --
//
// Audit of 2026-11-29: the resolution below reads a Task's
// `endpoint_roles` and `cs_sites` and nothing compared them with the
// Endpoints' roles and the Task's Resources. A Task whose role text named
// no role was charged one operation; a Task left out of its own role, or
// with a Resource and no site for it, lost the blocking term. `ties` finds
// the first such disagreement and `run` refuses the model on it.

/// `er` (an `endpoint.role` text) names role `y` of Endpoint `x` by the
/// lookup `ops_of` makes: the text up to the first `.`, the first Endpoint
/// of that id, its first role of the rest.
pub open spec fn names_role(f: Front, er: Seq<char>, x: int, y: int) -> bool {
    exists|e: Seq<char>, r: Seq<char>| #[trigger] split_dot(er, e, r) && ep_first(f, e, x) && role_first(f.endpoints@[x], r, y)
}

pub proof fn lemma_split_unique(er: Seq<char>, e: Seq<char>, r: Seq<char>, e2: Seq<char>, r2: Seq<char>)
    requires split_dot(er, e, r), split_dot(er, e2, r2),
    ensures e == e2, r == r2,
{
    if exists|k: int| #[trigger] first_of(er, '.', k) && e == er.subrange(0, k) && r == er.subrange(k + 1, er.len() as int) {
        let k = choose|k: int| #[trigger] first_of(er, '.', k) && e == er.subrange(0, k) && r == er.subrange(k + 1, er.len() as int);
        if exists|k2: int| #[trigger] first_of(er, '.', k2) && e2 == er.subrange(0, k2) && r2 == er.subrange(k2 + 1, er.len() as int) {
            let k2 = choose|k2: int| #[trigger] first_of(er, '.', k2) && e2 == er.subrange(0, k2) && r2 == er.subrange(k2 + 1, er.len() as int);
            assert(k == k2);
        }
    } else {
        if exists|k2: int| #[trigger] first_of(er, '.', k2) && e2 == er.subrange(0, k2) && r2 == er.subrange(k2 + 1, er.len() as int) {
            let k2 = choose|k2: int| #[trigger] first_of(er, '.', k2) && e2 == er.subrange(0, k2) && r2 == er.subrange(k2 + 1, er.len() as int);
            assert(er[k2] == '.');
        } else {
            assert(r =~= r2);
        }
    }
}

pub proof fn lemma_names_unique(f: Front, er: Seq<char>, x: int, y: int, x2: int, y2: int)
    requires names_role(f, er, x, y), names_role(f, er, x2, y2),
    ensures x == x2, y == y2,
{
    let (e, r) = choose|e: Seq<char>, r: Seq<char>| #[trigger] split_dot(er, e, r) && ep_first(f, e, x) && role_first(f.endpoints@[x], r, y);
    let (e2, r2) = choose|e: Seq<char>, r: Seq<char>| #[trigger] split_dot(er, e, r) && ep_first(f, e, x2) && role_first(f.endpoints@[x2], r, y2);
    lemma_split_unique(er, e, r, e2, r2);
    if x < x2 {
        assert(f.endpoints@[x].id@ != e);
    } else if x2 < x {
        assert(f.endpoints@[x2].id@ != e);
    }
    if y < y2 {
        assert(f.endpoints@[x].roles@[y].role@ != r);
    } else if y2 < y {
        assert(f.endpoints@[x].roles@[y2].role@ != r);
    }
}

/// The role an `endpoint.role` text names, by `ops_of`'s lookup.
pub fn role_at(f: &Front, er: &String) -> (res: Option<(usize, usize)>)
    ensures
        match res {
            Some((x, y)) => names_role(*f, er@, x as int, y as int),
            None => forall|x: int, y: int| !names_role(*f, er@, x, y),
        },
{
    let s = er.as_str();
    let n = s.unicode_len();
    let (to_e, from_r) = match find_char(s, '.') {
        Some(k) => (k, k + 1),
        None => (n, n),
    };
    let ghost e = er@.subrange(0, to_e as int);
    let ghost r = er@.subrange(from_r as int, n as int);
    proof {
        if to_e == n {
            assert(e =~= er@);
        } else {
            assert(first_of(er@, '.', to_e as int));
        }
        assert(split_dot(er@, e, r));
    }
    let mut x: usize = 0;
    while x < f.endpoints.len()
        invariant
            x <= f.endpoints@.len(),
            to_e <= n,
            from_r <= n,
            n == er@.len(),
            s@ == er@,
            e == er@.subrange(0, to_e as int),
            r == er@.subrange(from_r as int, n as int),
            split_dot(er@, e, r),
            forall|q: int| 0 <= q < x ==> (#[trigger] f.endpoints@[q]).id@ != e,
        decreases f.endpoints@.len() - x,
    {
        if seg_eq(s, 0, to_e, f.endpoints[x].id.as_str()) {
            proof {
                assert(ep_first(*f, e, x as int));
            }
            let mut y: usize = 0;
            while y < f.endpoints[x as usize].roles.len()
                invariant
                    x < f.endpoints@.len(),
                    y <= f.endpoints@[x as int].roles@.len(),
                    from_r <= n,
                    n == er@.len(),
                    s@ == er@,
                    r == er@.subrange(from_r as int, n as int),
                    ep_first(*f, e, x as int),
                    split_dot(er@, e, r),
                    forall|q: int| 0 <= q < y ==> (#[trigger] f.endpoints@[x as int].roles@[q]).role@ != r,
                decreases f.endpoints@[x as int].roles@.len() - y,
            {
                if seg_eq(s, from_r, n, f.endpoints[x].roles[y].role.as_str()) {
                    proof {
                        assert(role_first(f.endpoints@[x as int], r, y as int));
                        assert(names_role(*f, er@, x as int, y as int));
                    }
                    return Some((x, y));
                }
                y += 1;
            }
            proof {
                assert forall|x2: int, y2: int| !names_role(*f, er@, x2, y2) by {
                    if names_role(*f, er@, x2, y2) {
                        let (e2, r2) = choose|e2: Seq<char>, r2: Seq<char>| #[trigger] split_dot(er@, e2, r2) && ep_first(*f, e2, x2) && role_first(f.endpoints@[x2], r2, y2);
                        lemma_split_unique(er@, e, r, e2, r2);
                        if x2 < x {
                            assert(f.endpoints@[x2].id@ != e);
                        } else if (x as int) < x2 {
                            assert(f.endpoints@[x as int].id@ != e);
                        }
                        assert(f.endpoints@[x as int].roles@[y2].role@ != r);
                    }
                }
            }
            return None;
        }
        x += 1;
    }
    proof {
        assert forall|x2: int, y2: int| !names_role(*f, er@, x2, y2) by {
            if names_role(*f, er@, x2, y2) {
                let (e2, r2) = choose|e2: Seq<char>, r2: Seq<char>| #[trigger] split_dot(er@, e2, r2) && ep_first(*f, e2, x2) && role_first(f.endpoints@[x2], r2, y2);
                lemma_split_unique(er@, e, r, e2, r2);
                assert(f.endpoints@[x2].id@ != e);
            }
        }
    }
    None
}

/// Role text `r` of Task `i` names a role the model gives to that Task.
pub open spec fn role_tied(f: Front, i: int, r: int) -> bool {
    exists|x: int, y: int| #[trigger] names_role(f, f.tasks@[i].endpoint_roles@[r]@, x, y) && f.endpoints@[x].roles@[y].task@ == f.tasks@[i].id@
}

pub fn role_is_tied(f: &Front, i: usize, r: usize) -> (ok: bool)
    requires i < f.tasks@.len(), r < f.tasks@[i as int].endpoint_roles@.len(),
    ensures ok == role_tied(*f, i as int, r as int),
{
    match role_at(f, &f.tasks[i].endpoint_roles[r]) {
        Some((x, y)) => {
            proof {
                assert(names_role(*f, f.tasks@[i as int].endpoint_roles@[r as int]@, x as int, y as int));
                let (e, rl) = choose|e: Seq<char>, rl: Seq<char>| #[trigger] split_dot(f.tasks@[i as int].endpoint_roles@[r as int]@, e, rl) && ep_first(*f, e, x as int) && role_first(f.endpoints@[x as int], rl, y as int);
                assert(x < f.endpoints@.len() && y < f.endpoints@[x as int].roles@.len());
            }
            let ok = f.endpoints[x].roles[y].task == f.tasks[i].id;
            proof {
                if !ok {
                    assert forall|x2: int, y2: int| !(#[trigger] names_role(*f, f.tasks@[i as int].endpoint_roles@[r as int]@, x2, y2) && f.endpoints@[x2].roles@[y2].task@ == f.tasks@[i as int].id@) by {
                        if names_role(*f, f.tasks@[i as int].endpoint_roles@[r as int]@, x2, y2) {
                            lemma_names_unique(*f, f.tasks@[i as int].endpoint_roles@[r as int]@, x as int, y as int, x2, y2);
                        }
                    }
                }
            }
            ok
        }
        None => false,
    }
}

/// Role `y` of Endpoint `x` is among the role texts of the Task the model
/// names for it.
pub open spec fn listed(f: Front, x: int, y: int) -> bool {
    exists|i: int, r: int| 0 <= i < f.tasks@.len() && 0 <= r < f.tasks@[i].endpoint_roles@.len() && f.tasks@[i].id@ == f.endpoints@[x].roles@[y].task@
        && #[trigger] names_role(f, f.tasks@[i].endpoint_roles@[r]@, x, y)
}

pub fn is_listed(f: &Front, x: usize, y: usize) -> (ok: bool)
    requires x < f.endpoints@.len(), y < f.endpoints@[x as int].roles@.len(),
    ensures ok == listed(*f, x as int, y as int),
{
    let mut i: usize = 0;
    while i < f.tasks.len()
        invariant
            i <= f.tasks@.len(),
            x < f.endpoints@.len(),
            y < f.endpoints@[x as int].roles@.len(),
            forall|i2: int, r2: int| 0 <= i2 < i && 0 <= r2 < f.tasks@[i2].endpoint_roles@.len() && f.tasks@[i2].id@ == f.endpoints@[x as int].roles@[y as int].task@
                ==> !#[trigger] names_role(*f, f.tasks@[i2].endpoint_roles@[r2]@, x as int, y as int),
        decreases f.tasks@.len() - i,
    {
        if f.tasks[i].id == f.endpoints[x].roles[y].task {
            let mut r: usize = 0;
            while r < f.tasks[i].endpoint_roles.len()
                invariant
                    i < f.tasks@.len(),
                    r <= f.tasks@[i as int].endpoint_roles@.len(),
                    x < f.endpoints@.len(),
                    y < f.endpoints@[x as int].roles@.len(),
                    f.tasks@[i as int].id@ == f.endpoints@[x as int].roles@[y as int].task@,
                    forall|r2: int| 0 <= r2 < r ==> !#[trigger] names_role(*f, f.tasks@[i as int].endpoint_roles@[r2]@, x as int, y as int),
                decreases f.tasks@[i as int].endpoint_roles@.len() - r,
            {
                match role_at(f, &f.tasks[i].endpoint_roles[r]) {
                    Some((x2, y2)) => {
                        if x2 == x && y2 == y {
                            return true;
                        }
                        proof {
                            if names_role(*f, f.tasks@[i as int].endpoint_roles@[r as int]@, x as int, y as int) {
                                lemma_names_unique(*f, f.tasks@[i as int].endpoint_roles@[r as int]@, x as int, y as int, x2 as int, y2 as int);
                            }
                        }
                    }
                    None => {}
                }
                r += 1;
            }
        }
        i += 1;
    }
    false
}

/// Site `s` of Task `i` is the site of the Task's Resource `q`: the
/// Resource the resolution finds for the site (`res_first`) has that id.
pub open spec fn site_of(f: Front, i: int, q: int, s: int, ri: int) -> bool {
    &&& 0 <= s < f.tasks@[i].cs_sites@.len()
    &&& res_first(f, f.tasks@[i].partition@, f.tasks@[i].cs_sites@[s]@, ri)
    &&& f.resources@[ri].id@ == f.tasks@[i].resources@[q]@
}

pub open spec fn has_site(f: Front, i: int, q: int) -> bool {
    exists|s: int, ri: int| #[trigger] site_of(f, i, q, s, ri)
}

pub fn resource_has_site(f: &Front, i: usize, q: usize) -> (ok: bool)
    requires i < f.tasks@.len(), q < f.tasks@[i as int].resources@.len(),
    ensures ok == has_site(*f, i as int, q as int),
{
    let mut s: usize = 0;
    while s < f.tasks[i].cs_sites.len()
        invariant
            i < f.tasks@.len(),
            q < f.tasks@[i as int].resources@.len(),
            s <= f.tasks@[i as int].cs_sites@.len(),
            forall|s2: int, ri: int| 0 <= s2 < s ==> !#[trigger] site_of(*f, i as int, q as int, s2, ri),
        decreases f.tasks@[i as int].cs_sites@.len() - s,
    {
        match resource_of(f, &f.tasks[i].partition, &f.tasks[i].cs_sites[s]) {
            Some(ri) => {
                if f.resources[ri].id == f.tasks[i].resources[q] {
                    proof {
                        assert(site_of(*f, i as int, q as int, s as int, ri as int));
                    }
                    return true;
                }
                proof {
                    assert forall|r2: int| !site_of(*f, i as int, q as int, s as int, r2) by {
                        if site_of(*f, i as int, q as int, s as int, r2) {
                            if r2 < ri {
                                assert(res_match(*f, f.tasks@[i as int].partition@, f.tasks@[i as int].cs_sites@[s as int]@, r2));
                            } else if (ri as int) < r2 {
                                assert(res_match(*f, f.tasks@[i as int].partition@, f.tasks@[i as int].cs_sites@[s as int]@, ri as int));
                            }
                        }
                    }
                }
            }
            None => {}
        }
        s += 1;
    }
    false
}

/// A Task released by an Endpoint plays a role of the first Endpoint of
/// that id.
pub open spec fn source_tied(f: Front, i: int) -> bool {
    f.tasks@[i].source_endpoint is Some ==> exists|x: int, y: int|
        ep_first(f, f.tasks@[i].source_endpoint.unwrap()@, x) && 0 <= y < f.endpoints@[x].roles@.len() && (#[trigger] f.endpoints@[x].roles@[y]).task@ == f.tasks@[i].id@
}

pub fn source_is_tied(f: &Front, i: usize) -> (ok: bool)
    requires i < f.tasks@.len(),
    ensures ok == source_tied(*f, i as int),
{
    match &f.tasks[i].source_endpoint {
        None => true,
        Some(e) => match endpoint_index(f, e) {
            None => {
                proof {
                    assert forall|x: int, y: int| !(ep_first(*f, e@, x) && 0 <= y < f.endpoints@[x].roles@.len() && (#[trigger] f.endpoints@[x].roles@[y]).task@ == f.tasks@[i as int].id@) by {
                        if ep_first(*f, e@, x) {
                            assert(f.endpoints@[x].id@ != e@);
                        }
                    }
                }
                false
            }
            Some(x) => {
                let mut y: usize = 0;
                while y < f.endpoints[x].roles.len()
                    invariant
                        i < f.tasks@.len(),
                        x < f.endpoints@.len(),
                        y <= f.endpoints@[x as int].roles@.len(),
                        ep_first(*f, e@, x as int),
                        f.tasks@[i as int].source_endpoint == Some(*e),
                        forall|y2: int| 0 <= y2 < y ==> (#[trigger] f.endpoints@[x as int].roles@[y2]).task@ != f.tasks@[i as int].id@,
                    decreases f.endpoints@[x as int].roles@.len() - y,
                {
                    if f.endpoints[x].roles[y].task == f.tasks[i].id {
                        return true;
                    }
                    y += 1;
                }
                proof {
                    assert forall|x2: int, y2: int| !(ep_first(*f, e@, x2) && 0 <= y2 < f.endpoints@[x2].roles@.len() && (#[trigger] f.endpoints@[x2].roles@[y2]).task@ == f.tasks@[i as int].id@) by {
                        if ep_first(*f, e@, x2) {
                            if x2 < x {
                                assert(f.endpoints@[x2].id@ != e@);
                            } else if (x as int) < x2 {
                                assert(f.endpoints@[x as int].id@ != e@);
                            }
                        }
                    }
                }
                false
            }
        },
    }
}

/// One way the Task_Model's Endpoint and Critical_Section fields disagree
/// with one another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Untied {
    /// Role text `.1` of Task `.0` names no role the model gives the Task.
    Role(usize, usize),
    /// Role `.1` of Endpoint `.0` is not among its Task's role texts.
    Unlisted(usize, usize),
    /// Resource `.1` of Task `.0` has no Critical_Section site of the Task.
    NoSite(usize, usize),
    /// Task `.0` is released by an Endpoint it plays no role of.
    Source(usize),
}

/// The Task_Model's fields the resolution reads agree with one another
/// (R28.1, R40.2): every role text of a Task names a role the model gives
/// that Task; every role of an Endpoint is among its Task's role texts;
/// every Resource a Task accesses has a Critical_Section site of the Task;
/// a Task released by an Endpoint plays a role of it.
pub open spec fn ties_ok(f: Front) -> bool {
    &&& forall|i: int, r: int| 0 <= i < f.tasks@.len() && 0 <= r < f.tasks@[i].endpoint_roles@.len() ==> #[trigger] role_tied(f, i, r)
    &&& forall|x: int, y: int| 0 <= x < f.endpoints@.len() && 0 <= y < f.endpoints@[x].roles@.len() ==> #[trigger] listed(f, x, y)
    &&& forall|i: int, q: int| 0 <= i < f.tasks@.len() && 0 <= q < f.tasks@[i].resources@.len() ==> #[trigger] has_site(f, i, q)
    &&& forall|i: int| 0 <= i < f.tasks@.len() ==> #[trigger] source_tied(f, i)
}

pub open spec fn untied_true(u: Untied, f: Front) -> bool {
    match u {
        Untied::Role(i, r) => i < f.tasks@.len() && r < f.tasks@[i as int].endpoint_roles@.len() && !role_tied(f, i as int, r as int),
        Untied::Unlisted(x, y) => x < f.endpoints@.len() && y < f.endpoints@[x as int].roles@.len() && !listed(f, x as int, y as int),
        Untied::NoSite(i, q) => i < f.tasks@.len() && q < f.tasks@[i as int].resources@.len() && !has_site(f, i as int, q as int),
        Untied::Source(i) => i < f.tasks@.len() && !source_tied(f, i as int),
    }
}

/// The first disagreement, none exactly when `ties_ok`.
pub fn ties(f: &Front) -> (res: Option<Untied>)
    ensures
        res is None ==> ties_ok(*f),
        res is Some ==> untied_true(res.unwrap(), *f) && !ties_ok(*f),
{
    let mut i: usize = 0;
    while i < f.tasks.len()
        invariant
            i <= f.tasks@.len(),
            forall|i2: int, r: int| 0 <= i2 < i && 0 <= r < f.tasks@[i2].endpoint_roles@.len() ==> #[trigger] role_tied(*f, i2, r),
            forall|i2: int, q: int| 0 <= i2 < i && 0 <= q < f.tasks@[i2].resources@.len() ==> #[trigger] has_site(*f, i2, q),
            forall|i2: int| 0 <= i2 < i ==> #[trigger] source_tied(*f, i2),
        decreases f.tasks@.len() - i,
    {
        let mut r: usize = 0;
        while r < f.tasks[i].endpoint_roles.len()
            invariant
                i < f.tasks@.len(),
                r <= f.tasks@[i as int].endpoint_roles@.len(),
                forall|r2: int| 0 <= r2 < r ==> #[trigger] role_tied(*f, i as int, r2),
            decreases f.tasks@[i as int].endpoint_roles@.len() - r,
        {
            if !role_is_tied(f, i, r) {
                return Some(Untied::Role(i, r));
            }
            r += 1;
        }
        let mut q: usize = 0;
        while q < f.tasks[i].resources.len()
            invariant
                i < f.tasks@.len(),
                q <= f.tasks@[i as int].resources@.len(),
                forall|q2: int| 0 <= q2 < q ==> #[trigger] has_site(*f, i as int, q2),
            decreases f.tasks@[i as int].resources@.len() - q,
        {
            if !resource_has_site(f, i, q) {
                return Some(Untied::NoSite(i, q));
            }
            q += 1;
        }
        if !source_is_tied(f, i) {
            return Some(Untied::Source(i));
        }
        i += 1;
    }
    let mut x: usize = 0;
    while x < f.endpoints.len()
        invariant
            x <= f.endpoints@.len(),
            forall|x2: int, y: int| 0 <= x2 < x && 0 <= y < f.endpoints@[x2].roles@.len() ==> #[trigger] listed(*f, x2, y),
        decreases f.endpoints@.len() - x,
    {
        let mut y: usize = 0;
        while y < f.endpoints[x].roles.len()
            invariant
                x < f.endpoints@.len(),
                y <= f.endpoints@[x as int].roles@.len(),
                forall|y2: int| 0 <= y2 < y ==> #[trigger] listed(*f, x as int, y2),
            decreases f.endpoints@[x as int].roles@.len() - y,
        {
            if !is_listed(f, x, y) {
                return Some(Untied::Unlisted(x, y));
            }
            y += 1;
        }
        x += 1;
    }
    None
}

/// How the front end ends: with the first gate's findings, with the first
/// disagreement among the Task_Model's own fields, with the first
/// reason the Task set cannot be resolved or is not admissible or has a
/// term beyond 64 bits (R29.6) or a chain cannot be resolved, or with the
/// analysis.
pub enum Outcome {
    Findings(Vec<Finding>),
    /// The Task_Model's fields disagree with one another (`ties`).
    Untied(Untied),
    Refused(Refusal),
    /// `terms::check_inputs`' answer, with the Task set it is about.
    Inadmissible(Resolved, u8, usize),
    /// `terms::check_params` refused the Kernel_Timing_Parameters: one
    /// dispatch is longer than L_kernel (2026-11-30).
    DispatchOverHold,
    Overflow,
    Chain(ChainRefusal),
    Done(Analysed),
}

/// The inputs passed the first gate and `p` holds their parameters with
/// the whole entry charged (`charged_ok`; until 2026-12-20 `p` held them
/// as the records give them).
pub open spec fn gate_passed(f: Front, recs: Seq<Rec>, t: Timing, b: Build, o: Opts, required: Seq<String>, implemented: Seq<char>, hk: u64, p: Params) -> bool {
    screen_ok(f, recs, t, b, o, required, implemented)
        && exists|raw: Params| #[trigger] params_ok(t.parameters@, hk, raw) && charged_ok(raw, fpu_spec(f), p)
}

/// The analysis is that of the inputs: they pass the first gate; the
/// parameters are theirs; the Task set is resolved from them and
/// admissible; the terms and verdicts are those of that Task set
/// (`terms::derived_ok`, `terms::verdict_ok`); the rows are the
/// interferers of those recurrences; the chains are resolved.
pub open spec fn analysed_ok(f: Front, recs: Seq<Rec>, t: Timing, b: Build, o: Opts, required: Seq<String>, implemented: Seq<char>, hk: u64, a: Analysed) -> bool {
    let tasks = a.resolved.tasks@;
    let sites = a.resolved.sites@;
    let windows = a.resolved.windows@;
    let fpu = a.resolved.any_fpu;
    &&& gate_passed(f, recs, t, b, o, required, implemented, hk, a.params)
    &&& resolved_ok(f, recs, b, o, a.params, a.resolved)
    &&& terms::inputs_admissible(tasks, sites, windows)
    &&& terms::params_admissible(a.params)
    &&& a.derived@.len() == tasks.len()
    &&& a.verdicts@.len() == tasks.len()
    &&& a.terms@.len() == tasks.len()
    &&& a.quiet@.len() == tasks.len()
    &&& forall|i: int| 0 <= i < tasks.len() ==> terms::derived_ok(tasks, sites, a.params, fpu, i, #[trigger] a.derived@[i])
    &&& forall|i: int| 0 <= i < tasks.len() ==> terms::verdict_ok(tasks, sites, a.params, fpu, windows, a.quiet@, i, #[trigger] a.verdicts@[i], a.terms@[i]@)
    &&& forall|i: int| 0 <= i < tasks.len() && #[trigger] a.quiet@[i] ==> a.verdicts@[i].schedulable
    &&& a.rows@ == terms::spec_interferers(tasks, sites, a.params, fpu, windows, a.quiet@)
    &&& a.chains@.len() == f.chains@.len()
    &&& forall|c: int| 0 <= c < a.chains@.len() ==> chain_ok(f, c, #[trigger] a.chains@[c])
}

pub open spec fn outcome_ok(f: Front, recs: Seq<Rec>, t: Timing, b: Build, o: Opts, required: Seq<String>, implemented: Seq<char>, hk: u64, out: Outcome) -> bool {
    match out {
        Outcome::Findings(v) => v@.len() > 0 && !screen_ok(f, recs, t, b, o, required, implemented) && findings_true(v@, f, recs, t, b, o, required, implemented),
        Outcome::Untied(u) => screen_ok(f, recs, t, b, o, required, implemented) && untied_true(u, f) && !ties_ok(f),
        Outcome::Refused(e) => exists|p: Params| #[trigger] gate_passed(f, recs, t, b, o, required, implemented, hk, p) && refusal_true(e, f, recs, b, o, p),
        Outcome::Inadmissible(res, rule, at) => (exists|p: Params| #[trigger] gate_passed(f, recs, t, b, o, required, implemented, hk, p) && resolved_ok(f, recs, b, o, p, res))
            && !terms::inputs_admissible(res.tasks@, res.sites@, res.windows@),
        Outcome::DispatchOverHold => exists|p: Params| #[trigger] gate_passed(f, recs, t, b, o, required, implemented, hk, p) && !terms::params_admissible(p),
        // 2026-12-20: or a parameter with its entry charged exceeds u64.
        Outcome::Overflow => (screen_ok(f, recs, t, b, o, required, implemented) && exists|raw: Params| #[trigger] params_ok(t.parameters@, hk, raw) && !charge_fits(raw, fpu_spec(f)))
            || exists|p: Params, res: Resolved, i: int| #[trigger] gate_passed(f, recs, t, b, o, required, implemented, hk, p) && resolved_ok(f, recs, b, o, p, res)
            && 0 <= i < res.tasks@.len() && !#[trigger] terms::terms_fit(res.tasks@, res.sites@, p, res.any_fpu, i),
        Outcome::Chain(e) => screen_ok(f, recs, t, b, o, required, implemented) && chain_refusal_true(e, f),
        Outcome::Done(a) => ties_ok(f) && analysed_ok(f, recs, t, b, o, required, implemented, hk, a),
    }
}

/// The Analyzer's front end as one function (R28 to R29, R40.2, R41.4):
/// the first gate, the parameters, the resolution of the Task set, the
/// admissibility check, the analysis, the report's rows and the chains,
/// in that order, each handed what the one before returned.
pub fn run(f: &Front, recs: &Vec<Rec>, t: &Timing, b: &Build, o: &Opts, required: &Vec<String>, implemented: &str, hk: u64) -> (out: Outcome)
    ensures outcome_ok(*f, recs@, *t, *b, *o, required@, implemented@, hk, out),
{
    let findings = screen(f, recs, t, b, o, required, implemented);
    if findings.len() != 0 {
        return Outcome::Findings(findings);
    }
    let raw = params(&t.parameters, hk);
    let p = match charged(raw, any_fpu_of(f)) {
        Some(p) => p,
        None => return Outcome::Overflow,
    };
    assert(params_ok(t.parameters@, hk, raw) && charged_ok(raw, fpu_spec(*f), p));
    assert(gate_passed(*f, recs@, *t, *b, *o, required@, implemented@, hk, p));
    let resolved = match resolve(f, recs, b, o, p) {
        Ok(r) => r,
        Err(e) => return Outcome::Refused(e),
    };
    // After the resolution, so that a site that names no Resource is
    // reported as that (R28.1) and not as its Resource lacking a site.
    match ties(f) {
        Some(u) => return Outcome::Untied(u),
        None => {}
    }
    match terms::check_inputs(&resolved.tasks, &resolved.sites, &resolved.windows) {
        Some((rule, at)) => return Outcome::Inadmissible(resolved, rule, at),
        None => {}
    }
    if !terms::check_params(p) {
        return Outcome::DispatchOverHold;
    }
    let (derived, verdicts, own_terms, quiet) = match terms::analyse_all(&resolved.tasks, &resolved.sites, p, resolved.any_fpu, &resolved.windows) {
        Some(x) => x,
        None => return Outcome::Overflow,
    };
    let rows = match rows(&resolved.tasks, &resolved.sites, p, resolved.any_fpu, &resolved.windows, &derived, &quiet) {
        Some(x) => x,
        None => {
            proof {
                assert(derived_all(resolved.tasks@, resolved.sites@, p, resolved.any_fpu, resolved.windows@, derived@, quiet@));
            }
            return Outcome::Overflow;
        }
    };
    let chains = match resolve_chains(f) {
        Ok(c) => c,
        Err(e) => return Outcome::Chain(e),
    };
    Outcome::Done(Analysed { params: p, resolved, derived, verdicts, terms: own_terms, quiet, rows, chains })
}

} // verus!

verus! {

// ------------------------------------------------------------ the result --

/// The rows as loads: E_j over T_j (R29.9).
pub open spec fn loads_of(rows: Seq<Interferer>) -> Seq<terms::Load> {
    Seq::new(rows.len(), |i: int| terms::Load { e: rows[i].bound, period: rows[i].period })
}

/// R29.9: Σ E_j / T_j > 1 on the rows (`terms::utilization_exceeds_one`).
/// `None` for rows that are not an analysis's: a period of 0, or 2^32
/// rows or more.
pub fn over_utilized(rows: &Vec<Interferer>) -> (r: Option<bool>)
    ensures
        r matches Some(x) ==> terms::loads_ok(loads_of(rows@))
            && x == (terms::scaled_sum(loads_of(rows@), rows@.len() as int) > terms::SCALE as int)
            && (terms::utilization_over_one(loads_of(rows@)) ==> x),
        (rows@.len() < 0x1_0000_0000 && forall|i: int| 0 <= i < rows@.len() ==> (#[trigger] rows@[i]).period > 0) ==> r is Some,
{
    if rows.len() as u64 >= 0x1_0000_0000u64 {
        return None;
    }
    let mut loads: Vec<terms::Load> = Vec::new();
    let mut i: usize = 0;
    while i < rows.len()
        invariant
            i <= rows@.len(),
            loads@.len() == i,
            forall|j: int| 0 <= j < i ==> (#[trigger] loads@[j]) == (terms::Load { e: rows@[j].bound, period: rows@[j].period }) && rows@[j].period > 0,
        decreases rows@.len() - i,
    {
        if rows[i].period == 0 {
            return None;
        }
        loads.push(terms::Load { e: rows[i].bound, period: rows[i].period });
        i += 1;
    }
    assert(loads@ =~= loads_of(rows@));
    Some(terms::utilization_exceeds_one(&loads))
}

/// A Task's response time and verdict as reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaskJudged {
    pub r: u64,
    pub schedulable: bool,
}

/// R29.9: no response time when over-utilized; otherwise the verdict's,
/// schedulable only without overflow (R29.6).
pub open spec fn resp(v: terms::Verdict, over: bool) -> TaskJudged {
    if over {
        TaskJudged { r: 0, schedulable: false }
    } else {
        TaskJudged { r: v.r, schedulable: v.schedulable && !v.overflow }
    }
}

/// What precedes a Task's response in a chain's bound (R41.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gap {
    Nothing,
    /// Δ_stamp, in cycles.
    Term(u64),
    /// A period or an MIT in cycles, and the number of them a message on
    /// the hop can wait (`hop_waits`, at least one; one for an MIT).
    Waits(u64, u64),
    /// The receiving role has no operation per Job: no bound.
    Idle,
    /// The Task discards arrivals inside its MIT: no bound.
    Discards,
    /// A Sporadic_Task released by the hop's Endpoint takes fewer messages
    /// per Job than can wait there: a message left over waits for the next
    /// send, which alone releases the Task again. No bound.
    LeftOver,
    /// The Task is not released by the hop's Endpoint: no bound.
    NotReleased,
}

/// R41.4: before the first Task, Δ_stamp when an interrupt releases it;
/// before a later Periodic_Task its period (it samples the Endpoint once
/// per period); before a Sporadic_Task released by the hop's Endpoint
/// under `defer` its MIT; any other Sporadic_Task leaves the chain
/// unbounded. Amended 2026-12-21 (audit of 2026-12-20, M9; until then one
/// period or MIT whatever the channel held): the period is taken as many
/// times as a message on the hop can wait (`hop_waits`), and a receiving
/// role with no operation per Job leaves the chain unbounded. Amended
/// 2026-12-29 (audit of 2026-12-22, H9): for a Sporadic_Task the MIT is
/// taken once, and only where one Job takes every message that can wait
/// (`hop_waits` is one). The rule of 2026-12-21 took the MIT `hop_waits`
/// times, as if the Kernel released the Task again while messages wait;
/// only a send releases it, so a message left over waits for the next
/// send, however late, and the chain has no bound.
pub open spec fn gap(f: Front, a: Analysed, c: int, pos: int) -> Gap {
    let ti = a.chains@[c].tasks@[pos] as int;
    let t = f.tasks@[ti];
    let row = a.resolved.tasks@[ti];
    if pos == 0 {
        if t.source_interrupt { Gap::Term(a.params.stamp) } else { Gap::Nothing }
    } else {
        let m = a.chains@[c].waits@[pos - 1];
        if row.periodic {
            if m == 0 { Gap::Idle } else { Gap::Waits(a.resolved.windows@[ti].period, m) }
        } else if t.source_endpoint is Some && t.source_endpoint.unwrap()@ == f.chains@[c].hops@[pos - 1].endpoint@ {
            if !row.defer { Gap::Discards } else if m == 0 { Gap::Idle } else if m > 1 { Gap::LeftOver } else { Gap::Waits(a.resolved.windows@[ti].period, m) }
        } else {
            Gap::NotReleased
        }
    }
}

pub open spec fn gap_value(g: Gap) -> int {
    match g {
        Gap::Term(v) => v as int,
        Gap::Waits(p, m) => p as int * m as int,
        _ => 0,
    }
}

pub open spec fn gap_unbounded(g: Gap) -> bool {
    g is Discards || g is NotReleased || g is Idle || g is LeftOver
}

/// The sum of the first `n` Tasks' terms of chain `c`.
pub open spec fn chain_sum(f: Front, a: Analysed, over: bool, c: int, n: int) -> int
    decreases n,
{
    if n <= 0 {
        0
    } else {
        chain_sum(f, a, over, c, n - 1) + gap_value(gap(f, a, c, n - 1)) + resp(a.verdicts@[a.chains@[c].tasks@[n - 1] as int], over).r as int
    }
}

/// One term of a chain's bound, for the report: 0 Δ_stamp, 1 an MIT, 2 a
/// period, 3 a response time; the Task; the cycles (for an MIT or a
/// period all of them, `u64::MAX` when they do not fit); how many MITs or
/// periods the term is (1 for the other kinds).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChainTerm {
    pub kind: u8,
    pub task: usize,
    pub value: u64,
    pub times: u64,
}

#[derive(Clone, Debug)]
pub struct ChainJudged {
    pub terms: Vec<ChainTerm>,
    /// The first position that leaves the chain unbounded, and why.
    pub unbounded: Option<(Gap, usize)>,
    /// The sum fits 64 bits (R29.6).
    pub fits: bool,
    pub bound: u64,
    pub pass: bool,
}

pub open spec fn chain_unbounded(f: Front, a: Analysed, c: int) -> bool {
    exists|pos: int| 0 <= pos < a.chains@[c].tasks@.len() && gap_unbounded(#[trigger] gap(f, a, c, pos))
}

pub open spec fn chain_every(a: Analysed, over: bool, c: int, n: int) -> bool {
    forall|pos: int| 0 <= pos < n ==> resp(a.verdicts@[(#[trigger] a.chains@[c].tasks@[pos]) as int], over).schedulable
}

pub open spec fn chain_judged_ok(f: Front, a: Analysed, over: bool, c: int, j: ChainJudged) -> bool {
    let n = a.chains@[c].tasks@.len() as int;
    let ub = chain_unbounded(f, a, c);
    let sum = chain_sum(f, a, over, c, n);
    &&& (j.unbounded is Some) == ub
    &&& (j.unbounded matches Some(u) ==> u.1 < n && gap(f, a, c, u.1 as int) == u.0 && gap_unbounded(u.0)
            && forall|q: int| 0 <= q < u.1 ==> !gap_unbounded(#[trigger] gap(f, a, c, q)))
    &&& j.fits == (sum <= terms::u64_max())
    &&& if ub || sum > terms::u64_max() {
        j.bound == u64::MAX && !j.pass
    } else {
        j.bound as int == sum && j.pass == (chain_every(a, over, c, n) && j.bound <= a.chains@[c].deadline)
    }
}

/// What the report states as results.
#[derive(Clone, Debug)]
pub struct Judgement {
    /// R29.9.
    pub over: bool,
    pub tasks: Vec<TaskJudged>,
    pub chains: Vec<ChainJudged>,
    /// R29.5.
    pub pass: bool,
}

pub open spec fn all_schedulable(tasks: Seq<TaskJudged>) -> bool {
    forall|i: int| 0 <= i < tasks.len() ==> (#[trigger] tasks[i]).schedulable
}

pub open spec fn all_chains_pass(chains: Seq<ChainJudged>) -> bool {
    forall|c: int| 0 <= c < chains.len() ==> (#[trigger] chains[c]).pass
}

pub open spec fn judged_ok(f: Front, a: Analysed, j: Judgement) -> bool {
    &&& j.over == (terms::scaled_sum(loads_of(a.rows@), a.rows@.len() as int) > terms::SCALE as int)
    &&& j.tasks@.len() == a.verdicts@.len()
    &&& forall|i: int| 0 <= i < j.tasks@.len() ==> (#[trigger] j.tasks@[i]) == resp(a.verdicts@[i], j.over)
    &&& j.chains@.len() == a.chains@.len()
    &&& forall|c: int| 0 <= c < j.chains@.len() ==> chain_judged_ok(f, a, j.over, c, #[trigger] j.chains@[c])
    &&& j.pass == (!j.over && all_schedulable(j.tasks@) && all_chains_pass(j.chains@))
}

/// The lists are those of one analysis of the model, as far as `judge`
/// reads them.
pub open spec fn judgeable(f: Front, a: Analysed) -> bool {
    let n = f.tasks@.len();
    &&& a.resolved.tasks@.len() == n
    &&& a.resolved.windows@.len() == n
    &&& a.verdicts@.len() == n
    &&& a.rows@.len() < 0x1_0000_0000
    &&& forall|i: int| 0 <= i < a.rows@.len() ==> (#[trigger] a.rows@[i]).period > 0
    &&& a.chains@.len() == f.chains@.len()
    &&& forall|c: int| 0 <= c < a.chains@.len() ==> chain_ok(f, c, #[trigger] a.chains@[c])
}

/// A finished analysis of fewer than 2^32 Tasks can be judged.
pub proof fn lemma_analysed_judgeable(f: Front, recs: Seq<Rec>, t: Timing, b: Build, o: Opts, required: Seq<String>, implemented: Seq<char>, hk: u64, a: Analysed)
    requires analysed_ok(f, recs, t, b, o, required, implemented, hk, a), f.tasks@.len() < 0x1_0000_0000,
    ensures judgeable(f, a),
{
}

fn add_opt(acc: Option<u64>, v: u64) -> (r: Option<u64>)
    ensures
        match acc {
            Some(x) => (r matches Some(y) ==> y == x + v) && (r is None ==> x + v > u64::MAX) && (x + v <= u64::MAX ==> r is Some),
            None => r is None,
        },
{
    match acc {
        Some(x) => if v > u64::MAX - x { None } else { Some(x + v) },
        None => None,
    }
}

/// The product, or `None` when it does not fit 64 bits.
fn times_opt(p: u64, m: u64) -> (r: Option<u64>)
    ensures
        match r {
            Some(v) => v as int == p as int * m as int,
            None => p as int * m as int > u64::MAX,
        },
{
    assert(0 <= p as int * m as int <= 0xFFFF_FFFF_FFFF_FFFF * 0xFFFF_FFFF_FFFF_FFFF) by (nonlinear_arith)
        requires 0 <= p as int <= 0xFFFF_FFFF_FFFF_FFFF, 0 <= m as int <= 0xFFFF_FFFF_FFFF_FFFF;
    assert(0xFFFF_FFFF_FFFF_FFFF * 0xFFFF_FFFF_FFFF_FFFF < 0xFFFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF) by (compute);
    let w = p as u128 * m as u128;
    if w > u64::MAX as u128 { None } else { Some(w as u64) }
}

proof fn lemma_chain_sum_grows(f: Front, a: Analysed, over: bool, c: int, n: int)
    ensures chain_sum(f, a, over, c, n) <= chain_sum(f, a, over, c, n + 1), chain_sum(f, a, over, c, n) >= 0,
    decreases n,
{
    let g = gap(f, a, c, n);
    assert(gap_value(g) >= 0) by {
        if let Gap::Waits(p, m) = g {
            assert(p as int * m as int >= 0) by (nonlinear_arith)
                requires p as int >= 0, m as int >= 0;
        }
    }
    if n > 0 {
        lemma_chain_sum_grows(f, a, over, c, n - 1);
        let g1 = gap(f, a, c, n - 1);
        assert(gap_value(g1) >= 0) by {
            if let Gap::Waits(p, m) = g1 {
                assert(p as int * m as int >= 0) by (nonlinear_arith)
                    requires p as int >= 0, m as int >= 0;
            }
        }
    }
}

/// R29.5, R29.9, R41.4: the results the report states. `None` only for
/// lists that are not those of one analysis of the model.
pub fn judge(f: &Front, a: &Analysed) -> (r: Option<Judgement>)
    ensures
        r matches Some(j) ==> judged_ok(*f, *a, j),
        judgeable(*f, *a) ==> r is Some,
{
    let n = f.tasks.len();
    if a.resolved.tasks.len() != n || a.resolved.windows.len() != n || a.verdicts.len() != n || a.chains.len() != f.chains.len() {
        return None;
    }
    let over = match over_utilized(&a.rows) {
        Some(x) => x,
        None => return None,
    };
    let mut tasks: Vec<TaskJudged> = Vec::new();
    let mut all = true;
    let mut i: usize = 0;
    while i < n
        invariant
            i <= n,
            n == a.verdicts@.len(),
            tasks@.len() == i,
            forall|k: int| 0 <= k < i ==> (#[trigger] tasks@[k]) == resp(a.verdicts@[k], over),
            all == all_schedulable(tasks@),
        decreases n - i,
    {
        let v = a.verdicts[i];
        let tj = if over { TaskJudged { r: 0, schedulable: false } } else { TaskJudged { r: v.r, schedulable: v.schedulable && !v.overflow } };
        let ghost old = tasks@;
        tasks.push(tj);
        if !tj.schedulable {
            all = false;
            proof {
                assert(!tasks@[i as int].schedulable);
            }
        } else {
            proof {
                assert forall|k: int| 0 <= k < tasks@.len() && all_schedulable(old) implies (#[trigger] tasks@[k]).schedulable by {
                    if k < i {
                        assert(old[k].schedulable);
                    }
                }
                if all_schedulable(tasks@) {
                    assert forall|k: int| 0 <= k < old.len() implies (#[trigger] old[k]).schedulable by {
                        assert(tasks@[k].schedulable);
                    }
                }
            }
        }
        i += 1;
    }
    let mut chains: Vec<ChainJudged> = Vec::new();
    let mut chains_pass = true;
    let mut c: usize = 0;
    while c < a.chains.len()
        invariant
            c <= a.chains@.len(),
            a.chains@.len() == f.chains@.len(),
            n == f.tasks@.len(),
            n == a.verdicts@.len(),
            n == a.resolved.tasks@.len(),
            n == a.resolved.windows@.len(),
            tasks@.len() == n,
            forall|k: int| 0 <= k < n ==> (#[trigger] tasks@[k]) == resp(a.verdicts@[k], over),
            chains@.len() == c,
            forall|q: int| 0 <= q < c ==> chain_judged_ok(*f, *a, over, q, #[trigger] chains@[q]),
            chains_pass == all_chains_pass(chains@),
        decreases a.chains@.len() - c,
    {
        let nt = a.chains[c].tasks.len();
        let nh = f.chains[c].hops.len();
        if nt == 0 || nt - 1 != nh || a.chains[c].waits.len() != nh {
            proof {
                if judgeable(*f, *a) {
                    assert(chain_ok(*f, c as int, a.chains@[c as int]));
                }
            }
            return None;
        }
        let mut terms_out: Vec<ChainTerm> = Vec::new();
        let mut acc: Option<u64> = Some(0);
        let mut ub: Option<(Gap, usize)> = None;
        let mut every = true;
        let mut pos: usize = 0;
        while pos < nt
            invariant
                c < a.chains@.len(),
                a.chains@.len() == f.chains@.len(),
                nt == a.chains@[c as int].tasks@.len(),
                nh == f.chains@[c as int].hops@.len(),
                nt - 1 == nh,
                a.chains@[c as int].waits@.len() == nh,
                pos <= nt,
                n == f.tasks@.len(),
                n == a.verdicts@.len(),
                n == a.resolved.tasks@.len(),
                n == a.resolved.windows@.len(),
                tasks@.len() == n,
                forall|k: int| 0 <= k < n ==> (#[trigger] tasks@[k]) == resp(a.verdicts@[k], over),
                acc matches Some(v) ==> v as int == chain_sum(*f, *a, over, c as int, pos as int),
                acc is None ==> chain_sum(*f, *a, over, c as int, pos as int) > terms::u64_max(),
                (ub is Some) == (exists|q: int| 0 <= q < pos && gap_unbounded(#[trigger] gap(*f, *a, c as int, q))),
                ub matches Some(u) ==> u.1 < pos && gap(*f, *a, c as int, u.1 as int) == u.0 && gap_unbounded(u.0)
                    && forall|q: int| 0 <= q < u.1 ==> !gap_unbounded(#[trigger] gap(*f, *a, c as int, q)),
                every == chain_every(*a, over, c as int, pos as int),
            decreases nt - pos,
        {
            let ti = a.chains[c].tasks[pos];
            if ti >= n {
                proof {
                    if judgeable(*f, *a) {
                        assert(chain_ok(*f, c as int, a.chains@[c as int]));
                        if pos == 0 {
                            assert(hop_ok(*f, c as int, a.chains@[c as int].tasks@, 0));
                        } else {
                            assert(hop_ok(*f, c as int, a.chains@[c as int].tasks@, pos as int - 1));
                        }
                    }
                }
                return None;
            }
            let row = a.resolved.tasks[ti];
            let period = a.resolved.windows[ti].period;
            let g = if pos == 0 {
                if f.tasks[ti].source_interrupt { Gap::Term(a.params.stamp) } else { Gap::Nothing }
            } else {
                let m = a.chains[c].waits[pos - 1];
                if row.periodic {
                    if m == 0 { Gap::Idle } else { Gap::Waits(period, m) }
                } else {
                    let by_hop = match &f.tasks[ti].source_endpoint {
                        Some(x) => *x == f.chains[c].hops[pos - 1].endpoint,
                        None => false,
                    };
                    if by_hop {
                        if !row.defer { Gap::Discards } else if m == 0 { Gap::Idle } else if m > 1 { Gap::LeftOver } else { Gap::Waits(period, m) }
                    } else {
                        Gap::NotReleased
                    }
                }
            };
            assert(g == gap(*f, *a, c as int, pos as int));
            let tj = tasks[ti];
            let ghost old_ub = ub;
            proof {
                lemma_chain_sum_grows(*f, *a, over, c as int, pos as int);
            }
            match g {
                Gap::Term(v) => {
                    terms_out.push(ChainTerm { kind: 0, task: ti, value: v, times: 1 });
                    acc = add_opt(acc, v);
                }
                Gap::Waits(p, m) => {
                    let kind: u8 = if row.periodic { 2 } else { 1 };
                    match times_opt(p, m) {
                        Some(v) => {
                            terms_out.push(ChainTerm { kind, task: ti, value: v, times: m });
                            acc = add_opt(acc, v);
                        }
                        None => {
                            terms_out.push(ChainTerm { kind, task: ti, value: u64::MAX, times: m });
                            acc = None;
                        }
                    }
                }
                Gap::Nothing => {}
                _ => {
                    if ub.is_none() {
                        ub = Some((g, pos));
                    }
                }
            }
            terms_out.push(ChainTerm { kind: 3, task: ti, value: tj.r, times: 1 });
            acc = add_opt(acc, tj.r);
            if !tj.schedulable {
                every = false;
            }
            proof {
                let q0 = pos as int;
                assert(gap_unbounded(g) ==> ub is Some);
                if ub is Some && old_ub is None {
                    assert(gap_unbounded(gap(*f, *a, c as int, q0)));
                }
                if exists|q: int| 0 <= q < pos + 1 && gap_unbounded(#[trigger] gap(*f, *a, c as int, q)) {
                    let q = choose|q: int| 0 <= q < pos + 1 && gap_unbounded(#[trigger] gap(*f, *a, c as int, q));
                    if q < pos {
                        assert(old_ub is Some);
                    }
                }
                assert(chain_every(*a, over, c as int, pos as int + 1) == (chain_every(*a, over, c as int, pos as int) && tj.schedulable)) by {
                    if chain_every(*a, over, c as int, pos as int) && tj.schedulable {
                        assert forall|q: int| 0 <= q < pos + 1 implies resp(a.verdicts@[(#[trigger] a.chains@[c as int].tasks@[q]) as int], over).schedulable by {}
                    }
                    if chain_every(*a, over, c as int, pos as int + 1) {
                        assert(resp(a.verdicts@[a.chains@[c as int].tasks@[q0] as int], over).schedulable);
                        assert forall|q: int| 0 <= q < pos implies resp(a.verdicts@[(#[trigger] a.chains@[c as int].tasks@[q]) as int], over).schedulable by {}
                    }
                }
            }
            pos += 1;
        }
        let ghost sum = chain_sum(*f, *a, over, c as int, nt as int);
        let judged = match (ub, acc) {
            (Some(_), _) => ChainJudged { terms: terms_out, unbounded: ub, fits: acc.is_some(), bound: u64::MAX, pass: false },
            (None, None) => ChainJudged { terms: terms_out, unbounded: None, fits: false, bound: u64::MAX, pass: false },
            (None, Some(bound)) => ChainJudged { terms: terms_out, unbounded: None, fits: true, bound, pass: every && bound <= a.chains[c].deadline },
        };
        proof {
            assert(chain_judged_ok(*f, *a, over, c as int, judged));
        }
        let ghost old = chains@;
        let jp = judged.pass;
        chains.push(judged);
        if !jp {
            chains_pass = false;
            proof {
                assert(!chains@[c as int].pass);
            }
        } else {
            proof {
                if all_chains_pass(old) {
                    assert forall|q: int| 0 <= q < chains@.len() implies (#[trigger] chains@[q]).pass by {
                        if q < c {
                            assert(old[q].pass);
                        }
                    }
                }
                if all_chains_pass(chains@) {
                    assert forall|q: int| 0 <= q < old.len() implies (#[trigger] old[q]).pass by {
                        assert(chains@[q].pass);
                    }
                }
            }
        }
        proof {
            assert forall|q: int| 0 <= q < c + 1 implies chain_judged_ok(*f, *a, over, q, #[trigger] chains@[q]) by {
                if q < c {
                    assert(chains@[q] == old[q]);
                }
            }
        }
        c += 1;
    }
    Some(Judgement { over, tasks, chains, pass: !over && all && chains_pass })
}

} // verus!
