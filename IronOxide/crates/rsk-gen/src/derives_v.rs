//! That what `derive` produced is what was declared, checked by a proven
//! function on every run (2026-11-29). `derive` (`src/derive.rs`) is
//! ordinary Rust; `derived_ok` compares its result with the declaration
//! and answers `true` only when `derives` holds, and the Generator emits
//! nothing when it answers no. So the two proven acceptance checks, which
//! judge the derived configuration, judge the declaration's.
//!
//! | Part of `derives` | Says |
//! |---|---|
//! | `partition_from` | Partition `i` has the declared name, crate, Criticality_Level, responses, MIT threshold, region sizes, peripherals, pins and Release_Signals, the index `i`, and as its Tasks and Resources the runs of global indices that follow those of the Partitions before it |
//! | `task_from` | the Task at global index `first_task(i) + k` is Task `k` of Partition `i`: its name and identifier, Priority, FPU flag, raised signals and state; the Target's dispatch line of its index (DD-01); its Budget the declared one in cycles rounded up, its deadline, period or MIT in ticks rounded down, its offset to the nearest tick (R21.2, R29.8; `derive_v::rounded`, `rounded_nearest`); its kind, MIT policy and Release_Source the declared ones, an interrupt with the line of the Target's peripheral of that name; its Resources the global indices of the ones it lists, ascending |
//! | `resource_from` | the Resource at `first_resource(i) + k` is Resource `k` of Partition `i`, its accessors exactly the Tasks that list it, ascending, and its Ceiling the greatest Priority among them (R23.1, `derive_v::is_ceiling`) |
//! | `endpoint_from` | each Endpoint has the declared name, type, Protocol, capacity and payload; each role its name, operations and validation functions and the global index of the Task it is bound to; `validates[r][f]` exactly when role `r` declares a validation function for a message it receives from `f` (`received`; on the plain form the payload, from the other role) and `f` is of another Partition of lower Criticality_Level (R42.4; audit of 2026-12-20, M2: what a role of a Protocol-governed Endpoint receives is the derivation's, rendered from the Protocol_Checker's tables, and is not compared with the Protocol here); `release[r]` exactly when the role's Task is released by this role; each role's gates the declared `after`, then at most the Endpoint that releases its Task |
//! | `chain_from` | each chain's Tasks are the declared ones by global index, each hop the Endpoint the declaration names for it or, without a name, the first with a role of both its Tasks (`hop_from`, 2026-12-05), the deadline in ticks rounded down (R41.4) |
//! | `ppi_from` | each fixed PPI channel has its position as its number, and each register the declared peripheral and offset, the address the Target's window base of that peripheral plus the offset, and as owner the first Partition that lists the peripheral (PM33) |
//! | `scalars_from` | the variant, the safe state, the log capacity, the floating-point setting, the operating duration in ticks rounded down; the timed-event slots a plan of `derive_v::plan_ok` for the Tasks that have a release event (R9.4) |
//!
//! Not covered: what the Protocol_Checker returned for a Protocol (the
//! bound, the channels, the projections and labels, the role states) and
//! the gating rank (`own_v::gating_ok` judges the rank as derived); the
//! memory plan (`layout.rs`; judged by `plan_v::plan_check`, a proven
//! function of its own, since later on 2026-11-29); the entry paths, the lock-stack
//! capacity, the priority map and the checksum; the list of rounded
//! conversions for the summary.

use vstd::prelude::*;

use crate::decl::{ChainDecl, Declaration, EndpointDecl, Level, MitPolicy, PartitionDecl, PpiDecl, PpiRef, ProtocolDecl, Release, ResourceDecl, ResourcePlacement, Response, RoleDecl, SignalDecl, Source, StateDecl, TaskDecl, Time, TimeUnit};
use crate::derive::{GenChain, GenEndpoint, GenPartition, GenPpi, GenPpiReg, GenResource, GenTask, Generated, ReleaseSource};
#[cfg(verus_keep_ghost)]
use crate::derive_v::{rounded, rounded_nearest};
#[cfg(verus_keep_ghost)]
use crate::image_v::same_texts;
use crate::target::Target;

verus! {

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExTimeUnit(TimeUnit);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExTime(Time);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExSource(Source);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExRelease(Release);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExResourcePlacement(ResourcePlacement);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExResourceDecl(ResourceDecl);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExSignalDecl(SignalDecl);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExTaskDecl(TaskDecl);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExPartitionDecl(PartitionDecl);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExRoleDecl(RoleDecl);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExEndpointDecl(EndpointDecl);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExProtocolDecl(ProtocolDecl);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExChainDecl(ChainDecl);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExPpiRef(PpiRef);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExPpiDecl(PpiDecl);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExDeclaration(Declaration);

// ---------------------------------------------------------------- times --

/// The nanoseconds of a unit of wall-clock time (`TimeUnit::nanos`); 0 for
/// the two units that are not.
pub open spec fn unit_nanos(u: TimeUnit) -> int {
    match u {
        TimeUnit::Ns => 1,
        TimeUnit::Us => 1_000,
        TimeUnit::Ms => 1_000_000,
        TimeUnit::S => 1_000_000_000,
        TimeUnit::Min => 60_000_000_000,
        TimeUnit::H => 3_600_000_000_000,
        TimeUnit::Cycles => 0,
        TimeUnit::Ticks => 0,
    }
}

fn nanos_of(u: &TimeUnit) -> (n: u64)
    ensures n as int == unit_nanos(*u), n <= 3_600_000_000_000,
{
    match u {
        TimeUnit::Ns => 1,
        TimeUnit::Us => 1_000,
        TimeUnit::Ms => 1_000_000,
        TimeUnit::S => 1_000_000_000,
        TimeUnit::Min => 60_000_000_000,
        TimeUnit::H => 3_600_000_000_000,
        TimeUnit::Cycles => 0,
        TimeUnit::Ticks => 0,
    }
}

/// `x` is `value * num / den` rounded: 0 down, 1 up, 2 to the nearest.
pub open spec fn conv(value: int, num: int, den: int, mode: u8, x: int) -> bool {
    if mode == 2 {
        rounded_nearest(value, num, den, x)
    } else {
        rounded(value, num, den, mode == 1, x)
    }
}

/// R21.2: `x` is the declared time in time-base ticks, rounded as `mode`
/// says.
pub open spec fn ticks_of(t: Time, tick_hz: u64, cpu_hz: u64, mode: u8, x: u64) -> bool {
    match t.unit {
        TimeUnit::Ticks => x == t.value,
        TimeUnit::Cycles => cpu_hz > 0 && conv(t.value as int, tick_hz as int, cpu_hz as int, mode, x as int),
        _ => conv(t.value as int, unit_nanos(t.unit) * tick_hz as int, 1_000_000_000, mode, x as int),
    }
}

/// R21.2: `x` is the declared time in CPU cycles.
pub open spec fn cycles_of(t: Time, tick_hz: u64, cpu_hz: u64, mode: u8, x: u64) -> bool {
    match t.unit {
        TimeUnit::Cycles => x == t.value,
        TimeUnit::Ticks => tick_hz > 0 && conv(t.value as int, cpu_hz as int, tick_hz as int, mode, x as int),
        _ => conv(t.value as int, unit_nanos(t.unit) * cpu_hz as int, 1_000_000_000, mode, x as int),
    }
}

fn scale_v(value: u64, num: u128, den: u128, mode: u8) -> (r: Option<u64>)
    requires den > 0,
    ensures r matches Some(x) ==> conv(value as int, num as int, den as int, mode, x as int),
{
    let out = if mode == 2 {
        crate::derive_v::scale_nearest(value, num, den)
    } else {
        crate::derive_v::scale(value, num, den, mode == 1)
    };
    match out {
        Some((x, _)) => Some(x),
        None => None,
    }
}

fn to_ticks_v(t: &Time, tick_hz: u64, cpu_hz: u64, mode: u8) -> (r: Option<u64>)
    ensures r matches Some(x) ==> ticks_of(*t, tick_hz, cpu_hz, mode, x),
{
    match t.unit {
        TimeUnit::Ticks => Some(t.value),
        TimeUnit::Cycles => {
            if cpu_hz == 0 {
                return None;
            }
            scale_v(t.value, tick_hz as u128, cpu_hz as u128, mode)
        }
        _ => {
            let n = nanos_of(&t.unit);
            assert((n as int) * (tick_hz as int) < 0x1_0000_0000_0000_0000_0000_0000_0000 && (n as int) * (tick_hz as int) >= 0) by (nonlinear_arith)
                requires 0 <= n <= 3_600_000_000_000, 0 <= tick_hz < 0x1_0000_0000_0000_0000;
            scale_v(t.value, (n as u128) * (tick_hz as u128), 1_000_000_000, mode)
        }
    }
}

fn to_cycles_v(t: &Time, tick_hz: u64, cpu_hz: u64, mode: u8) -> (r: Option<u64>)
    ensures r matches Some(x) ==> cycles_of(*t, tick_hz, cpu_hz, mode, x),
{
    match t.unit {
        TimeUnit::Cycles => Some(t.value),
        TimeUnit::Ticks => {
            if tick_hz == 0 {
                return None;
            }
            scale_v(t.value, cpu_hz as u128, tick_hz as u128, mode)
        }
        _ => {
            let n = nanos_of(&t.unit);
            assert((n as int) * (cpu_hz as int) < 0x1_0000_0000_0000_0000_0000_0000_0000 && (n as int) * (cpu_hz as int) >= 0) by (nonlinear_arith)
                requires 0 <= n <= 3_600_000_000_000, 0 <= cpu_hz < 0x1_0000_0000_0000_0000;
            scale_v(t.value, (n as u128) * (cpu_hz as u128), 1_000_000_000, mode)
        }
    }
}

// -------------------------------------------------------------- helpers --

fn texts_eq(a: &Vec<String>, b: &Vec<String>) -> (r: bool)
    ensures r == same_texts(a@, b@),
{
    if a.len() != b.len() {
        return false;
    }
    let mut i: usize = 0;
    while i < a.len()
        invariant i <= a@.len(), a@.len() == b@.len(), forall|j: int| 0 <= j < i ==> (#[trigger] a@[j])@ == b@[j]@,
        decreases a@.len() - i,
    {
        if !(a[i] == b[i]) {
            return false;
        }
        i += 1;
    }
    true
}

pub open spec fn opt_text(a: Option<String>, b: Option<String>) -> bool {
    match a {
        Some(x) => b is Some && b.unwrap()@ == x@,
        None => b is None,
    }
}

fn opt_text_eq(a: &Option<String>, b: &Option<String>) -> (r: bool)
    ensures r == opt_text(*a, *b),
{
    match (a, b) {
        (Some(x), Some(y)) => *x == *y,
        (None, None) => true,
        _ => false,
    }
}

fn level_eq(a: &Level, b: &Level) -> (r: bool)
    ensures r == (*a == *b),
{
    crate::image_v::level_of_x(a) == crate::image_v::level_of_x(b)
}

fn response_eq(a: &Response, b: &Response) -> (r: bool)
    ensures r == (*a == *b),
{
    crate::image_v::response_of_x(a) == crate::image_v::response_of_x(b)
}

/// The number of Tasks declared in the Partitions before Partition `i`:
/// the global index of its first Task.
pub open spec fn first_task(d: Declaration, i: int) -> int
    decreases i,
{
    if i <= 0 {
        0
    } else {
        first_task(d, i - 1) + d.partitions@[i - 1].tasks@.len()
    }
}

/// The global index of the first Resource of Partition `i`.
pub open spec fn first_resource(d: Declaration, i: int) -> int
    decreases i,
{
    if i <= 0 {
        0
    } else {
        first_resource(d, i - 1) + d.partitions@[i - 1].resources@.len()
    }
}

/// `xs` is `from, from + 1, ..` for `n` entries.
pub open spec fn run_from(xs: Seq<usize>, from: int, n: int) -> bool {
    xs.len() == n && forall|k: int| 0 <= k < n ==> #[trigger] xs[k] == from + k
}

fn is_run(xs: &Vec<usize>, from: usize, n: usize) -> (r: bool)
    ensures r ==> run_from(xs@, from as int, n as int),
{
    if xs.len() != n {
        return false;
    }
    let mut k: usize = 0;
    while k < n
        invariant k <= n, n == xs@.len(), forall|j: int| 0 <= j < k ==> #[trigger] xs@[j] == from + j,
        decreases n - k,
    {
        if from > usize::MAX - k || xs[k] != from + k {
            return false;
        }
        k += 1;
    }
    true
}

// ----------------------------------------------------------- partitions --

pub open spec fn signals_same(a: Seq<SignalDecl>, b: Seq<String>) -> bool {
    a.len() == b.len() && forall|i: int| 0 <= i < a.len() ==> (#[trigger] a[i]).name@ == b[i]@
}

/// Partition `i` of the derived configuration is the declared one.
pub open spec fn partition_from(d: Declaration, i: int, x: GenPartition) -> bool {
    let p = d.partitions@[i];
    &&& x.name@ == p.name@
    &&& x.index == i
    &&& x.krate@ == p.krate@
    &&& x.level == p.level
    &&& x.fault == p.fault
    &&& x.overrun == p.overrun
    &&& x.deadline_miss == p.deadline_miss
    &&& x.mit_threshold == p.mit_threshold
    &&& x.code_bytes == p.code
    &&& x.ram_bytes == p.ram
    &&& x.stack_bytes == p.stack
    &&& x.init_arena == p.init_arena
    &&& same_texts(p.peripherals@, x.peripherals@)
    &&& same_texts(p.pins@, x.pins@)
    &&& signals_same(p.signals@, x.signals@)
    &&& run_from(x.tasks@, first_task(d, i), p.tasks@.len() as int)
    &&& run_from(x.resources@, first_resource(d, i), p.resources@.len() as int)
}

fn partition_check(d: &Declaration, i: usize, x: &GenPartition, ft: usize, fr: usize) -> (r: bool)
    requires i < d.partitions@.len(), ft as int == first_task(*d, i as int), fr as int == first_resource(*d, i as int),
    ensures r ==> partition_from(*d, i as int, *x),
{
    let p = &d.partitions[i];
    if !(x.name == p.name && x.index == i && x.krate == p.krate && level_eq(&x.level, &p.level) && response_eq(&x.fault, &p.fault)
        && response_eq(&x.overrun, &p.overrun) && response_eq(&x.deadline_miss, &p.deadline_miss) && x.mit_threshold == p.mit_threshold
        && x.code_bytes == p.code && x.ram_bytes == p.ram && x.stack_bytes == p.stack && x.init_arena == p.init_arena)
    {
        return false;
    }
    if !texts_eq(&p.peripherals, &x.peripherals) || !texts_eq(&p.pins, &x.pins) || p.signals.len() != x.signals.len() {
        return false;
    }
    let mut s: usize = 0;
    while s < p.signals.len()
        invariant
            i < d.partitions@.len(),
            p == d.partitions@[i as int],
            s <= p.signals@.len(),
            p.signals@.len() == x.signals@.len(),
            forall|j: int| 0 <= j < s ==> (#[trigger] p.signals@[j]).name@ == x.signals@[j]@,
        decreases p.signals@.len() - s,
    {
        if !(p.signals[s].name == x.signals[s]) {
            return false;
        }
        s += 1;
    }
    is_run(&x.tasks, ft, p.tasks.len()) && is_run(&x.resources, fr, p.resources.len())
}

} // verus!

verus! {

// ---------------------------------------------------------------- tasks --

/// The states are the declared ones: name, type and initial value.
pub open spec fn states_same(a: Seq<StateDecl>, b: Seq<StateDecl>) -> bool {
    a.len() == b.len() && forall|i: int| 0 <= i < a.len() ==> (#[trigger] a[i]).name@ == b[i].name@ && a[i].ty@ == b[i].ty@ && a[i].init@ == b[i].init@
}

fn states_eq(a: &Vec<StateDecl>, b: &Vec<StateDecl>) -> (r: bool)
    ensures r ==> states_same(a@, b@),
{
    if a.len() != b.len() {
        return false;
    }
    let mut i: usize = 0;
    while i < a.len()
        invariant i <= a@.len(), a@.len() == b@.len(), forall|j: int| 0 <= j < i ==> (#[trigger] a@[j]).name@ == b@[j].name@ && a@[j].ty@ == b@[j].ty@ && a@[j].init@ == b@[j].init@,
        decreases a@.len() - i,
    {
        if !(a[i].name == b[i].name && a[i].ty == b[i].ty && a[i].init == b[i].init) {
            return false;
        }
        i += 1;
    }
    true
}

/// `k` is the Target's first peripheral of the name.
pub open spec fn tper_first(t: Target, name: Seq<char>, k: int) -> bool {
    &&& 0 <= k < t.peripherals@.len()
    &&& t.peripherals@[k].name@ == name
    &&& forall|q: int| 0 <= q < k ==> (#[trigger] t.peripherals@[q]).name@ != name
}

fn tper_lookup(t: &Target, name: &String) -> (r: Option<usize>)
    ensures r matches Some(k) ==> tper_first(*t, name@, k as int),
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

/// `e` is the first declared Endpoint of the name.
pub open spec fn dep_first(d: Declaration, name: Seq<char>, e: int) -> bool {
    &&& 0 <= e < d.endpoints@.len()
    &&& d.endpoints@[e].name@ == name
    &&& forall|q: int| 0 <= q < e ==> (#[trigger] d.endpoints@[q]).name@ != name
}

fn dep_lookup(d: &Declaration, name: &String) -> (r: Option<usize>)
    ensures r matches Some(e) ==> dep_first(*d, name@, e as int),
{
    let mut i: usize = 0;
    while i < d.endpoints.len()
        invariant i <= d.endpoints@.len(), forall|q: int| 0 <= q < i ==> (#[trigger] d.endpoints@[q]).name@ != name@,
        decreases d.endpoints@.len() - i,
    {
        if d.endpoints[i].name == *name {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Role `r` is the Endpoint's first role bound to the Task.
pub open spec fn drole_first(e: EndpointDecl, pn: Seq<char>, tn: Seq<char>, r: int) -> bool {
    &&& 0 <= r < e.roles@.len()
    &&& e.roles@[r].partition@ == pn
    &&& e.roles@[r].task@ == tn
    &&& forall|q: int| 0 <= q < r ==> !((#[trigger] e.roles@[q]).partition@ == pn && e.roles@[q].task@ == tn)
}

fn drole_lookup(e: &EndpointDecl, pn: &String, tn: &String) -> (r: Option<usize>)
    ensures r matches Some(x) ==> drole_first(*e, pn@, tn@, x as int),
{
    let mut i: usize = 0;
    while i < e.roles.len()
        invariant i <= e.roles@.len(), forall|q: int| 0 <= q < i ==> !((#[trigger] e.roles@[q]).partition@ == pn@ && e.roles@[q].task@ == tn@),
        decreases e.roles@.len() - i,
    {
        if e.roles[i].partition == *pn && e.roles[i].task == *tn {
            return Some(i);
        }
        i += 1;
    }
    None
}

pub open spec fn src_irq(y: Option<ReleaseSource>) -> Option<(Seq<char>, u16)> {
    match y {
        Some(ReleaseSource::Interrupt { peripheral, irq }) => Some((peripheral@, irq)),
        _ => None,
    }
}

pub open spec fn src_signal(y: Option<ReleaseSource>) -> Option<Seq<char>> {
    match y {
        Some(ReleaseSource::Signal(n)) => Some(n@),
        _ => None,
    }
}

pub open spec fn src_ep(y: Option<ReleaseSource>) -> Option<(Seq<char>, Seq<char>)> {
    match y {
        Some(ReleaseSource::Endpoint { endpoint, role }) => Some((endpoint@, role@)),
        _ => None,
    }
}

/// The interrupt line of the Target's peripheral of the name is `irq`.
pub open spec fn line_is(t: Target, name: Seq<char>, irq: u16) -> bool {
    exists|k: int| #[trigger] tper_first(t, name, k) && t.peripherals@[k].irq == Some(irq)
}

/// `role` is the role of the Endpoint of the name that is bound to the
/// Task (the first such Endpoint, its first such role).
pub open spec fn role_of_task(d: Declaration, en: Seq<char>, pn: Seq<char>, tn: Seq<char>, role: Seq<char>) -> bool {
    exists|e: int, r: int| #[trigger] dep_first(d, en, e) && #[trigger] drole_first(d.endpoints@[e], pn, tn, r) && d.endpoints@[e].roles@[r].role@ == role
}

/// The derived Release_Source is the declared one.
pub open spec fn source_from(d: Declaration, t: Target, pn: Seq<char>, tn: Seq<char>, s: Source, y: Option<ReleaseSource>) -> bool {
    match s {
        Source::Interrupt(n) => src_irq(y) is Some && src_irq(y).unwrap().0 == n@ && line_is(t, n@, src_irq(y).unwrap().1),
        Source::Signal(n) => src_signal(y) == Some(n@),
        Source::Endpoint(n) => src_ep(y) is Some && src_ep(y).unwrap().0 == n@ && role_of_task(d, n@, pn, tn, src_ep(y).unwrap().1),
    }
}

fn source_check(d: &Declaration, t: &Target, pn: &String, tn: &String, s: &Source, y: &Option<ReleaseSource>) -> (r: bool)
    ensures r ==> source_from(*d, *t, pn@, tn@, *s, *y),
{
    match s {
        Source::Interrupt(n) => match y {
            Some(ReleaseSource::Interrupt { peripheral, irq }) => {
                if !(*peripheral == *n) {
                    return false;
                }
                match tper_lookup(t, n) {
                    Some(k) => match t.peripherals[k].irq {
                        Some(l) => {
                            if l == *irq {
                                assert(tper_first(*t, n@, k as int) && t.peripherals@[k as int].irq == Some(*irq));
                                true
                            } else {
                                false
                            }
                        }
                        None => false,
                    },
                    None => false,
                }
            }
            _ => false,
        },
        Source::Signal(n) => match y {
            Some(ReleaseSource::Signal(m)) => *m == *n,
            _ => false,
        },
        Source::Endpoint(n) => match y {
            Some(ReleaseSource::Endpoint { endpoint, role }) => {
                if !(*endpoint == *n) {
                    return false;
                }
                match dep_lookup(d, n) {
                    Some(e) => match drole_lookup(&d.endpoints[e], pn, tn) {
                        Some(x) => {
                            if d.endpoints[e].roles[x].role == *role {
                                assert(dep_first(*d, n@, e as int) && drole_first(d.endpoints@[e as int], pn@, tn@, x as int));
                                true
                            } else {
                                false
                            }
                        }
                        None => false,
                    },
                    None => false,
                }
            }
            _ => false,
        },
    }
}

/// The derived kind, window, offset, MIT policy and source are the
/// declared release's (R21.2: a period or MIT rounded down, an offset to
/// the nearest tick).
pub open spec fn release_from(d: Declaration, t: Target, pn: Seq<char>, tn: Seq<char>, rel: Release, x: GenTask) -> bool {
    match rel {
        Release::Periodic { period, offset } => {
            &&& x.kind is Periodic
            &&& ticks_of(period, t.tick_hz, t.cpu_hz, 0, x.period_ticks)
            &&& match offset {
                Some(o) => ticks_of(o, t.tick_hz, t.cpu_hz, 2, x.offset_ticks),
                None => x.offset_ticks == 0,
            }
            &&& x.mit_policy is Defer
            &&& x.source is None
        },
        Release::Sporadic { mit, policy, source } => {
            &&& x.kind is Sporadic
            &&& ticks_of(mit, t.tick_hz, t.cpu_hz, 0, x.period_ticks)
            &&& x.offset_ticks == 0
            &&& x.mit_policy == policy
            &&& source_from(d, t, pn, tn, source, x.source)
        },
    }
}

fn release_check(d: &Declaration, t: &Target, pn: &String, tn: &String, rel: &Release, x: &GenTask) -> (r: bool)
    ensures r ==> release_from(*d, *t, pn@, tn@, *rel, *x),
{
    match rel {
        Release::Periodic { period, offset } => {
            let kind = match x.kind {
                crate::derive::Kind::Periodic => true,
                crate::derive::Kind::Sporadic => false,
            };
            let defer = match x.mit_policy {
                MitPolicy::Defer => true,
                MitPolicy::Discard => false,
            };
            if !kind || !defer || x.source.is_some() {
                return false;
            }
            match to_ticks_v(period, t.tick_hz, t.cpu_hz, 0) {
                Some(v) => {
                    if v != x.period_ticks {
                        return false;
                    }
                }
                None => return false,
            }
            match offset {
                Some(o) => match to_ticks_v(o, t.tick_hz, t.cpu_hz, 2) {
                    Some(v) => v == x.offset_ticks,
                    None => false,
                },
                None => x.offset_ticks == 0,
            }
        }
        Release::Sporadic { mit, policy, source } => {
            let kind = match x.kind {
                crate::derive::Kind::Periodic => false,
                crate::derive::Kind::Sporadic => true,
            };
            let same_policy = match (&x.mit_policy, policy) {
                (MitPolicy::Defer, MitPolicy::Defer) => true,
                (MitPolicy::Discard, MitPolicy::Discard) => true,
                _ => false,
            };
            if !kind || !same_policy || x.offset_ticks != 0 {
                return false;
            }
            match to_ticks_v(mit, t.tick_hz, t.cpu_hz, 0) {
                Some(v) => {
                    if v != x.period_ticks {
                        return false;
                    }
                }
                None => return false,
            }
            source_check(d, t, pn, tn, source, &x.source)
        }
    }
}

/// `pos` is the first Resource of the Partition with the name.
pub open spec fn dres_first(p: PartitionDecl, name: Seq<char>, pos: int) -> bool {
    &&& 0 <= pos < p.resources@.len()
    &&& p.resources@[pos].name@ == name
    &&& forall|q: int| 0 <= q < pos ==> (#[trigger] p.resources@[q]).name@ != name
}

fn dres_lookup(p: &PartitionDecl, name: &String) -> (r: Option<usize>)
    ensures r matches Some(pos) ==> dres_first(*p, name@, pos as int),
{
    let mut i: usize = 0;
    while i < p.resources.len()
        invariant i <= p.resources@.len(), forall|q: int| 0 <= q < i ==> (#[trigger] p.resources@[q]).name@ != name@,
        decreases p.resources@.len() - i,
    {
        if p.resources[i].name == *name {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Global index `r` is the Resource that Task `k` of Partition `i` lists
/// as its `a`-th.
pub open spec fn lists_at(d: Declaration, i: int, k: int, a: int, r: int) -> bool {
    let p = d.partitions@[i];
    0 <= a < p.tasks@[k].resources@.len() && exists|pos: int| #[trigger] dres_first(p, p.tasks@[k].resources@[a]@, pos) && r == first_resource(d, i) + pos
}

/// The Resource the Task lists as its `a`-th is among its derived ones.
pub open spec fn listed_has(d: Declaration, i: int, k: int, x: GenTask, a: int) -> bool {
    exists|b: int| 0 <= b < x.resources@.len() && #[trigger] lists_at(d, i, k, a, x.resources@[b] as int)
}

/// The Task's `b`-th derived Resource is one it lists.
pub open spec fn has_listed(d: Declaration, i: int, k: int, x: GenTask, b: int) -> bool {
    exists|a: int| #[trigger] lists_at(d, i, k, a, x.resources@[b] as int)
}

/// The Task's Resources are the global indices of the ones it lists,
/// ascending: every listed one is among them, and each of them is a
/// listed one.
pub open spec fn resources_from(d: Declaration, i: int, k: int, x: GenTask) -> bool {
    let names = d.partitions@[i].tasks@[k].resources@;
    &&& x.resources@.len() == names.len()
    &&& forall|a: int, b: int| 0 <= a < b < x.resources@.len() ==> x.resources@[a] <= x.resources@[b]
    &&& forall|a: int| 0 <= a < names.len() ==> #[trigger] listed_has(d, i, k, x, a)
    &&& forall|b: int| 0 <= b < x.resources@.len() ==> #[trigger] has_listed(d, i, k, x, b)
}

fn resources_check(d: &Declaration, i: usize, k: usize, x: &GenTask, fr: usize) -> (r: bool)
    requires i < d.partitions@.len(), k < d.partitions@[i as int].tasks@.len(), fr as int == first_resource(*d, i as int),
    ensures r ==> resources_from(*d, i as int, k as int, *x),
{
    let p = &d.partitions[i];
    let names = &p.tasks[k].resources;
    let n = names.len();
    if x.resources.len() != n {
        return false;
    }
    let mut b: usize = 1;
    while b < n
        invariant 1 <= b, n == x.resources@.len(), forall|u: int, v: int| 0 <= u < v < b && v < n ==> x.resources@[u] <= x.resources@[v],
        decreases n - b,
    {
        if x.resources[b - 1] > x.resources[b] {
            return false;
        }
        assert forall|u: int, v: int| 0 <= u < v < b + 1 && v < n implies x.resources@[u] <= x.resources@[v] by {
            if v == b && u < b - 1 {
                assert(x.resources@[u] <= x.resources@[b as int - 1]);
            }
        }
        b += 1;
    }
    let mut a: usize = 0;
    while a < n
        invariant
            i < d.partitions@.len(),
            p == d.partitions@[i as int],
            k < p.tasks@.len(),
            names == p.tasks@[k as int].resources,
            n == names@.len(),
            n == x.resources@.len(),
            fr as int == first_resource(*d, i as int),
            a <= n,
            forall|u: int| 0 <= u < a ==> #[trigger] listed_has(*d, i as int, k as int, *x, u),
        decreases n - a,
    {
        let pos = match dres_lookup(p, &names[a]) {
            Some(pos) => pos,
            None => return false,
        };
        if fr > usize::MAX - pos {
            return false;
        }
        let want = fr + pos;
        let mut v: usize = 0;
        let mut found = false;
        while v < n && !found
            invariant v <= n, n == x.resources@.len(), found ==> v < n && x.resources@[v as int] == want,
            decreases n - v + (if found { 0int } else { 1int }),
        {
            if x.resources[v] == want {
                found = true;
            } else {
                v += 1;
            }
        }
        if !found {
            return false;
        }
        assert(lists_at(*d, i as int, k as int, a as int, x.resources@[v as int] as int));
        assert(listed_has(*d, i as int, k as int, *x, a as int));
        a += 1;
    }
    let mut v: usize = 0;
    while v < n
        invariant
            i < d.partitions@.len(),
            p == d.partitions@[i as int],
            k < p.tasks@.len(),
            names == p.tasks@[k as int].resources,
            n == names@.len(),
            n == x.resources@.len(),
            fr as int == first_resource(*d, i as int),
            v <= n,
            forall|u: int| 0 <= u < v ==> #[trigger] has_listed(*d, i as int, k as int, *x, u),
        decreases n - v,
    {
        let have = x.resources[v];
        let mut a: usize = 0;
        let mut found = false;
        while a < n && !found
            invariant
                i < d.partitions@.len(),
                p == d.partitions@[i as int],
                k < p.tasks@.len(),
                names == p.tasks@[k as int].resources,
                n == names@.len(),
                fr as int == first_resource(*d, i as int),
                a <= n,
                found ==> a < n && lists_at(*d, i as int, k as int, a as int, have as int),
            decreases n - a + (if found { 0int } else { 1int }),
        {
            match dres_lookup(p, &names[a]) {
                Some(pos) => {
                    if fr <= usize::MAX - pos && fr + pos == have {
                        found = true;
                    }
                }
                None => {}
            }
            if !found {
                a += 1;
            }
        }
        if !found {
            return false;
        }
        assert(lists_at(*d, i as int, k as int, a as int, x.resources@[v as int] as int));
        assert(has_listed(*d, i as int, k as int, *x, v as int));
        v += 1;
    }
    true
}

/// The identifier `partition.task` (R25.2).
pub open spec fn dotted(a: Seq<char>, b: Seq<char>) -> Seq<char> {
    a + seq!['.'] + b
}

fn is_dotted(id: &String, a: &String, b: &String) -> (r: bool)
    ensures r ==> id@ == dotted(a@, b@),
{
    let mut s = a.clone();
    s.push('.');
    s.push_str(b.as_str());
    proof {
        assert(a@.push('.') =~= a@ + seq!['.']);
    }
    s == *id
}

/// The Task at global index `first_task(i) + k` is Task `k` of Partition
/// `i` as declared.
pub open spec fn task_from(d: Declaration, t: Target, i: int, k: int, x: GenTask) -> bool {
    let p = d.partitions@[i];
    let td = p.tasks@[k];
    let index = first_task(d, i) + k;
    &&& x.name@ == td.name@
    &&& x.id@ == dotted(p.name@, td.name@)
    &&& x.partition == i
    &&& x.index == index
    &&& x.priority == td.priority
    &&& x.fpu == td.fpu
    &&& same_texts(td.raises@, x.raises@)
    &&& states_same(td.state@, x.state@)
    &&& index < t.dispatch_irqs@.len()
    &&& x.dispatch_irq == t.dispatch_irqs@[index]
    &&& cycles_of(td.budget, t.tick_hz, t.cpu_hz, 1, x.budget_cycles as u64)
    &&& ticks_of(td.deadline, t.tick_hz, t.cpu_hz, 0, x.deadline_ticks)
    &&& release_from(d, t, p.name@, td.name@, td.release, x)
    &&& resources_from(d, i, k, x)
}

fn task_check(d: &Declaration, t: &Target, i: usize, k: usize, x: &GenTask, ft: usize, fr: usize) -> (r: bool)
    requires
        i < d.partitions@.len(),
        k < d.partitions@[i as int].tasks@.len(),
        ft as int == first_task(*d, i as int),
        fr as int == first_resource(*d, i as int),
    ensures r ==> task_from(*d, *t, i as int, k as int, *x),
{
    let p = &d.partitions[i];
    let td = &p.tasks[k];
    if ft > usize::MAX - k {
        return false;
    }
    let index = ft + k;
    if !(x.name == td.name && x.partition == i && x.index == index && x.priority == td.priority && x.fpu == td.fpu) {
        return false;
    }
    if !is_dotted(&x.id, &p.name, &td.name) || !texts_eq(&td.raises, &x.raises) || !states_eq(&td.state, &x.state) {
        return false;
    }
    if index >= t.dispatch_irqs.len() || x.dispatch_irq != t.dispatch_irqs[index] {
        return false;
    }
    match to_cycles_v(&td.budget, t.tick_hz, t.cpu_hz, 1) {
        Some(v) => {
            if v != x.budget_cycles as u64 {
                return false;
            }
        }
        None => return false,
    }
    match to_ticks_v(&td.deadline, t.tick_hz, t.cpu_hz, 0) {
        Some(v) => {
            if v != x.deadline_ticks {
                return false;
            }
        }
        None => return false,
    }
    release_check(d, t, &p.name, &td.name, &td.release, x) && resources_check(d, i, k, x, fr)
}

} // verus!

verus! {

// ------------------------------------------------------------ resources --

/// The Priorities of the Tasks of the list.
pub open spec fn priorities_of(g: Generated, acc: Seq<usize>) -> Seq<u8> {
    Seq::new(acc.len(), |a: int| g.tasks@[acc[a] as int].priority)
}

/// Task `j` lists the Resource of global index `r`.
pub open spec fn task_lists(g: Generated, j: int, r: usize) -> bool {
    g.tasks@[j].resources@.contains(r)
}

/// The Resource at global index `first_resource(i) + k` is Resource `k` of
/// Partition `i` as declared; its accessors are exactly the Tasks that
/// list it, ascending; its Ceiling is the greatest Priority among them
/// (R23.1).
pub open spec fn resource_from(d: Declaration, g: Generated, i: int, k: int, x: GenResource) -> bool {
    let p = d.partitions@[i];
    let rd = p.resources@[k];
    let index = first_resource(d, i) + k;
    &&& x.name@ == rd.name@
    &&& x.id@ == dotted(p.name@, rd.name@)
    &&& x.partition == i
    &&& x.index == index
    &&& x.ty@ == rd.ty@
    &&& x.init@ == rd.init@
    &&& opt_text(rd.invariant, x.invariant)
    &&& forall|a: int, b: int| 0 <= a < b < x.accessors@.len() ==> x.accessors@[a] < x.accessors@[b]
    &&& forall|a: int| 0 <= a < x.accessors@.len() ==> (#[trigger] x.accessors@[a]) < g.tasks@.len() && task_lists(g, x.accessors@[a] as int, x.index)
    &&& forall|j: int| 0 <= j < g.tasks@.len() && #[trigger] task_lists(g, j, x.index) ==> x.accessors@.contains(j as usize)
    &&& crate::derive_v::is_ceiling(priorities_of(g, x.accessors@), x.ceiling)
}

fn ix_in(xs: &Vec<usize>, x: usize) -> (r: bool)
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

fn resource_check(d: &Declaration, g: &Generated, i: usize, k: usize, x: &GenResource, fr: usize) -> (r: bool)
    requires i < d.partitions@.len(), k < d.partitions@[i as int].resources@.len(), fr as int == first_resource(*d, i as int),
    ensures r ==> resource_from(*d, *g, i as int, k as int, *x),
{
    let p = &d.partitions[i];
    let rd = &p.resources[k];
    if fr > usize::MAX - k {
        return false;
    }
    if !(x.name == rd.name && x.partition == i && x.index == fr + k && x.ty == rd.ty && x.init == rd.init) {
        return false;
    }
    if !is_dotted(&x.id, &p.name, &rd.name) || !opt_text_eq(&rd.invariant, &x.invariant) {
        return false;
    }
    let n = x.accessors.len();
    let mut prios: Vec<u8> = Vec::new();
    let mut a: usize = 0;
    while a < n
        invariant
            a <= n,
            n == x.accessors@.len(),
            prios@.len() == a,
            forall|u: int, v: int| 0 <= u < v < a ==> x.accessors@[u] < x.accessors@[v],
            forall|u: int| 0 <= u < a ==> (#[trigger] x.accessors@[u]) < g.tasks@.len() && task_lists(*g, x.accessors@[u] as int, x.index)
                && prios@[u] == g.tasks@[x.accessors@[u] as int].priority,
        decreases n - a,
    {
        let t = x.accessors[a];
        if t >= g.tasks.len() || !ix_in(&g.tasks[t].resources, x.index) {
            return false;
        }
        if a > 0 && x.accessors[a - 1] >= t {
            return false;
        }
        proof {
            assert forall|u: int, v: int| 0 <= u < v < a + 1 implies x.accessors@[u] < x.accessors@[v] by {
                if v == a && u < a - 1 {
                    assert(x.accessors@[u] < x.accessors@[a as int - 1]);
                }
            }
        }
        prios.push(g.tasks[t].priority);
        a += 1;
    }
    assert(prios@ =~= priorities_of(*g, x.accessors@));
    let mut j: usize = 0;
    while j < g.tasks.len()
        invariant j <= g.tasks@.len(), forall|u: int| 0 <= u < j && #[trigger] task_lists(*g, u, x.index) ==> x.accessors@.contains(u as usize),
        decreases g.tasks@.len() - j,
    {
        if ix_in(&g.tasks[j].resources, x.index) && !ix_in(&x.accessors, j) {
            return false;
        }
        j += 1;
    }
    crate::derive_v::ceiling(&prios) == x.ceiling
}

// ------------------------------------------------------------ endpoints --

/// Global index `ti` is the Task `partition.task`: a Task of that name in
/// a Partition of that name.
pub open spec fn task_named(d: Declaration, g: Generated, pn: Seq<char>, tn: Seq<char>, ti: usize) -> bool {
    &&& ti < g.tasks@.len()
    &&& g.tasks@[ti as int].name@ == tn
    &&& g.tasks@[ti as int].partition < d.partitions@.len()
    &&& d.partitions@[g.tasks@[ti as int].partition as int].name@ == pn
}

fn task_named_x(d: &Declaration, g: &Generated, pn: &String, tn: &String, ti: usize) -> (r: bool)
    ensures r == task_named(*d, *g, pn@, tn@, ti),
{
    ti < g.tasks.len() && g.tasks[ti].name == *tn && g.tasks[ti].partition < d.partitions.len() && d.partitions[g.tasks[ti].partition].name == *pn
}

/// The validation functions are the declared ones: label and path.
pub open spec fn validators_same(a: Seq<(Option<String>, String)>, b: Seq<(Option<String>, String)>) -> bool {
    a.len() == b.len() && forall|i: int| 0 <= i < a.len() ==> opt_text((#[trigger] a[i]).0, b[i].0) && a[i].1@ == b[i].1@
}

fn validators_eq(a: &Vec<(Option<String>, String)>, b: &Vec<(Option<String>, String)>) -> (r: bool)
    ensures r ==> validators_same(a@, b@),
{
    if a.len() != b.len() {
        return false;
    }
    let mut i: usize = 0;
    while i < a.len()
        invariant i <= a@.len(), a@.len() == b@.len(), forall|j: int| 0 <= j < i ==> opt_text((#[trigger] a@[j]).0, b@[j].0) && a@[j].1@ == b@[j].1@,
        decreases a@.len() - i,
    {
        if !opt_text_eq(&a[i].0, &b[i].0) || !(a[i].1 == b[i].1) {
            return false;
        }
        i += 1;
    }
    true
}

/// The Task of role `f` is of another Partition than that of role `r`, of
/// lower Criticality_Level.
pub open spec fn up(g: Generated, x: GenEndpoint, r: int, f: int) -> bool {
    let a = g.tasks@[x.roles@[r].1 as int].partition;
    let b = g.tasks@[x.roles@[f].1 as int].partition;
    a != b && crate::image_v::level_code(g.partitions@[a as int].level) < crate::image_v::level_code(g.partitions@[b as int].level)
}

/// Entry `k` of what a role receives comes from role `f` and has a
/// validation function among `v` (audit of 2026-12-20, M2).
pub open spec fn entry_validated(v: Seq<(Option<String>, String)>, rec: Seq<(Option<String>, usize)>, f: int, k: int) -> bool {
    0 <= k < rec.len() && rec[k].1 == f && has_validator(v, rec[k].0)
}

/// A validation function among `v` is for the message `l` (a label, or
/// the plain form's payload).
pub open spec fn has_validator(v: Seq<(Option<String>, String)>, l: Option<String>) -> bool {
    exists|j: int| 0 <= j < v.len() && opt_text((#[trigger] v[j]).0, l)
}

/// The role declares a validation function for a message it receives from
/// role `f`.
pub open spec fn validated_from(v: Seq<(Option<String>, String)>, rec: Seq<(Option<String>, usize)>, f: int) -> bool {
    exists|k: int| #[trigger] entry_validated(v, rec, f, k)
}

fn has_validator_x(v: &Vec<(Option<String>, String)>, l: &Option<String>) -> (r: bool)
    ensures r == has_validator(v@, *l),
{
    let mut j: usize = 0;
    while j < v.len()
        invariant j <= v@.len(), forall|q: int| 0 <= q < j ==> !opt_text((#[trigger] v@[q]).0, *l),
        decreases v@.len() - j,
    {
        if opt_text_eq(&v[j].0, l) {
            return true;
        }
        j += 1;
    }
    false
}

fn validated_from_x(v: &Vec<(Option<String>, String)>, rec: &Vec<(Option<String>, usize)>, f: usize) -> (r: bool)
    ensures r == validated_from(v@, rec@, f as int),
{
    let mut k: usize = 0;
    while k < rec.len()
        invariant k <= rec@.len(), forall|q: int| 0 <= q < k ==> !entry_validated(v@, rec@, f as int, q),
        decreases rec@.len() - k,
    {
        if rec[k].1 == f && has_validator_x(v, &rec[k].0) {
            assert(entry_validated(v@, rec@, f as int, k as int));
            return true;
        }
        k += 1;
    }
    false
}

/// What a role of a plain Endpoint of two roles receives: the payload,
/// from the other role.
pub open spec fn plain_received(rec: Seq<(Option<String>, usize)>, r: int) -> bool {
    rec.len() == 1 && rec[0].0 is None && rec[0].1 == 1 - r
}

/// The gates of a role: the declared `after`, then at most the Endpoint
/// whose arrival releases the role's Task.
pub open spec fn after_from(declared: Seq<String>, derived: Seq<String>, source: Option<ReleaseSource>) -> bool {
    &&& declared.len() <= derived.len() <= declared.len() + 1
    &&& forall|a: int| 0 <= a < declared.len() ==> (#[trigger] declared[a])@ == derived[a]@
    &&& derived.len() == declared.len() + 1 ==> src_ep(source) is Some && src_ep(source).unwrap().0 == derived[declared.len() as int]@
}

/// Role `r` of the derived Endpoint `x` is the declared one.
pub open spec fn role_from(d: Declaration, g: Generated, ed: EndpointDecl, x: GenEndpoint, r: int) -> bool {
    let rd = ed.roles@[r];
    let ti = x.roles@[r].1;
    &&& x.roles@[r].0@ == rd.role@
    &&& task_named(d, g, rd.partition@, rd.task@, ti)
    &&& g.tasks@[ti as int].partition < g.partitions@.len()
    &&& x.ops@[r] == rd.ops
    &&& validators_same(rd.validate@, x.validators@[r]@)
    &&& x.validates@[r]@.len() == x.roles@.len()
    &&& (forall|f: int| 0 <= f < x.roles@.len() ==> #[trigger] x.validates@[r]@[f] == (up(g, x, r, f) && validated_from(rd.validate@, x.received@[r]@, f)))
    &&& (ed.protocol is None && ed.roles@.len() == 2 ==> plain_received(x.received@[r]@, r))
    &&& x.release@[r] == (src_ep(g.tasks@[ti as int].source) == Some((x.name@, x.roles@[r].0@)))
    &&& after_from(rd.after@, x.after@[r]@, g.tasks@[ti as int].source)
}

/// Endpoint `e` of the derived configuration is the declared one.
pub open spec fn endpoint_from(d: Declaration, g: Generated, e: int, x: GenEndpoint) -> bool {
    let ed = d.endpoints@[e];
    let n = ed.roles@.len();
    &&& x.name@ == ed.name@
    &&& x.index == e
    &&& x.ty@ == ed.ty@
    &&& opt_text(ed.protocol, x.protocol)
    &&& x.capacity == ed.capacity
    &&& x.payload == ed.payload
    &&& x.roles@.len() == n
    &&& x.ops@.len() == n
    &&& x.validators@.len() == n
    &&& x.validates@.len() == n
    &&& x.received@.len() == n
    &&& x.release@.len() == n
    &&& x.after@.len() == n
    &&& forall|r: int| 0 <= r < n ==> #[trigger] role_from(d, g, ed, x, r)
}

fn src_is(y: &Option<ReleaseSource>, endpoint: &String, role: &String) -> (r: bool)
    ensures r == (src_ep(*y) == Some((endpoint@, role@))),
{
    match y {
        Some(ReleaseSource::Endpoint { endpoint: e, role: q }) => *e == *endpoint && *q == *role,
        _ => false,
    }
}

fn role_check(d: &Declaration, g: &Generated, ed: &EndpointDecl, x: &GenEndpoint, r: usize) -> (ok: bool)
    requires
        r < ed.roles@.len(),
        x.roles@.len() == ed.roles@.len(),
        x.ops@.len() == ed.roles@.len(),
        x.validators@.len() == ed.roles@.len(),
        x.validates@.len() == ed.roles@.len(),
        x.received@.len() == ed.roles@.len(),
        x.release@.len() == ed.roles@.len(),
        x.after@.len() == ed.roles@.len(),
        forall|q: int| 0 <= q < x.roles@.len() ==> (#[trigger] x.roles@[q]).1 < g.tasks@.len() && g.tasks@[x.roles@[q].1 as int].partition < g.partitions@.len(),
    ensures ok ==> role_from(*d, *g, *ed, *x, r as int),
{
    let rd = &ed.roles[r];
    let n = x.roles.len();
    let ti = x.roles[r].1;
    if !(x.roles[r].0 == rd.role) || !task_named_x(d, g, &rd.partition, &rd.task, ti) || x.ops[r] != rd.ops {
        return false;
    }
    if !validators_eq(&rd.validate, &x.validators[r]) || x.validates[r].len() != n {
        return false;
    }
    if ed.protocol.is_none() && n == 2 {
        let rec = &x.received[r];
        if !(rec.len() == 1 && rec[0].0.is_none() && rec[0].1 == 1 - r) {
            return false;
        }
    }
    let pa = g.tasks[ti].partition;
    let la = crate::image_v::level_of_x(&g.partitions[pa].level);
    let mut f: usize = 0;
    while f < n
        invariant
            f <= n,
            n == x.roles@.len(),
            r < n,
            ti == x.roles@[r as int].1,
            pa == g.tasks@[ti as int].partition,
            la == crate::image_v::level_code(g.partitions@[pa as int].level),
            x.validates@.len() == n,
            x.validates@[r as int]@.len() == n,
            x.received@.len() == n,
            forall|q: int| 0 <= q < x.roles@.len() ==> (#[trigger] x.roles@[q]).1 < g.tasks@.len() && g.tasks@[x.roles@[q].1 as int].partition < g.partitions@.len(),
            forall|q: int| 0 <= q < f ==> #[trigger] x.validates@[r as int]@[q] == (up(*g, *x, r as int, q) && validated_from(rd.validate@, x.received@[r as int]@, q)),
        decreases n - f,
    {
        assert(x.roles@[f as int].1 < g.tasks@.len());
        let pb = g.tasks[x.roles[f].1].partition;
        let lb = crate::image_v::level_of_x(&g.partitions[pb].level);
        if x.validates[r][f] != (pa != pb && la < lb && validated_from_x(&rd.validate, &x.received[r], f)) {
            return false;
        }
        f += 1;
    }
    if x.release[r] != src_is(&g.tasks[ti].source, &x.name, &x.roles[r].0) {
        return false;
    }
    let nd = rd.after.len();
    let na = x.after[r].len();
    if na < nd || na - nd > 1 {
        return false;
    }
    let mut a: usize = 0;
    while a < nd
        invariant
            a <= nd,
            nd == rd.after@.len(),
            r < x.after@.len(),
            nd <= x.after@[r as int]@.len(),
            forall|q: int| 0 <= q < a ==> (#[trigger] rd.after@[q])@ == x.after@[r as int]@[q]@,
        decreases nd - a,
    {
        if !(rd.after[a] == x.after[r][a]) {
            return false;
        }
        a += 1;
    }
    if na - nd == 1 {
        match &g.tasks[ti].source {
            Some(ReleaseSource::Endpoint { endpoint, .. }) => {
                if !(*endpoint == x.after[r][nd]) {
                    return false;
                }
            }
            _ => return false,
        }
    }
    true
}

fn endpoint_check(d: &Declaration, g: &Generated, e: usize, x: &GenEndpoint) -> (ok: bool)
    requires e < d.endpoints@.len(),
    ensures ok ==> endpoint_from(*d, *g, e as int, *x),
{
    let ed = &d.endpoints[e];
    let n = ed.roles.len();
    if !(x.name == ed.name && x.index == e && x.ty == ed.ty && opt_text_eq(&ed.protocol, &x.protocol) && x.capacity == ed.capacity && x.payload == ed.payload) {
        return false;
    }
    if !(x.roles.len() == n && x.ops.len() == n && x.validators.len() == n && x.validates.len() == n && x.received.len() == n && x.release.len() == n && x.after.len() == n) {
        return false;
    }
    let mut q: usize = 0;
    while q < n
        invariant
            q <= n,
            n == x.roles@.len(),
            forall|u: int| 0 <= u < q ==> (#[trigger] x.roles@[u]).1 < g.tasks@.len() && g.tasks@[x.roles@[u].1 as int].partition < g.partitions@.len(),
        decreases n - q,
    {
        let ti = x.roles[q].1;
        if ti >= g.tasks.len() || g.tasks[ti].partition >= g.partitions.len() {
            return false;
        }
        q += 1;
    }
    let mut r: usize = 0;
    while r < n
        invariant
            e < d.endpoints@.len(),
            ed == d.endpoints@[e as int],
            r <= n,
            n == ed.roles@.len(),
            x.roles@.len() == n,
            x.ops@.len() == n,
            x.validators@.len() == n,
            x.validates@.len() == n,
            x.received@.len() == n,
            x.release@.len() == n,
            x.after@.len() == n,
            forall|u: int| 0 <= u < n ==> (#[trigger] x.roles@[u]).1 < g.tasks@.len() && g.tasks@[x.roles@[u].1 as int].partition < g.partitions@.len(),
            forall|u: int| 0 <= u < r ==> #[trigger] role_from(*d, *g, *ed, *x, u),
        decreases n - r,
    {
        if !role_check(d, g, ed, x, r) {
            return false;
        }
        r += 1;
    }
    true
}

// --------------------------------------------------------------- chains --

/// The Endpoint has a role bound to the Task of the global index.
pub open spec fn ep_has(x: GenEndpoint, t: usize) -> bool {
    exists|r: int| 0 <= r < x.roles@.len() && (#[trigger] x.roles@[r]).1 == t
}

fn ep_has_x(x: &GenEndpoint, t: usize) -> (r: bool)
    ensures r == ep_has(*x, t),
{
    let mut i: usize = 0;
    while i < x.roles.len()
        invariant i <= x.roles@.len(), forall|q: int| 0 <= q < i ==> (#[trigger] x.roles@[q]).1 != t,
        decreases x.roles@.len() - i,
    {
        if x.roles[i].1 == t {
            return true;
        }
        i += 1;
    }
    false
}

/// `e` is the first Endpoint with a role of each of the two Tasks.
pub open spec fn first_connecting(g: Generated, a: usize, b: usize, e: usize) -> bool {
    &&& e < g.endpoints@.len()
    &&& ep_has(g.endpoints@[e as int], a)
    &&& ep_has(g.endpoints@[e as int], b)
    &&& forall|q: int| 0 <= q < e ==> !(ep_has(#[trigger] g.endpoints@[q], a) && ep_has(g.endpoints@[q], b))
}

/// `e` is the Endpoint of the name, and has a role of each of the two Tasks.
pub open spec fn named_connecting(g: Generated, a: usize, b: usize, e: usize, name: Seq<char>) -> bool {
    &&& e < g.endpoints@.len()
    &&& g.endpoints@[e as int].name@ == name
    &&& ep_has(g.endpoints@[e as int], a)
    &&& ep_has(g.endpoints@[e as int], b)
}

/// The Endpoint of a hop (2026-12-05, the audit's finding 48): the one the
/// declaration names for it, or, for a hop without a name, the first that
/// connects its two Tasks. Until this date every hop was the first
/// connecting Endpoint; a declaration that names none derives as before.
pub open spec fn hop_from(g: Generated, via: Option<String>, a: usize, b: usize, e: usize) -> bool {
    match via {
        Some(name) => named_connecting(g, a, b, e, name@),
        None => first_connecting(g, a, b, e),
    }
}

/// Chain `c` of the derived configuration is the declared one (R41.4).
pub open spec fn chain_from(d: Declaration, g: Generated, c: int, x: GenChain) -> bool {
    let cd = d.chains@[c];
    &&& x.name@ == cd.name@
    &&& x.tasks@.len() == cd.tasks@.len()
    &&& (forall|h: int| 0 <= h < x.tasks@.len() ==> task_named(d, g, (#[trigger] cd.tasks@[h]).0@, cd.tasks@[h].1@, x.tasks@[h]))
    &&& x.tasks@.len() >= 1 ==> x.endpoints@.len() == x.tasks@.len() - 1
    &&& x.tasks@.len() >= 1 ==> cd.via@.len() == x.tasks@.len() - 1
    &&& (forall|h: int| 0 <= h < x.endpoints@.len() && h + 1 < x.tasks@.len() ==> hop_from(g, cd.via@[h], x.tasks@[h], x.tasks@[h + 1], #[trigger] x.endpoints@[h]))
    &&& ticks_of(cd.deadline, g.target.tick_hz, g.target.cpu_hz, 0, x.deadline_ticks)
}

fn chain_check(d: &Declaration, g: &Generated, c: usize, x: &GenChain) -> (ok: bool)
    requires c < d.chains@.len(),
    ensures ok ==> chain_from(*d, *g, c as int, *x),
{
    let cd = &d.chains[c];
    let n = x.tasks.len();
    if !(x.name == cd.name) || n != cd.tasks.len() {
        return false;
    }
    let mut h: usize = 0;
    while h < n
        invariant
            c < d.chains@.len(),
            cd == d.chains@[c as int],
            h <= n,
            n == x.tasks@.len(),
            n == cd.tasks@.len(),
            forall|u: int| 0 <= u < h ==> task_named(*d, *g, (#[trigger] cd.tasks@[u]).0@, cd.tasks@[u].1@, x.tasks@[u]),
        decreases n - h,
    {
        if !task_named_x(d, g, &cd.tasks[h].0, &cd.tasks[h].1, x.tasks[h]) {
            return false;
        }
        h += 1;
    }
    if n >= 1 && (x.endpoints.len() != n - 1 || cd.via.len() != n - 1) {
        return false;
    }
    let m = x.endpoints.len();
    let mut h: usize = 0;
    while h < m
        invariant
            h <= m,
            m == x.endpoints@.len(),
            n == x.tasks@.len(),
            n >= 1 ==> cd.via@.len() == n - 1,
            cd == d.chains@[c as int],
            forall|u: int| 0 <= u < h && u + 1 < n ==> hop_from(*g, cd.via@[u], x.tasks@[u], x.tasks@[u + 1], #[trigger] x.endpoints@[u]),
        decreases m - h,
    {
        if h + 1 < n {
            let (a, b, e) = (x.tasks[h], x.tasks[h + 1], x.endpoints[h]);
            if e >= g.endpoints.len() || !ep_has_x(&g.endpoints[e], a) || !ep_has_x(&g.endpoints[e], b) {
                return false;
            }
            match &cd.via[h] {
                Some(name) => {
                    if !(g.endpoints[e].name == *name) {
                        return false;
                    }
                }
                None => {
                    let mut q: usize = 0;
                    while q < e
                        invariant q <= e, e < g.endpoints@.len(), forall|u: int| 0 <= u < q ==> !(ep_has(#[trigger] g.endpoints@[u], a) && ep_has(g.endpoints@[u], b)),
                        decreases e - q,
                    {
                        if ep_has_x(&g.endpoints[q], a) && ep_has_x(&g.endpoints[q], b) {
                            return false;
                        }
                        q += 1;
                    }
                }
            }
        }
        h += 1;
    }
    match to_ticks_v(&cd.deadline, g.target.tick_hz, g.target.cpu_hz, 0) {
        Some(v) => v == x.deadline_ticks,
        None => false,
    }
}

// ----------------------------------------------------------------- ppi --

/// Partition `q` lists the peripheral.
pub open spec fn plists(d: Declaration, q: int, name: Seq<char>) -> bool {
    exists|a: int| 0 <= a < d.partitions@[q].peripherals@.len() && (#[trigger] d.partitions@[q].peripherals@[a])@ == name
}

fn plists_x(d: &Declaration, q: usize, name: &String) -> (r: bool)
    requires q < d.partitions@.len(),
    ensures r == plists(*d, q as int, name@),
{
    let ps = &d.partitions[q].peripherals;
    let mut a: usize = 0;
    while a < ps.len()
        invariant q < d.partitions@.len(), ps == d.partitions@[q as int].peripherals, a <= ps@.len(), forall|u: int| 0 <= u < a ==> (#[trigger] ps@[u])@ != name@,
        decreases ps@.len() - a,
    {
        if ps[a] == *name {
            return true;
        }
        a += 1;
    }
    false
}

/// The owner is the first Partition that lists the peripheral, none when
/// none does.
pub open spec fn owner_from(d: Declaration, name: Seq<char>, owner: Option<usize>) -> bool {
    match owner {
        Some(o) => o < d.partitions@.len() && plists(d, o as int, name) && forall|q: int| 0 <= q < o ==> !#[trigger] plists(d, q, name),
        None => forall|q: int| 0 <= q < d.partitions@.len() ==> !#[trigger] plists(d, q, name),
    }
}

/// A register of a fixed PPI channel is the declared one, at the address
/// of the Target's peripheral (PM33).
pub open spec fn reg_from(d: Declaration, t: Target, rd: PpiRef, x: GenPpiReg) -> bool {
    &&& x.peripheral@ == rd.peripheral@
    &&& x.offset == rd.offset
    &&& exists|k: int| #[trigger] tper_first(t, rd.peripheral@, k) && x.address as int == t.peripherals@[k].window_base + rd.offset
    &&& owner_from(d, rd.peripheral@, x.owner)
}

fn reg_check(d: &Declaration, t: &Target, rd: &PpiRef, x: &GenPpiReg) -> (ok: bool)
    ensures ok ==> reg_from(*d, *t, *rd, *x),
{
    if !(x.peripheral == rd.peripheral) || x.offset != rd.offset {
        return false;
    }
    match tper_lookup(t, &rd.peripheral) {
        Some(k) => {
            let base = t.peripherals[k].window_base;
            if base > u32::MAX - rd.offset || x.address != base + rd.offset {
                return false;
            }
            assert(tper_first(*t, rd.peripheral@, k as int));
        }
        None => return false,
    }
    let limit = match x.owner {
        Some(o) => {
            if o >= d.partitions.len() || !plists_x(d, o, &rd.peripheral) {
                return false;
            }
            o
        }
        None => d.partitions.len(),
    };
    let mut q: usize = 0;
    while q < limit
        invariant q <= limit, limit <= d.partitions@.len(), forall|u: int| 0 <= u < q ==> !#[trigger] plists(*d, u, rd.peripheral@),
        decreases limit - q,
    {
        if plists_x(d, q, &rd.peripheral) {
            return false;
        }
        q += 1;
    }
    true
}

pub open spec fn ppi_from(d: Declaration, t: Target, c: int, x: GenPpi) -> bool {
    let cd = d.ppi@[c];
    &&& x.name@ == cd.name@
    &&& x.channel as int == c
    &&& reg_from(d, t, cd.event, x.event)
    &&& reg_from(d, t, cd.task, x.task)
    &&& match cd.fork {
        Some(f) => x.fork is Some && reg_from(d, t, f, x.fork.unwrap()),
        None => x.fork is None,
    }
}

fn ppi_check(d: &Declaration, t: &Target, c: usize, x: &GenPpi) -> (ok: bool)
    requires c < d.ppi@.len(),
    ensures ok ==> ppi_from(*d, *t, c as int, *x),
{
    let cd = &d.ppi[c];
    if !(x.name == cd.name) || x.channel as usize != c {
        return false;
    }
    if !reg_check(d, t, &cd.event, &x.event) || !reg_check(d, t, &cd.task, &x.task) {
        return false;
    }
    match (&cd.fork, &x.fork) {
        (Some(f), Some(y)) => reg_check(d, t, f, y),
        (None, None) => true,
        _ => false,
    }
}

// -------------------------------------------------------------- scalars --

/// The Tasks with a release event: a Periodic_Task, or a Sporadic_Task
/// that defers (R9.4).
pub open spec fn wants_of(g: Generated) -> Seq<bool> {
    Seq::new(g.tasks@.len(), |j: int| g.tasks@[j].kind is Periodic || g.tasks@[j].mit_policy is Defer)
}

pub open spec fn slots_of_tasks(g: Generated) -> Seq<crate::derive_v::Slots> {
    Seq::new(g.tasks@.len(), |j: int| crate::derive_v::Slots { release: g.tasks@[j].slot_release, deadline: g.tasks@[j].slot_deadline, budget: g.tasks@[j].slot_budget })
}

pub open spec fn scalars_from(d: Declaration, g: Generated) -> bool {
    &&& g.variant@ == d.variant@
    &&& g.safe_state@ == d.safe_state@
    &&& g.log_capacity == d.log_capacity as usize
    &&& g.fp_flush_to_zero == d.fp_flush_to_zero
    &&& ticks_of(d.operating_duration, g.target.tick_hz, g.target.cpu_hz, 0, g.operating_duration_ticks)
    &&& crate::derive_v::plan_ok(wants_of(g), slots_of_tasks(g), g.slot_count as int)
    // R9.4, R23.4 (the audit's low finding 57, 2026-12-05): the timer
    // queue has one slot per declared timed event (two per Task, a third
    // for a periodic Task or a deferring one) and the Kernel's two, and
    // no more. The check compared the count before; the statement did
    // not say so.
    &&& g.slot_count as int == crate::derive_v::taken(wants_of(g), g.tasks@.len() as int) + 2
}

fn scalars_check(d: &Declaration, g: &Generated) -> (ok: bool)
    ensures ok ==> scalars_from(*d, *g),
{
    if !(g.variant == d.variant && g.safe_state == d.safe_state && g.log_capacity == d.log_capacity as usize && g.fp_flush_to_zero == d.fp_flush_to_zero) {
        return false;
    }
    match to_ticks_v(&d.operating_duration, g.target.tick_hz, g.target.cpu_hz, 0) {
        Some(v) => {
            if v != g.operating_duration_ticks {
                return false;
            }
        }
        None => return false,
    }
    let n = g.tasks.len();
    let mut wants: Vec<bool> = Vec::new();
    let mut j: usize = 0;
    while j < n
        invariant j <= n, n == g.tasks@.len(), wants@.len() == j, forall|u: int| 0 <= u < j ==> #[trigger] wants@[u] == wants_of(*g)[u],
        decreases n - j,
    {
        let periodic = match g.tasks[j].kind {
            crate::derive::Kind::Periodic => true,
            crate::derive::Kind::Sporadic => false,
        };
        let defer = match g.tasks[j].mit_policy {
            MitPolicy::Defer => true,
            MitPolicy::Discard => false,
        };
        wants.push(periodic || defer);
        j += 1;
    }
    assert(wants@ =~= wants_of(*g));
    let (plan, count) = match crate::derive_v::slot_plan(&wants) {
        Some(x) => x,
        None => return false,
    };
    if count as usize != g.slot_count {
        return false;
    }
    assert(plan@.len() == n);
    let mut j: usize = 0;
    while j < n
        invariant j <= n, n == g.tasks@.len(), plan@.len() == n, forall|u: int| 0 <= u < j ==> #[trigger] plan@[u] == slots_of_tasks(*g)[u],
        decreases n - j,
    {
        let t = &g.tasks[j];
        if plan[j].release != t.slot_release || plan[j].deadline != t.slot_deadline || plan[j].budget != t.slot_budget {
            return false;
        }
        j += 1;
    }
    assert(plan@ =~= slots_of_tasks(*g));
    true
}

// ------------------------------------------------------------ the whole --

/// Task `k` of Partition `i` stands at its global index.
pub open spec fn task_placed(d: Declaration, g: Generated, i: int, k: int) -> bool {
    first_task(d, i) + k < g.tasks@.len() && task_from(d, *g.target, i, k, g.tasks@[first_task(d, i) + k])
}

/// Resource `k` of Partition `i` stands at its global index.
pub open spec fn resource_placed(d: Declaration, g: Generated, i: int, k: int) -> bool {
    first_resource(d, i) + k < g.resources@.len() && resource_from(d, g, i, k, g.resources@[first_resource(d, i) + k])
}

// ---------------------------------------------------- Endpoint storage --
//
// 2026-12-03 (the audit's finding: no statement said that two Endpoints'
// storage ranges share no byte; the offsets are a running sum computed in
// plain Rust).

/// The bytes of an Endpoint's Kernel storage: one channel per ordered pair
/// of roles, each of `capacity` messages of `payload` bytes.
pub open spec fn ep_bytes(x: GenEndpoint) -> int {
    x.roles@.len() * x.roles@.len() * x.capacity as int * x.payload as int
}

/// The storage of the Endpoints before `e`, in order.
pub open spec fn storage_before(g: Generated, e: int) -> int
    decreases e,
{
    if e <= 0 {
        0
    } else {
        storage_before(g, e - 1) + ep_bytes(g.endpoints@[e - 1])
    }
}

/// Every Endpoint's storage begins where the storage of the Endpoints
/// before it ends, and the total is the sum.
pub open spec fn storage_laid_out(g: Generated) -> bool {
    &&& forall|e: int| 0 <= e < g.endpoints@.len() ==> (#[trigger] g.endpoints@[e]).storage as int == storage_before(g, e)
    &&& g.endpoint_storage_bytes as int == storage_before(g, g.endpoints@.len() as int)
}

/// **Two Endpoints' storage ranges share no byte**: the earlier one's
/// range ends at or before the later one's begins.
pub proof fn lemma_storage_disjoint(g: Generated, a: int, b: int)
    requires storage_laid_out(g), 0 <= a < b < g.endpoints@.len(),
    ensures g.endpoints@[a].storage as int + ep_bytes(g.endpoints@[a]) <= g.endpoints@[b].storage as int,
{
    lemma_storage_before_grows(g, a + 1, b);
}

proof fn lemma_storage_before_grows(g: Generated, m: int, n: int)
    requires 0 <= m <= n,
    ensures storage_before(g, m) <= storage_before(g, n),
    decreases n - m,
{
    if m < n {
        lemma_storage_before_grows(g, m, n - 1);
        let x = g.endpoints@[n - 1];
        assert(ep_bytes(x) >= 0) by (nonlinear_arith)
            requires x.roles@.len() >= 0, x.capacity >= 0, x.payload >= 0, ep_bytes(x) == x.roles@.len() * x.roles@.len() * x.capacity as int * x.payload as int;
    }
}

/// Decides `storage_laid_out` (it returns for every value; a count of
/// roles beyond 65,535 is refused, far past any accepted Endpoint's).
fn storage_check(g: &Generated) -> (ok: bool)
    ensures ok ==> storage_laid_out(*g),
{
    let n = g.endpoints.len();
    let mut acc: u128 = 0;
    let mut e: usize = 0;
    while e < n
        invariant
            e <= n, n == g.endpoints@.len(),
            acc as int == storage_before(*g, e as int), acc <= 0xFFFF_FFFF,
            forall|u: int| 0 <= u < e ==> (#[trigger] g.endpoints@[u]).storage as int == storage_before(*g, u),
        decreases n - e,
    {
        let x = &g.endpoints[e];
        if x.storage as u128 != acc {
            return false;
        }
        let r = x.roles.len();
        if r > 0xFFFF {
            return false;
        }
        let r = r as u128;
        assert(r * r <= 0xFFFF * 0xFFFF && r * r * (x.capacity as u128) <= 0xFFFF * 0xFFFF * 0xFFFF_FFFF
            && r * r * (x.capacity as u128) * (x.payload as u128) <= 0xFFFF * 0xFFFF * 0xFFFF_FFFF * 0xFFFF_FFFF) by (nonlinear_arith)
            requires r <= 0xFFFF, x.capacity <= 0xFFFF_FFFF, x.payload <= 0xFFFF_FFFF;
        let bytes: u128 = r * r * (x.capacity as u128) * (x.payload as u128);
        assert(bytes as int == ep_bytes(*x));
        if acc + bytes > 0xFFFF_FFFF {
            return false;
        }
        acc = acc + bytes;
        e += 1;
    }
    g.endpoint_storage_bytes as u128 == acc
}

/// **What was derived is what was declared.**
pub open spec fn derives(d: Declaration, g: Generated) -> bool {
    let n = d.partitions@.len() as int;
    &&& g.partitions@.len() == n
    &&& (forall|i: int| 0 <= i < n ==> partition_from(d, i, #[trigger] g.partitions@[i]))
    &&& g.tasks@.len() == first_task(d, n)
    &&& (forall|i: int, k: int| 0 <= i < n && 0 <= k < d.partitions@[i].tasks@.len() ==> #[trigger] task_placed(d, g, i, k))
    &&& g.resources@.len() == first_resource(d, n)
    &&& (forall|i: int, k: int| 0 <= i < n && 0 <= k < d.partitions@[i].resources@.len() ==> #[trigger] resource_placed(d, g, i, k))
    &&& g.endpoints@.len() == d.endpoints@.len()
    &&& (forall|e: int| 0 <= e < g.endpoints@.len() ==> endpoint_from(d, g, e, #[trigger] g.endpoints@[e]))
    // 2026-12-03: the Endpoints' storage is laid out in order, so no two
    // Endpoints share a byte of it (`lemma_storage_disjoint`).
    &&& storage_laid_out(g)
    &&& g.chains@.len() == d.chains@.len()
    &&& (forall|c: int| 0 <= c < g.chains@.len() ==> chain_from(d, g, c, #[trigger] g.chains@[c]))
    &&& g.ppi@.len() == d.ppi@.len()
    &&& (forall|c: int| 0 <= c < g.ppi@.len() ==> ppi_from(d, *g.target, c, #[trigger] g.ppi@[c]))
    &&& scalars_from(d, g)
}

/// Compares what `derive` produced with the declaration: `true` only when
/// `derives`. It returns for every pair.
pub fn derived_ok(d: &Declaration, g: &Generated) -> (ok: bool)
    ensures ok ==> derives(*d, *g),
{
    let n = d.partitions.len();
    if g.partitions.len() != n {
        return false;
    }
    let mut ft: usize = 0;
    let mut fr: usize = 0;
    let mut i: usize = 0;
    while i < n
        invariant
            i <= n,
            n == d.partitions@.len(),
            g.partitions@.len() == n,
            ft as int == first_task(*d, i as int),
            fr as int == first_resource(*d, i as int),
            ft <= g.tasks@.len(),
            fr <= g.resources@.len(),
            forall|u: int| 0 <= u < i ==> partition_from(*d, u, #[trigger] g.partitions@[u]),
            forall|u: int, k: int| 0 <= u < i && 0 <= k < d.partitions@[u].tasks@.len() ==> #[trigger] task_placed(*d, *g, u, k),
            forall|u: int, k: int| 0 <= u < i && 0 <= k < d.partitions@[u].resources@.len() ==> #[trigger] resource_placed(*d, *g, u, k),
        decreases n - i,
    {
        if !partition_check(d, i, &g.partitions[i], ft, fr) {
            return false;
        }
        let nt = d.partitions[i].tasks.len();
        let nr = d.partitions[i].resources.len();
        let (gt, gr) = (g.tasks.len(), g.resources.len());
        if nt > gt - ft || nr > gr - fr {
            return false;
        }
        let mut k: usize = 0;
        while k < nt
            invariant
                i < n,
                n == d.partitions@.len(),
                nt == d.partitions@[i as int].tasks@.len(),
                ft as int == first_task(*d, i as int),
                fr as int == first_resource(*d, i as int),
                gt == g.tasks@.len(),
                ft + nt <= gt,
                k <= nt,
                forall|v: int| 0 <= v < k ==> #[trigger] task_placed(*d, *g, i as int, v),
            decreases nt - k,
        {
            if !task_check(d, g.target, i, k, &g.tasks[ft + k], ft, fr) {
                return false;
            }
            k += 1;
        }
        let mut k: usize = 0;
        while k < nr
            invariant
                i < n,
                n == d.partitions@.len(),
                nr == d.partitions@[i as int].resources@.len(),
                fr as int == first_resource(*d, i as int),
                gr == g.resources@.len(),
                fr + nr <= gr,
                k <= nr,
                forall|v: int| 0 <= v < k ==> #[trigger] resource_placed(*d, *g, i as int, v),
            decreases nr - k,
        {
            if !resource_check(d, g, i, k, &g.resources[fr + k], fr) {
                return false;
            }
            k += 1;
        }
        ft = ft + nt;
        fr = fr + nr;
        i += 1;
    }
    if g.tasks.len() != ft || g.resources.len() != fr {
        return false;
    }
    if g.endpoints.len() != d.endpoints.len() || g.chains.len() != d.chains.len() || g.ppi.len() != d.ppi.len() {
        return false;
    }
    let mut e: usize = 0;
    while e < g.endpoints.len()
        invariant e <= g.endpoints@.len(), g.endpoints@.len() == d.endpoints@.len(), forall|u: int| 0 <= u < e ==> endpoint_from(*d, *g, u, #[trigger] g.endpoints@[u]),
        decreases g.endpoints@.len() - e,
    {
        if !endpoint_check(d, g, e, &g.endpoints[e]) {
            return false;
        }
        e += 1;
    }
    if !storage_check(g) {
        return false;
    }
    let mut c: usize = 0;
    while c < g.chains.len()
        invariant c <= g.chains@.len(), g.chains@.len() == d.chains@.len(), forall|u: int| 0 <= u < c ==> chain_from(*d, *g, u, #[trigger] g.chains@[u]),
        decreases g.chains@.len() - c,
    {
        if !chain_check(d, g, c, &g.chains[c]) {
            return false;
        }
        c += 1;
    }
    let mut c: usize = 0;
    while c < g.ppi.len()
        invariant c <= g.ppi@.len(), g.ppi@.len() == d.ppi@.len(), forall|u: int| 0 <= u < c ==> ppi_from(*d, *g.target, u, #[trigger] g.ppi@[u]),
        decreases g.ppi@.len() - c,
    {
        if !ppi_check(d, g.target, c, &g.ppi[c]) {
            return false;
        }
        c += 1;
    }
    scalars_check(d, g)
}

} // verus!
