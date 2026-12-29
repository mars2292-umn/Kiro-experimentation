//! The acceptance conditions of a declaration that are not conditions on
//! numbers alone: who owns what, which names may coincide, and the counts
//! and ranges `accept_v` leaves out; stated as one predicate and decided
//! by a proven function (2026-11-29). As with `accept_v::accept`,
//! `validate` produces the diagnostics and is tested; `own_accept` is run
//! on what `derive` produced from a declaration `validate` accepted, and
//! the Generator emits nothing when it answers no. So whatever the
//! validation code does, no Generated_Config exists for a declaration
//! outside `owned`.
//!
//! | Part of `owned` | Says |
//! |---|---|
//! | `names_ok` | no two Partitions, Endpoints, chains or fixed PPI channels have one name; no two Tasks and no two Resources of one Partition have one name (PR-28) |
//! | `peripherals_ok` | every peripheral a Partition lists is a peripheral of the Target that the Kernel does not own (R21.5, PR-29, R15.6), and is listed once, by one Partition (PR-28) |
//! | `pins_ok` | every pin a Partition declares is a pin of the Target, and is declared once, by one Partition (R15.8, PR-28) |
//! | `interrupts_ok` | a Task released by an interrupt names a peripheral of the Target with that interrupt line, not the Kernel's, which the Task's own Partition lists (R21.5, PR-29, R21.6), does not discard (R19.4), and the line is not the time base's; no two Tasks are released by one line (PR-12, R22.3); Task `i` has the Target's dispatch line `i` (DD-01), the dispatch lines ascend strictly in Task order (A12, DD-03; `lemma_dispatch_ascending`), so no two Tasks have one, and no released line is a dispatch line |
//! | `resources_ok` | every Resource has a Partition and at least one accessor (R22.5); each accessor is a Task of the Resource's Partition that lists it, and each Resource a Task lists is of its Partition, lists it, and is listed once (PR-30, R15.3, R8.10) |
//! | `signals_ok` | a Release_Signal is declared once over all Partitions (PR-28); every signal a Task is released by or raises is declared (R21.3); every declared signal releases exactly one Task (R22.5, PR-12, R22.3) |
//! | `partitions_ok` | each Partition's responses are responses of R14.5 for their event (R15.7); its code and RAM sizes are positive, its stack positive, within the RAM and a multiple of 8 (R15.7, R16.5, HW-06); RECORD_AND_CONTINUE only at the highest Criticality_Level (R18.5, R18.6) |
//! | `levels_ok` | the distinct Task Priorities and the Kernel's level fit the Target's NVIC levels (PR-33, PAR-06, R22.2) |
//! | `counts_ok` | 1 to 255 Tasks, at most 8 Endpoints, an operating duration of 1 tick to below 2^62 (R9.5, R22.6), a log capacity of 1 to below 2^30 (R14.6) |
//! | `endpoints_ok` | each Endpoint has a capacity of 1 to 255, a payload of 4 to 65,532 bytes in words, one name, one Task and 1 to 255 operations per role, no role name and no Task twice (R38.1, PR-14); together they take at most 8 KiB of Kernel storage (PR-14) |
//! | `gating_ok` | a plain Endpoint is gated by nothing; every Protocol-governed Endpoint named in an `after` of a role of Endpoint `e`, or whose arrival releases a Task with a role of `e`, has a lower gating rank than `e` (R41.3, A-P8): the ranks rise along every gating edge, so the relation has no cycle (`lemma_no_gating_cycle`) |
//! | `chains_ok` | a chain has at least two Tasks, each hop an Endpoint with a role of each of its two Tasks, and a Sporadic_Task after the first is released by its hop's Endpoint and does not discard (R41.4) |
//! | `validators_ok` | R42.4 on the Protocol form, label by label: a role declares a validation function for every label it receives with a payload from a role of another Partition of lower Criticality_Level; each function names a label the role so receives, from such roles only, and no label twice. On the plain form a role declares at most one function, on the payload (which roles need one is `accept_v::edge_ok`) |
//! | `times_ok` | each Task's period or MIT and its offset lie within the operating duration (R22.6), and its Budget is not longer than its relative deadline at the clock ratio (R22.1; `lemma_budget_within_deadline`: the rule as the quotient) |
//! | `contexts_ok` | a Task's state names are distinct and none is the name of a Resource it lists, a signal it raises, or an Endpoint it has a role of; nor is such an Endpoint's name one of those (PR-25, PR-28, R21.3) |
//!
//! Not covered: the text of a Protocol and what the Protocol_Checker
//! makes of it (the roles a Protocol names, R38.5, R41.1; which labels a
//! role receives is taken from the checker's verified state tables by
//! `image`); paths, types and initial values, which the
//! compiler checks in the emitted code; the EasyDMA description of a
//! peripheral (DD-08); one crate per Partition (DD-11). And the image
//! itself: `image` copies the fields of what `derive` produced into the
//! structures below, as `accept_v::image` does.

use vstd::prelude::*;

verus! {

// ------------------------------------------------------------ the image --

/// A peripheral of the Target table.
pub struct PerT {
    pub name: String,
    pub irq: Option<u16>,
    pub kernel_owned: bool,
}

pub struct TargetO {
    pub peripherals: Vec<PerT>,
    /// The names of the pins a Partition may declare (R15.8).
    pub pins: Vec<String>,
    /// The dispatch lines, in Task order.
    pub dispatch: Vec<u16>,
    pub timer_irq: u16,
    pub priority_bits: u8,
    pub tick_hz: u64,
    pub cpu_hz: u64,
}

/// A Task's Release_Source.
pub enum SrcO {
    Nothing,
    /// The peripheral and its NVIC line.
    Interrupt(String, u16),
    Signal(String),
    /// The Endpoint whose arrival releases the Task.
    Endpoint(String),
}

pub struct TaskO {
    pub name: String,
    pub partition: usize,
    pub priority: u8,
    pub sporadic: bool,
    /// The `discard` MIT policy.
    pub discard: bool,
    pub source: SrcO,
    pub resources: Vec<usize>,
    pub raises: Vec<String>,
    pub states: Vec<String>,
    pub dispatch_irq: u16,
    /// Period or MIT, deadline and offset in ticks; the Budget in cycles.
    pub period: u64,
    pub deadline: u64,
    pub offset: u64,
    pub budget: u32,
}

pub struct ResO {
    pub name: String,
    pub partition: usize,
    pub accessors: Vec<usize>,
}

pub struct PartO {
    pub name: String,
    /// The Criticality_Level's code (A is 0) and the response codes
    /// (`decl::Response::code`).
    pub level: u8,
    pub fault: u8,
    pub overrun: u8,
    pub deadline_miss: u8,
    pub code: u64,
    pub ram: u64,
    pub stack: u64,
    pub peripherals: Vec<String>,
    /// The pins the Partition declares (R15.8).
    pub pins: Vec<String>,
    pub signals: Vec<String>,
}

pub struct EpO {
    pub name: String,
    /// Governed by a Protocol (otherwise the plain form).
    pub protocol: bool,
    pub capacity: u32,
    pub payload: u32,
    pub role_names: Vec<String>,
    pub role_tasks: Vec<usize>,
    pub ops: Vec<u32>,
    /// Per role, the Endpoints named in its `after`.
    pub after: Vec<Vec<String>>,
    pub gating_rank: u32,
    /// Per role, the label of each validation function it declares (none
    /// for the plain form's one function on the payload).
    pub validators: Vec<Vec<Option<String>>>,
    /// Per role of a Protocol-governed Endpoint, the labels it receives
    /// with a payload, each with the role it comes from.
    pub received: Vec<Vec<RecvO>>,
    /// Per role of a Protocol-governed Endpoint, whether its first action
    /// is a send (2026-11-29, for `releases_ok`).
    pub first_send: Vec<bool>,
    /// `carries[x][y]`: the Endpoint has a directed channel from role `x`
    /// to role `y` on which a message travels (2026-12-05, for the
    /// direction of a chain's hop): each way for the plain form, the
    /// channels the Protocol_Checker reports for a Protocol.
    pub carries: Vec<Vec<bool>>,
}

/// A label a role receives with a payload, and the role that sends it.
pub struct RecvO {
    pub label: String,
    pub from: String,
}

pub struct ChainO {
    pub name: String,
    pub tasks: Vec<usize>,
    pub endpoints: Vec<usize>,
}

pub struct ImageO {
    pub target: TargetO,
    pub partitions: Vec<PartO>,
    pub tasks: Vec<TaskO>,
    pub resources: Vec<ResO>,
    pub endpoints: Vec<EpO>,
    pub chains: Vec<ChainO>,
    pub ppi_names: Vec<String>,
    pub duration: u64,
    pub log_capacity: usize,
}

// -------------------------------------------------------------- helpers --

/// `x` is among `xs`.
pub open spec fn among(xs: Seq<String>, x: Seq<char>) -> bool {
    exists|i: int| 0 <= i < xs.len() && (#[trigger] xs[i])@ == x
}

pub fn str_in(xs: &Vec<String>, x: &String) -> (r: bool)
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

/// No text twice.
pub open spec fn distinct(xs: Seq<String>) -> bool {
    forall|i: int, j: int| 0 <= i < j < xs.len() ==> (#[trigger] xs[i])@ != (#[trigger] xs[j])@
}

pub fn all_distinct(xs: &Vec<String>) -> (r: bool)
    ensures r == distinct(xs@),
{
    let mut j: usize = 0;
    while j < xs.len()
        invariant j <= xs@.len(), forall|a: int, b: int| 0 <= a < b < j ==> (#[trigger] xs@[a])@ != (#[trigger] xs@[b])@,
        decreases xs@.len() - j,
    {
        let mut i: usize = 0;
        while i < j
            invariant i <= j, j < xs@.len(), forall|a: int| 0 <= a < i ==> (#[trigger] xs@[a])@ != xs@[j as int]@,
            decreases j - i,
        {
            if xs[i] == xs[j] {
                return false;
            }
            i += 1;
        }
        j += 1;
    }
    true
}

pub fn usize_in(xs: &Vec<usize>, x: usize) -> (r: bool)
    ensures r == xs@.contains(x),
{
    let mut i: usize = 0;
    while i < xs.len()
        invariant i <= xs@.len(), forall|j: int| 0 <= j < i ==> xs@[j] != x,
        decreases xs@.len() - i,
    {
        if xs[i] == x {
            return true;
        }
        i += 1;
    }
    false
}

/// No index twice.
pub open spec fn distinct_ix(xs: Seq<usize>) -> bool {
    forall|i: int, j: int| 0 <= i < j < xs.len() ==> xs[i] != xs[j]
}

pub fn all_distinct_ix(xs: &Vec<usize>) -> (r: bool)
    ensures r == distinct_ix(xs@),
{
    let mut j: usize = 0;
    while j < xs.len()
        invariant j <= xs@.len(), forall|a: int, b: int| 0 <= a < b < j ==> xs@[a] != xs@[b],
        decreases xs@.len() - j,
    {
        let mut i: usize = 0;
        while i < j
            invariant i <= j, j < xs@.len(), forall|a: int| 0 <= a < i ==> xs@[a] != xs@[j as int],
            decreases j - i,
        {
            if xs[i] == xs[j] {
                return false;
            }
            i += 1;
        }
        j += 1;
    }
    true
}

// ---------------------------------------------------------------- names --

pub open spec fn part_names_ok(im: ImageO) -> bool {
    forall|i: int, j: int| 0 <= i < j < im.partitions@.len() ==> (#[trigger] im.partitions@[i]).name@ != (#[trigger] im.partitions@[j]).name@
}

pub open spec fn task_names_ok(im: ImageO) -> bool {
    forall|i: int, j: int| 0 <= i < j < im.tasks@.len() && (#[trigger] im.tasks@[i]).partition == (#[trigger] im.tasks@[j]).partition ==> im.tasks@[i].name@ != im.tasks@[j].name@
}

pub open spec fn res_names_ok(im: ImageO) -> bool {
    forall|i: int, j: int| 0 <= i < j < im.resources@.len() && (#[trigger] im.resources@[i]).partition == (#[trigger] im.resources@[j]).partition ==> im.resources@[i].name@ != im.resources@[j].name@
}

pub open spec fn ep_names_ok(im: ImageO) -> bool {
    forall|i: int, j: int| 0 <= i < j < im.endpoints@.len() ==> (#[trigger] im.endpoints@[i]).name@ != (#[trigger] im.endpoints@[j]).name@
}

pub open spec fn chain_names_ok(im: ImageO) -> bool {
    forall|i: int, j: int| 0 <= i < j < im.chains@.len() ==> (#[trigger] im.chains@[i]).name@ != (#[trigger] im.chains@[j]).name@
}

/// PR-28.
pub open spec fn names_ok(im: ImageO) -> bool {
    part_names_ok(im) && task_names_ok(im) && res_names_ok(im) && ep_names_ok(im) && chain_names_ok(im) && distinct(im.ppi_names@)
}

fn names_accept(im: &ImageO) -> (r: bool)
    ensures r == names_ok(*im),
{
    let mut j: usize = 0;
    while j < im.partitions.len()
        invariant j <= im.partitions@.len(), forall|a: int, b: int| 0 <= a < b < j ==> (#[trigger] im.partitions@[a]).name@ != (#[trigger] im.partitions@[b]).name@,
        decreases im.partitions@.len() - j,
    {
        let mut i: usize = 0;
        while i < j
            invariant i <= j, j < im.partitions@.len(), forall|a: int| 0 <= a < i ==> (#[trigger] im.partitions@[a]).name@ != im.partitions@[j as int].name@,
            decreases j - i,
        {
            if im.partitions[i].name == im.partitions[j].name {
                return false;
            }
            i += 1;
        }
        j += 1;
    }
    j = 0;
    while j < im.tasks.len()
        invariant
            j <= im.tasks@.len(),
            part_names_ok(*im),
            forall|a: int, b: int| 0 <= a < b < j && (#[trigger] im.tasks@[a]).partition == (#[trigger] im.tasks@[b]).partition ==> im.tasks@[a].name@ != im.tasks@[b].name@,
        decreases im.tasks@.len() - j,
    {
        let mut i: usize = 0;
        while i < j
            invariant
                i <= j,
                j < im.tasks@.len(),
                forall|a: int| 0 <= a < i && (#[trigger] im.tasks@[a]).partition == im.tasks@[j as int].partition ==> im.tasks@[a].name@ != im.tasks@[j as int].name@,
            decreases j - i,
        {
            if im.tasks[i].partition == im.tasks[j].partition && im.tasks[i].name == im.tasks[j].name {
                return false;
            }
            i += 1;
        }
        j += 1;
    }
    j = 0;
    while j < im.resources.len()
        invariant
            j <= im.resources@.len(),
            part_names_ok(*im),
            task_names_ok(*im),
            forall|a: int, b: int| 0 <= a < b < j && (#[trigger] im.resources@[a]).partition == (#[trigger] im.resources@[b]).partition ==> im.resources@[a].name@ != im.resources@[b].name@,
        decreases im.resources@.len() - j,
    {
        let mut i: usize = 0;
        while i < j
            invariant
                i <= j,
                j < im.resources@.len(),
                forall|a: int| 0 <= a < i && (#[trigger] im.resources@[a]).partition == im.resources@[j as int].partition ==> im.resources@[a].name@ != im.resources@[j as int].name@,
            decreases j - i,
        {
            if im.resources[i].partition == im.resources[j].partition && im.resources[i].name == im.resources[j].name {
                return false;
            }
            i += 1;
        }
        j += 1;
    }
    j = 0;
    while j < im.endpoints.len()
        invariant
            j <= im.endpoints@.len(),
            part_names_ok(*im),
            task_names_ok(*im),
            res_names_ok(*im),
            forall|a: int, b: int| 0 <= a < b < j ==> (#[trigger] im.endpoints@[a]).name@ != (#[trigger] im.endpoints@[b]).name@,
        decreases im.endpoints@.len() - j,
    {
        let mut i: usize = 0;
        while i < j
            invariant i <= j, j < im.endpoints@.len(), forall|a: int| 0 <= a < i ==> (#[trigger] im.endpoints@[a]).name@ != im.endpoints@[j as int].name@,
            decreases j - i,
        {
            if im.endpoints[i].name == im.endpoints[j].name {
                return false;
            }
            i += 1;
        }
        j += 1;
    }
    j = 0;
    while j < im.chains.len()
        invariant
            j <= im.chains@.len(),
            part_names_ok(*im),
            task_names_ok(*im),
            res_names_ok(*im),
            ep_names_ok(*im),
            forall|a: int, b: int| 0 <= a < b < j ==> (#[trigger] im.chains@[a]).name@ != (#[trigger] im.chains@[b]).name@,
        decreases im.chains@.len() - j,
    {
        let mut i: usize = 0;
        while i < j
            invariant i <= j, j < im.chains@.len(), forall|a: int| 0 <= a < i ==> (#[trigger] im.chains@[a]).name@ != im.chains@[j as int].name@,
            decreases j - i,
        {
            if im.chains[i].name == im.chains[j].name {
                return false;
            }
            i += 1;
        }
        j += 1;
    }
    all_distinct(&im.ppi_names)
}

// ---------------------------------------------------------- peripherals --

/// `k` is the Target's first peripheral of the name.
pub open spec fn per_first(t: TargetO, name: Seq<char>, k: int) -> bool {
    &&& 0 <= k < t.peripherals@.len()
    &&& t.peripherals@[k].name@ == name
    &&& forall|q: int| 0 <= q < k ==> (#[trigger] t.peripherals@[q]).name@ != name
}

pub fn per_lookup(t: &TargetO, name: &String) -> (r: Option<usize>)
    ensures
        match r {
            Some(k) => per_first(*t, name@, k as int),
            None => forall|q: int| 0 <= q < t.peripherals@.len() ==> (#[trigger] t.peripherals@[q]).name@ != name@,
        },
{
    let mut i: usize = 0;
    while i < t.peripherals.len()
        invariant i <= t.peripherals@.len(), forall|q: int| 0 <= q < i ==> (#[trigger] t.peripherals@[q]).name@ != name@,
        decreases t.peripherals@.len() - i,
    {
        if t.peripherals[i].name == *name {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// The name is a peripheral of the Target that a Partition may own
/// (R21.5; PR-29, R15.6: not the Kernel's).
pub open spec fn ownable(t: TargetO, name: Seq<char>) -> bool {
    exists|k: int| #[trigger] per_first(t, name, k) && !t.peripherals@[k].kernel_owned
}

fn is_ownable(t: &TargetO, name: &String) -> (r: bool)
    ensures r == ownable(*t, name@),
{
    match per_lookup(t, name) {
        Some(k) => {
            proof {
                assert forall|k2: int| per_first(*t, name@, k2) implies k2 == k by {}
            }
            !t.peripherals[k].kernel_owned
        }
        None => false,
    }
}

/// Peripheral `a` of Partition `p`: ownable, and listed by no Partition
/// before `p`.
pub open spec fn listing_ok(im: ImageO, p: int, a: int) -> bool {
    let name = im.partitions@[p].peripherals@[a]@;
    &&& ownable(im.target, name)
    &&& forall|q: int| 0 <= q < p ==> !among((#[trigger] im.partitions@[q]).peripherals@, name)
}

/// R21.5, PR-29, R15.6, PR-28: every listed peripheral is ownable, and is
/// listed once: not twice by its Partition, and by no other Partition.
pub open spec fn peripherals_ok(im: ImageO) -> bool {
    forall|p: int| 0 <= p < im.partitions@.len() ==> distinct((#[trigger] im.partitions@[p]).peripherals@)
        && forall|a: int| 0 <= a < im.partitions@[p].peripherals@.len() ==> #[trigger] listing_ok(im, p, a)
}

fn peripherals_accept(im: &ImageO) -> (r: bool)
    ensures r == peripherals_ok(*im),
{
    let mut p: usize = 0;
    while p < im.partitions.len()
        invariant
            p <= im.partitions@.len(),
            forall|x: int| 0 <= x < p ==> distinct((#[trigger] im.partitions@[x]).peripherals@)
                && forall|a: int| 0 <= a < im.partitions@[x].peripherals@.len() ==> #[trigger] listing_ok(*im, x, a),
        decreases im.partitions@.len() - p,
    {
        if !all_distinct(&im.partitions[p].peripherals) {
            return false;
        }
        let mut a: usize = 0;
        while a < im.partitions[p].peripherals.len()
            invariant
                p < im.partitions@.len(),
                a <= im.partitions@[p as int].peripherals@.len(),
                forall|x: int| 0 <= x < a ==> #[trigger] listing_ok(*im, p as int, x),
            decreases im.partitions@[p as int].peripherals@.len() - a,
        {
            if !is_ownable(&im.target, &im.partitions[p].peripherals[a]) {
                assert(!listing_ok(*im, p as int, a as int));
                return false;
            }
            let mut q: usize = 0;
            while q < p
                invariant
                    q <= p,
                    p < im.partitions@.len(),
                    a < im.partitions@[p as int].peripherals@.len(),
                    forall|x: int| 0 <= x < q ==> !among((#[trigger] im.partitions@[x]).peripherals@, im.partitions@[p as int].peripherals@[a as int]@),
                decreases p - q,
            {
                if str_in(&im.partitions[q].peripherals, &im.partitions[p].peripherals[a]) {
                    assert(!listing_ok(*im, p as int, a as int));
                    return false;
                }
                q += 1;
            }
            a += 1;
        }
        p += 1;
    }
    true
}

// ----------------------------------------------------------------- pins --

/// Pin `a` of Partition `p`: a pin of the Target, and declared by no
/// Partition before `p`.
pub open spec fn pin_listing_ok(im: ImageO, p: int, a: int) -> bool {
    let name = im.partitions@[p].pins@[a]@;
    &&& among(im.target.pins@, name)
    &&& forall|q: int| 0 <= q < p ==> !among((#[trigger] im.partitions@[q]).pins@, name)
}

/// R15.8, PR-28 (2026-12-29; the audit of 2026-12-22, H7): every declared
/// pin is a pin of the Target, and is declared once: not twice by its
/// Partition, and by no other Partition. The Kernel connects a
/// Partition's serial peripherals to the Partition's pins alone (R17.8),
/// so no two Partitions can be given one pin.
pub open spec fn pins_ok(im: ImageO) -> bool {
    forall|p: int| 0 <= p < im.partitions@.len() ==> distinct((#[trigger] im.partitions@[p]).pins@)
        && forall|a: int| 0 <= a < im.partitions@[p].pins@.len() ==> #[trigger] pin_listing_ok(im, p, a)
}

fn pins_accept(im: &ImageO) -> (r: bool)
    ensures r == pins_ok(*im),
{
    let mut p: usize = 0;
    while p < im.partitions.len()
        invariant
            p <= im.partitions@.len(),
            forall|x: int| 0 <= x < p ==> distinct((#[trigger] im.partitions@[x]).pins@)
                && forall|a: int| 0 <= a < im.partitions@[x].pins@.len() ==> #[trigger] pin_listing_ok(*im, x, a),
        decreases im.partitions@.len() - p,
    {
        if !all_distinct(&im.partitions[p].pins) {
            return false;
        }
        let mut a: usize = 0;
        while a < im.partitions[p].pins.len()
            invariant
                p < im.partitions@.len(),
                a <= im.partitions@[p as int].pins@.len(),
                forall|x: int| 0 <= x < a ==> #[trigger] pin_listing_ok(*im, p as int, x),
            decreases im.partitions@[p as int].pins@.len() - a,
        {
            if !str_in(&im.target.pins, &im.partitions[p].pins[a]) {
                assert(!pin_listing_ok(*im, p as int, a as int));
                return false;
            }
            let mut q: usize = 0;
            while q < p
                invariant
                    q <= p,
                    p < im.partitions@.len(),
                    a < im.partitions@[p as int].pins@.len(),
                    forall|x: int| 0 <= x < q ==> !among((#[trigger] im.partitions@[x]).pins@, im.partitions@[p as int].pins@[a as int]@),
                decreases p - q,
            {
                if str_in(&im.partitions[q].pins, &im.partitions[p].pins[a]) {
                    assert(!pin_listing_ok(*im, p as int, a as int));
                    return false;
                }
                q += 1;
            }
            a += 1;
        }
        p += 1;
    }
    true
}

// ----------------------------------------------------------- interrupts --

/// The interrupt line that releases the Task.
pub open spec fn line_of(t: TaskO) -> Option<u16> {
    match t.source {
        SrcO::Interrupt(_, irq) => Some(irq),
        _ => None,
    }
}

/// The peripheral has this interrupt line and is not the Kernel's.
pub open spec fn bindable(t: TargetO, name: Seq<char>, irq: u16) -> bool {
    exists|k: int| #[trigger] per_first(t, name, k) && t.peripherals@[k].irq == Some(irq) && !t.peripherals@[k].kernel_owned
}

/// R21.5, PR-29, R21.6, R19.4 on Task `i`, and DD-01: its dispatch line.
pub open spec fn binding_ok(im: ImageO, i: int) -> bool {
    let t = im.tasks@[i];
    &&& t.dispatch_irq == im.target.dispatch@[i]
    &&& match t.source {
        SrcO::Interrupt(name, irq) => {
            &&& t.partition < im.partitions@.len()
            &&& bindable(im.target, name@, irq)
            &&& among(im.partitions@[t.partition as int].peripherals@, name@)
            &&& irq != im.target.timer_irq
            &&& !t.discard
        },
        _ => true,
    }
}

/// Tasks `i` and `j`, `i` before `j`: the dispatch line of `i` is the
/// lower (A12, DD-03: exception-number order is Task order, so not one
/// dispatch line either; until 2026-12-02 the clause was "not one line" and
/// the order a test of the built-in Targets), not released by one line
/// (PR-12, R22.3), and neither released by the other's dispatch line.
pub open spec fn lines_apart(im: ImageO, i: int, j: int) -> bool {
    let a = im.tasks@[i];
    let b = im.tasks@[j];
    &&& a.dispatch_irq < b.dispatch_irq
    &&& !(line_of(a) is Some && line_of(a) == line_of(b))
    &&& line_of(a) != Some(b.dispatch_irq)
    &&& line_of(b) != Some(a.dispatch_irq)
}

/// Task `i`'s binding is in order and it is not released by its own
/// dispatch line.
pub open spec fn own_line_ok(im: ImageO, i: int) -> bool {
    binding_ok(im, i) && line_of(im.tasks@[i]) != Some(im.tasks@[i].dispatch_irq)
}

pub open spec fn interrupts_ok(im: ImageO) -> bool {
    &&& im.tasks@.len() <= im.target.dispatch@.len()
    &&& forall|i: int| 0 <= i < im.tasks@.len() ==> #[trigger] own_line_ok(im, i)
    &&& forall|i: int, j: int| 0 <= i < j < im.tasks@.len() ==> #[trigger] lines_apart(im, i, j)
}

fn line(t: &TaskO) -> (r: Option<u16>)
    ensures r == line_of(*t),
{
    match &t.source {
        SrcO::Interrupt(_, irq) => Some(*irq),
        _ => None,
    }
}

fn binding_accept(im: &ImageO, i: usize) -> (r: bool)
    requires i < im.tasks@.len(), im.tasks@.len() <= im.target.dispatch@.len(),
    ensures r == binding_ok(*im, i as int),
{
    let t = &im.tasks[i];
    if t.dispatch_irq != im.target.dispatch[i] {
        return false;
    }
    match &t.source {
        SrcO::Interrupt(name, irq) => {
            if t.partition >= im.partitions.len() || *irq == im.target.timer_irq || t.discard {
                return false;
            }
            let bind = match per_lookup(&im.target, name) {
                Some(k) => {
                    proof {
                        assert forall|k2: int| per_first(im.target, name@, k2) implies k2 == k by {}
                    }
                    match im.target.peripherals[k].irq {
                        Some(l) => l == *irq && !im.target.peripherals[k].kernel_owned,
                        None => false,
                    }
                }
                None => false,
            };
            assert(bind == bindable(im.target, name@, *irq));
            bind && str_in(&im.partitions[t.partition].peripherals, name)
        }
        _ => true,
    }
}

fn interrupts_accept(im: &ImageO) -> (r: bool)
    ensures r == interrupts_ok(*im),
{
    let n = im.tasks.len();
    if n > im.target.dispatch.len() {
        return false;
    }
    let mut j: usize = 0;
    while j < n
        invariant
            j <= n,
            n == im.tasks@.len(),
            n <= im.target.dispatch@.len(),
            forall|x: int| 0 <= x < j ==> #[trigger] own_line_ok(*im, x),
            forall|a: int, b: int| 0 <= a < b < j ==> #[trigger] lines_apart(*im, a, b),
        decreases n - j,
    {
        if !binding_accept(im, j) {
            assert(!own_line_ok(*im, j as int));
            return false;
        }
        let lj = line(&im.tasks[j]);
        let dj = im.tasks[j].dispatch_irq;
        if lj == Some(dj) {
            assert(!own_line_ok(*im, j as int));
            return false;
        }
        let mut i: usize = 0;
        while i < j
            invariant
                i <= j,
                j < n,
                n == im.tasks@.len(),
                lj == line_of(im.tasks@[j as int]),
                dj == im.tasks@[j as int].dispatch_irq,
                binding_ok(*im, j as int),
                lj != Some(dj),
                forall|a: int| 0 <= a < i ==> #[trigger] lines_apart(*im, a, j as int),
            decreases j - i,
        {
            let li = line(&im.tasks[i]);
            let di = im.tasks[i].dispatch_irq;
            if di >= dj || (li.is_some() && li == lj) || li == Some(dj) || lj == Some(di) {
                assert(!lines_apart(*im, i as int, j as int));
                return false;
            }
            i += 1;
        }
        j += 1;
    }
    true
}

/// **A12** (DD-03, `hw_model::dispatch_vectors_ok`'s first clause): in an
/// image that passes, the dispatch lines ascend strictly in Task order, so
/// the exception numbers do.
pub proof fn lemma_dispatch_ascending(im: ImageO)
    requires interrupts_ok(im),
    ensures forall|i: int, j: int| 0 <= i < j < im.tasks@.len() ==> (#[trigger] im.tasks@[i]).dispatch_irq < (#[trigger] im.tasks@[j]).dispatch_irq,
{
    assert forall|i: int, j: int| 0 <= i < j < im.tasks@.len() implies (#[trigger] im.tasks@[i]).dispatch_irq < (#[trigger] im.tasks@[j]).dispatch_irq by {
        assert(lines_apart(im, i, j));
    }
}

// ------------------------------------------------------------ resources --

/// R22.5, PR-30, R15.3 on Resource `r`.
pub open spec fn res_ok(im: ImageO, r: int) -> bool {
    let x = im.resources@[r];
    &&& x.partition < im.partitions@.len()
    &&& x.accessors@.len() >= 1
    &&& forall|a: int| 0 <= a < x.accessors@.len() ==> {
        let t = #[trigger] x.accessors@[a];
        t < im.tasks@.len() && im.tasks@[t as int].partition == x.partition && im.tasks@[t as int].resources@.contains(r as usize)
    }
}

/// PR-30, R15.3, R8.10 on Task `i`.
pub open spec fn task_res_ok(im: ImageO, i: int) -> bool {
    let t = im.tasks@[i];
    &&& distinct_ix(t.resources@)
    &&& forall|a: int| 0 <= a < t.resources@.len() ==> {
        let r = #[trigger] t.resources@[a];
        r < im.resources@.len() && im.resources@[r as int].partition == t.partition && im.resources@[r as int].accessors@.contains(i as usize)
    }
}

pub open spec fn resources_ok(im: ImageO) -> bool {
    &&& forall|r: int| 0 <= r < im.resources@.len() ==> #[trigger] res_ok(im, r)
    &&& forall|i: int| 0 <= i < im.tasks@.len() ==> #[trigger] task_res_ok(im, i)
}

fn resources_accept(im: &ImageO) -> (ok: bool)
    ensures ok == resources_ok(*im),
{
    let mut r: usize = 0;
    while r < im.resources.len()
        invariant r <= im.resources@.len(), forall|x: int| 0 <= x < r ==> #[trigger] res_ok(*im, x),
        decreases im.resources@.len() - r,
    {
        let x = &im.resources[r];
        if x.partition >= im.partitions.len() || x.accessors.len() < 1 {
            assert(!res_ok(*im, r as int));
            return false;
        }
        let mut a: usize = 0;
        while a < x.accessors.len()
            invariant
                r < im.resources@.len(),
                x == im.resources@[r as int],
                a <= x.accessors@.len(),
                forall|b: int| 0 <= b < a ==> {
                    let t = #[trigger] x.accessors@[b];
                    t < im.tasks@.len() && im.tasks@[t as int].partition == x.partition && im.tasks@[t as int].resources@.contains(r)
                },
            decreases x.accessors@.len() - a,
        {
            let t = x.accessors[a];
            if t >= im.tasks.len() || im.tasks[t].partition != x.partition || !usize_in(&im.tasks[t].resources, r) {
                assert(!res_ok(*im, r as int));
                return false;
            }
            a += 1;
        }
        r += 1;
    }
    let mut i: usize = 0;
    while i < im.tasks.len()
        invariant
            i <= im.tasks@.len(),
            forall|x: int| 0 <= x < im.resources@.len() ==> #[trigger] res_ok(*im, x),
            forall|x: int| 0 <= x < i ==> #[trigger] task_res_ok(*im, x),
        decreases im.tasks@.len() - i,
    {
        let t = &im.tasks[i];
        if !all_distinct_ix(&t.resources) {
            assert(!task_res_ok(*im, i as int));
            return false;
        }
        let mut a: usize = 0;
        while a < t.resources.len()
            invariant
                i < im.tasks@.len(),
                t == im.tasks@[i as int],
                a <= t.resources@.len(),
                forall|b: int| 0 <= b < a ==> {
                    let r = #[trigger] t.resources@[b];
                    r < im.resources@.len() && im.resources@[r as int].partition == t.partition && im.resources@[r as int].accessors@.contains(i)
                },
            decreases t.resources@.len() - a,
        {
            let r = t.resources[a];
            if r >= im.resources.len() || im.resources[r].partition != t.partition || !usize_in(&im.resources[r].accessors, i) {
                assert(!task_res_ok(*im, i as int));
                return false;
            }
            a += 1;
        }
        i += 1;
    }
    true
}

// -------------------------------------------------------------- signals --

/// Some Partition declares the Release_Signal.
pub open spec fn declared(im: ImageO, s: Seq<char>) -> bool {
    exists|p: int| 0 <= p < im.partitions@.len() && among((#[trigger] im.partitions@[p]).signals@, s)
}

fn is_declared(im: &ImageO, s: &String) -> (r: bool)
    ensures r == declared(*im, s@),
{
    let mut p: usize = 0;
    while p < im.partitions.len()
        invariant p <= im.partitions@.len(), forall|q: int| 0 <= q < p ==> !among((#[trigger] im.partitions@[q]).signals@, s@),
        decreases im.partitions@.len() - p,
    {
        if str_in(&im.partitions[p].signals, s) {
            return true;
        }
        p += 1;
    }
    false
}

/// The Release_Signal that releases the Task.
pub open spec fn signal_of(t: TaskO) -> Option<Seq<char>> {
    match t.source {
        SrcO::Signal(x) => Some(x@),
        _ => None,
    }
}

/// The Release_Signal releases Task `i`.
pub open spec fn bound(im: ImageO, i: int, s: Seq<char>) -> bool {
    0 <= i < im.tasks@.len() && signal_of(im.tasks@[i]) == Some(s)
}

/// R22.5, PR-12, R22.3: exactly one Task is released by the signal.
pub open spec fn one_binder(im: ImageO, s: Seq<char>) -> bool {
    (exists|i: int| #[trigger] bound(im, i, s)) && forall|i: int, j: int| #[trigger] bound(im, i, s) && #[trigger] bound(im, j, s) ==> i == j
}

fn is_bound(im: &ImageO, i: usize, s: &String) -> (r: bool)
    requires i < im.tasks@.len(),
    ensures r == bound(*im, i as int, s@),
{
    match &im.tasks[i].source {
        SrcO::Signal(x) => *x == *s,
        _ => false,
    }
}

#[allow(unused_variables)]
fn has_one_binder(im: &ImageO, s: &String) -> (r: bool)
    ensures r == one_binder(*im, s@),
{
    let mut first: Option<usize> = None;
    let mut i: usize = 0;
    while i < im.tasks.len()
        invariant
            i <= im.tasks@.len(),
            match first {
                Some(k) => k < i && bound(*im, k as int, s@) && forall|x: int| 0 <= x < i && #[trigger] bound(*im, x, s@) ==> x == k,
                None => forall|x: int| 0 <= x < i ==> !#[trigger] bound(*im, x, s@),
            },
        decreases im.tasks@.len() - i,
    {
        if is_bound(im, i, s) {
            match first {
                Some(k) => {
                    assert(bound(*im, k as int, s@) && bound(*im, i as int, s@));
                    return false;
                }
                None => {
                    first = Some(i);
                }
            }
        }
        i += 1;
    }
    match first {
        Some(k) => {
            assert(bound(*im, k as int, s@));
            true
        }
        None => false,
    }
}

/// Signal `a` of Partition `p`: declared by no Partition before `p`, and
/// releasing exactly one Task.
pub open spec fn signal_ok(im: ImageO, p: int, a: int) -> bool {
    let s = im.partitions@[p].signals@[a]@;
    &&& one_binder(im, s)
    &&& forall|q: int| 0 <= q < p ==> !among((#[trigger] im.partitions@[q]).signals@, s)
}

/// A signal Task `t` raises is one of its own Partition's (R10.5, R21.3;
/// audit of 2026-12-03). The Kernel refuses a raise of another Partition's
/// signal as an API misuse, and the emitted handle of one was the index
/// 255, so such a declaration is refused here.
pub open spec fn raises_own(im: ImageO, t: TaskO, s: Seq<char>) -> bool {
    t.partition < im.partitions@.len() && among(im.partitions@[t.partition as int].signals@, s)
}

/// R21.3 on Task `i`: the signal that releases it and those it raises are
/// declared, and those it raises by its own Partition.
pub open spec fn task_signals_ok(im: ImageO, i: int) -> bool {
    let t = im.tasks@[i];
    &&& (signal_of(t) is Some ==> declared(im, signal_of(t).unwrap()))
    &&& forall|a: int| 0 <= a < t.raises@.len() ==> declared(im, (#[trigger] t.raises@[a])@) && raises_own(im, t, t.raises@[a]@)
}

pub open spec fn signals_ok(im: ImageO) -> bool {
    &&& forall|p: int| 0 <= p < im.partitions@.len() ==> distinct((#[trigger] im.partitions@[p]).signals@)
        && forall|a: int| 0 <= a < im.partitions@[p].signals@.len() ==> #[trigger] signal_ok(im, p, a)
    &&& forall|i: int| 0 <= i < im.tasks@.len() ==> #[trigger] task_signals_ok(im, i)
}

fn signals_accept(im: &ImageO) -> (r: bool)
    ensures r == signals_ok(*im),
{
    let mut p: usize = 0;
    while p < im.partitions.len()
        invariant
            p <= im.partitions@.len(),
            forall|x: int| 0 <= x < p ==> distinct((#[trigger] im.partitions@[x]).signals@)
                && forall|a: int| 0 <= a < im.partitions@[x].signals@.len() ==> #[trigger] signal_ok(*im, x, a),
        decreases im.partitions@.len() - p,
    {
        if !all_distinct(&im.partitions[p].signals) {
            return false;
        }
        let mut a: usize = 0;
        while a < im.partitions[p].signals.len()
            invariant
                p < im.partitions@.len(),
                a <= im.partitions@[p as int].signals@.len(),
                forall|x: int| 0 <= x < a ==> #[trigger] signal_ok(*im, p as int, x),
            decreases im.partitions@[p as int].signals@.len() - a,
        {
            if !has_one_binder(im, &im.partitions[p].signals[a]) {
                assert(!signal_ok(*im, p as int, a as int));
                return false;
            }
            let mut q: usize = 0;
            while q < p
                invariant
                    q <= p,
                    p < im.partitions@.len(),
                    a < im.partitions@[p as int].signals@.len(),
                    forall|x: int| 0 <= x < q ==> !among((#[trigger] im.partitions@[x]).signals@, im.partitions@[p as int].signals@[a as int]@),
                decreases p - q,
            {
                if str_in(&im.partitions[q].signals, &im.partitions[p].signals[a]) {
                    assert(!signal_ok(*im, p as int, a as int));
                    return false;
                }
                q += 1;
            }
            a += 1;
        }
        p += 1;
    }
    let mut i: usize = 0;
    while i < im.tasks.len()
        invariant
            i <= im.tasks@.len(),
            forall|x: int| 0 <= x < im.partitions@.len() ==> distinct((#[trigger] im.partitions@[x]).signals@)
                && forall|a: int| 0 <= a < im.partitions@[x].signals@.len() ==> #[trigger] signal_ok(*im, x, a),
            forall|x: int| 0 <= x < i ==> #[trigger] task_signals_ok(*im, x),
        decreases im.tasks@.len() - i,
    {
        let t = &im.tasks[i];
        match &t.source {
            SrcO::Signal(x) => {
                if !is_declared(im, x) {
                    assert(!task_signals_ok(*im, i as int));
                    return false;
                }
            }
            _ => {}
        }
        let mut a: usize = 0;
        while a < t.raises.len()
            invariant
                i < im.tasks@.len(),
                t == im.tasks@[i as int],
                a <= t.raises@.len(),
                forall|b: int| 0 <= b < a ==> declared(*im, (#[trigger] t.raises@[b])@) && raises_own(*im, *t, t.raises@[b]@),
            decreases t.raises@.len() - a,
        {
            if !is_declared(im, &t.raises[a]) {
                assert(!task_signals_ok(*im, i as int));
                return false;
            }
            if t.partition >= im.partitions.len() || !str_in(&im.partitions[t.partition].signals, &t.raises[a]) {
                assert(!raises_own(*im, *t, t.raises@[a as int]@));
                assert(!task_signals_ok(*im, i as int));
                return false;
            }
            a += 1;
        }
        i += 1;
    }
    true
}

} // verus!

verus! {

// ----------------------------------------------------------- partitions --

/// R15.7, R14.5: the responses are responses for their event (codes of
/// `decl::Response`: 0 END_JOB, 1 RESTART_PARTITION, 2 STOP_PARTITION,
/// 3 SAFE_STATE, 4 RECORD_ONLY, 5 RECORD_AND_CONTINUE); R15.7, R16.5,
/// HW-06: the region sizes.
pub open spec fn part_ok(p: PartO) -> bool {
    &&& p.fault <= 3
    &&& (p.overrun <= 3 || p.overrun == 5)
    &&& 1 <= p.deadline_miss <= 4
    &&& p.code > 0
    &&& p.ram > 0
    &&& 0 < p.stack <= p.ram
    &&& p.stack % 8 == 0
}

/// R18.5, R18.6: RECORD_AND_CONTINUE only at the highest
/// Criticality_Level (the least code) of the Application.
pub open spec fn continue_ok(im: ImageO, p: int) -> bool {
    im.partitions@[p].overrun == 5 ==> forall|q: int| 0 <= q < im.partitions@.len() ==> im.partitions@[p].level <= (#[trigger] im.partitions@[q]).level
}

pub open spec fn partitions_ok(im: ImageO) -> bool {
    &&& im.partitions@.len() >= 1
    &&& forall|p: int| 0 <= p < im.partitions@.len() ==> part_ok(#[trigger] im.partitions@[p]) && continue_ok(im, p)
}

fn partitions_accept(im: &ImageO) -> (r: bool)
    ensures r == partitions_ok(*im),
{
    let n = im.partitions.len();
    if n < 1 {
        return false;
    }
    let mut least: u8 = im.partitions[0].level;
    let mut q: usize = 1;
    while q < n
        invariant
            1 <= q <= n,
            n == im.partitions@.len(),
            forall|x: int| 0 <= x < q ==> least <= (#[trigger] im.partitions@[x]).level,
            exists|x: int| 0 <= x < q && (#[trigger] im.partitions@[x]).level == least,
        decreases n - q,
    {
        if im.partitions[q].level < least {
            least = im.partitions[q].level;
        }
        q += 1;
    }
    let mut p: usize = 0;
    while p < n
        invariant
            p <= n,
            n == im.partitions@.len(),
            forall|x: int| 0 <= x < n ==> least <= (#[trigger] im.partitions@[x]).level,
            exists|x: int| 0 <= x < n && (#[trigger] im.partitions@[x]).level == least,
            forall|x: int| 0 <= x < p ==> part_ok(#[trigger] im.partitions@[x]) && continue_ok(*im, x),
        decreases n - p,
    {
        let x = &im.partitions[p];
        let shape = x.fault <= 3 && (x.overrun <= 3 || x.overrun == 5) && 1 <= x.deadline_miss && x.deadline_miss <= 4 && x.code > 0 && x.ram > 0 && 0 < x.stack && x.stack <= x.ram && x.stack % 8 == 0;
        if !shape {
            return false;
        }
        if x.overrun == 5 && x.level != least {
            proof {
                let w = choose|w: int| 0 <= w < n && (#[trigger] im.partitions@[w]).level == least;
                assert(im.partitions@[w].level < im.partitions@[p as int].level);
                assert(!continue_ok(*im, p as int));
            }
            return false;
        }
        p += 1;
    }
    true
}

// --------------------------------------------------------------- levels --

/// Some Task has the Priority.
pub open spec fn used(im: ImageO, v: u8) -> bool {
    exists|i: int| 0 <= i < im.tasks@.len() && (#[trigger] im.tasks@[i]).priority == v
}

/// The number of distinct Priorities from 1 to `n` that Tasks have.
pub open spec fn used_count(im: ImageO, n: int) -> int
    decreases n,
{
    if n <= 0 {
        0
    } else {
        used_count(im, n - 1) + (if used(im, n as u8) { 1int } else { 0int })
    }
}

/// The NVIC levels the Generator uses of the Target (at most 8).
pub open spec fn nvic_levels(bits: u8) -> int {
    if bits >= 3 { 8 } else if bits == 2 { 4 } else if bits == 1 { 2 } else { 1 }
}

/// PR-33, PAR-06, R22.2: the distinct Task Priorities and the Kernel's
/// one level fit the Target's NVIC levels.
pub open spec fn levels_ok(im: ImageO) -> bool {
    used_count(im, 7) + 1 <= nvic_levels(im.target.priority_bits)
}

fn is_used(im: &ImageO, v: u8) -> (r: bool)
    ensures r == used(*im, v),
{
    let mut i: usize = 0;
    while i < im.tasks.len()
        invariant i <= im.tasks@.len(), forall|x: int| 0 <= x < i ==> (#[trigger] im.tasks@[x]).priority != v,
        decreases im.tasks@.len() - i,
    {
        if im.tasks[i].priority == v {
            return true;
        }
        i += 1;
    }
    false
}

fn levels_accept(im: &ImageO) -> (r: bool)
    ensures r == levels_ok(*im),
{
    let mut count: u8 = 0;
    let mut v: u8 = 1;
    while v <= 7
        invariant 1 <= v <= 8, count as int == used_count(*im, v as int - 1), count < v,
        decreases 8 - v,
    {
        if is_used(im, v) {
            count += 1;
        }
        v += 1;
    }
    let bits = im.target.priority_bits;
    let levels: u8 = if bits >= 3 { 8 } else if bits == 2 { 4 } else if bits == 1 { 2 } else { 1 };
    count + 1 <= levels
}

// --------------------------------------------------------------- counts --

/// R21.3, PR-14 (1 to 255 Tasks, at most 8 Endpoints), R9.5 and R22.6
/// (the operating duration), R14.6 (the log capacity).
pub open spec fn counts_ok(im: ImageO) -> bool {
    &&& 1 <= im.tasks@.len() <= 255
    &&& im.endpoints@.len() <= 8
    &&& 1 <= im.duration < 0x4000_0000_0000_0000
    &&& 1 <= im.log_capacity < 0x4000_0000
}

fn counts_accept(im: &ImageO) -> (r: bool)
    ensures r == counts_ok(*im),
{
    1 <= im.tasks.len() && im.tasks.len() <= 255 && im.endpoints.len() <= 8 && 1 <= im.duration && im.duration < 0x4000_0000_0000_0000 && 1 <= im.log_capacity && im.log_capacity < 0x4000_0000
}

// ------------------------------------------------------------ endpoints --

/// R38.1, PR-14 on one Endpoint.
pub open spec fn ep_ok(e: EpO) -> bool {
    &&& 1 <= e.capacity <= 255
    &&& 4 <= e.payload <= 65532
    &&& e.payload % 4 == 0
    &&& e.role_names@.len() <= 4
    &&& e.role_tasks@.len() == e.role_names@.len()
    &&& e.ops@.len() == e.role_names@.len()
    &&& e.after@.len() == e.role_names@.len()
    &&& distinct(e.role_names@)
    &&& distinct_ix(e.role_tasks@)
    &&& forall|r: int| 0 <= r < e.ops@.len() ==> 1 <= #[trigger] e.ops@[r] <= 255
}

/// The Kernel storage of an Endpoint: one channel per ordered pair of
/// roles, each of `capacity` messages of `payload` bytes.
pub open spec fn ep_storage(e: EpO) -> int {
    e.role_names@.len() * e.role_names@.len() * e.capacity as int * e.payload as int
}

pub open spec fn storage(im: ImageO, n: int) -> int
    decreases n,
{
    if n <= 0 {
        0
    } else {
        storage(im, n - 1) + ep_storage(im.endpoints@[n - 1])
    }
}

pub open spec fn endpoints_ok(im: ImageO) -> bool {
    &&& forall|e: int| 0 <= e < im.endpoints@.len() ==> ep_ok(#[trigger] im.endpoints@[e])
    &&& storage(im, im.endpoints@.len() as int) <= 8192
}

fn ep_accept(e: &EpO) -> (r: bool)
    ensures r == ep_ok(*e),
{
    let n = e.role_names.len();
    if !(1 <= e.capacity && e.capacity <= 255 && 4 <= e.payload && e.payload <= 65532 && e.payload % 4 == 0 && n <= 4 && e.role_tasks.len() == n && e.ops.len() == n && e.after.len() == n) {
        return false;
    }
    if !all_distinct(&e.role_names) || !all_distinct_ix(&e.role_tasks) {
        return false;
    }
    let mut r: usize = 0;
    while r < n
        invariant r <= n, n == e.ops@.len(), forall|x: int| 0 <= x < r ==> 1 <= #[trigger] e.ops@[x] <= 255,
        decreases n - r,
    {
        if e.ops[r] < 1 || e.ops[r] > 255 {
            return false;
        }
        r += 1;
    }
    true
}

proof fn lemma_storage_grows(im: ImageO, m: int, n: int)
    requires 0 <= m <= n,
    ensures storage(im, m) <= storage(im, n),
    decreases n - m,
{
    if m < n {
        lemma_storage_grows(im, m, n - 1);
        let e = im.endpoints@[n - 1];
        assert(ep_storage(e) >= 0) by (nonlinear_arith)
            requires e.role_names@.len() >= 0, e.capacity >= 0, e.payload >= 0, ep_storage(e) == e.role_names@.len() * e.role_names@.len() * e.capacity as int * e.payload as int;
    }
}

fn endpoints_accept(im: &ImageO) -> (r: bool)
    ensures r == endpoints_ok(*im),
{
    let n = im.endpoints.len();
    let mut acc: u64 = 0;
    let mut i: usize = 0;
    while i < n
        invariant
            i <= n,
            n == im.endpoints@.len(),
            forall|x: int| 0 <= x < i ==> ep_ok(#[trigger] im.endpoints@[x]),
            acc as int == storage(*im, i as int),
            acc <= 8192,
        decreases n - i,
    {
        let e = &im.endpoints[i];
        if !ep_accept(e) {
            return false;
        }
        let roles = e.role_names.len() as u64;
        assert(roles * roles * (e.capacity as u64) * (e.payload as u64) <= 16 * 255 * 65532 && roles * roles <= 16 && roles * roles * (e.capacity as u64) <= 16 * 255) by (nonlinear_arith)
            requires roles <= 4, e.capacity <= 255, e.payload <= 65532;
        let s: u64 = roles * roles * (e.capacity as u64) * (e.payload as u64);
        assert(s as int == ep_storage(*e));
        if acc + s > 8192 {
            proof {
                lemma_storage_grows(*im, i as int + 1, n as int);
            }
            return false;
        }
        acc = acc + s;
        i += 1;
    }
    true
}

// --------------------------------------------------------------- gating --

/// `x` is the first Endpoint of the name.
pub open spec fn ep_named(im: ImageO, name: Seq<char>, x: int) -> bool {
    &&& 0 <= x < im.endpoints@.len()
    &&& im.endpoints@[x].name@ == name
    &&& forall|q: int| 0 <= q < x ==> (#[trigger] im.endpoints@[q]).name@ != name
}

pub fn ep_lookup(im: &ImageO, name: &String) -> (r: Option<usize>)
    ensures
        match r {
            Some(x) => ep_named(*im, name@, x as int),
            None => forall|q: int| 0 <= q < im.endpoints@.len() ==> (#[trigger] im.endpoints@[q]).name@ != name@,
        },
{
    let mut i: usize = 0;
    while i < im.endpoints.len()
        invariant i <= im.endpoints@.len(), forall|q: int| 0 <= q < i ==> (#[trigger] im.endpoints@[q]).name@ != name@,
        decreases im.endpoints@.len() - i,
    {
        if im.endpoints[i].name == *name {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Endpoint `x` gates Endpoint `e` through the name: it is the Endpoint of
/// that name, Protocol-governed, and not `e` itself.
pub open spec fn gates_by(im: ImageO, x: int, e: int, name: Seq<char>) -> bool {
    ep_named(im, name, x) && im.endpoints@[x].protocol && x != e
}

/// The name, if it names a gate of `e`, names one of lower rank.
pub open spec fn edge_rises(im: ImageO, e: int, name: Seq<char>) -> bool {
    forall|x: int| #[trigger] gates_by(im, x, e, name) ==> im.endpoints@[x].gating_rank < im.endpoints@[e].gating_rank
}

/// The Endpoint whose arrival releases the Task.
pub open spec fn released_by(t: TaskO) -> Option<Seq<char>> {
    match t.source {
        SrcO::Endpoint(n) => Some(n@),
        _ => None,
    }
}

/// R41.3, A-P8 on Endpoint `e`: nothing gates a plain Endpoint; for a
/// Protocol-governed one, the rank rises along each `after` of its roles
/// and from the Endpoint that releases a Task with a role of it.
pub open spec fn gating_ep_ok(im: ImageO, e: int) -> bool {
    let ep = im.endpoints@[e];
    &&& !ep.protocol ==> forall|r: int| 0 <= r < ep.after@.len() ==> (#[trigger] ep.after@[r])@.len() == 0
    &&& ep.protocol ==> forall|r: int, a: int| 0 <= r < ep.after@.len() && 0 <= a < ep.after@[r]@.len() ==> edge_rises(im, e, (#[trigger] ep.after@[r]@[a])@)
    &&& ep.protocol ==> forall|r: int| 0 <= r < ep.role_tasks@.len() && (#[trigger] ep.role_tasks@[r]) < im.tasks@.len() && released_by(im.tasks@[ep.role_tasks@[r] as int]) is Some
            ==> edge_rises(im, e, released_by(im.tasks@[ep.role_tasks@[r] as int]).unwrap())
}

pub open spec fn gating_ok(im: ImageO) -> bool {
    forall|e: int| 0 <= e < im.endpoints@.len() ==> #[trigger] gating_ep_ok(im, e)
}

fn edge_accept(im: &ImageO, e: usize, name: &String) -> (r: bool)
    requires e < im.endpoints@.len(),
    ensures r == edge_rises(*im, e as int, name@),
{
    match ep_lookup(im, name) {
        Some(x) => {
            proof {
                assert forall|x2: int| ep_named(*im, name@, x2) implies x2 == x by {}
            }
            let r = !(im.endpoints[x].protocol && x != e) || im.endpoints[x].gating_rank < im.endpoints[e].gating_rank;
            proof {
                if !r {
                    assert(gates_by(*im, x as int, e as int, name@));
                }
            }
            r
        }
        None => true,
    }
}

fn gating_accept(im: &ImageO) -> (ok: bool)
    ensures ok == gating_ok(*im),
{
    let mut e: usize = 0;
    while e < im.endpoints.len()
        invariant e <= im.endpoints@.len(), forall|x: int| 0 <= x < e ==> #[trigger] gating_ep_ok(*im, x),
        decreases im.endpoints@.len() - e,
    {
        let ep = &im.endpoints[e];
        let mut r: usize = 0;
        while r < ep.after.len()
            invariant
                e < im.endpoints@.len(),
                ep == im.endpoints@[e as int],
                r <= ep.after@.len(),
                !ep.protocol ==> forall|x: int| 0 <= x < r ==> (#[trigger] ep.after@[x])@.len() == 0,
                ep.protocol ==> forall|x: int, a: int| 0 <= x < r && 0 <= a < ep.after@[x]@.len() ==> edge_rises(*im, e as int, (#[trigger] ep.after@[x]@[a])@),
            decreases ep.after@.len() - r,
        {
            if !ep.protocol {
                if ep.after[r].len() != 0 {
                    assert(!gating_ep_ok(*im, e as int));
                    return false;
                }
            } else {
                let mut a: usize = 0;
                while a < ep.after[r].len()
                    invariant
                        e < im.endpoints@.len(),
                        ep == im.endpoints@[e as int],
                        ep.protocol,
                        r < ep.after@.len(),
                        a <= ep.after@[r as int]@.len(),
                        forall|b: int| 0 <= b < a ==> edge_rises(*im, e as int, (#[trigger] ep.after@[r as int]@[b])@),
                    decreases ep.after@[r as int]@.len() - a,
                {
                    if !edge_accept(im, e, &ep.after[r][a]) {
                        assert(!gating_ep_ok(*im, e as int));
                        return false;
                    }
                    a += 1;
                }
            }
            r += 1;
        }
        if ep.protocol {
            let mut r: usize = 0;
            while r < ep.role_tasks.len()
                invariant
                    e < im.endpoints@.len(),
                    ep == im.endpoints@[e as int],
                    ep.protocol,
                    r <= ep.role_tasks@.len(),
                    forall|x: int| 0 <= x < r && (#[trigger] ep.role_tasks@[x]) < im.tasks@.len() && released_by(im.tasks@[ep.role_tasks@[x] as int]) is Some
                        ==> edge_rises(*im, e as int, released_by(im.tasks@[ep.role_tasks@[x] as int]).unwrap()),
                decreases ep.role_tasks@.len() - r,
            {
                let t = ep.role_tasks[r];
                if t < im.tasks.len() {
                    match &im.tasks[t].source {
                        SrcO::Endpoint(n) => {
                            if !edge_accept(im, e, n) {
                                assert(!gating_ep_ok(*im, e as int));
                                return false;
                            }
                        }
                        _ => {}
                    }
                }
                r += 1;
            }
        }
        e += 1;
    }
    true
}

/// Endpoint `x` gates Endpoint `e` (R41.3, A-P8): a role of `e` names it
/// in its `after`, or its arrival releases a Task with a role of `e`.
pub open spec fn gates(im: ImageO, x: int, e: int) -> bool {
    let ep = im.endpoints@[e];
    &&& 0 <= e < im.endpoints@.len()
    &&& ep.protocol
    &&& ({
        ||| exists|r: int, a: int| 0 <= r < ep.after@.len() && 0 <= a < ep.after@[r]@.len() && gates_by(im, x, e, (#[trigger] ep.after@[r]@[a])@)
        ||| exists|r: int| 0 <= r < ep.role_tasks@.len() && (#[trigger] ep.role_tasks@[r]) < im.tasks@.len() && released_by(im.tasks@[ep.role_tasks@[r] as int]) is Some
                && gates_by(im, x, e, released_by(im.tasks@[ep.role_tasks@[r] as int]).unwrap())
    })
}

/// The ranks rise along every gating edge.
pub proof fn lemma_gating_rises(im: ImageO, x: int, e: int)
    requires gating_ok(im), gates(im, x, e),
    ensures im.endpoints@[x].gating_rank < im.endpoints@[e].gating_rank,
{
    assert(gating_ep_ok(im, e));
}

/// `xs` is a path of the gating relation.
pub open spec fn gating_path(im: ImageO, xs: Seq<int>) -> bool {
    forall|k: int| 0 <= k < xs.len() - 1 ==> #[trigger] gates(im, xs[k], xs[k + 1])
}

/// **The gating relation has no cycle** (R41.3, A-P8): along a path of one
/// edge or more the rank rises, so the path does not return to its start.
pub proof fn lemma_no_gating_cycle(im: ImageO, xs: Seq<int>)
    requires gating_ok(im), gating_path(im, xs), xs.len() >= 2,
    ensures im.endpoints@[xs[0]].gating_rank < im.endpoints@[xs.last()].gating_rank, xs[0] != xs.last(),
    decreases xs.len(),
{
    let n = xs.len() as int;
    assert(gates(im, xs[n - 2], xs[n - 2 + 1]));
    lemma_gating_rises(im, xs[n - 2], xs[n - 1]);
    if n > 2 {
        let ys = xs.drop_last();
        assert forall|k: int| 0 <= k < ys.len() - 1 implies #[trigger] gates(im, ys[k], ys[k + 1]) by {
            assert(gates(im, xs[k], xs[k + 1]));
        }
        lemma_no_gating_cycle(im, ys);
    }
}

// --------------------------------------------------------------- chains --

/// Role `x` of the Endpoint is Task `a`'s, role `y` is Task `b`'s, and a
/// message travels from `x` to `y`.
pub open spec fn flow(e: EpO, x: int, y: int, a: usize, b: usize) -> bool {
    &&& 0 <= x < e.role_tasks@.len()
    &&& 0 <= y < e.role_tasks@.len()
    &&& e.role_tasks@[x] == a
    &&& e.role_tasks@[y] == b
    &&& x < e.carries@.len()
    &&& y < e.carries@[x]@.len()
    &&& e.carries@[x]@[y]
}

/// The Endpoint carries a message from Task `a` to Task `b`.
pub open spec fn flows(e: EpO, a: usize, b: usize) -> bool {
    exists|x: int, y: int| #[trigger] flow(e, x, y, a, b)
}

fn flows_x(e: &EpO, a: usize, b: usize) -> (r: bool)
    ensures r == flows(*e, a, b),
{
    let n = e.role_tasks.len();
    let mut x: usize = 0;
    while x < n
        invariant
            x <= n,
            n == e.role_tasks@.len(),
            forall|p: int, q: int| 0 <= p < x ==> !#[trigger] flow(*e, p, q, a, b),
        decreases n - x,
    {
        if e.role_tasks[x] == a && x < e.carries.len() {
            let mut y: usize = 0;
            while y < n
                invariant
                    y <= n,
                    x < n,
                    n == e.role_tasks@.len(),
                    x < e.carries@.len(),
                    e.role_tasks@[x as int] == a,
                    forall|q: int| 0 <= q < y ==> !#[trigger] flow(*e, x as int, q, a, b),
                decreases n - y,
            {
                if e.role_tasks[y] == b && y < e.carries[x].len() && e.carries[x][y] {
                    assert(flow(*e, x as int, y as int, a, b));
                    return true;
                }
                y += 1;
            }
        }
        x += 1;
    }
    false
}

/// R41.4 on hop `h` of a chain: an Endpoint with a role of each of the
/// hop's two Tasks, which carries a message from the first to the second
/// (2026-12-05); a Sporadic_Task at its end is released by that Endpoint
/// and does not discard.
pub open spec fn hop_ok(im: ImageO, c: ChainO, h: int) -> bool {
    let e = c.endpoints@[h];
    let a = c.tasks@[h];
    let b = c.tasks@[h + 1];
    &&& e < im.endpoints@.len()
    &&& a < im.tasks@.len()
    &&& b < im.tasks@.len()
    &&& im.endpoints@[e as int].role_tasks@.contains(a)
    &&& im.endpoints@[e as int].role_tasks@.contains(b)
    &&& flows(im.endpoints@[e as int], a, b)
    &&& im.tasks@[b as int].sporadic ==> released_by(im.tasks@[b as int]) == Some(im.endpoints@[e as int].name@) && !im.tasks@[b as int].discard
}

pub open spec fn chain_ok(im: ImageO, c: ChainO) -> bool {
    &&& c.tasks@.len() >= 2
    &&& c.endpoints@.len() == c.tasks@.len() - 1
    &&& forall|h: int| 0 <= h < c.endpoints@.len() ==> #[trigger] hop_ok(im, c, h)
}

pub open spec fn chains_ok(im: ImageO) -> bool {
    forall|c: int| 0 <= c < im.chains@.len() ==> chain_ok(im, #[trigger] im.chains@[c])
}

fn chain_accept(im: &ImageO, c: &ChainO) -> (r: bool)
    ensures r == chain_ok(*im, *c),
{
    if c.tasks.len() < 2 || c.endpoints.len() != c.tasks.len() - 1 {
        return false;
    }
    let mut h: usize = 0;
    while h < c.endpoints.len()
        invariant h <= c.endpoints@.len(), c.endpoints@.len() == c.tasks@.len() - 1, forall|x: int| 0 <= x < h ==> #[trigger] hop_ok(*im, *c, x),
        decreases c.endpoints@.len() - h,
    {
        let e = c.endpoints[h];
        let a = c.tasks[h];
        let b = c.tasks[h + 1];
        if e >= im.endpoints.len() || a >= im.tasks.len() || b >= im.tasks.len() {
            assert(!hop_ok(*im, *c, h as int));
            return false;
        }
        if !usize_in(&im.endpoints[e].role_tasks, a) || !usize_in(&im.endpoints[e].role_tasks, b) {
            assert(!hop_ok(*im, *c, h as int));
            return false;
        }
        if !flows_x(&im.endpoints[e], a, b) {
            assert(!hop_ok(*im, *c, h as int));
            return false;
        }
        if im.tasks[b].sporadic {
            let by = match &im.tasks[b].source {
                SrcO::Endpoint(n) => *n == im.endpoints[e].name,
                _ => false,
            };
            if !by || im.tasks[b].discard {
                assert(!hop_ok(*im, *c, h as int));
                return false;
            }
        }
        h += 1;
    }
    true
}

fn chains_accept(im: &ImageO) -> (r: bool)
    ensures r == chains_ok(*im),
{
    let mut c: usize = 0;
    while c < im.chains.len()
        invariant c <= im.chains@.len(), forall|x: int| 0 <= x < c ==> chain_ok(*im, #[trigger] im.chains@[x]),
        decreases im.chains@.len() - c,
    {
        if !chain_accept(im, &im.chains[c]) {
            return false;
        }
        c += 1;
    }
    true
}

// ------------------------------------------------------------- contexts --

/// A Resource Task `i` lists has the name.
pub open spec fn lists_resource(im: ImageO, i: int, s: Seq<char>) -> bool {
    exists|a: int| 0 <= a < im.tasks@[i].resources@.len() && (#[trigger] im.tasks@[i].resources@[a]) < im.resources@.len()
        && im.resources@[im.tasks@[i].resources@[a] as int].name@ == s
}

fn lists_resource_x(im: &ImageO, i: usize, s: &String) -> (r: bool)
    requires i < im.tasks@.len(),
    ensures r == lists_resource(*im, i as int, s@),
{
    let t = &im.tasks[i];
    let mut a: usize = 0;
    while a < t.resources.len()
        invariant
            i < im.tasks@.len(),
            t == im.tasks@[i as int],
            a <= t.resources@.len(),
            forall|b: int| 0 <= b < a ==> !((#[trigger] t.resources@[b]) < im.resources@.len() && im.resources@[t.resources@[b] as int].name@ == s@),
        decreases t.resources@.len() - a,
    {
        let r = t.resources[a];
        if r < im.resources.len() && im.resources[r].name == *s {
            return true;
        }
        a += 1;
    }
    false
}

/// The name is a field of Task `i`'s Context already: a Resource it lists
/// or a Release_Signal it raises.
pub open spec fn field_name(im: ImageO, i: int, s: Seq<char>) -> bool {
    lists_resource(im, i, s) || among(im.tasks@[i].raises@, s)
}

/// PR-25, PR-28, R21.3 on Task `i`'s state.
pub open spec fn context_ok(im: ImageO, i: int) -> bool {
    &&& distinct(im.tasks@[i].states@)
    &&& forall|a: int| 0 <= a < im.tasks@[i].states@.len() ==> !field_name(im, i, (#[trigger] im.tasks@[i].states@[a])@)
    // The audit of 2026-12-05 (finding 49): no Release_Signal the Task
    // raises has the name of a Resource it lists (two fields of one name).
    &&& forall|a: int| 0 <= a < im.tasks@[i].raises@.len() ==> !lists_resource(im, i, (#[trigger] im.tasks@[i].raises@[a])@)
}

/// R21.3 on Endpoint `e`: its name is no field of the Context of a Task
/// with a role of it.
pub open spec fn ep_context_ok(im: ImageO, e: int) -> bool {
    let ep = im.endpoints@[e];
    forall|r: int| 0 <= r < ep.role_tasks@.len() && (#[trigger] ep.role_tasks@[r]) < im.tasks@.len()
        ==> !field_name(im, ep.role_tasks@[r] as int, ep.name@) && !among(im.tasks@[ep.role_tasks@[r] as int].states@, ep.name@)
}

pub open spec fn contexts_ok(im: ImageO) -> bool {
    &&& forall|i: int| 0 <= i < im.tasks@.len() ==> #[trigger] context_ok(im, i)
    &&& forall|e: int| 0 <= e < im.endpoints@.len() ==> #[trigger] ep_context_ok(im, e)
}

fn contexts_accept(im: &ImageO) -> (ok: bool)
    ensures ok == contexts_ok(*im),
{
    let mut i: usize = 0;
    while i < im.tasks.len()
        invariant i <= im.tasks@.len(), forall|x: int| 0 <= x < i ==> #[trigger] context_ok(*im, x),
        decreases im.tasks@.len() - i,
    {
        let t = &im.tasks[i];
        if !all_distinct(&t.states) {
            assert(!context_ok(*im, i as int));
            return false;
        }
        let mut a: usize = 0;
        while a < t.states.len()
            invariant
                i < im.tasks@.len(),
                t == im.tasks@[i as int],
                a <= t.states@.len(),
                forall|b: int| 0 <= b < a ==> !field_name(*im, i as int, (#[trigger] t.states@[b])@),
            decreases t.states@.len() - a,
        {
            if lists_resource_x(im, i, &t.states[a]) || str_in(&t.raises, &t.states[a]) {
                assert(!context_ok(*im, i as int));
                return false;
            }
            a += 1;
        }
        let mut g: usize = 0;
        while g < t.raises.len()
            invariant
                i < im.tasks@.len(),
                t == im.tasks@[i as int],
                g <= t.raises@.len(),
                forall|b: int| 0 <= b < g ==> !lists_resource(*im, i as int, (#[trigger] t.raises@[b])@),
            decreases t.raises@.len() - g,
        {
            if lists_resource_x(im, i, &t.raises[g]) {
                assert(!context_ok(*im, i as int));
                return false;
            }
            g += 1;
        }
        i += 1;
    }
    let mut e: usize = 0;
    while e < im.endpoints.len()
        invariant
            e <= im.endpoints@.len(),
            forall|x: int| 0 <= x < im.tasks@.len() ==> #[trigger] context_ok(*im, x),
            forall|x: int| 0 <= x < e ==> #[trigger] ep_context_ok(*im, x),
        decreases im.endpoints@.len() - e,
    {
        let ep = &im.endpoints[e];
        let mut r: usize = 0;
        while r < ep.role_tasks.len()
            invariant
                e < im.endpoints@.len(),
                ep == im.endpoints@[e as int],
                r <= ep.role_tasks@.len(),
                forall|x: int| 0 <= x < r && (#[trigger] ep.role_tasks@[x]) < im.tasks@.len()
                    ==> !field_name(*im, ep.role_tasks@[x] as int, ep.name@) && !among(im.tasks@[ep.role_tasks@[x] as int].states@, ep.name@),
            decreases ep.role_tasks@.len() - r,
        {
            let t = ep.role_tasks[r];
            if t < im.tasks.len() {
                if lists_resource_x(im, t, &ep.name) || str_in(&im.tasks[t].raises, &ep.name) || str_in(&im.tasks[t].states, &ep.name) {
                    assert(!ep_context_ok(*im, e as int));
                    return false;
                }
            }
            r += 1;
        }
        e += 1;
    }
    true
}

// ----------------------------------------------- validation functions --

/// `f` is the Endpoint's first role of the name.
pub open spec fn role_named(e: EpO, name: Seq<char>, f: int) -> bool {
    &&& 0 <= f < e.role_names@.len()
    &&& e.role_names@[f]@ == name
    &&& forall|q: int| 0 <= q < f ==> (#[trigger] e.role_names@[q])@ != name
}

fn role_lookup(e: &EpO, name: &String) -> (r: Option<usize>)
    ensures
        match r {
            Some(f) => role_named(*e, name@, f as int),
            None => forall|q: int| 0 <= q < e.role_names@.len() ==> (#[trigger] e.role_names@[q])@ != name@,
        },
{
    let mut i: usize = 0;
    while i < e.role_names.len()
        invariant i <= e.role_names@.len(), forall|q: int| 0 <= q < i ==> (#[trigger] e.role_names@[q])@ != name@,
        decreases e.role_names@.len() - i,
    {
        if e.role_names[i] == *name {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Every role of the Endpoint is bound to a Task of a Partition, and the
/// per-role lists have one entry per role.
pub open spec fn roles_placed(im: ImageO, e: EpO) -> bool {
    &&& e.role_tasks@.len() == e.role_names@.len()
    &&& e.validators@.len() == e.role_names@.len()
    &&& e.received@.len() == e.role_names@.len()
    &&& forall|r: int| 0 <= r < e.role_tasks@.len() ==> (#[trigger] e.role_tasks@[r]) < im.tasks@.len() && im.tasks@[e.role_tasks@[r] as int].partition < im.partitions@.len()
}

/// Role `f` is of another Partition than role `r`, of lower
/// Criticality_Level (`accept_v::upward`).
pub open spec fn upward(im: ImageO, e: EpO, r: int, f: int) -> bool {
    let a = im.tasks@[e.role_tasks@[r] as int].partition;
    let b = im.tasks@[e.role_tasks@[f] as int].partition;
    a != b && im.partitions@[a as int].level < im.partitions@[b as int].level
}

/// What role `r` receives as entry `k` comes from a role of another
/// Partition of lower Criticality_Level.
pub open spec fn recv_up(im: ImageO, e: EpO, r: int, k: int) -> bool {
    exists|f: int| #[trigger] role_named(e, e.received@[r]@[k].from@, f) && upward(im, e, r, f)
}

/// The sender of entry `k` is a role of the Endpoint.
pub open spec fn recv_known(e: EpO, r: int, k: int) -> bool {
    exists|f: int| #[trigger] role_named(e, e.received@[r]@[k].from@, f)
}

/// Validation function `v` of role `r` is for the label.
pub open spec fn validator_for(e: EpO, r: int, v: int, label: Seq<char>) -> bool {
    0 <= v < e.validators@[r]@.len() && e.validators@[r]@[v] is Some && e.validators@[r]@[v].unwrap()@ == label
}

/// Role `r` declares a validation function for the label.
pub open spec fn validated(e: EpO, r: int, label: Seq<char>) -> bool {
    exists|v: int| #[trigger] validator_for(e, r, v, label)
}

/// Entry `k` of what role `r` receives has the label.
pub open spec fn recv_of(e: EpO, r: int, k: int, label: Seq<char>) -> bool {
    0 <= k < e.received@[r]@.len() && e.received@[r]@[k].label@ == label
}

/// R42.4 on validation function `v` of role `r` of a Protocol-governed
/// Endpoint: it names a label, no earlier function of the role names the
/// same, the role receives the label with a payload, and each role it
/// receives it from is of another Partition of lower Criticality_Level.
pub open spec fn validator_ok(im: ImageO, e: EpO, r: int, v: int) -> bool {
    let x = e.validators@[r]@[v];
    &&& x is Some
    &&& forall|w: int| 0 <= w < v ==> !#[trigger] validator_for(e, r, w, x.unwrap()@)
    &&& exists|k: int| #[trigger] recv_of(e, r, k, x.unwrap()@)
    &&& forall|k: int| #[trigger] recv_of(e, r, k, x.unwrap()@) && recv_known(e, r, k) ==> recv_up(im, e, r, k)
}

/// R42.4 on the Protocol form, role `r`: every label it receives with a
/// payload from a role of another Partition of lower Criticality_Level has
/// a validation function, and every function it declares is in order.
pub open spec fn role_validates(im: ImageO, e: EpO, r: int) -> bool {
    &&& forall|k: int| 0 <= k < e.received@[r]@.len() && #[trigger] recv_up(im, e, r, k) ==> validated(e, r, e.received@[r]@[k].label@)
    &&& forall|v: int| 0 <= v < e.validators@[r]@.len() ==> #[trigger] validator_ok(im, e, r, v)
}

/// The plain form, role `r`: at most one validation function, on the
/// payload (which roles need one is `accept_v::edge_ok`).
pub open spec fn role_plain(e: EpO, r: int) -> bool {
    e.validators@[r]@.len() <= 1 && forall|v: int| 0 <= v < e.validators@[r]@.len() ==> (#[trigger] e.validators@[r]@[v]) is None
}

/// Role `r`'s validation functions, by the Endpoint's form.
pub open spec fn role_form_ok(im: ImageO, e: EpO, r: int) -> bool {
    if e.protocol { role_validates(im, e, r) } else { role_plain(e, r) }
}

pub open spec fn ep_validates(im: ImageO, e: EpO) -> bool {
    &&& roles_placed(im, e)
    &&& forall|r: int| 0 <= r < e.role_names@.len() ==> #[trigger] role_form_ok(im, e, r)
}

/// R42.4 beyond `accept_v::accepted`: the validation functions of every
/// role, label by label.
pub open spec fn validators_ok(im: ImageO) -> bool {
    forall|e: int| 0 <= e < im.endpoints@.len() ==> ep_validates(im, #[trigger] im.endpoints@[e])
}

fn recv_up_x(im: &ImageO, e: &EpO, r: usize, k: usize) -> (res: (bool, bool))
    requires roles_placed(*im, *e), r < e.role_names@.len(), k < e.received@[r as int]@.len(),
    ensures res.0 == recv_known(*e, r as int, k as int), res.1 == recv_up(*im, *e, r as int, k as int),
{
    match role_lookup(e, &e.received[r][k].from) {
        Some(f) => {
            proof {
                assert forall|f2: int| role_named(*e, e.received@[r as int]@[k as int].from@, f2) implies f2 == f by {}
            }
            let a = im.tasks[e.role_tasks[r]].partition;
            let b = im.tasks[e.role_tasks[f]].partition;
            (true, a != b && im.partitions[a].level < im.partitions[b].level)
        }
        None => (false, false),
    }
}

fn validated_x(e: &EpO, r: usize, label: &String, below: usize) -> (res: bool)
    requires r < e.validators@.len(), below <= e.validators@[r as int]@.len(),
    ensures res == (exists|v: int| 0 <= v < below && #[trigger] validator_for(*e, r as int, v, label@)),
{
    let mut v: usize = 0;
    while v < below
        invariant
            v <= below,
            r < e.validators@.len(),
            below <= e.validators@[r as int]@.len(),
            forall|w: int| 0 <= w < v ==> !#[trigger] validator_for(*e, r as int, w, label@),
        decreases below - v,
    {
        match &e.validators[r][v] {
            Some(x) => {
                if *x == *label {
                    assert(validator_for(*e, r as int, v as int, label@));
                    return true;
                }
            }
            None => {}
        }
        v += 1;
    }
    false
}

fn validator_accept(im: &ImageO, e: &EpO, r: usize, v: usize) -> (res: bool)
    requires roles_placed(*im, *e), r < e.role_names@.len(), v < e.validators@[r as int]@.len(),
    ensures res == validator_ok(*im, *e, r as int, v as int),
{
    let label = match &e.validators[r][v] {
        Some(x) => x,
        None => return false,
    };
    if validated_x(e, r, label, v) {
        return false;
    }
    let mut seen = false;
    let mut k: usize = 0;
    while k < e.received[r].len()
        invariant
            roles_placed(*im, *e),
            r < e.role_names@.len(),
            k <= e.received@[r as int]@.len(),
            v < e.validators@[r as int]@.len(),
            e.validators@[r as int]@[v as int] is Some,
            label@ == e.validators@[r as int]@[v as int].unwrap()@,
            seen == (exists|j: int| 0 <= j < k && #[trigger] recv_of(*e, r as int, j, label@)),
            forall|j: int| 0 <= j < k && #[trigger] recv_of(*e, r as int, j, label@) && recv_known(*e, r as int, j) ==> recv_up(*im, *e, r as int, j),
        decreases e.received@[r as int]@.len() - k,
    {
        if e.received[r][k].label == *label {
            assert(recv_of(*e, r as int, k as int, label@));
            seen = true;
            let (known, up) = recv_up_x(im, e, r, k);
            if known && !up {
                assert(recv_of(*e, r as int, k as int, label@) && recv_known(*e, r as int, k as int) && !recv_up(*im, *e, r as int, k as int));
                return false;
            }
        }
        k += 1;
    }
    proof {
        if seen {
            let j = choose|j: int| 0 <= j < k && #[trigger] recv_of(*e, r as int, j, label@);
            assert(recv_of(*e, r as int, j, label@));
        }
    }
    seen
}

fn role_validates_x(im: &ImageO, e: &EpO, r: usize) -> (res: bool)
    requires roles_placed(*im, *e), r < e.role_names@.len(),
    ensures res == role_validates(*im, *e, r as int),
{
    let nv = e.validators[r].len();
    let mut k: usize = 0;
    while k < e.received[r].len()
        invariant
            roles_placed(*im, *e),
            r < e.role_names@.len(),
            nv == e.validators@[r as int]@.len(),
            k <= e.received@[r as int]@.len(),
            forall|j: int| 0 <= j < k && #[trigger] recv_up(*im, *e, r as int, j) ==> validated(*e, r as int, e.received@[r as int]@[j].label@),
        decreases e.received@[r as int]@.len() - k,
    {
        let (_, up) = recv_up_x(im, e, r, k);
        if up && !validated_x(e, r, &e.received[r][k].label, nv) {
            proof {
                assert forall|v: int| !#[trigger] validator_for(*e, r as int, v, e.received@[r as int]@[k as int].label@) by {}
            }
            return false;
        }
        k += 1;
    }
    let mut v: usize = 0;
    while v < nv
        invariant
            roles_placed(*im, *e),
            r < e.role_names@.len(),
            nv == e.validators@[r as int]@.len(),
            v <= nv,
            forall|j: int| 0 <= j < e.received@[r as int]@.len() && #[trigger] recv_up(*im, *e, r as int, j) ==> validated(*e, r as int, e.received@[r as int]@[j].label@),
            forall|w: int| 0 <= w < v ==> #[trigger] validator_ok(*im, *e, r as int, w),
        decreases nv - v,
    {
        if !validator_accept(im, e, r, v) {
            return false;
        }
        v += 1;
    }
    true
}

fn ep_validates_x(im: &ImageO, e: &EpO) -> (res: bool)
    ensures res == ep_validates(*im, *e),
{
    let n = e.role_names.len();
    if e.role_tasks.len() != n || e.validators.len() != n || e.received.len() != n {
        return false;
    }
    let mut r: usize = 0;
    while r < n
        invariant
            r <= n,
            n == e.role_names@.len(),
            e.role_tasks@.len() == n,
            forall|x: int| 0 <= x < r ==> (#[trigger] e.role_tasks@[x]) < im.tasks@.len() && im.tasks@[e.role_tasks@[x] as int].partition < im.partitions@.len(),
        decreases n - r,
    {
        let t = e.role_tasks[r];
        if t >= im.tasks.len() || im.tasks[t].partition >= im.partitions.len() {
            return false;
        }
        r += 1;
    }
    assert(roles_placed(*im, *e));
    let mut r: usize = 0;
    while r < n
        invariant
            r <= n,
            n == e.role_names@.len(),
            roles_placed(*im, *e),
            forall|x: int| 0 <= x < r ==> #[trigger] role_form_ok(*im, *e, x),
        decreases n - r,
    {
        if e.protocol {
            if !role_validates_x(im, e, r) {
                assert(!role_form_ok(*im, *e, r as int));
                return false;
            }
        } else {
            if e.validators[r].len() > 1 {
                assert(!role_plain(*e, r as int));
                assert(!role_form_ok(*im, *e, r as int));
                return false;
            }
            if e.validators[r].len() == 1 && e.validators[r][0].is_some() {
                assert(!role_plain(*e, r as int));
                assert(!role_form_ok(*im, *e, r as int));
                return false;
            }
        }
        r += 1;
    }
    true
}

fn validators_accept(im: &ImageO) -> (r: bool)
    ensures r == validators_ok(*im),
{
    let mut e: usize = 0;
    while e < im.endpoints.len()
        invariant e <= im.endpoints@.len(), forall|x: int| 0 <= x < e ==> ep_validates(*im, #[trigger] im.endpoints@[x]),
        decreases im.endpoints@.len() - e,
    {
        if !ep_validates_x(im, &im.endpoints[e]) {
            return false;
        }
        e += 1;
    }
    true
}

// ---------------------------------------------------------------- times --

/// R22.6 and R22.1 on one Task: its period or MIT and its offset lie
/// within the operating duration, and its Budget is not longer than its
/// relative deadline (the Budget in cycles against the deadline's ticks at
/// the clock ratio: `budget <= floor(deadline * cpu_hz / tick_hz)`).
pub open spec fn time_ok(im: ImageO, t: TaskO) -> bool {
    &&& t.period <= im.duration
    &&& t.offset <= im.duration
    &&& t.budget as int * im.target.tick_hz as int <= t.deadline as int * im.target.cpu_hz as int
}

pub open spec fn times_ok(im: ImageO) -> bool {
    &&& im.target.tick_hz > 0
    &&& forall|i: int| 0 <= i < im.tasks@.len() ==> time_ok(im, #[trigger] im.tasks@[i])
}

/// The Budget rule as the quotient it is stated with.
pub proof fn lemma_budget_within_deadline(im: ImageO, t: TaskO)
    requires im.target.tick_hz > 0,
    ensures (t.budget as int * im.target.tick_hz as int <= t.deadline as int * im.target.cpu_hz as int)
        == (t.budget as int <= (t.deadline as int * im.target.cpu_hz as int) / (im.target.tick_hz as int)),
{
    let b = t.budget as int;
    let k = im.target.tick_hz as int;
    let x = t.deadline as int * im.target.cpu_hz as int;
    assert(x >= 0) by (nonlinear_arith) requires x == t.deadline as int * im.target.cpu_hz as int, t.deadline >= 0, im.target.cpu_hz >= 0;
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod(x, k);
    vstd::arithmetic::div_mod::lemma_mod_bound(x, k);
    let q = x / k;
    assert(x == k * q + x % k);
    if b <= q {
        assert(b * k <= q * k) by (nonlinear_arith) requires b <= q, k > 0;
        assert(q * k == k * q) by (nonlinear_arith);
    } else {
        assert(b * k >= (q + 1) * k) by (nonlinear_arith) requires b >= q + 1, k > 0;
        assert((q + 1) * k == k * q + k) by (nonlinear_arith);
    }
}

fn times_accept(im: &ImageO) -> (r: bool)
    ensures r == times_ok(*im),
{
    if im.target.tick_hz == 0 {
        return false;
    }
    let mut i: usize = 0;
    while i < im.tasks.len()
        invariant i <= im.tasks@.len(), im.target.tick_hz > 0, forall|x: int| 0 <= x < i ==> time_ok(*im, #[trigger] im.tasks@[x]),
        decreases im.tasks@.len() - i,
    {
        let t = &im.tasks[i];
        assert((t.budget as int) * (im.target.tick_hz as int) < 0x1_0000_0000_0000_0000_0000_0000 && (t.budget as int) * (im.target.tick_hz as int) >= 0) by (nonlinear_arith)
            requires 0 <= t.budget < 0x1_0000_0000, 0 <= im.target.tick_hz < 0x1_0000_0000_0000_0000;
        assert((t.deadline as int) * (im.target.cpu_hz as int) < 0x1_0000_0000_0000_0000_0000_0000_0000_0000 && (t.deadline as int) * (im.target.cpu_hz as int) >= 0) by (nonlinear_arith)
            requires 0 <= t.deadline < 0x1_0000_0000_0000_0000, 0 <= im.target.cpu_hz < 0x1_0000_0000_0000_0000;
        let need: u128 = (t.budget as u128) * (im.target.tick_hz as u128);
        let have: u128 = (t.deadline as u128) * (im.target.cpu_hz as u128);
        if t.period > im.duration || t.offset > im.duration || need > have {
            return false;
        }
        i += 1;
    }
    true
}

// ---------------------------------------- released by an arrival (R41.3) --
//
// Audit of 2026-11-29: a Task released by an arrival on a Protocol-governed
// Endpoint awaits that arrival before every operation, so the role it
// plays must begin with a receive; a role that begins with a send would
// never be released, and its peer would wait for it. The rule was in the
// validation pass alone (`validate.rs`), whose verdict no proof rests on.

/// Task `i`, when an Endpoint's arrival releases it and the first Endpoint
/// of that name is governed by a Protocol, plays no role of it that begins
/// with a send (a role with no entry in `first_send` is not known to begin
/// with a receive, and is refused).
pub open spec fn release_ok(im: ImageO, i: int) -> bool {
    match im.tasks@[i].source {
        SrcO::Endpoint(name) => forall|x: int| #[trigger] ep_named(im, name@, x) && im.endpoints@[x].protocol ==> receive_first(im.endpoints@[x], i),
        _ => true,
    }
}

pub open spec fn releases_ok(im: ImageO) -> bool {
    forall|i: int| 0 <= i < im.tasks@.len() ==> #[trigger] release_ok(im, i)
}

/// Every role of the Endpoint that Task `i` plays is known to begin with
/// a receive.
pub open spec fn receive_first(e: EpO, i: int) -> bool {
    forall|y: int| 0 <= y < e.role_tasks@.len() && #[trigger] e.role_tasks@[y] == i ==> y < e.first_send@.len() && !e.first_send@[y]
}

fn roles_receive_first(e: &EpO, i: usize) -> (ok: bool)
    ensures ok == receive_first(*e, i as int),
{
    let mut y: usize = 0;
    while y < e.role_tasks.len()
        invariant
            y <= e.role_tasks@.len(),
            forall|q: int| 0 <= q < y && #[trigger] e.role_tasks@[q] == i ==> q < e.first_send@.len() && !e.first_send@[q],
        decreases e.role_tasks@.len() - y,
    {
        if e.role_tasks[y] == i && !(y < e.first_send.len() && !e.first_send[y]) {
            assert(e.role_tasks@[y as int] == i);
            return false;
        }
        y += 1;
    }
    true
}

fn releases_accept(im: &ImageO) -> (ok: bool)
    ensures ok == releases_ok(*im),
{
    let mut i: usize = 0;
    while i < im.tasks.len()
        invariant i <= im.tasks@.len(), forall|q: int| 0 <= q < i ==> #[trigger] release_ok(*im, q),
        decreases im.tasks@.len() - i,
    {
        match &im.tasks[i].source {
            SrcO::Endpoint(name) => match ep_lookup(im, name) {
                Some(x) => {
                    if im.endpoints[x].protocol && !roles_receive_first(&im.endpoints[x], i) {
                        proof {
                            assert(ep_named(*im, name@, x as int));
                            assert(!release_ok(*im, i as int));
                        }
                        return false;
                    }
                    proof {
                        assert forall|x2: int| #[trigger] ep_named(*im, name@, x2) && im.endpoints@[x2].protocol implies receive_first(im.endpoints@[x2], i as int) by {
                            if x2 < x {
                                assert(im.endpoints@[x2].name@ != name@);
                            } else if (x as int) < x2 {
                                assert(im.endpoints@[x as int].name@ != name@);
                            }
                        }
                        assert(release_ok(*im, i as int));
                    }
                }
                None => {
                    proof {
                        assert forall|x2: int| #[trigger] ep_named(*im, name@, x2) && im.endpoints@[x2].protocol implies receive_first(im.endpoints@[x2], i as int) by {
                            assert(im.endpoints@[x2].name@ != name@);
                        }
                        assert(release_ok(*im, i as int));
                    }
                }
            },
            _ => {
                assert(release_ok(*im, i as int));
            }
        }
        i += 1;
    }
    true
}

// ------------------------------------------------------------ the whole --

/// **The acceptance conditions beyond `accept_v::accepted`.**
pub open spec fn owned(im: ImageO) -> bool {
    &&& names_ok(im)
    &&& peripherals_ok(im)
    &&& pins_ok(im)
    &&& interrupts_ok(im)
    &&& resources_ok(im)
    &&& signals_ok(im)
    &&& partitions_ok(im)
    &&& levels_ok(im)
    &&& counts_ok(im)
    &&& endpoints_ok(im)
    &&& gating_ok(im)
    &&& chains_ok(im)
    &&& contexts_ok(im)
    &&& validators_ok(im)
    &&& times_ok(im)
    &&& releases_ok(im)
}

/// Decides `owned`: it returns for every image and answers `true` exactly
/// when the conditions hold.
pub fn own_accept(im: &ImageO) -> (r: bool)
    ensures r == owned(*im),
{
    names_accept(im) && peripherals_accept(im) && pins_accept(im) && interrupts_accept(im) && resources_accept(im) && signals_accept(im) && partitions_accept(im)
        && levels_accept(im) && counts_accept(im) && endpoints_accept(im) && gating_accept(im) && chains_accept(im) && contexts_accept(im) && validators_accept(im) && times_accept(im) && releases_accept(im)
}

} // verus!

/// The image of what `derive` produced that `own_accept` decides on:
/// `image_v::own_image` (verified: the fields copied one for one, the
/// Target's table with them), and for each role of a Protocol-governed
/// Endpoint the labels it receives with a payload.
pub fn image(g: &crate::derive::Generated) -> ImageO {
    let mut im = crate::image_v::own_image(g);
    for (v, e) in im.endpoints.iter_mut().zip(&g.endpoints) {
        v.received = e.roles.iter().map(|(role, _)| received_of(e, role)).collect();
        v.first_send = e.roles.iter().map(|(role, _)| first_send_of(e, role)).collect();
    }
    im
}

/// Whether role `role` of a Protocol-governed Endpoint begins with a send,
/// from the role's states as rendered from the Protocol_Checker's verified
/// tables; `false` for a plain Endpoint and for a role with no state.
fn first_send_of(e: &crate::derive::GenEndpoint, role: &str) -> bool {
    e.verified_states.iter().find(|(name, _)| name == role).is_some_and(|(_, states)| matches!(states.first().map(|st| &st.kind), Some(crate::roles::Kind::Send { .. })))
}

/// The labels role `role` of a Protocol-governed Endpoint receives with a
/// payload, each with its sender, from the role's states as rendered from
/// the Protocol_Checker's verified tables (`roles::states_for`); nothing
/// for a plain Endpoint.
fn received_of(e: &crate::derive::GenEndpoint, role: &str) -> Vec<RecvO> {
    let mut out = Vec::new();
    for (name, states) in &e.verified_states {
        if name != role {
            continue;
        }
        for state in states {
            if let crate::roles::Kind::Recv { from, branches } = &state.kind {
                for (label, payload, _) in branches {
                    if payload.is_some() {
                        out.push(RecvO { label: label.clone(), from: from.clone() });
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(x: &str) -> String {
        x.to_string()
    }

    /// Two Partitions, `p` (level A, owning UART, declaring `sig`) and `q`
    /// (level C). `p.t0` is released by UART's interrupt, lists Resource
    /// `r`, raises `sig` and has state `st`; `p.t1` is released by `sig`;
    /// `q.t2` is released by the Protocol-governed Endpoint `link`, whose
    /// role `a` (`t0`) receives label `m` from role `b` (`t2`) and
    /// validates it. One chain, `t0` to `t2` over `link`.
    fn base() -> ImageO {
        let part = |name: &str, level: u8, peripherals: Vec<String>, signals: Vec<String>| PartO { name: s(name), level, fault: 1, overrun: 0, deadline_miss: 1, code: 4096, ram: 4096, stack: 1024, peripherals, pins: vec![], signals };
        let task = |name: &str, partition: usize, priority: u8, source: SrcO, dispatch_irq: u16| TaskO { name: s(name), partition, priority, sporadic: true, discard: false, source, resources: vec![], raises: vec![], states: vec![], dispatch_irq, period: 100, deadline: 100, offset: 0, budget: 400 };
        let mut t0 = task("t0", 0, 3, SrcO::Interrupt(s("UART"), 2), 20);
        t0.resources = vec![0];
        t0.raises = vec![s("sig")];
        t0.states = vec![s("st")];
        ImageO {
            target: TargetO {
                peripherals: vec![
                    PerT { name: s("TIMER"), irq: Some(8), kernel_owned: true },
                    PerT { name: s("UART"), irq: Some(2), kernel_owned: false },
                    PerT { name: s("SPI"), irq: Some(3), kernel_owned: false },
                    PerT { name: s("PPI"), irq: None, kernel_owned: false },
                ],
                pins: vec![s("P0_00"), s("P0_01"), s("P1_00")],
                dispatch: vec![20, 21, 22],
                timer_irq: 8,
                priority_bits: 3,
                tick_hz: 16,
                cpu_hz: 64,
            },
            partitions: vec![part("p", 0, vec![s("UART")], vec![s("sig")]), part("q", 2, vec![], vec![])],
            tasks: vec![t0, task("t1", 0, 2, SrcO::Signal(s("sig")), 21), task("t2", 1, 1, SrcO::Endpoint(s("link")), 22)],
            resources: vec![ResO { name: s("r"), partition: 0, accessors: vec![0] }],
            endpoints: vec![EpO {
                name: s("link"),
                protocol: true,
                capacity: 1,
                payload: 4,
                role_names: vec![s("a"), s("b")],
                role_tasks: vec![0, 2],
                ops: vec![1, 1],
                after: vec![vec![], vec![]],
                gating_rank: 0,
                validators: vec![vec![Some(s("m"))], vec![]],
                received: vec![vec![RecvO { label: s("m"), from: s("b") }], vec![]],
                first_send: vec![true, false],
                carries: vec![vec![false, true], vec![true, false]],
            }],
            chains: vec![ChainO { name: s("c"), tasks: vec![0, 2], endpoints: vec![0] }],
            ppi_names: vec![s("ch0")],
            duration: 1000,
            log_capacity: 16,
        }
    }

    fn second_endpoint(im: &mut ImageO, name: &str, protocol: bool) {
        im.endpoints.push(EpO {
            name: s(name),
            protocol,
            capacity: 1,
            payload: 4,
            role_names: vec![s("a"), s("b")],
            role_tasks: vec![0, 1],
            ops: vec![1, 1],
            after: vec![vec![], vec![]],
            gating_rank: 0,
            validators: vec![vec![], vec![]],
            received: vec![vec![], vec![]],
            first_send: vec![false, false],
            carries: vec![vec![false, true], vec![true, false]],
        });
    }

    #[test]
    fn the_check_accepts_the_base_and_refuses_each_altered_condition() {
        assert!(own_accept(&base()));
        {
            // R15.8: each Partition declares pins of the Target, no pin twice.
            let mut im = base();
            im.partitions[0].pins = vec![s("P1_00"), s("P0_00")];
            im.partitions[1].pins = vec![s("P0_01")];
            assert!(own_accept(&im));
        }
        let refused = |what: &str, f: &dyn Fn(&mut ImageO)| {
            let mut im = base();
            f(&mut im);
            assert!(!own_accept(&im), "{what}");
        };
        // R41.3 (2026-11-29): a Task released by an arrival on a
        // Protocol-governed Endpoint plays a role that begins with a receive.
        // R41.4 (2026-12-05): a hop's Endpoint carries a message from the
        // hop's first Task to its second.
        refused("a chain against the flow of its Endpoint", &|im| im.endpoints[0].carries = vec![vec![false, false], vec![true, false]]);
        refused("a chain over an Endpoint whose flow is not known", &|im| im.endpoints[0].carries = vec![]);
        refused("a released Task whose role begins with a send", &|im| im.endpoints[0].first_send = vec![true, true]);
        refused("a released Task whose role's first action is not known", &|im| im.endpoints[0].first_send = vec![true]);
        {
            // The plain form has no roles' order to ask about.
            let mut im = base();
            im.endpoints[0].first_send = vec![true, true];
            im.endpoints[0].protocol = false;
            im.endpoints[0].validators = vec![vec![], vec![]];
            im.endpoints[0].received = vec![vec![], vec![]];
            let _ = own_accept(&im);
        }
        // PR-28: names.
        refused("two Partitions of one name", &|im| im.partitions[1].name = s("p"));
        refused("two Tasks of one name in a Partition", &|im| im.tasks[1].name = s("t0"));
        refused("two fixed PPI channels of one name", &|im| im.ppi_names.push(s("ch0")));
        refused("two Endpoints of one name", &|im| second_endpoint(im, "link", false));
        // R21.5, PR-29, R15.6, PR-28: peripherals.
        refused("a peripheral the Target has not", &|im| im.partitions[1].peripherals.push(s("NONE")));
        refused("a peripheral of the Kernel", &|im| im.partitions[1].peripherals.push(s("TIMER")));
        refused("a peripheral of two Partitions", &|im| im.partitions[1].peripherals.push(s("UART")));
        refused("a peripheral listed twice", &|im| im.partitions[0].peripherals.push(s("UART")));
        // R15.8 (2026-12-29).
        refused("a pin the Target has not", &|im| im.partitions[1].pins.push(s("P0_02")));
        refused("a pin listed twice", &|im| im.partitions[0].pins = vec![s("P0_01"), s("P1_00"), s("P0_01")]);
        refused("a pin of two Partitions", &|im| {
            im.partitions[0].pins = vec![s("P0_00"), s("P1_00")];
            im.partitions[1].pins = vec![s("P0_01"), s("P1_00")];
        });
        refused("a pin of a Target without pins", &|im| {
            im.target.pins = vec![];
            im.partitions[0].pins = vec![s("P0_00")];
        });
        // R21.5, R21.6, PR-12, R19.4, DD-01: interrupts.
        refused("another line than the peripheral's", &|im| im.tasks[0].source = SrcO::Interrupt(s("UART"), 3));
        refused("a peripheral without a line", &|im| {
            im.partitions[0].peripherals.push(s("PPI"));
            im.tasks[0].source = SrcO::Interrupt(s("PPI"), 2)
        });
        refused("a peripheral the Partition does not own", &|im| im.tasks[0].source = SrcO::Interrupt(s("SPI"), 3));
        refused("one line releasing two Tasks", &|im| {
            im.tasks[1].source = SrcO::Interrupt(s("UART"), 2);
            im.tasks[0].raises.clear();
            im.partitions[0].signals.clear()
        });
        refused("an interrupt source that discards", &|im| im.tasks[0].discard = true);
        refused("another dispatch line than the Target's", &|im| im.tasks[1].dispatch_irq = 22);
        // A12, DD-03: the dispatch lines ascend in Task order.
        refused("dispatch lines that descend in Task order", &|im| {
            im.target.dispatch.swap(0, 1);
            let (a, b) = (im.tasks[0].dispatch_irq, im.tasks[1].dispatch_irq);
            im.tasks[0].dispatch_irq = b;
            im.tasks[1].dispatch_irq = a
        });
        refused("more Tasks than dispatch lines", &|im| {
            im.target.dispatch.pop();
        });
        // R22.5, PR-30, R15.3, R8.10: Resources.
        refused("a Resource without an accessor", &|im| {
            im.resources[0].accessors.clear();
            im.tasks[0].resources.clear()
        });
        refused("an accessor of another Partition", &|im| {
            im.resources[0].accessors.push(2);
            im.tasks[2].resources.push(0)
        });
        refused("an accessor that does not list the Resource", &|im| im.resources[0].accessors.push(1));
        refused("a Resource listed twice", &|im| im.tasks[0].resources.push(0));
        // PR-28, R21.3, R22.5, PR-12: Release_Signals.
        refused("a signal declared by two Partitions", &|im| im.partitions[1].signals.push(s("sig")));
        refused("a signal that releases no Task", &|im| im.tasks[1].source = SrcO::Nothing);
        refused("a signal that releases two Tasks", &|im| im.tasks[2].source = SrcO::Signal(s("sig")));
        refused("an undeclared signal raised", &|im| im.tasks[1].raises.push(s("other")));
        // R15.7, R14.5, R16.5, HW-06, R18.5: Partitions.
        refused("RECORD_ONLY as a fault response", &|im| im.partitions[0].fault = 4);
        refused("RECORD_ONLY as an Overrun_Response", &|im| im.partitions[0].overrun = 4);
        refused("END_JOB as a deadline-miss response", &|im| im.partitions[0].deadline_miss = 0);
        refused("a stack that is no multiple of 8", &|im| im.partitions[0].stack = 1028);
        refused("a stack beyond the RAM", &|im| im.partitions[0].stack = 8192);
        refused("RECORD_AND_CONTINUE below the highest level", &|im| im.partitions[1].overrun = 5);
        // PR-33.
        refused("more Priorities than NVIC levels", &|im| im.target.priority_bits = 1);
        // R21.3, PR-14, R9.5, R14.6: counts.
        refused("an operating duration of no tick", &|im| im.duration = 0);
        refused("an operating duration of 2^62 ticks", &|im| im.duration = 1 << 62);
        refused("no log capacity", &|im| im.log_capacity = 0);
        // R38.1, PR-14: Endpoints.
        refused("no capacity", &|im| im.endpoints[0].capacity = 0);
        refused("a payload that is no word", &|im| im.endpoints[0].payload = 6);
        refused("a role without operations", &|im| im.endpoints[0].ops[1] = 0);
        refused("two roles of one Task", &|im| im.endpoints[0].role_tasks[1] = 0);
        refused("two roles of one name", &|im| im.endpoints[0].role_names[1] = s("a"));
        refused("more storage than the Kernel has", &|im| {
            im.endpoints[0].capacity = 255;
            im.endpoints[0].payload = 4096
        });
        // R41.3, A-P8: gating.
        refused("a plain Endpoint with a gate", &|im| {
            second_endpoint(im, "plain", false);
            im.endpoints[1].after[0].push(s("link"))
        });
        refused("a gate of no lower rank", &|im| {
            second_endpoint(im, "second", true);
            im.endpoints[1].after[0].push(s("link"))
        });
        // R41.4: chains.
        refused("a chain of one Task", &|im| {
            im.chains[0].tasks.pop();
            im.chains[0].endpoints.pop();
        });
        refused("a hop over an Endpoint without a role of its Task", &|im| im.chains[0].tasks[0] = 1);
        refused("a Sporadic_Task of a chain released otherwise", &|im| {
            second_endpoint(im, "plain", false);
            im.endpoints[1].role_tasks = vec![0, 1];
            im.chains[0] = ChainO { name: s("c"), tasks: vec![0, 1], endpoints: vec![1] }
        });
        refused("a Sporadic_Task of a chain that discards", &|im| im.tasks[2].discard = true);
        // PR-25, PR-28, R21.3: Context fields.
        refused("a state with the name of a Resource", &|im| im.tasks[0].states.push(s("r")));
        refused("a state declared twice", &|im| im.tasks[0].states.push(s("st")));
        refused("an Endpoint with the name of a state", &|im| im.tasks[0].states.push(s("link")));
        // R42.4: validation functions.
        refused("no validation function for a label from below", &|im| im.endpoints[0].validators[0].clear());
        refused("a validation function for a label not received", &|im| im.endpoints[0].validators[0].push(Some(s("n"))));
        refused("two validation functions for one label", &|im| im.endpoints[0].validators[0].push(Some(s("m"))));
        refused("a validation function for a label from above", &|im| {
            im.endpoints[0].validators[1].push(Some(s("x")));
            im.endpoints[0].received[1].push(RecvO { label: s("x"), from: s("a") })
        });
        refused("a labelled function on a plain Endpoint", &|im| {
            second_endpoint(im, "plain", false);
            im.endpoints[1].validators[0].push(Some(s("m")))
        });
        // R22.6, R22.1: times.
        refused("a period beyond the operating duration", &|im| im.tasks[1].period = 1001);
        refused("an offset beyond the operating duration", &|im| im.tasks[1].offset = 1001);
        refused("a Budget longer than the deadline", &|im| im.tasks[1].budget = 401);
        // The gate of rising rank is accepted.
        let mut im = base();
        second_endpoint(&mut im, "second", true);
        im.endpoints[1].after[0].push(s("link"));
        im.endpoints[1].gating_rank = 1;
        assert!(own_accept(&im));
    }
}
