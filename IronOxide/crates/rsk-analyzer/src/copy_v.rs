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

/// `v` holds what the checks read of the WCET_Record `r`.
pub open spec fn rec_is(r: wc::WcetRecord, v: Rec) -> bool {
    &&& v.item@ == r.item@
    &&& v.wcet == r.wcet_cycles
    &&& v.method@ == r.method@
    &&& v.binary_hash@ == r.binary_hash@
    &&& v.clock_hz == r.clock_hz
    &&& v.icache@ == r.icache@
    &&& v.observed == observed_of(r.measured)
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
    EpF { id: e.id.clone(), cores: bytes(&e.cores), roles, protocol: e.protocol.is_some(), channels }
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

} // verus!
