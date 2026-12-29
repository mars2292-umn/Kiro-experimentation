//! The images of what `derive` produced that the two proven acceptance
//! checks decide on, verified (2026-11-29): `own_image` for
//! `own_v::own_accept` and `accept_image` for `accept_v::accept` hold the
//! derived configuration's values field for field (`own_image_is`,
//! `accept_image_is`), the Target's table with them. Until then the two
//! images were ordinary Rust (`accept_v::image`, kept for the tests that
//! call it).
//!
//! One part of the image for `own_accept` is not built here: the labels a
//! role of a Protocol-governed Endpoint receives (`EpO::received`), which
//! `own_v::image` reads from the states rendered from the
//! Protocol_Checker's tables.

use vstd::prelude::*;

use crate::accept_v::{EndpointA, PpiA, TaskA};
use crate::decl::{Level, MitPolicy, Response, StateDecl};
use crate::derive::{GenChain, GenEndpoint, GenPartition, GenPpi, GenPpiReg, GenResource, GenTask, Generated, Kind, ReleaseSource};
use crate::own_v::{ChainO, EpO, ImageO, PartO, PerT, ResO, SrcO, TargetO, TaskO};
use crate::target::{Peripheral, Target};

verus! {

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExPlan(crate::layout::Plan);

#[verifier::external_type_specification]
#[verifier::external_body]
#[allow(dead_code)]
pub struct ExChange(crate::convert::Change);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExMemoryRegion(crate::target::MemoryRegion);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExDmaRegs(crate::target::DmaRegs);

#[verifier::external_type_specification]
#[verifier::external_body]
#[allow(dead_code)]
pub struct ExLocal(rsk_protocol::Local);

#[verifier::external_type_specification]
#[verifier::external_body]
#[allow(dead_code)]
pub struct ExRoleState(crate::roles::RoleState);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExLevel(Level);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExResponse(Response);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExMitPolicy(MitPolicy);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExStateDecl(StateDecl);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExKind(Kind);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExReleaseSource(ReleaseSource);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExPeripheral(Peripheral);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExTarget(Target);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExGenPpiReg(GenPpiReg);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExGenPpi(GenPpi);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExGenChain(GenChain);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExGenEndpoint(GenEndpoint);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExGenTask(GenTask);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExGenResource(GenResource);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExGenPartition(GenPartition);

#[verifier::external_type_specification]
#[allow(dead_code)]
pub struct ExGenerated(Generated);

// -------------------------------------------------------------- helpers --

/// Two lists of texts are the same texts in the same order.
pub open spec fn same_texts(a: Seq<String>, b: Seq<String>) -> bool {
    a.len() == b.len() && forall|i: int| 0 <= i < a.len() ==> (#[trigger] a[i])@ == b[i]@
}

fn texts(a: &Vec<String>) -> (b: Vec<String>)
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

fn indices(a: &Vec<usize>) -> (b: Vec<usize>)
    ensures b@ == a@,
{
    let mut b: Vec<usize> = Vec::new();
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

/// The code of a Criticality_Level: A is 0 (`decl::Level::code`).
pub open spec fn level_code(l: Level) -> u8 {
    match l {
        Level::A => 0,
        Level::B => 1,
        Level::C => 2,
        Level::D => 3,
        Level::E => 4,
    }
}

fn level_of(l: &Level) -> (c: u8)
    ensures c == level_code(*l),
{
    match l {
        Level::A => 0,
        Level::B => 1,
        Level::C => 2,
        Level::D => 3,
        Level::E => 4,
    }
}

/// The code of a response (`decl::Response::code`), as `own_v::part_ok`
/// reads it.
pub open spec fn response_code(r: Response) -> u8 {
    match r {
        Response::EndJob => 0,
        Response::RestartPartition => 1,
        Response::StopPartition => 2,
        Response::SafeState => 3,
        Response::RecordOnly => 4,
        Response::RecordAndContinue => 5,
    }
}

fn response_of(r: &Response) -> (c: u8)
    ensures c == response_code(*r),
{
    match r {
        Response::EndJob => 0,
        Response::RestartPartition => 1,
        Response::StopPartition => 2,
        Response::SafeState => 3,
        Response::RecordOnly => 4,
        Response::RecordAndContinue => 5,
    }
}

pub fn level_of_x(l: &Level) -> (c: u8)
    ensures c == level_code(*l), forall|m: Level| level_code(m) == c ==> m == *l,
{
    level_of(l)
}

pub fn response_of_x(r: &Response) -> (c: u8)
    ensures c == response_code(*r), forall|m: Response| response_code(m) == c ==> m == *r,
{
    response_of(r)
}

// ------------------------------------------------- the image for `owned` --

pub open spec fn target_is(t: Target, v: TargetO) -> bool {
    &&& v.timer_irq == t.timer_irq
    &&& v.priority_bits == t.priority_bits
    &&& v.tick_hz == t.tick_hz
    &&& v.cpu_hz == t.cpu_hz
    &&& v.dispatch@ == t.dispatch_irqs@
    &&& v.peripherals@.len() == t.peripherals@.len()
    &&& forall|i: int| 0 <= i < v.peripherals@.len() ==> (#[trigger] v.peripherals@[i]).name@ == t.peripherals@[i].name@
        && v.peripherals@[i].irq == t.peripherals@[i].irq && v.peripherals@[i].kernel_owned == t.peripherals@[i].kernel_owned
    &&& v.pins@.len() == t.pins@.len()
    &&& forall|i: int| 0 <= i < v.pins@.len() ==> (#[trigger] v.pins@[i])@ == t.pins@[i]@
}

fn target_of(t: &Target) -> (v: TargetO)
    ensures target_is(*t, v),
{
    let mut peripherals: Vec<PerT> = Vec::new();
    let mut i: usize = 0;
    while i < t.peripherals.len()
        invariant
            i <= t.peripherals@.len(),
            peripherals@.len() == i,
            forall|j: int| 0 <= j < i ==> (#[trigger] peripherals@[j]).name@ == t.peripherals@[j].name@
                && peripherals@[j].irq == t.peripherals@[j].irq && peripherals@[j].kernel_owned == t.peripherals@[j].kernel_owned,
        decreases t.peripherals@.len() - i,
    {
        let p = &t.peripherals[i];
        peripherals.push(PerT { name: p.name.to_owned(), irq: p.irq, kernel_owned: p.kernel_owned });
        i += 1;
    }
    let mut dispatch: Vec<u16> = Vec::new();
    i = 0;
    while i < t.dispatch_irqs.len()
        invariant i <= t.dispatch_irqs@.len(), dispatch@.len() == i, forall|j: int| 0 <= j < i ==> #[trigger] dispatch@[j] == t.dispatch_irqs@[j],
        decreases t.dispatch_irqs@.len() - i,
    {
        dispatch.push(t.dispatch_irqs[i]);
        i += 1;
    }
    assert(dispatch@ =~= t.dispatch_irqs@);
    let mut pins: Vec<String> = Vec::new();
    i = 0;
    while i < t.pins.len()
        invariant i <= t.pins@.len(), pins@.len() == i, forall|j: int| 0 <= j < i ==> (#[trigger] pins@[j])@ == t.pins@[j]@,
        decreases t.pins@.len() - i,
    {
        pins.push(t.pins[i].to_owned());
        i += 1;
    }
    TargetO { peripherals, pins, dispatch, timer_irq: t.timer_irq, priority_bits: t.priority_bits, tick_hz: t.tick_hz, cpu_hz: t.cpu_hz }
}

pub open spec fn source_is(s: Option<ReleaseSource>, v: SrcO) -> bool {
    match s {
        None => v is Nothing,
        Some(ReleaseSource::Interrupt { peripheral, irq }) => v matches SrcO::Interrupt(n, l) && n@ == peripheral@ && l == irq,
        Some(ReleaseSource::Signal(x)) => v matches SrcO::Signal(n) && n@ == x@,
        Some(ReleaseSource::Endpoint { endpoint, role }) => v matches SrcO::Endpoint(n) && n@ == endpoint@,
    }
}

pub open spec fn task_is(t: GenTask, v: TaskO) -> bool {
    &&& v.name@ == t.name@
    &&& v.partition == t.partition
    &&& v.priority == t.priority
    &&& v.sporadic == (t.kind is Sporadic)
    &&& v.discard == (t.kind is Sporadic && t.mit_policy is Discard)
    &&& source_is(t.source, v.source)
    &&& v.resources@ == t.resources@
    &&& same_texts(t.raises@, v.raises@)
    &&& v.states@.len() == t.state@.len()
    &&& (forall|i: int| 0 <= i < v.states@.len() ==> (#[trigger] v.states@[i])@ == t.state@[i].name@)
    &&& v.dispatch_irq == t.dispatch_irq
    &&& v.period == t.period_ticks
    &&& v.deadline == t.deadline_ticks
    &&& v.offset == t.offset_ticks
    &&& v.budget == t.budget_cycles
}

fn task_of(t: &GenTask) -> (v: TaskO)
    ensures task_is(*t, v),
{
    let mut states: Vec<String> = Vec::new();
    let mut i: usize = 0;
    while i < t.state.len()
        invariant i <= t.state@.len(), states@.len() == i, forall|j: int| 0 <= j < i ==> (#[trigger] states@[j])@ == t.state@[j].name@,
        decreases t.state@.len() - i,
    {
        states.push(t.state[i].name.clone());
        i += 1;
    }
    let sporadic = match t.kind {
        Kind::Sporadic => true,
        Kind::Periodic => false,
    };
    let discard = sporadic && match t.mit_policy {
        MitPolicy::Discard => true,
        MitPolicy::Defer => false,
    };
    TaskO {
        name: t.name.clone(),
        partition: t.partition,
        priority: t.priority,
        sporadic,
        discard,
        source: match &t.source {
            None => SrcO::Nothing,
            Some(ReleaseSource::Interrupt { peripheral, irq }) => SrcO::Interrupt(peripheral.clone(), *irq),
            Some(ReleaseSource::Signal(x)) => SrcO::Signal(x.clone()),
            Some(ReleaseSource::Endpoint { endpoint, .. }) => SrcO::Endpoint(endpoint.clone()),
        },
        resources: indices(&t.resources),
        raises: texts(&t.raises),
        states,
        dispatch_irq: t.dispatch_irq,
        period: t.period_ticks,
        deadline: t.deadline_ticks,
        offset: t.offset_ticks,
        budget: t.budget_cycles,
    }
}

pub open spec fn partition_is(p: GenPartition, v: PartO) -> bool {
    &&& v.name@ == p.name@
    &&& v.level == level_code(p.level)
    &&& v.fault == response_code(p.fault)
    &&& v.overrun == response_code(p.overrun)
    &&& v.deadline_miss == response_code(p.deadline_miss)
    &&& v.code == p.code_bytes
    &&& v.ram == p.ram_bytes
    &&& v.stack == p.stack_bytes
    &&& same_texts(p.peripherals@, v.peripherals@)
    &&& same_texts(p.pins@, v.pins@)
    &&& same_texts(p.signals@, v.signals@)
}

fn partition_of(p: &GenPartition) -> (v: PartO)
    ensures partition_is(*p, v),
{
    PartO {
        name: p.name.clone(),
        level: level_of(&p.level),
        fault: response_of(&p.fault),
        overrun: response_of(&p.overrun),
        deadline_miss: response_of(&p.deadline_miss),
        code: p.code_bytes,
        ram: p.ram_bytes,
        stack: p.stack_bytes,
        peripherals: texts(&p.peripherals),
        pins: texts(&p.pins),
        signals: texts(&p.signals),
    }
}

/// Channel `c` of the derived Endpoint runs from role `x` to role `y` and
/// carries a message (its bound is above zero).
pub open spec fn channel_from_to(e: GenEndpoint, c: int, x: int, y: int) -> bool {
    &&& 0 <= c < e.channels@.len()
    &&& e.channels@[c].0@ == e.roles@[x].0@
    &&& e.channels@[c].1@ == e.roles@[y].0@
    &&& e.channels@[c].2 > 0
}

/// A message travels from role `x` to role `y` of the derived Endpoint
/// (2026-12-05, the direction of a chain's hop): each way between two
/// roles of the plain form; for a Protocol, when the Protocol_Checker
/// lists the directed channel with a bound above zero.
pub open spec fn carries_spec(e: GenEndpoint, x: int, y: int) -> bool {
    x != y && (e.protocol is None || exists|c: int| #[trigger] channel_from_to(e, c, x, y))
}

/// `v.carries` is `carries_spec` of the derived Endpoint, role by role.
pub open spec fn carries_is(e: GenEndpoint, m: Seq<Vec<bool>>) -> bool {
    &&& m.len() == e.roles@.len()
    &&& forall|x: int| 0 <= x < m.len() ==> (#[trigger] m[x])@.len() == e.roles@.len()
    &&& forall|x: int, y: int| 0 <= x < e.roles@.len() && 0 <= y < e.roles@.len() ==> (#[trigger] m[x]@[y]) == carries_spec(e, x, y)
}

fn channel_listed(e: &GenEndpoint, x: usize, y: usize) -> (r: bool)
    requires x < e.roles@.len(), y < e.roles@.len(),
    ensures r == exists|c: int| #[trigger] channel_from_to(*e, c, x as int, y as int),
{
    let mut c: usize = 0;
    while c < e.channels.len()
        invariant
            c <= e.channels@.len(),
            x < e.roles@.len(),
            y < e.roles@.len(),
            forall|k: int| 0 <= k < c ==> !#[trigger] channel_from_to(*e, k, x as int, y as int),
        decreases e.channels@.len() - c,
    {
        if e.channels[c].0 == e.roles[x].0 && e.channels[c].1 == e.roles[y].0 && e.channels[c].2 > 0 {
            assert(channel_from_to(*e, c as int, x as int, y as int));
            return true;
        }
        c += 1;
    }
    false
}

fn carries_of(e: &GenEndpoint) -> (m: Vec<Vec<bool>>)
    ensures carries_is(*e, m@),
{
    let n = e.roles.len();
    let plain = e.protocol.is_none();
    let mut m: Vec<Vec<bool>> = Vec::new();
    let mut x: usize = 0;
    while x < n
        invariant
            x <= n,
            n == e.roles@.len(),
            plain == (e.protocol is None),
            m@.len() == x,
            forall|p: int| 0 <= p < x ==> (#[trigger] m@[p])@.len() == n,
            forall|p: int, q: int| 0 <= p < x && 0 <= q < n ==> (#[trigger] m@[p]@[q]) == carries_spec(*e, p, q),
        decreases n - x,
    {
        let mut row: Vec<bool> = Vec::new();
        let mut y: usize = 0;
        while y < n
            invariant
                y <= n,
                x < n,
                n == e.roles@.len(),
                plain == (e.protocol is None),
                row@.len() == y,
                forall|q: int| 0 <= q < y ==> (#[trigger] row@[q]) == carries_spec(*e, x as int, q),
            decreases n - y,
        {
            let found = x != y && !plain && channel_listed(e, x, y);
            let bit = x != y && (plain || found);
            assert(bit == carries_spec(*e, x as int, y as int));
            row.push(bit);
            y += 1;
        }
        m.push(row);
        x += 1;
    }
    m
}

/// Everything of the Endpoint but `received`.
pub open spec fn endpoint_is(e: GenEndpoint, v: EpO) -> bool {
    &&& carries_is(e, v.carries@)
    &&& v.name@ == e.name@
    &&& v.protocol == (e.protocol is Some)
    &&& v.capacity == e.capacity
    &&& v.payload == e.payload
    &&& v.role_names@.len() == e.roles@.len()
    &&& v.role_tasks@.len() == e.roles@.len()
    &&& (forall|r: int| 0 <= r < e.roles@.len() ==> (#[trigger] v.role_names@[r])@ == e.roles@[r].0@ && v.role_tasks@[r] == e.roles@[r].1)
    &&& v.ops@ == e.ops@
    &&& v.after@.len() == e.after@.len()
    &&& (forall|r: int| 0 <= r < v.after@.len() ==> same_texts(e.after@[r]@, (#[trigger] v.after@[r])@))
    &&& v.gating_rank == e.gating_rank
    &&& v.validators@.len() == e.validators@.len()
    &&& (forall|r: int| 0 <= r < v.validators@.len() ==> labels_are(e.validators@[r]@, (#[trigger] v.validators@[r])@))
}

/// The labels of a role's validation functions, in order.
pub open spec fn labels_are(a: Seq<(Option<String>, String)>, b: Seq<Option<String>>) -> bool {
    a.len() == b.len() && forall|i: int| 0 <= i < a.len() ==> match (#[trigger] a[i]).0 {
        Some(x) => b[i] is Some && b[i].unwrap()@ == x@,
        None => b[i] is None,
    }
}

fn endpoint_of(e: &GenEndpoint) -> (v: EpO)
    ensures endpoint_is(*e, v), v.received@.len() == 0,
{
    let mut role_names: Vec<String> = Vec::new();
    let mut role_tasks: Vec<usize> = Vec::new();
    let mut r: usize = 0;
    while r < e.roles.len()
        invariant
            r <= e.roles@.len(),
            role_names@.len() == r,
            role_tasks@.len() == r,
            forall|j: int| 0 <= j < r ==> (#[trigger] role_names@[j])@ == e.roles@[j].0@ && role_tasks@[j] == e.roles@[j].1,
        decreases e.roles@.len() - r,
    {
        let name = e.roles[r].0.clone();
        let task = e.roles[r].1;
        assert(name@ == e.roles@[r as int].0@ && task == e.roles@[r as int].1);
        let ghost old_names = role_names@;
        let ghost old_tasks = role_tasks@;
        role_names.push(name);
        role_tasks.push(task);
        assert forall|j: int| 0 <= j < r + 1 implies (#[trigger] role_names@[j])@ == e.roles@[j].0@ && role_tasks@[j] == e.roles@[j].1 by {
            if j < r {
                assert(role_names@[j] == old_names[j] && role_tasks@[j] == old_tasks[j]);
            }
        }
        r += 1;
    }
    let mut ops: Vec<u32> = Vec::new();
    r = 0;
    while r < e.ops.len()
        invariant r <= e.ops@.len(), ops@.len() == r, forall|j: int| 0 <= j < r ==> #[trigger] ops@[j] == e.ops@[j],
        decreases e.ops@.len() - r,
    {
        ops.push(e.ops[r]);
        r += 1;
    }
    assert(ops@ =~= e.ops@);
    let mut after: Vec<Vec<String>> = Vec::new();
    r = 0;
    while r < e.after.len()
        invariant r <= e.after@.len(), after@.len() == r, forall|j: int| 0 <= j < r ==> same_texts(e.after@[j]@, (#[trigger] after@[j])@),
        decreases e.after@.len() - r,
    {
        after.push(texts(&e.after[r]));
        r += 1;
    }
    let mut validators: Vec<Vec<Option<String>>> = Vec::new();
    r = 0;
    while r < e.validators.len()
        invariant r <= e.validators@.len(), validators@.len() == r, forall|j: int| 0 <= j < r ==> labels_are(e.validators@[j]@, (#[trigger] validators@[j])@),
        decreases e.validators@.len() - r,
    {
        let mut labels: Vec<Option<String>> = Vec::new();
        let mut k: usize = 0;
        while k < e.validators[r].len()
            invariant
                r < e.validators@.len(),
                k <= e.validators@[r as int]@.len(),
                labels@.len() == k,
                forall|i: int| 0 <= i < k ==> match (#[trigger] e.validators@[r as int]@[i]).0 {
                    Some(x) => labels@[i] is Some && labels@[i].unwrap()@ == x@,
                    None => labels@[i] is None,
                },
            decreases e.validators@[r as int]@.len() - k,
        {
            labels.push(match &e.validators[r][k].0 {
                Some(x) => Some(x.clone()),
                None => None,
            });
            k += 1;
        }
        validators.push(labels);
        r += 1;
    }
    EpO {
        name: e.name.clone(),
        protocol: e.protocol.is_some(),
        capacity: e.capacity,
        payload: e.payload,
        role_names,
        role_tasks,
        ops,
        after,
        gating_rank: e.gating_rank,
        validators,
        received: Vec::new(),
        first_send: Vec::new(),
        carries: carries_of(e),
    }
}

/// `im` holds what `own_v::owned` reads of the derived configuration `g`,
/// field for field, but each Endpoint's `received`.
pub open spec fn own_image_is(g: Generated, im: ImageO) -> bool {
    &&& target_is(*g.target, im.target)
    &&& im.partitions@.len() == g.partitions@.len()
    &&& (forall|i: int| 0 <= i < im.partitions@.len() ==> partition_is(g.partitions@[i], #[trigger] im.partitions@[i]))
    &&& im.tasks@.len() == g.tasks@.len()
    &&& (forall|i: int| 0 <= i < im.tasks@.len() ==> task_is(g.tasks@[i], #[trigger] im.tasks@[i]))
    &&& im.resources@.len() == g.resources@.len()
    &&& (forall|i: int| 0 <= i < im.resources@.len() ==> (#[trigger] im.resources@[i]).name@ == g.resources@[i].name@
            && im.resources@[i].partition == g.resources@[i].partition && im.resources@[i].accessors@ == g.resources@[i].accessors@)
    &&& im.endpoints@.len() == g.endpoints@.len()
    &&& (forall|i: int| 0 <= i < im.endpoints@.len() ==> endpoint_is(g.endpoints@[i], #[trigger] im.endpoints@[i]))
    &&& im.chains@.len() == g.chains@.len()
    &&& (forall|i: int| 0 <= i < im.chains@.len() ==> (#[trigger] im.chains@[i]).name@ == g.chains@[i].name@
            && im.chains@[i].tasks@ == g.chains@[i].tasks@ && im.chains@[i].endpoints@ == g.chains@[i].endpoints@)
    &&& im.ppi_names@.len() == g.ppi@.len()
    &&& (forall|i: int| 0 <= i < im.ppi_names@.len() ==> (#[trigger] im.ppi_names@[i])@ == g.ppi@[i].name@)
    &&& im.duration == g.operating_duration_ticks
    &&& im.log_capacity == g.log_capacity
}

/// The image for `own_v::own_accept`, without the labels received.
pub fn own_image(g: &Generated) -> (im: ImageO)
    ensures own_image_is(*g, im),
{
    let mut partitions: Vec<PartO> = Vec::new();
    let mut i: usize = 0;
    while i < g.partitions.len()
        invariant i <= g.partitions@.len(), partitions@.len() == i, forall|j: int| 0 <= j < i ==> partition_is(g.partitions@[j], #[trigger] partitions@[j]),
        decreases g.partitions@.len() - i,
    {
        partitions.push(partition_of(&g.partitions[i]));
        i += 1;
    }
    let mut tasks: Vec<TaskO> = Vec::new();
    i = 0;
    while i < g.tasks.len()
        invariant i <= g.tasks@.len(), tasks@.len() == i, forall|j: int| 0 <= j < i ==> task_is(g.tasks@[j], #[trigger] tasks@[j]),
        decreases g.tasks@.len() - i,
    {
        tasks.push(task_of(&g.tasks[i]));
        i += 1;
    }
    let mut resources: Vec<ResO> = Vec::new();
    i = 0;
    while i < g.resources.len()
        invariant
            i <= g.resources@.len(),
            resources@.len() == i,
            forall|j: int| 0 <= j < i ==> (#[trigger] resources@[j]).name@ == g.resources@[j].name@ && resources@[j].partition == g.resources@[j].partition
                && resources@[j].accessors@ == g.resources@[j].accessors@,
        decreases g.resources@.len() - i,
    {
        let r = &g.resources[i];
        resources.push(ResO { name: r.name.clone(), partition: r.partition, accessors: indices(&r.accessors) });
        i += 1;
    }
    let mut endpoints: Vec<EpO> = Vec::new();
    i = 0;
    while i < g.endpoints.len()
        invariant i <= g.endpoints@.len(), endpoints@.len() == i, forall|j: int| 0 <= j < i ==> endpoint_is(g.endpoints@[j], #[trigger] endpoints@[j]),
        decreases g.endpoints@.len() - i,
    {
        endpoints.push(endpoint_of(&g.endpoints[i]));
        i += 1;
    }
    let mut chains: Vec<ChainO> = Vec::new();
    i = 0;
    while i < g.chains.len()
        invariant
            i <= g.chains@.len(),
            chains@.len() == i,
            forall|j: int| 0 <= j < i ==> (#[trigger] chains@[j]).name@ == g.chains@[j].name@ && chains@[j].tasks@ == g.chains@[j].tasks@
                && chains@[j].endpoints@ == g.chains@[j].endpoints@,
        decreases g.chains@.len() - i,
    {
        let c = &g.chains[i];
        chains.push(ChainO { name: c.name.clone(), tasks: indices(&c.tasks), endpoints: indices(&c.endpoints) });
        i += 1;
    }
    let mut ppi_names: Vec<String> = Vec::new();
    i = 0;
    while i < g.ppi.len()
        invariant i <= g.ppi@.len(), ppi_names@.len() == i, forall|j: int| 0 <= j < i ==> (#[trigger] ppi_names@[j])@ == g.ppi@[j].name@,
        decreases g.ppi@.len() - i,
    {
        ppi_names.push(g.ppi[i].name.clone());
        i += 1;
    }
    ImageO { target: target_of(g.target), partitions, tasks, resources, endpoints, chains, ppi_names, duration: g.operating_duration_ticks, log_capacity: g.log_capacity }
}

// ----------------------------------------------- the image for `accepted` --

/// The Partition that owns a register's peripheral; a value that is no
/// Partition's index when none does.
pub open spec fn owner_of(r: GenPpiReg) -> usize {
    match r.owner {
        Some(x) => x,
        None => usize::MAX,
    }
}

fn owner(r: &GenPpiReg) -> (o: usize)
    ensures o == owner_of(*r),
{
    match r.owner {
        Some(x) => x,
        None => usize::MAX,
    }
}

pub open spec fn ppi_is(c: GenPpi, v: PpiA) -> bool {
    &&& v.channel == c.channel
    &&& v.event_offset == c.event.offset
    &&& v.event_owner == owner_of(c.event)
    &&& v.task_offset == c.task.offset
    &&& v.task_owner == owner_of(c.task)
    &&& v.fork == (c.fork is Some)
    &&& match c.fork {
        Some(f) => v.fork_offset == f.offset && v.fork_owner == owner_of(f),
        None => v.fork_offset == 0 && v.fork_owner == 0,
    }
}

pub open spec fn endpoint_a_is(e: GenEndpoint, v: EndpointA) -> bool {
    &&& v.plain == (e.protocol is None)
    &&& v.capacity == e.capacity
    &&& v.roles@.len() == e.roles@.len()
    &&& (forall|r: int| 0 <= r < v.roles@.len() ==> #[trigger] v.roles@[r] == e.roles@[r].1)
    &&& v.validates@.len() == e.validates@.len()
    &&& (forall|r: int| 0 <= r < v.validates@.len() ==> (#[trigger] v.validates@[r])@ == e.validates@[r]@)
}

/// The five values hold what `accept_v::accepted` reads of the derived
/// configuration `g`, field for field.
pub open spec fn accept_image_is(g: Generated, tasks: Seq<TaskA>, levels: Seq<u8>, endpoints: Seq<EndpointA>, ppi: Seq<PpiA>, limit: usize) -> bool {
    &&& tasks.len() == g.tasks@.len()
    &&& (forall|i: int| 0 <= i < tasks.len() ==> (#[trigger] tasks[i]).priority == g.tasks@[i].priority && tasks[i].partition == g.tasks@[i].partition
            && tasks[i].period == g.tasks@[i].period_ticks && tasks[i].deadline == g.tasks@[i].deadline_ticks && tasks[i].budget == g.tasks@[i].budget_cycles)
    &&& levels.len() == g.partitions@.len()
    &&& (forall|i: int| 0 <= i < levels.len() ==> #[trigger] levels[i] == level_code(g.partitions@[i].level))
    &&& endpoints.len() == g.endpoints@.len()
    &&& (forall|i: int| 0 <= i < endpoints.len() ==> endpoint_a_is(g.endpoints@[i], #[trigger] endpoints[i]))
    &&& ppi.len() == g.ppi@.len()
    &&& (forall|i: int| 0 <= i < ppi.len() ==> ppi_is(g.ppi@[i], #[trigger] ppi[i]))
    &&& limit == g.target.ppi_channels as usize
}

fn endpoint_a_of(e: &GenEndpoint) -> (v: EndpointA)
    ensures endpoint_a_is(*e, v),
{
    let mut roles: Vec<usize> = Vec::new();
    let mut r: usize = 0;
    while r < e.roles.len()
        invariant r <= e.roles@.len(), roles@.len() == r, forall|j: int| 0 <= j < r ==> #[trigger] roles@[j] == e.roles@[j].1,
        decreases e.roles@.len() - r,
    {
        roles.push(e.roles[r].1);
        r += 1;
    }
    let mut validates: Vec<Vec<bool>> = Vec::new();
    r = 0;
    while r < e.validates.len()
        invariant r <= e.validates@.len(), validates@.len() == r, forall|j: int| 0 <= j < r ==> (#[trigger] validates@[j])@ == e.validates@[j]@,
        decreases e.validates@.len() - r,
    {
        let mut row: Vec<bool> = Vec::new();
        let mut k: usize = 0;
        while k < e.validates[r].len()
            invariant r < e.validates@.len(), k <= e.validates@[r as int]@.len(), row@.len() == k, forall|j: int| 0 <= j < k ==> #[trigger] row@[j] == e.validates@[r as int]@[j],
            decreases e.validates@[r as int]@.len() - k,
        {
            row.push(e.validates[r][k]);
            k += 1;
        }
        assert(row@ =~= e.validates@[r as int]@);
        validates.push(row);
        r += 1;
    }
    EndpointA { plain: e.protocol.is_none(), capacity: e.capacity, roles, validates }
}

/// One Task's row of the image (a function of its own since 2026-12-02:
/// Aeneas does not translate the row built inside the loop).
fn task_a_of(t: &GenTask) -> (v: TaskA)
    ensures v.priority == t.priority, v.partition == t.partition, v.period == t.period_ticks, v.deadline == t.deadline_ticks, v.budget == t.budget_cycles,
{
    TaskA { priority: t.priority, partition: t.partition, period: t.period_ticks, deadline: t.deadline_ticks, budget: t.budget_cycles }
}

/// One fixed PPI channel's row of the image.
fn ppi_a_of(c: &GenPpi) -> (v: PpiA)
    ensures ppi_is(*c, v),
{
    let (fork, fork_offset, fork_owner) = match &c.fork {
        Some(f) => (true, f.offset, owner(f)),
        None => (false, 0, 0),
    };
    PpiA { channel: c.channel, event_offset: c.event.offset, event_owner: owner(&c.event), task_offset: c.task.offset, task_owner: owner(&c.task), fork, fork_offset, fork_owner }
}

/// The Tasks' rows (the four loops are functions of their own since
/// 2026-12-02, each over the one vector it reads, for the Lean translation:
/// Aeneas refuses these loops inside `accept_image` and over the whole
/// `Generated`).
fn tasks_a_of(src: &Vec<GenTask>) -> (tasks: Vec<TaskA>)
    ensures
        tasks@.len() == src@.len(),
        forall|j: int| 0 <= j < tasks@.len() ==> (#[trigger] tasks@[j]).priority == src@[j].priority && tasks@[j].partition == src@[j].partition
            && tasks@[j].period == src@[j].period_ticks && tasks@[j].deadline == src@[j].deadline_ticks && tasks@[j].budget == src@[j].budget_cycles,
{
    let mut tasks: Vec<TaskA> = Vec::new();
    let mut i: usize = 0;
    while i < src.len()
        invariant
            i <= src@.len(),
            tasks@.len() == i,
            forall|j: int| 0 <= j < i ==> (#[trigger] tasks@[j]).priority == src@[j].priority && tasks@[j].partition == src@[j].partition
                && tasks@[j].period == src@[j].period_ticks && tasks@[j].deadline == src@[j].deadline_ticks && tasks@[j].budget == src@[j].budget_cycles,
        decreases src@.len() - i,
    {
        tasks.push(task_a_of(&src[i]));
        i += 1;
    }
    tasks
}

fn levels_a_of(src: &Vec<GenPartition>) -> (levels: Vec<u8>)
    ensures levels@.len() == src@.len(), forall|j: int| 0 <= j < levels@.len() ==> #[trigger] levels@[j] == level_code(src@[j].level),
{
    let mut levels: Vec<u8> = Vec::new();
    let mut i: usize = 0;
    while i < src.len()
        invariant i <= src@.len(), levels@.len() == i, forall|j: int| 0 <= j < i ==> #[trigger] levels@[j] == level_code(src@[j].level),
        decreases src@.len() - i,
    {
        levels.push(level_of(&src[i].level));
        i += 1;
    }
    levels
}

fn endpoints_a_of(src: &Vec<GenEndpoint>) -> (endpoints: Vec<EndpointA>)
    ensures endpoints@.len() == src@.len(), forall|j: int| 0 <= j < endpoints@.len() ==> endpoint_a_is(src@[j], #[trigger] endpoints@[j]),
{
    let mut endpoints: Vec<EndpointA> = Vec::new();
    let mut i: usize = 0;
    while i < src.len()
        invariant i <= src@.len(), endpoints@.len() == i, forall|j: int| 0 <= j < i ==> endpoint_a_is(src@[j], #[trigger] endpoints@[j]),
        decreases src@.len() - i,
    {
        endpoints.push(endpoint_a_of(&src[i]));
        i += 1;
    }
    endpoints
}

fn ppis_a_of(src: &Vec<GenPpi>) -> (ppi: Vec<PpiA>)
    ensures ppi@.len() == src@.len(), forall|j: int| 0 <= j < ppi@.len() ==> ppi_is(src@[j], #[trigger] ppi@[j]),
{
    let mut ppi: Vec<PpiA> = Vec::new();
    let mut i: usize = 0;
    while i < src.len()
        invariant i <= src@.len(), ppi@.len() == i, forall|j: int| 0 <= j < i ==> ppi_is(src@[j], #[trigger] ppi@[j]),
        decreases src@.len() - i,
    {
        ppi.push(ppi_a_of(&src[i]));
        i += 1;
    }
    ppi
}

/// The image for `accept_v::accept`.
pub fn accept_image(g: &Generated) -> (r: (Vec<TaskA>, Vec<u8>, Vec<EndpointA>, Vec<PpiA>, usize))
    ensures accept_image_is(*g, r.0@, r.1@, r.2@, r.3@, r.4),
{
    (tasks_a_of(&g.tasks), levels_a_of(&g.partitions), endpoints_a_of(&g.endpoints), ppis_a_of(&g.ppi), g.target.ppi_channels as usize)
}

// ------------------------------------------------------------------ CRC-32
//
// The audit's low finding 51 (2026-12-05): the Generator's checksum is
// CRC-32 of the bytes it is given, proven of the code. The three
// definitions are restated here from the Config_Checker's
// (`rsk-confcheck/src/image_v.rs`) and the Kernel's
// (`rsk-kernel/src/arch/bound.rs`): the three tools share no code (R26.1).
// Until this date `derive::crc32` was ordinary Rust with one test vector.
// The byte images it is applied to (`derive::tables_bytes`, `ppi_bytes`,
// `endpoint_bytes`, `layout_bytes`) are `encode_v.rs`'s, proven since
// 2026-12-15.

/// One round of CRC-32 (IEEE 802.3, reflected): the register shifted right
/// by one bit and, when the bit shifted out is 1, the reflected polynomial
/// added.
pub open spec fn crc_round(crc: u32) -> u32 {
    if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320u32 } else { crc >> 1 }
}

pub open spec fn crc_rounds(crc: u32, n: nat) -> u32
    decreases n,
{
    if n == 0 { crc } else { crc_rounds(crc_round(crc), (n - 1) as nat) }
}

/// The register after one more byte: the byte added to the low bits, then
/// eight rounds.
pub open spec fn crc_byte(crc: u32, b: u8) -> u32 {
    crc_rounds(crc ^ (b as u32), 8)
}

/// The register after the first `n` bytes, from all ones.
pub open spec fn crc_state(bytes: Seq<u8>, n: int) -> u32
    decreases n,
{
    if n <= 0 { 0xFFFF_FFFFu32 } else { crc_byte(crc_state(bytes, n - 1), bytes[n - 1]) }
}

/// CRC-32 of a byte sequence: the register after every byte, complemented.
pub open spec fn crc32_of(bytes: Seq<u8>) -> u32 {
    !crc_state(bytes, bytes.len() as int)
}

/// **The Generator's checksum is CRC-32 of the bytes.** `derive::crc32`
/// is this function.
/// The audit of 2026-12-05 (finding 51): the Generator's CRC-32 of an
/// emitted image, proven equal to the specification the Config_Checker's
/// own is proven against (restated here; the two crates share no code).
pub fn crc32(bytes: &[u8]) -> (r: u32)
    ensures r == crc32_of(bytes@),
{
    let mut crc: u32 = 0xFFFF_FFFF;
    let mut i: usize = 0;
    while i < bytes.len()
        invariant i <= bytes.len(), crc == crc_state(bytes@, i as int),
        decreases bytes.len() - i,
    {
        let start: u32 = crc ^ (bytes[i] as u32);
        let mut c: u32 = start;
        let mut k: usize = 0;
        while k < 8
            invariant k <= 8, crc_rounds(c, (8 - k) as nat) == crc_rounds(start, 8),
            decreases 8 - k,
        {
            let mask: u32 = if (c & 1) == 1 { 0xFFFF_FFFF } else { 0 };
            let next: u32 = (c >> 1) ^ (0xEDB8_8320u32 & mask);
            assert(next == (if c & 1 == 1 { (c >> 1) ^ 0xEDB8_8320u32 } else { c >> 1 })) by (bit_vector)
                requires next == (c >> 1) ^ (0xEDB8_8320u32 & mask), mask == (if (c & 1) == 1 { 0xFFFF_FFFFu32 } else { 0u32 });
            assert(crc_rounds(c, (8 - k) as nat) == crc_rounds(crc_round(c), (8 - k - 1) as nat));
            c = next;
            k = k + 1;
        }
        assert(crc_rounds(c, 0) == c);
        crc = c;
        i = i + 1;
    }
    !crc
}

} // verus!
