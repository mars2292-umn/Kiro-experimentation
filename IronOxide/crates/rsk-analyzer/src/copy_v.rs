//! The copy of the parsed inputs into the structures `front_v` reads,
//! verified (2026-11-29).

use vstd::prelude::*;

use rsk_model::task_model as tm;
use rsk_model::wcet as wc;

use crate::front_v::{ChainF, ChanF, EpF, Front, HopF, Par, PartF, Rec, ResF, RoleF, TaskF, Timing};

verus! {

#[verifier::external_type_specification]
pub struct ExMeasured(wc::Measured);

#[verifier::external_type_specification]
pub struct ExWcetRecord(wc::WcetRecord);

#[verifier::external_type_specification]
pub struct ExWcetSet(wc::WcetSet);

#[verifier::external_type_specification]
pub struct ExKernelTimingParameter(wc::KernelTimingParameter);

#[verifier::external_type_specification]
pub struct ExKernelTiming(wc::KernelTiming);

/// The observed maximum of a record or parameter that carries one.
pub open spec fn observed_of(m: Option<wc::Measured>) -> Option<u64> {
    match m {
        Some(x) => Some(x.max_observed),
        None => None,
    }
}

/// The margin stated with that maximum, in percent (0 with none).
pub open spec fn margin_of(m: Option<wc::Measured>) -> u64 {
    match m {
        Some(x) => x.margin_percent,
        None => 0,
    }
}

/// `v` holds what the checks read of the WCET_Record `r`.
pub open spec fn rec_is(r: wc::WcetRecord, v: Rec) -> bool {
    &&& v.item@ == r.item@
    &&& v.wcet == r.wcet_cycles
    &&& v.method@ == r.method@
    &&& v.binary_hash@ == r.binary_hash@
    &&& v.clock_hz == r.clock_hz
    &&& v.icache@ == r.icache@
    &&& v.observed == observed_of(r.measured)
    &&& v.margin == margin_of(r.measured)
}

pub fn recs_of(w: &wc::WcetSet) -> (out: Vec<Rec>)
    ensures out@.len() == w.records@.len(), forall|i: int| 0 <= i < out@.len() ==> rec_is(w.records@[i], #[trigger] out@[i]),
{
    let mut out: Vec<Rec> = Vec::new();
    let mut i: usize = 0;
    while i < w.records.len()
        invariant i <= w.records@.len(), out@.len() == i, forall|j: int| 0 <= j < i ==> rec_is(w.records@[j], #[trigger] out@[j]),
        decreases w.records@.len() - i,
    {
        let r = &w.records[i];
        out.push(Rec {
            item: r.item.clone(),
            wcet: r.wcet_cycles,
            method: r.method.clone(),
            binary_hash: r.binary_hash.clone(),
            clock_hz: r.clock_hz,
            icache: r.icache.clone(),
            observed: match &r.measured {
                Some(m) => Some(m.max_observed),
                None => None,
            },
            margin: match &r.measured {
                Some(m) => m.margin_percent,
                None => 0,
            },
        });
        i += 1;
    }
    out
}

/// `v` holds what the checks read of the Kernel_Timing_Parameter `p`.
pub open spec fn par_is(p: wc::KernelTimingParameter, v: Par) -> bool {
    &&& v.symbol@ == p.symbol@
    &&& v.cycles == p.cycles
    &&& v.method@ == p.method@
    &&& v.observed == observed_of(p.measured)
    &&& v.margin == margin_of(p.measured)
}

pub open spec fn timing_is(t: wc::KernelTiming, v: Timing) -> bool {
    &&& v.binary_hash@ == t.binary_hash@
    &&& v.clock_hz == t.clock_hz
    &&& v.icache@ == t.icache@
    &&& v.parameters@.len() == t.parameters@.len()
    &&& forall|i: int| 0 <= i < v.parameters@.len() ==> par_is(t.parameters@[i], #[trigger] v.parameters@[i])
}

pub fn timing_of(t: &wc::KernelTiming) -> (v: Timing)
    ensures timing_is(*t, v),
{
    let mut parameters: Vec<Par> = Vec::new();
    let mut i: usize = 0;
    while i < t.parameters.len()
        invariant i <= t.parameters@.len(), parameters@.len() == i, forall|j: int| 0 <= j < i ==> par_is(t.parameters@[j], #[trigger] parameters@[j]),
        decreases t.parameters@.len() - i,
    {
        let p = &t.parameters[i];
        parameters.push(Par {
            symbol: p.symbol.clone(),
            cycles: p.cycles,
            method: p.method.clone(),
            observed: match &p.measured {
                Some(m) => Some(m.max_observed),
                None => None,
            },
            margin: match &p.measured {
                Some(m) => m.margin_percent,
                None => 0,
            },
        });
        i += 1;
    }
    Timing { binary_hash: t.binary_hash.clone(), clock_hz: t.clock_hz, icache: t.icache.clone(), parameters }
}

// ------------------------------------------------------- the Task_Model --

#[verifier::external_type_specification]
#[verifier::external_body]
pub struct ExPriorityMapping(tm::PriorityMapping);

#[verifier::external_type_specification]
#[verifier::external_body]
pub struct ExCapacities(tm::Capacities);

#[verifier::external_type_specification]
#[verifier::external_body]
pub struct ExLayout(tm::Layout);

#[verifier::external_type_specification]
#[verifier::external_body]
pub struct ExRegionSizes(tm::RegionSizes);

#[verifier::external_type_specification]
#[verifier::external_body]
pub struct ExPartitionMpu(tm::PartitionMpu);

#[verifier::external_type_specification]
#[verifier::external_body]
pub struct ExSignal(tm::Signal);

#[verifier::external_type_specification]
#[verifier::external_body]
pub struct ExConversion(tm::Conversion);

#[verifier::external_type_specification]
#[verifier::external_body]
pub struct ExPpiChannel(tm::PpiChannel);

#[verifier::external_type_specification]
pub struct ExSource(tm::Source);

#[verifier::external_type_specification]
#[verifier::external_body]
pub struct ExSlots(tm::Slots);

#[verifier::external_type_specification]
#[verifier::external_body]
pub struct ExValidator(tm::Validator);

#[verifier::external_type_specification]
pub struct ExEndpointChannel(tm::EndpointChannel);

#[verifier::external_type_specification]
#[verifier::external_body]
pub struct ExEndpointProjection(tm::EndpointProjection);

#[verifier::external_type_specification]
pub struct ExProfile(tm::Profile);

#[verifier::external_type_specification]
pub struct ExClock(tm::Clock);

#[verifier::external_type_specification]
pub struct ExStopWork(tm::StopWork);

#[verifier::external_type_specification]
pub struct ExPartition(tm::Partition);

#[verifier::external_type_specification]
pub struct ExTask(tm::Task);

#[verifier::external_type_specification]
pub struct ExResourceCore(tm::ResourceCore);

#[verifier::external_type_specification]
pub struct ExResource(tm::Resource);

#[verifier::external_type_specification]
pub struct ExEndpointRole(tm::EndpointRole);

#[verifier::external_type_specification]
pub struct ExEndpoint(tm::Endpoint);

#[verifier::external_type_specification]
pub struct ExHop(tm::Hop);

#[verifier::external_type_specification]
pub struct ExChain(tm::Chain);

#[verifier::external_type_specification]
pub struct ExTaskModel(tm::TaskModel);

/// The Resource's core is the number 0 (R27.2; the Task_Model writes a
/// global Resource's core as text). Checked code since 2026-12-06: the
/// core is a type of the Task_Model's crate (`ResourceCore`), where it was
/// a JSON value compared by a trusted function.
pub open spec fn core_zero(v: tm::ResourceCore) -> bool {
    v == tm::ResourceCore::Number(0)
}

pub fn core_is_zero(v: &tm::ResourceCore) -> (r: bool)
    ensures r == core_zero(*v),
{
    match v {
        tm::ResourceCore::Number(n) => *n == 0,
        tm::ResourceCore::Text(_) => false,
    }
}

/// Two lists of texts are the same texts in the same order.
pub open spec fn same_texts(a: Seq<String>, b: Seq<String>) -> bool {
    a.len() == b.len() && forall|i: int| 0 <= i < a.len() ==> (#[trigger] a[i])@ == b[i]@
}

pub fn texts(a: &Vec<String>) -> (b: Vec<String>)
    ensures same_texts(a@, b@),
{
    let mut b: Vec<String> = Vec::new();
    let mut i: usize = 0;
    while i < a.len()
        invariant i <= a@.len(), b@.len() == i, forall|j: int| 0 <= j < i ==> (#[trigger] a@[j])@ == b@[j]@,
        decreases a@.len() - i,
    {
        b.push(a[i].clone());
        i += 1;
    }
    b
}

pub fn bytes(a: &Vec<u8>) -> (b: Vec<u8>)
    ensures b@ == a@,
{
    let mut b: Vec<u8> = Vec::new();
    let mut i: usize = 0;
    while i < a.len()
        invariant i <= a@.len(), b@.len() == i, forall|j: int| 0 <= j < i ==> a@[j] == b@[j],
        decreases a@.len() - i,
    {
        b.push(a[i]);
        i += 1;
    }
    assert(b@ =~= a@);
    b
}

pub open spec fn opt_text(a: Option<String>, b: Option<String>) -> bool {
    match a {
        Some(x) => b is Some && b.unwrap()@ == x@,
        None => b is None,
    }
}

pub open spec fn task_is(t: tm::Task, v: TaskF) -> bool {
    &&& v.id@ == t.id@
    &&& v.core == t.core
    &&& v.partition@ == t.partition@
    &&& v.priority == t.priority
    &&& v.kind@ == t.kind@
    &&& v.period_ticks == t.period_ticks
    &&& v.mit_ticks == t.mit_ticks
    &&& opt_text(t.mit_policy, v.mit_policy)
    &&& v.deadline_ticks == t.deadline_ticks
    &&& v.budget_cycles == t.budget_cycles
    &&& v.fpu == t.fpu
    &&& same_texts(t.endpoint_roles@, v.endpoint_roles@)
    &&& same_texts(t.cs_sites@, v.cs_sites@)
    &&& same_texts(t.resources@, v.resources@)
    &&& v.source_interrupt == (t.source is Some && t.source.unwrap() is Interrupt)
    &&& match t.source {
        Some(tm::Source::Endpoint { endpoint, role }) => v.source_endpoint is Some && v.source_endpoint.unwrap()@ == endpoint@,
        _ => v.source_endpoint is None,
    }
}

pub open spec fn role_is(r: tm::EndpointRole, v: RoleF) -> bool {
    v.role@ == r.role@ && v.task@ == r.task@ && v.ops == r.ops
}

pub open spec fn endpoint_is(e: tm::Endpoint, v: EpF) -> bool {
    &&& v.id@ == e.id@
    &&& v.cores@ == e.cores@
    &&& v.roles@.len() == e.roles@.len()
    &&& forall|i: int| 0 <= i < v.roles@.len() ==> role_is(e.roles@[i], #[trigger] v.roles@[i])
    &&& v.protocol == (e.protocol is Some)
    &&& v.capacity == e.capacity
    &&& v.channels@.len() == e.channels@.len()
    &&& forall|i: int| 0 <= i < v.channels@.len() ==> (#[trigger] v.channels@[i]).from@ == e.channels@[i].from@
            && v.channels@[i].to@ == e.channels@[i].to@ && v.channels@[i].k == e.channels@[i].k
}

pub open spec fn hop_is(h: tm::Hop, v: HopF) -> bool {
    v.from@ == h.from@ && v.to@ == h.to@ && v.endpoint@ == h.endpoint@
}

pub open spec fn chain_is(c: tm::Chain, v: ChainF) -> bool {
    &&& v.deadline_ticks == c.deadline_ticks
    &&& v.hops@.len() == c.hops@.len()
    &&& forall|i: int| 0 <= i < v.hops@.len() ==> hop_is(c.hops@[i], #[trigger] v.hops@[i])
}

/// `f` holds what the Analyzer's checks and resolution read of the
/// Task_Model `m`, field for field.
pub open spec fn front_is(m: tm::TaskModel, f: Front) -> bool {
    &&& f.profile_version@ == m.profile.version@
    &&& f.profile_variant@ == m.profile.variant@
    &&& f.cpu_hz == m.clock.cpu_hz
    &&& f.tick_hz == m.clock.tick_hz
    &&& f.config_checksum@ == m.config_checksum@
    &&& f.partitions@.len() == m.partitions@.len()
    &&& forall|i: int| 0 <= i < f.partitions@.len() ==> (#[trigger] f.partitions@[i]).id@ == m.partitions@[i].id@ && f.partitions@[i].overrun@ == m.partitions@[i].overrun@
    &&& f.tasks@.len() == m.tasks@.len()
    &&& forall|i: int| 0 <= i < f.tasks@.len() ==> task_is(m.tasks@[i], #[trigger] f.tasks@[i])
    &&& f.resources@.len() == m.resources@.len()
    &&& forall|i: int| 0 <= i < f.resources@.len() ==> (#[trigger] f.resources@[i]).id@ == m.resources@[i].id@ && f.resources@[i].partition@ == m.resources@[i].partition@
        && f.resources@[i].ceiling == m.resources@[i].ceiling && f.resources@[i].core0 == core_zero(m.resources@[i].core)
    &&& f.endpoints@.len() == m.endpoints@.len()
    &&& forall|i: int| 0 <= i < f.endpoints@.len() ==> endpoint_is(m.endpoints@[i], #[trigger] f.endpoints@[i])
    &&& f.chains@.len() == m.chains@.len()
    &&& forall|i: int| 0 <= i < f.chains@.len() ==> chain_is(m.chains@[i], #[trigger] f.chains@[i])
}

fn task_of(t: &tm::Task) -> (v: TaskF)
    ensures task_is(*t, v),
{
    TaskF {
        id: t.id.clone(),
        core: t.core,
        partition: t.partition.clone(),
        priority: t.priority,
        kind: t.kind.clone(),
        period_ticks: t.period_ticks,
        mit_ticks: t.mit_ticks,
        mit_policy: match &t.mit_policy {
            Some(x) => Some(x.clone()),
            None => None,
        },
        deadline_ticks: t.deadline_ticks,
        budget_cycles: t.budget_cycles,
        fpu: t.fpu,
        endpoint_roles: texts(&t.endpoint_roles),
        cs_sites: texts(&t.cs_sites),
        resources: texts(&t.resources),
        source_interrupt: match &t.source {
            Some(tm::Source::Interrupt { .. }) => true,
            _ => false,
        },
        source_endpoint: match &t.source {
            Some(tm::Source::Endpoint { endpoint, .. }) => Some(endpoint.clone()),
            _ => None,
        },
    }
}

fn endpoint_of(e: &tm::Endpoint) -> (v: EpF)
    ensures endpoint_is(*e, v),
{
    let mut roles: Vec<RoleF> = Vec::new();
    let mut i: usize = 0;
    while i < e.roles.len()
        invariant i <= e.roles@.len(), roles@.len() == i, forall|j: int| 0 <= j < i ==> role_is(e.roles@[j], #[trigger] roles@[j]),
        decreases e.roles@.len() - i,
    {
        roles.push(RoleF { role: e.roles[i].role.clone(), task: e.roles[i].task.clone(), ops: e.roles[i].ops });
        i += 1;
    }
    let mut channels: Vec<ChanF> = Vec::new();
    let mut i: usize = 0;
    while i < e.channels.len()
        invariant
            i <= e.channels@.len(),
            channels@.len() == i,
            forall|j: int| 0 <= j < i ==> (#[trigger] channels@[j]).from@ == e.channels@[j].from@ && channels@[j].to@ == e.channels@[j].to@ && channels@[j].k == e.channels@[j].k,
        decreases e.channels@.len() - i,
    {
        channels.push(ChanF { from: e.channels[i].from.clone(), to: e.channels[i].to.clone(), k: e.channels[i].k });
        i += 1;
    }
    EpF { id: e.id.clone(), cores: bytes(&e.cores), roles, protocol: e.protocol.is_some(), capacity: e.capacity, channels }
}

fn chain_of(c: &tm::Chain) -> (v: ChainF)
    ensures chain_is(*c, v),
{
    let mut hops: Vec<HopF> = Vec::new();
    let mut i: usize = 0;
    while i < c.hops.len()
        invariant i <= c.hops@.len(), hops@.len() == i, forall|j: int| 0 <= j < i ==> hop_is(c.hops@[j], #[trigger] hops@[j]),
        decreases c.hops@.len() - i,
    {
        hops.push(HopF { from: c.hops[i].from.clone(), to: c.hops[i].to.clone(), endpoint: c.hops[i].endpoint.clone() });
        i += 1;
    }
    ChainF { hops, deadline_ticks: c.deadline_ticks }
}

/// The Task_Model as the verified front end reads it.
pub fn front_of(m: &tm::TaskModel) -> (f: Front)
    ensures front_is(*m, f),
{
    let mut partitions: Vec<PartF> = Vec::new();
    let mut i: usize = 0;
    while i < m.partitions.len()
        invariant
            i <= m.partitions@.len(),
            partitions@.len() == i,
            forall|j: int| 0 <= j < i ==> (#[trigger] partitions@[j]).id@ == m.partitions@[j].id@ && partitions@[j].overrun@ == m.partitions@[j].overrun@,
        decreases m.partitions@.len() - i,
    {
        partitions.push(PartF { id: m.partitions[i].id.clone(), overrun: m.partitions[i].overrun.clone() });
        i += 1;
    }
    let mut tasks: Vec<TaskF> = Vec::new();
    i = 0;
    while i < m.tasks.len()
        invariant i <= m.tasks@.len(), tasks@.len() == i, forall|j: int| 0 <= j < i ==> task_is(m.tasks@[j], #[trigger] tasks@[j]),
        decreases m.tasks@.len() - i,
    {
        tasks.push(task_of(&m.tasks[i]));
        i += 1;
    }
    let mut resources: Vec<ResF> = Vec::new();
    i = 0;
    while i < m.resources.len()
        invariant
            i <= m.resources@.len(),
            resources@.len() == i,
            forall|j: int| 0 <= j < i ==> (#[trigger] resources@[j]).id@ == m.resources@[j].id@ && resources@[j].partition@ == m.resources@[j].partition@
                && resources@[j].ceiling == m.resources@[j].ceiling && resources@[j].core0 == core_zero(m.resources@[j].core),
        decreases m.resources@.len() - i,
    {
        let r = &m.resources[i];
        resources.push(ResF { id: r.id.clone(), partition: r.partition.clone(), ceiling: r.ceiling, core0: core_is_zero(&r.core) });
        i += 1;
    }
    let mut endpoints: Vec<EpF> = Vec::new();
    i = 0;
    while i < m.endpoints.len()
        invariant i <= m.endpoints@.len(), endpoints@.len() == i, forall|j: int| 0 <= j < i ==> endpoint_is(m.endpoints@[j], #[trigger] endpoints@[j]),
        decreases m.endpoints@.len() - i,
    {
        endpoints.push(endpoint_of(&m.endpoints[i]));
        i += 1;
    }
    let mut chains: Vec<ChainF> = Vec::new();
    i = 0;
    while i < m.chains.len()
        invariant i <= m.chains@.len(), chains@.len() == i, forall|j: int| 0 <= j < i ==> chain_is(m.chains@[j], #[trigger] chains@[j]),
        decreases m.chains@.len() - i,
    {
        chains.push(chain_of(&m.chains[i]));
        i += 1;
    }
    Front {
        profile_version: m.profile.version.clone(),
        profile_variant: m.profile.variant.clone(),
        cpu_hz: m.clock.cpu_hz,
        tick_hz: m.clock.tick_hz,
        config_checksum: m.config_checksum.clone(),
        partitions,
        tasks,
        resources,
        endpoints,
        chains,
    }
}

// ------------------------------------- the merge over the placeholders --
//
// `--placeholders` (tasks 19.1, 19.3): the measured WCET_Records and
// Kernel_Timing_Parameters of the files given replace the placeholders of
// their items and symbols. Stated and proven on 2026-12-06 (the audit of
// 2026-12-05, finding 69: until then the merge was tested and had no
// statement, although the proven front end starts from its output). What
// is stated is which records and parameters the merged sets hold. Not
// covered: the set's own binary hash, clock and cache setting, which
// `main` takes from the last file that gives a parameter after checking
// each such file against the Build_Manifest and the files before it (the
// audit of 2026-12-03); and that no item and method, and no symbol, occurs
// twice, which `inputs::prepare` refuses before the gate.

/// A record of method `placeholder`.
pub open spec fn rec_placeholder(r: wc::WcetRecord) -> bool {
    r.method@ == "placeholder"@
}

/// A record of `m` that is not a placeholder names the item.
pub open spec fn rec_named(m: Seq<wc::WcetRecord>, item: Seq<char>) -> bool {
    exists|j: int| 0 <= j < m.len() && !rec_placeholder(#[trigger] m[j]) && m[j].item@ == item
}

/// The record is one the merge drops: a placeholder whose item a record
/// of `m` that is not a placeholder names.
pub open spec fn rec_dropped(r: wc::WcetRecord, m: Seq<wc::WcetRecord>) -> bool {
    rec_placeholder(r) && rec_named(m, r.item@)
}

/// `new` is `old` with the records of `m` merged in:
/// - every record of `new` is a record of `old` or a record of `m` that
///   is not a placeholder, unchanged;
/// - every record of `m` that is not a placeholder is in `new`;
/// - no placeholder stays beside a record taken for its item;
/// - every other record of `old` is kept.
pub open spec fn recs_overlaid(old: Seq<wc::WcetRecord>, m: Seq<wc::WcetRecord>, new: Seq<wc::WcetRecord>) -> bool {
    &&& forall|k: int| 0 <= k < new.len() ==> old.contains(#[trigger] new[k]) || (m.contains(new[k]) && !rec_placeholder(new[k]))
    &&& forall|j: int| 0 <= j < m.len() && !rec_placeholder(#[trigger] m[j]) ==> new.contains(m[j])
    &&& forall|k: int| 0 <= k < new.len() ==> !rec_dropped(#[trigger] new[k], m)
    &&& forall|a: int| 0 <= a < old.len() && !rec_dropped(#[trigger] old[a], m) ==> new.contains(old[a])
}

fn rec_names(m: &Vec<wc::WcetRecord>, item: &String) -> (r: bool)
    ensures r == rec_named(m@, item@),
{
    let mut j: usize = 0;
    while j < m.len()
        invariant
            j <= m@.len(),
            forall|x: int| 0 <= x < j ==> !(!rec_placeholder(#[trigger] m@[x]) && m@[x].item@ == item@),
        decreases m@.len() - j,
    {
        if !crate::front_v::text_is(&m[j].method, "placeholder") && m[j].item == *item {
            return true;
        }
        j += 1;
    }
    false
}

proof fn lemma_remove_keeps<T>(s: Seq<T>, i: int, x: T)
    requires 0 <= i < s.len(), s.contains(x), s[i] != x,
    ensures s.remove(i).contains(x),
{
    let w = choose|w: int| 0 <= w < s.len() && s[w] == x;
    if w < i {
        assert(s.remove(i)[w] == x);
    } else {
        assert(s.remove(i)[w - 1] == x);
    }
}

proof fn lemma_push_has<T>(s: Seq<T>, y: T)
    ensures
        s.push(y).contains(y),
        forall|x: T| s.contains(x) ==> #[trigger] s.push(y).contains(x),
{
    assert(s.push(y)[s.len() as int] == y);
    assert forall|x: T| s.contains(x) implies #[trigger] s.push(y).contains(x) by {
        let i = choose|i: int| 0 <= i < s.len() && s[i] == x;
        assert(s.push(y)[i] == x);
    }
}

/// Task 19.1: the records of `measured` that are not placeholders replace
/// the placeholder records of their items (a placeholder is the Task's
/// Budget, never a bound to keep); an item without a placeholder gains
/// the record. Returns the number of records taken.
pub fn overlay_records(set: &mut Vec<wc::WcetRecord>, measured: Vec<wc::WcetRecord>) -> (taken: usize)
    ensures
        recs_overlaid(old(set)@, measured@, final(set)@),
        taken <= measured@.len(),
{
    let ghost before = set@;
    let ghost m = measured@;
    // The placeholders the measured records replace.
    let mut i: usize = 0;
    while i < set.len()
        invariant
            i <= set@.len(),
            m == measured@,
            forall|k: int| 0 <= k < set@.len() ==> before.contains(#[trigger] set@[k]),
            forall|k: int| 0 <= k < i ==> !rec_dropped(#[trigger] set@[k], m),
            forall|a: int| 0 <= a < before.len() && !rec_dropped(#[trigger] before[a], m) ==> set@.contains(before[a]),
        decreases set@.len() - i,
    {
        if crate::front_v::text_is(&set[i].method, "placeholder") && rec_names(&measured, &set[i].item) {
            let ghost s0 = set@;
            proof {
                assert(rec_dropped(s0[i as int], m));
                assert forall|a: int| 0 <= a < before.len() && !rec_dropped(#[trigger] before[a], m) implies s0.remove(i as int).contains(before[a]) by {
                    lemma_remove_keeps(s0, i as int, before[a]);
                }
            }
            let _ = set.remove(i);
            assert(set@ == s0.remove(i as int));
            assert forall|k: int| 0 <= k < set@.len() implies before.contains(#[trigger] set@[k]) by {
                if k < i {
                    assert(set@[k] == s0[k]);
                } else {
                    assert(set@[k] == s0[k + 1]);
                }
            }
            assert forall|k: int| 0 <= k < i implies !rec_dropped(#[trigger] set@[k], m) by {
                assert(set@[k] == s0[k]);
            }
        } else {
            i += 1;
        }
    }
    // The measured records, in their order.
    let n = measured.len();
    let mut rest = measured;
    let mut taken: usize = 0;
    let ghost mut j: int = 0;
    while rest.len() > 0
        invariant
            n == m.len(),
            0 <= j <= m.len(),
            rest@ == m.subrange(j, m.len() as int),
            taken <= j,
            forall|k: int| 0 <= k < set@.len() ==> before.contains(#[trigger] set@[k]) || (m.contains(set@[k]) && !rec_placeholder(set@[k])),
            forall|x: int| 0 <= x < j && !rec_placeholder(#[trigger] m[x]) ==> set@.contains(m[x]),
            forall|k: int| 0 <= k < set@.len() ==> !rec_dropped(#[trigger] set@[k], m),
            forall|a: int| 0 <= a < before.len() && !rec_dropped(#[trigger] before[a], m) ==> set@.contains(before[a]),
        decreases rest@.len(),
    {
        let ghost r0 = rest@;
        let r = rest.remove(0);
        proof {
            assert(r == m[j]);
            assert(rest@ =~= m.subrange(j + 1, m.len() as int));
        }
        if !crate::front_v::text_is(&r.method, "placeholder") {
            proof {
                lemma_push_has(set@, r);
                assert(m.contains(r));
            }
            let ghost s0 = set@;
            set.push(r);
            assert forall|k: int| 0 <= k < set@.len() implies before.contains(#[trigger] set@[k]) || (m.contains(set@[k]) && !rec_placeholder(set@[k])) by {
                if k < s0.len() {
                    assert(set@[k] == s0[k]);
                }
            }
            assert forall|k: int| 0 <= k < set@.len() implies !rec_dropped(#[trigger] set@[k], m) by {
                if k < s0.len() {
                    assert(set@[k] == s0[k]);
                }
            }
            taken += 1;
        }
        proof {
            j = j + 1;
        }
    }
    taken
}

/// A parameter of method `placeholder`.
pub open spec fn par_placeholder(p: wc::KernelTimingParameter) -> bool {
    p.method@ == "placeholder"@
}

/// A parameter of the set has the symbol.
pub open spec fn has_symbol(s: Seq<wc::KernelTimingParameter>, symbol: Seq<char>) -> bool {
    exists|k: int| 0 <= k < s.len() && (#[trigger] s[k]).symbol@ == symbol
}

pub open spec fn no_par_placeholder(o: Seq<wc::KernelTimingParameter>) -> bool {
    forall|j: int| 0 <= j < o.len() ==> !par_placeholder(#[trigger] o[j])
}

/// Position `i` of the merged set against the same position before: the
/// same symbol, and the parameter it had or a parameter of `o`; when no
/// parameter of `o` is a placeholder, a parameter that was not a
/// placeholder has a bound at least as large as before.
pub open spec fn par_kept(old: Seq<wc::KernelTimingParameter>, o: Seq<wc::KernelTimingParameter>, new: Seq<wc::KernelTimingParameter>, i: int) -> bool {
    &&& new[i].symbol@ == old[i].symbol@
    &&& new[i] == old[i] || o.contains(new[i])
    &&& no_par_placeholder(o) ==> par_placeholder(old[i]) || new[i].cycles >= old[i].cycles
}

/// `new` is `old` with the parameters of `o` merged in (task 19.3): the
/// set keeps its length or grows; each earlier position is as `par_kept`
/// says; each added position holds a parameter of `o`; and every symbol
/// of `o` is a symbol of `new`.
pub open spec fn pars_overlaid(old: Seq<wc::KernelTimingParameter>, o: Seq<wc::KernelTimingParameter>, new: Seq<wc::KernelTimingParameter>) -> bool {
    &&& new.len() >= old.len()
    &&& forall|i: int| 0 <= i < old.len() ==> #[trigger] par_kept(old, o, new, i)
    &&& forall|k: int| old.len() <= k < new.len() ==> o.contains(#[trigger] new[k])
    &&& forall|j: int| 0 <= j < o.len() ==> has_symbol(new, (#[trigger] o[j]).symbol@)
}

fn find_symbol(set: &Vec<wc::KernelTimingParameter>, symbol: &String) -> (r: Option<usize>)
    ensures
        match r {
            Some(q) => q < set@.len() && set@[q as int].symbol@ == symbol@,
            None => !has_symbol(set@, symbol@),
        },
{
    let mut k: usize = 0;
    while k < set.len()
        invariant k <= set@.len(), forall|x: int| 0 <= x < k ==> (#[trigger] set@[x]).symbol@ != symbol@,
        decreases set@.len() - k,
    {
        if set[k].symbol == *symbol {
            return Some(k);
        }
        k += 1;
    }
    None
}

/// Task 19.3: a symbol `other` carries replaces the set's entry for it
/// when `other`'s bound is at least as large, or when the set's entry is
/// a placeholder (a measurement replaces a nominal value whatever its
/// size); a symbol the set lacks is added. Returns the symbols taken.
/// (`rsk_model::KernelTiming::overlay` is the same rule in plain Rust,
/// kept for the tools that do not build with Verus; the test
/// `task_19_3_the_verified_merge_is_the_models` holds the two together.)
pub fn overlay_parameters(set: &mut Vec<wc::KernelTimingParameter>, other: Vec<wc::KernelTimingParameter>) -> (taken: Vec<String>)
    ensures pars_overlaid(old(set)@, other@, final(set)@),
{
    let ghost before = set@;
    let ghost o = other@;
    let mut rest = other;
    let mut taken: Vec<String> = Vec::new();
    let ghost mut j: int = 0;
    while rest.len() > 0
        invariant
            0 <= j <= o.len(),
            rest@ == o.subrange(j, o.len() as int),
            set@.len() >= before.len(),
            forall|i: int| 0 <= i < before.len() ==> #[trigger] par_kept(before, o, set@, i),
            forall|k: int| before.len() <= k < set@.len() ==> o.contains(#[trigger] set@[k]),
            forall|x: int| 0 <= x < j ==> has_symbol(set@, (#[trigger] o[x]).symbol@),
        decreases rest@.len(),
    {
        let p = rest.remove(0);
        proof {
            assert(p == o[j]);
            assert(rest@ =~= o.subrange(j + 1, o.len() as int));
            assert(o.contains(p));
        }
        let ghost s0 = set@;
        match find_symbol(set, &p.symbol) {
            Some(q) => {
                if crate::front_v::text_is(&set[q].method, "placeholder") || p.cycles >= set[q].cycles {
                    taken.push(p.symbol.clone());
                    set.set(q, p);
                    assert forall|i: int| 0 <= i < before.len() implies #[trigger] par_kept(before, o, set@, i) by {
                        assert(par_kept(before, o, s0, i));
                        if i == q {
                            if no_par_placeholder(o) && !par_placeholder(before[i]) {
                                if s0[i] != before[i] {
                                    let w = choose|w: int| 0 <= w < o.len() && o[w] == s0[i];
                                    assert(!par_placeholder(o[w]));
                                }
                            }
                        } else {
                            assert(set@[i] == s0[i]);
                        }
                    }
                    assert forall|k: int| before.len() <= k < set@.len() implies o.contains(#[trigger] set@[k]) by {
                        if k != q {
                            assert(set@[k] == s0[k]);
                        }
                    }
                }
                assert forall|x: int| 0 <= x <= j implies has_symbol(set@, (#[trigger] o[x]).symbol@) by {
                    if x < j {
                        let w = choose|w: int| 0 <= w < s0.len() && (#[trigger] s0[w]).symbol@ == o[x].symbol@;
                        assert(set@[w].symbol@ == o[x].symbol@);
                    } else {
                        assert(set@[q as int].symbol@ == o[x].symbol@);
                    }
                }
            }
            None => {
                taken.push(p.symbol.clone());
                set.push(p);
                assert forall|i: int| 0 <= i < before.len() implies #[trigger] par_kept(before, o, set@, i) by {
                    assert(par_kept(before, o, s0, i));
                    assert(set@[i] == s0[i]);
                }
                assert forall|k: int| before.len() <= k < set@.len() implies o.contains(#[trigger] set@[k]) by {
                    if k < s0.len() {
                        assert(set@[k] == s0[k]);
                    }
                }
                assert forall|x: int| 0 <= x <= j implies has_symbol(set@, (#[trigger] o[x]).symbol@) by {
                    if x < j {
                        let w = choose|w: int| 0 <= w < s0.len() && (#[trigger] s0[w]).symbol@ == o[x].symbol@;
                        assert(set@[w].symbol@ == o[x].symbol@);
                    } else {
                        assert(set@[s0.len() as int].symbol@ == o[x].symbol@);
                    }
                }
            }
        }
        proof {
            j = j + 1;
        }
    }
    taken
}

// ---------------------------------------------------------------------------
// The refusal of repeated records and symbols (R28.7, R13.3), verified
// since 2026-12-06 (the audit of 2026-12-05, finding 69: until then the two
// scans were ordinary Rust in `inputs::prepare`). What passes them has one
// record an item and method and one parameter a symbol, which the gate and
// the overlay above suppose.
// ---------------------------------------------------------------------------

/// Record `i` has the item and the method of an earlier record.
pub open spec fn rec_repeats(recs: Seq<wc::WcetRecord>, i: int) -> bool {
    exists|j: int| 0 <= j < i && (#[trigger] recs[j]).item@ == recs[i].item@ && recs[j].method@ == recs[i].method@
}

/// Parameter `i` has the symbol of an earlier parameter.
pub open spec fn par_repeats(pars: Seq<wc::KernelTimingParameter>, i: int) -> bool {
    exists|j: int| 0 <= j < i && (#[trigger] pars[j]).symbol@ == pars[i].symbol@
}

/// The positions of the records that repeat an earlier one, in order.
/// Empty exactly when no two records have one item and one method.
pub fn repeated_records(recs: &Vec<wc::WcetRecord>) -> (r: Vec<usize>)
    ensures
        forall|k: int| 0 <= k < r@.len() ==> (#[trigger] r@[k]) < recs@.len() && rec_repeats(recs@, r@[k] as int),
        forall|i: int| 0 <= i < recs@.len() && rec_repeats(recs@, i) ==> r@.contains(i as usize),
        forall|a: int, b: int| 0 <= a < b < r@.len() ==> r@[a] < r@[b],
{
    let mut out: Vec<usize> = Vec::new();
    let mut i: usize = 0;
    while i < recs.len()
        invariant
            i <= recs@.len(),
            forall|k: int| 0 <= k < out@.len() ==> (#[trigger] out@[k]) < i && rec_repeats(recs@, out@[k] as int),
            forall|x: int| 0 <= x < i && rec_repeats(recs@, x) ==> out@.contains(x as usize),
            forall|a: int, b: int| 0 <= a < b < out@.len() ==> out@[a] < out@[b],
        decreases recs@.len() - i,
    {
        let mut found = false;
        let mut j: usize = 0;
        while j < i
            invariant
                j <= i,
                i < recs@.len(),
                found ==> rec_repeats(recs@, i as int),
                !found ==> forall|x: int| 0 <= x < j ==> !((#[trigger] recs@[x]).item@ == recs@[i as int].item@ && recs@[x].method@ == recs@[i as int].method@),
            decreases i - j,
        {
            if recs[j].item == recs[i].item && recs[j].method == recs[i].method {
                found = true;
            }
            j += 1;
        }
        let ghost before = out@;
        if found {
            out.push(i);
            proof {
                assert forall|x: int| 0 <= x <= i && rec_repeats(recs@, x) implies out@.contains(x as usize) by {
                    if x < i {
                        let w = choose|w: int| 0 <= w < before.len() && before[w] == x as usize;
                        assert(out@[w] == x as usize);
                    } else {
                        assert(out@[out@.len() - 1] == i);
                    }
                }
            }
        }
        i += 1;
    }
    out
}

/// The positions of the parameters that repeat an earlier symbol, in
/// order. Empty exactly when no two parameters have one symbol.
pub fn repeated_parameters(pars: &Vec<wc::KernelTimingParameter>) -> (r: Vec<usize>)
    ensures
        forall|k: int| 0 <= k < r@.len() ==> (#[trigger] r@[k]) < pars@.len() && par_repeats(pars@, r@[k] as int),
        forall|i: int| 0 <= i < pars@.len() && par_repeats(pars@, i) ==> r@.contains(i as usize),
        forall|a: int, b: int| 0 <= a < b < r@.len() ==> r@[a] < r@[b],
{
    let mut out: Vec<usize> = Vec::new();
    let mut i: usize = 0;
    while i < pars.len()
        invariant
            i <= pars@.len(),
            forall|k: int| 0 <= k < out@.len() ==> (#[trigger] out@[k]) < i && par_repeats(pars@, out@[k] as int),
            forall|x: int| 0 <= x < i && par_repeats(pars@, x) ==> out@.contains(x as usize),
            forall|a: int, b: int| 0 <= a < b < out@.len() ==> out@[a] < out@[b],
        decreases pars@.len() - i,
    {
        let mut found = false;
        let mut j: usize = 0;
        while j < i
            invariant
                j <= i,
                i < pars@.len(),
                found ==> par_repeats(pars@, i as int),
                !found ==> forall|x: int| 0 <= x < j ==> (#[trigger] pars@[x]).symbol@ != pars@[i as int].symbol@,
            decreases i - j,
        {
            if pars[j].symbol == pars[i].symbol {
                found = true;
            }
            j += 1;
        }
        let ghost before = out@;
        if found {
            out.push(i);
            proof {
                assert forall|x: int| 0 <= x <= i && par_repeats(pars@, x) implies out@.contains(x as usize) by {
                    if x < i {
                        let w = choose|w: int| 0 <= w < before.len() && before[w] == x as usize;
                        assert(out@[w] == x as usize);
                    } else {
                        assert(out@[out@.len() - 1] == i);
                    }
                }
            }
        }
        i += 1;
    }
    out
}

/// What the merge of measured Kernel_Timing_Parameter files reads of one
/// file that gave a value (the audit of 2026-12-05, finding 69;
/// 2026-12-06): the binary its header names, whether the Build_Manifest
/// lists that binary, and the clock and cache setting it was measured at.
pub struct Given {
    pub binary_hash: String,
    pub listed: bool,
    pub clock_hz: u64,
    pub icache: String,
}

/// The verdict on the files that gave a value, in the order given.
pub enum Label {
    /// No file gave a value: the set is the placeholders'.
    Placeholders,
    /// The set carries the header of this file, the last.
    Of(usize),
    /// This file's binary is not in the Build_Manifest (R28.3).
    Unlisted(usize),
    /// This file was measured at another clock or cache setting than the
    /// files before it (R28.3, R33.4).
    Disagrees(usize),
}

pub open spec fn given_agree(a: Given, b: Given) -> bool {
    a.clock_hz == b.clock_hz && a.icache@ == b.icache@
}

/// The first `n` files are of binaries the Build_Manifest lists and were
/// measured at the first file's clock and cache setting.
pub open spec fn givens_ok(g: Seq<Given>, n: int) -> bool {
    forall|i: int| 0 <= i < n ==> (#[trigger] g[i]).listed && given_agree(g[i], g[0])
}

/// R28.3, R33.4 for the merged Kernel_Timing_Parameters (finding 69): the
/// merged set has one header, and the gate downstream sees that header
/// alone. The label is the last file's exactly when every file that gave
/// a value is of a binary the Build_Manifest lists and all were measured
/// at one clock and cache setting, so that the header's clock and cache
/// are every contributing file's, and its binary is a listed one. The
/// first file that fails is named, an unlisted binary before a
/// disagreement of the same file, as the merge reported them before this
/// function was written.
pub fn merged_label(g: &Vec<Given>) -> (l: Label)
    ensures
        match l {
            Label::Placeholders => g@.len() == 0,
            Label::Of(k) => g@.len() > 0 && k == g@.len() - 1 && givens_ok(g@, g@.len() as int),
            Label::Unlisted(i) => i < g@.len() && !g@[i as int].listed && givens_ok(g@, i as int),
            Label::Disagrees(i) => 0 < i < g@.len() && g@[i as int].listed && !given_agree(g@[i as int], g@[0]) && givens_ok(g@, i as int),
        },
{
    if g.len() == 0 {
        return Label::Placeholders;
    }
    let mut i: usize = 0;
    while i < g.len()
        invariant i <= g@.len(), g@.len() > 0, givens_ok(g@, i as int),
        decreases g@.len() - i,
    {
        if !g[i].listed {
            return Label::Unlisted(i);
        }
        if g[i].clock_hz != g[0].clock_hz || g[i].icache != g[0].icache {
            return Label::Disagrees(i);
        }
        i += 1;
    }
    Label::Of(g.len() - 1)
}

} // verus!
