//! Derived values (R23): Ceilings, nesting depths, capacities (the timer
//! slots by the rule of R9.4, the lock stack, the event log), the
//! priority-to-hardware map, the dispatch vectors, the converted times
//! (R21.2), and the Generated_Config checksum (R24.1). Every derived value
//! is a function of the validated declaration alone, so two runs on the
//! same declaration give the same values (R23.6), and Ceilings and
//! capacities do not depend on the declaration order (R23.2, Property 13).

use crate::convert::{to_cycles, to_ticks, Change, Rounding};
use crate::decl::{Declaration, Diagnostic, ItemRef, Level, MitPolicy, Release, Response, Source, StateDecl};
use crate::layout::{self, Plan};
use crate::target::Target;

/// "No timed-event slot" (`rsk_kernel::logic::NO_SLOT`).
pub const NO_SLOT: u8 = 0xFF;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Periodic,
    Sporadic,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Periodic => "periodic",
            Kind::Sporadic => "sporadic",
        }
    }
    /// The Kernel encoding (`KIND_PERIODIC` = 0, `KIND_SPORADIC` = 1).
    pub fn code(self) -> u8 {
        match self {
            Kind::Periodic => 0,
            Kind::Sporadic => 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReleaseSource {
    /// A peripheral interrupt: the peripheral and its NVIC line.
    Interrupt { peripheral: String, irq: u16 },
    Signal(String),
    /// A message arriving at role `role` of Endpoint `endpoint` (R40.3).
    Endpoint { endpoint: String, role: String },
}

/// An end-to-end chain (task 21.5; R41.4): global Task indices in order,
/// the Endpoint index of each hop, and the deadline in ticks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenChain {
    pub name: String,
    pub tasks: Vec<usize>,
    pub endpoints: Vec<usize>,
    pub deadline_ticks: u64,
}

/// An Endpoint of Generated_Config (task 21.2): two roles bound to Tasks,
/// two directed channels of `capacity` messages of `payload` bytes in the
/// Kernel's Endpoint storage from byte `storage`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenEndpoint {
    pub name: String,
    pub index: usize,
    pub ty: String,
    /// The governing Protocol (task 21.1), `None` for the plain form.
    pub protocol: Option<String>,
    /// The Protocol_Checker's bound (R41.1): the largest over the channels,
    /// the capacity for the plain form.
    pub k: u32,
    /// Per directed channel (from role, to role, k), Protocol form only.
    pub channels: Vec<(String, String, u32)>,
    /// The configurations of the product of the projections the
    /// Protocol_Checker certified deadlock-free (task 21.6, R41.3); 0 for
    /// the plain form.
    pub configurations: usize,
    /// (role, its local type rendered), Protocol form only (R38.3).
    pub projections: Vec<(String, String)>,
    /// (role, its local type), for the role APIs of task 21.3.
    pub locals: Vec<(String, rsk_protocol::Local)>,
    /// The roles' states from the verified flattening (A-P1, 2026-11-09):
    /// (role, states), in the declared roles' order.
    pub verified_states: Vec<(String, Vec<crate::roles::RoleState>)>,
    /// The Protocol's labels in order of appearance: the label word of a message.
    pub labels: Vec<String>,
    pub capacity: u32,
    pub payload: u32,
    /// (role name, global Task index), in declaration order.
    pub roles: Vec<(String, usize)>,
    /// Whether a message arriving for the role releases its Task (R40.3).
    /// Whether a message arriving for each role releases its Task (R40.3),
    /// per role (task 21.7: two to `MAX_ROLES` roles).
    pub release: Vec<bool>,
    /// Per role (declaration order), the validation functions `(label,
    /// path)` of task 21.4 (R42.4).
    pub validators: Vec<Vec<(Option<String>, String)>>,
    /// R42.4 (audit finding 2): `validates[r][f]`: role `r` declares a
    /// validation function and role `f` is of another Partition of lower
    /// Criticality_Level (`EndpointCfg::validates`: the edges on which the
    /// Kernel accepts a rejection report).
    pub validates: Vec<Vec<bool>>,
    /// Task 21.6 (R41.3, A-P8): per role, the Endpoints whose receives its
    /// operations may wait for (`after`).
    pub after: Vec<Vec<String>>,
    /// The Endpoint's rank in the acyclic gating order (every `after` edge
    /// rises in rank; 0 for an Endpoint nothing gates, and for plain ones).
    pub gating_rank: u32,
    /// Per role, the declared operations per Job (task 21.5, R40.2).
    pub ops: Vec<u32>,
    pub storage: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenTask {
    /// `partition.task`, the stable identifier (R25.2).
    pub id: String,
    pub name: String,
    pub partition: usize,
    pub index: usize,
    pub priority: u8,
    pub kind: Kind,
    pub offset_ticks: u64,
    /// Period (periodic) or MIT (sporadic).
    pub period_ticks: u64,
    pub deadline_ticks: u64,
    pub budget_cycles: u32,
    pub fpu: bool,
    pub mit_policy: MitPolicy,
    pub source: Option<ReleaseSource>,
    /// Global Resource indices, ascending.
    pub resources: Vec<usize>,
    pub raises: Vec<String>,
    /// Per-Task state (PR-25), emitted as cells of the Partition's glue.
    pub state: Vec<StateDecl>,
    /// PR-07: at most the number of declared Resources.
    pub nesting_depth: u8,
    pub dispatch_irq: u16,
    pub slot_release: u8,
    pub slot_deadline: u8,
    pub slot_budget: u8,
    /// The Rust path of the Job wrapper in the Partition crate.
    pub entry_path: String,
}

impl GenTask {
    pub fn vector(&self) -> u16 {
        16 + self.dispatch_irq
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenResource {
    pub id: String,
    pub name: String,
    pub partition: usize,
    pub index: usize,
    pub ceiling: u8,
    /// Global Task indices, ascending.
    pub accessors: Vec<usize>,
    pub ty: String,
    pub init: String,
    /// The Resource invariant closure, as declared (R46.4).
    pub invariant: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenPartition {
    pub name: String,
    pub index: usize,
    pub krate: String,
    pub level: Level,
    pub fault: Response,
    pub overrun: Response,
    pub deadline_miss: Response,
    pub mit_threshold: u32,
    pub code_bytes: u64,
    pub ram_bytes: u64,
    pub stack_bytes: u64,
    pub init_arena: u64,
    pub peripherals: Vec<String>,
    pub tasks: Vec<usize>,
    pub resources: Vec<usize>,
    pub signals: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Generated {
    pub target: &'static Target,
    pub variant: String,
    pub operating_duration_ticks: u64,
    pub safe_state: String,
    pub tasks: Vec<GenTask>,
    pub resources: Vec<GenResource>,
    pub partitions: Vec<GenPartition>,
    /// Endpoints (task 21.2), in declaration order.
    pub endpoints: Vec<GenEndpoint>,
    /// The bytes of the Kernel's Endpoint storage.
    pub endpoint_storage_bytes: u32,
    /// End-to-end chains (task 21.5; R41.4).
    pub chains: Vec<GenChain>,
    /// Fixed PPI channels (docs/pacemaker PM33.1), by channel number.
    pub ppi: Vec<GenPpi>,
    pub plan: Plan,
    /// Capacities (PR-14): lock stack, timed-event slots, event log.
    pub lock_capacity: usize,
    pub slot_count: usize,
    pub log_capacity: usize,
    /// FPDSCR.FZ for every Job's floating-point context (erratum 839676).
    pub fp_flush_to_zero: bool,
    /// (Task level, NVIC priority byte) for every level in use, ascending level.
    pub priority_map: Vec<(u8, u8)>,
    pub kernel_levels: Vec<u8>,
    pub changes: Vec<Change>,
    /// CRC-32 over the Generated_Config tables (R24.1, R12.3).
    pub checksum: u32,
}

/// One register of a fixed PPI channel, resolved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenPpiReg {
    pub peripheral: String,
    pub offset: u32,
    /// The register's address: what the Kernel writes to the channel's
    /// end-point register.
    pub address: u32,
    /// The Partition that owns the peripheral (PM33.2), or none.
    pub owner: Option<usize>,
}

/// A fixed PPI channel (docs/pacemaker PM33.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenPpi {
    pub name: String,
    pub channel: u8,
    pub event: GenPpiReg,
    pub task: GenPpiReg,
    pub fork: Option<GenPpiReg>,
}

/// The labels of a global Protocol in order of first appearance (the label
/// word of a message, task 21.3).
/// The rank of an Endpoint in the gating order (task 21.6, R41.3, A-P8):
/// one more than the largest rank of the Endpoints that gate it, 0 when
/// none does. The declaration is validated acyclic, so the recursion ends.
fn gating_rank(decl: &Declaration, name: &str) -> u32 {
    fn go(decl: &Declaration, name: &str, depth: usize) -> u32 {
        if depth > decl.endpoints.len() {
            return 0;
        }
        let Some(e) = decl.endpoints.iter().find(|e| e.name == name) else { return 0 };
        let mut gates: Vec<String> = e.roles.iter().flat_map(|r| r.after.iter().cloned()).collect();
        if e.protocol.is_some() {
            for r in &e.roles {
                if let Some(rel) = crate::validate::release_endpoint_of(decl, &r.partition, &r.task) {
                    gates.push(rel);
                }
            }
        }
        gates
            .iter()
            .filter(|g| decl.endpoints.iter().any(|x| &x.name == *g && x.protocol.is_some() && x.name != name))
            .map(|g| go(decl, g, depth + 1) + 1)
            .max()
            .unwrap_or(0)
    }
    go(decl, name, 0)
}

fn global_labels(g: &rsk_protocol::Global) -> Vec<String> {
    fn walk(g: &rsk_protocol::Global, out: &mut Vec<String>) {
        match g {
            rsk_protocol::Global::End | rsk_protocol::Global::Continue(_) => {}
            rsk_protocol::Global::Msg(m, rest) => {
                if !out.contains(&m.label) {
                    out.push(m.label.clone());
                }
                walk(rest, out);
            }
            rsk_protocol::Global::Choice { branches, .. } => {
                for b in branches {
                    walk(b, out);
                }
            }
            rsk_protocol::Global::Rec { body, .. } => walk(body, out),
        }
    }
    let mut out = Vec::new();
    walk(g, &mut out);
    out
}

/// NVIC priority byte of a Task level (DD-02, `arch::cm4::encode_level`).
pub fn encode_level(level: u8) -> u8 {
    // Verified (`derive_v::priority_byte`): total, where `(8 - level) << 5`
    // underflowed for a level above 8.
    crate::derive_v::priority_byte(level)
}

pub fn derive(decl: &Declaration, target: &'static Target) -> Result<Generated, Vec<Diagnostic>> {
    let (tick_hz, cpu_hz) = (target.tick_hz, target.cpu_hz);
    let mut changes = Vec::new();
    let mut note = |what: String, declared, converted: u64, unit: &'static str, rounded: bool| {
        if rounded {
            changes.push(Change {
                what,
                declared,
                converted,
                unit,
            });
        }
    };
    let (operating_duration_ticks, r) = to_ticks(decl.operating_duration, tick_hz, cpu_hz, Rounding::Down).expect("validated");
    note("operating_duration".into(), decl.operating_duration, operating_duration_ticks, "ticks", r);

    let plan = layout::plan(decl, target)?;

    // Global numbering in declaration order.
    let mut partitions = Vec::new();
    let mut resources = Vec::new();
    let mut tasks = Vec::new();
    for (pi, p) in decl.partitions.iter().enumerate() {
        let first_resource = resources.len();
        for r in &p.resources {
            resources.push(GenResource {
                id: format!("{}.{}", p.name, r.name),
                name: r.name.clone(),
                partition: pi,
                index: resources.len(),
                ceiling: 0,
                accessors: Vec::new(),
                ty: r.ty.clone(),
                init: r.init.clone(),
                invariant: r.invariant.clone(),
            });
        }
        let first_task = tasks.len();
        for t in &p.tasks {
            let index = tasks.len();
            let (budget_cycles, rb) = to_cycles(t.budget, tick_hz, cpu_hz, Rounding::Up).expect("validated");
            note(format!("{}.{}.budget", p.name, t.name), t.budget, budget_cycles, "cycles", rb);
            let (deadline_ticks, rd) = to_ticks(t.deadline, tick_hz, cpu_hz, Rounding::Down).expect("validated");
            note(format!("{}.{}.deadline", p.name, t.name), t.deadline, deadline_ticks, "ticks", rd);
            let (kind, period_ticks, offset_ticks, mit_policy, source) = match &t.release {
                Release::Periodic { period, offset } => {
                    let (pt, rp) = to_ticks(*period, tick_hz, cpu_hz, Rounding::Down).expect("validated");
                    note(format!("{}.{}.period", p.name, t.name), *period, pt, "ticks", rp);
                    let ot = match offset {
                        Some(o) => {
                            let (ot, ro) = to_ticks(*o, tick_hz, cpu_hz, Rounding::Nearest).expect("validated");
                            note(format!("{}.{}.offset", p.name, t.name), *o, ot, "ticks", ro);
                            ot
                        }
                        None => 0,
                    };
                    (Kind::Periodic, pt, ot, MitPolicy::Defer, None)
                }
                Release::Sporadic { mit, policy, source } => {
                    let (mt, rm) = to_ticks(*mit, tick_hz, cpu_hz, Rounding::Down).expect("validated");
                    note(format!("{}.{}.mit", p.name, t.name), *mit, mt, "ticks", rm);
                    let src = match source {
                        Source::Interrupt(name) => {
                            let per = target.peripheral(name).expect("validated");
                            ReleaseSource::Interrupt {
                                peripheral: name.clone(),
                                irq: per.irq.expect("validated"),
                            }
                        }
                        Source::Signal(name) => ReleaseSource::Signal(name.clone()),
                        Source::Endpoint(name) => {
                            let e = decl.endpoints.iter().find(|e| &e.name == name).expect("validated");
                            let role = e.roles.iter().find(|r| r.partition == p.name && r.task == t.name).expect("validated");
                            ReleaseSource::Endpoint { endpoint: name.clone(), role: role.role.clone() }
                        }
                    };
                    (Kind::Sporadic, mt, 0, *policy, Some(src))
                }
            };
            let mut res: Vec<usize> = t
                .resources
                .iter()
                .map(|name| first_resource + p.resources.iter().position(|r| &r.name == name).expect("validated"))
                .collect();
            res.sort_unstable();
            for &ri in &res {
                resources[ri].accessors.push(index);
            }
            // Verified (`derive_v::nesting_depth`): the count as the byte the
            // Task_Model holds. The cast it replaces truncated above 255.
            let Some(nesting_depth) = crate::derive_v::nesting_depth(res.len()) else {
                return Err(vec![Diagnostic::new(
                    "PR-07",
                    ItemRef::Declaration,
                    format!("Task `{}.{}` lists {} Resources; at most 255", p.name, t.name, res.len()),
                )]);
            };
            tasks.push(GenTask {
                id: format!("{}.{}", p.name, t.name),
                name: t.name.clone(),
                partition: pi,
                index,
                priority: t.priority,
                kind,
                offset_ticks,
                period_ticks,
                deadline_ticks,
                budget_cycles: budget_cycles as u32,
                fpu: t.fpu,
                mit_policy,
                source,
                resources: res,
                raises: t.raises.clone(),
                state: t.state.clone(),
                nesting_depth,
                dispatch_irq: target.dispatch_irqs[index],
                slot_release: NO_SLOT,
                slot_deadline: NO_SLOT,
                slot_budget: NO_SLOT,
                entry_path: format!("::{}::rsk_jobs::{}", p.krate, t.name),
            });
        }
        partitions.push(GenPartition {
            name: p.name.clone(),
            index: pi,
            krate: p.krate.clone(),
            level: p.level,
            fault: p.fault,
            overrun: p.overrun,
            deadline_miss: p.deadline_miss,
            mit_threshold: p.mit_threshold,
            code_bytes: p.code,
            ram_bytes: p.ram,
            stack_bytes: p.stack,
            init_arena: p.init_arena,
            peripherals: p.peripherals.clone(),
            tasks: (first_task..tasks.len()).collect(),
            resources: (first_resource..resources.len()).collect(),
            signals: p.signals.iter().map(|s| s.name.clone()).collect(),
        });
    }
    // Endpoints (task 21.2): roles resolved to Task indices, the arrival
    // releases from the Tasks' sources, the storage laid out in order.
    let mut endpoints = Vec::new();
    let mut storage: u32 = 0;
    for (ei, e) in decl.endpoints.iter().enumerate() {
        let roles: Vec<(String, usize)> = e
            .roles
            .iter()
            .map(|r| (r.role.clone(), tasks.iter().position(|t| t.id == format!("{}.{}", r.partition, r.task)).expect("validated")))
            .collect();
        let release: Vec<bool> = roles
            .iter()
            .map(|(role, ti)| matches!(&tasks[*ti].source, Some(ReleaseSource::Endpoint { endpoint, role: r }) if endpoint == &e.name && r == role))
            .collect();
        // Task 21.1: the Protocol's bound and projections (validated: the
        // checker accepted it).
        let (k, channels, projections, locals, labels, configurations, verified_states) = match &e.protocol {
            None => (e.capacity, Vec::new(), Vec::new(), Vec::new(), Vec::new(), 0, Vec::new()),
            Some(pname) => {
                let p = decl.protocols.iter().find(|p| &p.name == pname).expect("validated");
                let role_names: Vec<&str> = e.roles.iter().map(|r| r.role.as_str()).collect();
                let checked = rsk_protocol::check_protocol(&p.text, &role_names, e.capacity).expect("validated");
                // The role modules' states from the verified tables (A-P1; the
                // plain projection `checked.locals` is rendered in the
                // documentation comments and the Task_Model only, 2026-11-09).
                let verified_states: Vec<(String, Vec<crate::roles::RoleState>)> =
                    checked.locals.iter().map(|(r, _)| (r.clone(), crate::roles::states_for(&checked, r))).collect();
                (
                    checked.k,
                    checked.channels.iter().map(|c| (c.from.clone(), c.to.clone(), c.k)).collect(),
                    checked.locals.iter().map(|(r, l)| (r.clone(), l.render())).collect(),
                    checked.locals.clone(),
                    checked.labels.clone(),
                    checked.configurations,
                    verified_states,
                )
            }
        };
        let validators = e.roles.iter().map(|r| r.validate.clone()).collect();
        let level = |r: &crate::decl::RoleDecl| decl.partitions.iter().find(|p| p.name == r.partition).map(|p| p.level.code()).expect("validated");
        let validates: Vec<Vec<bool>> = e
            .roles
            .iter()
            .map(|r| e.roles.iter().map(|f| !r.validate.is_empty() && r.partition != f.partition && level(r) < level(f)).collect())
            .collect();
        let ops = e.roles.iter().map(|r| r.ops).collect();
        // Task 21.7 (R41.3): the explicit `after` edges, plus the implicit one
        // from the Protocol Endpoint whose arrival releases the role's Task
        // (its gate is the Release's receive; validate.rs checks the relation).
        let after: Vec<Vec<String>> = e
            .roles
            .iter()
            .map(|r| {
                let mut a = r.after.clone();
                if e.protocol.is_some() {
                    if let Some(rel) = crate::validate::release_endpoint_of(decl, &r.partition, &r.task) {
                        if rel != e.name && !a.contains(&rel) && decl.endpoints.iter().any(|x| x.name == rel && x.protocol.is_some()) {
                            a.push(rel);
                        }
                    }
                }
                a
            })
            .collect();
        let gating_rank = gating_rank(decl, &e.name);
        endpoints.push(GenEndpoint { name: e.name.clone(), index: ei, ty: e.ty.clone(), protocol: e.protocol.clone(), k, channels, configurations, projections, locals, verified_states, labels, after, gating_rank, capacity: e.capacity, payload: e.payload, roles, release, validators, validates, ops, storage });
        storage += (e.roles.len() * e.roles.len()) as u32 * e.capacity as u32 * e.payload as u32; // task 21.7: one channel per ordered pair, the diagonal unused
    }
    let endpoint_storage_bytes = storage;
    // Chains (task 21.5): Tasks and connecting Endpoints by index, the
    // deadline rounded down (R21.2).
    let mut chains = Vec::new();
    for c in &decl.chains {
        let task_ix: Vec<usize> = c.tasks.iter().map(|(p, t)| tasks.iter().position(|x| x.id == format!("{p}.{t}")).expect("validated")).collect();
        let mut hops = Vec::new();
        for (h, w) in task_ix.windows(2).enumerate() {
            // The Endpoint the hop names, or the first that connects its
            // two Tasks (2026-12-05, the audit's finding 48).
            let ei = match c.via.get(h).and_then(|v| v.as_ref()) {
                Some(name) => endpoints.iter().position(|e: &GenEndpoint| &e.name == name).expect("validated"),
                None => endpoints.iter().position(|e: &GenEndpoint| e.roles.iter().any(|(_, t)| *t == w[0]) && e.roles.iter().any(|(_, t)| *t == w[1])).expect("validated"),
            };
            hops.push(ei);
        }
        let (deadline_ticks, rd) = to_ticks(c.deadline, tick_hz, cpu_hz, Rounding::Down).expect("validated");
        note(format!("chain.{}.deadline", c.name), c.deadline, deadline_ticks, "ticks", rd);
        chains.push(GenChain { name: c.name.clone(), tasks: task_ix, endpoints: hops, deadline_ticks });
    }
    // Fixed PPI channels (docs/pacemaker PM33.1): the channel number is the
    // position in the declaration; each register resolved to its address.
    let resolve = |r: &crate::decl::PpiRef| GenPpiReg {
        peripheral: r.peripheral.clone(),
        offset: r.offset,
        address: target.peripheral(&r.peripheral).expect("validated").window_base + r.offset,
        owner: decl.partitions.iter().position(|p| p.peripherals.iter().any(|x| *x == r.peripheral)),
    };
    let ppi: Vec<GenPpi> = decl
        .ppi
        .iter()
        .enumerate()
        .map(|(i, c)| GenPpi { name: c.name.clone(), channel: i as u8, event: resolve(&c.event), task: resolve(&c.task), fork: c.fork.as_ref().map(resolve) })
        .collect();
    // Ceilings (R23.1): the maximum Priority over the accessor set, a
    // function of the set alone (R23.2).
    for r in &mut resources {
        // Verified (`derive_v::ceiling`): no accessor above it, one at it.
        let priorities: Vec<u8> = r.accessors.iter().map(|&t| tasks[t].priority).collect();
        assert!(!priorities.is_empty(), "validated: at least one accessor");
        r.ceiling = crate::derive_v::ceiling(&priorities);
    }
    // Timed-event slots (R9.4, PR-14): one release slot per Periodic_Task
    // or deferring Sporadic_Task, one deadline and one Budget slot per
    // Task, then the end-of-operation and housekeeping slots.
    // Verified (`derive_v::slot_plan`): every slot given once, below the
    // count less the Kernel's two, the count at most 253. The loop it
    // replaces counted in a `u8` and checked the limit afterwards.
    let wants: Vec<bool> = tasks.iter().map(|t| t.kind == Kind::Periodic || t.mit_policy == MitPolicy::Defer).collect();
    let Some((slots, count)) = crate::derive_v::slot_plan(&wants) else {
        let needed: usize = wants.iter().map(|w| if *w { 3 } else { 2 }).sum::<usize>() + 2;
        return Err(vec![Diagnostic::new(
            "PR-14",
            ItemRef::Declaration,
            format!("{needed} timed-event slots exceed the 253 the Kernel addresses"),
        )]);
    };
    for (t, s) in tasks.iter_mut().zip(slots.iter()) {
        t.slot_release = s.release;
        t.slot_deadline = s.deadline;
        t.slot_budget = s.budget;
    }
    let slot_count = count as usize;
    // Lock stack (PR-07): every in-progress Job holds at most its declared
    // Resources, so the sum over Tasks bounds the stack.
    // Verified (`derive_v::lock_capacity`): the sum, 1 when it is 0.
    let counts: Vec<usize> = tasks.iter().map(|t| t.resources.len()).collect();
    let Some(lock_capacity) = crate::derive_v::lock_capacity(&counts) else {
        return Err(vec![Diagnostic::new("PR-07", ItemRef::Declaration, "the Tasks' Resource lists exceed what a lock stack can hold")]);
    };
    let mut levels: Vec<u8> = tasks.iter().map(|t| t.priority).collect();
    levels.sort_unstable();
    levels.dedup();
    let priority_map = levels.iter().map(|&l| (l, encode_level(l))).collect();

    let mut g = Generated {
        target,
        variant: decl.variant.clone(),
        operating_duration_ticks,
        safe_state: decl.safe_state.clone(),
        tasks,
        resources,
        partitions,
        endpoints,
        endpoint_storage_bytes,
        chains,
        ppi,
        plan,
        lock_capacity,
        slot_count,
        log_capacity: decl.log_capacity as usize,
        fp_flush_to_zero: decl.fp_flush_to_zero,
        priority_map,
        kernel_levels: vec![0],
        changes,
        checksum: 0,
    };
    g.checksum = checksum(&g);
    Ok(g)
}

/// CRC-32 (IEEE 802.3, reflected, as `crc32` tools compute it).
///
/// Since 2026-12-05 (the audit's low finding 51) this is
/// `image_v::crc32`, proven by Verus to be CRC-32 of the bytes.
pub fn crc32(bytes: &[u8]) -> u32 {
    crate::image_v::crc32(bytes)
}

/// The canonical byte image of Generated_Config (R24.1): the tables the
/// Kernel holds (`tables_bytes`) and then the fixed PPI channels
/// (`ppi_bytes`, empty when none is declared). Its CRC-32 is the
/// configuration checksum the boot check covers (R12.3) and the
/// Config_Checker recomputes (R26.4).
pub fn config_bytes(g: &Generated) -> Vec<u8> {
    let mut out = tables_bytes(g);
    out.extend_from_slice(&ppi_bytes(g));
    out
}

/// The CRC-32 of the Kernel's tables alone: what `boot_core` compares with
/// the CRC-32 of the tables in memory. For a configuration without
/// channels it is the configuration checksum; with channels the Kernel
/// continues it over the channel table (`rsk_kernel::arch::cm4::ppi`).
pub fn tables_checksum(g: &Generated) -> u32 {
    crc32(&tables_bytes(g))
}

/// The canonical byte image of the tables the Kernel holds: the same field
/// order that `rsk_kernel::arch::bound::config_crc` hashes at boot.
pub fn tables_bytes(g: &Generated) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(g.tasks.len() as u32).to_le_bytes());
    out.extend_from_slice(&(g.resources.len() as u32).to_le_bytes());
    out.extend_from_slice(&(g.partitions.len() as u32).to_le_bytes());
    for t in &g.tasks {
        out.push(t.priority);
        out.push(t.partition as u8);
        out.push(t.kind.code());
        out.extend_from_slice(&t.offset_ticks.to_le_bytes());
        out.extend_from_slice(&t.period_ticks.to_le_bytes());
        out.extend_from_slice(&t.deadline_ticks.to_le_bytes());
        out.extend_from_slice(&t.budget_cycles.to_le_bytes());
        out.push(match t.mit_policy {
            MitPolicy::Defer => 0,
            MitPolicy::Discard => 1,
        });
        out.push(t.fpu as u8);
    }
    for r in &g.resources {
        out.push(r.ceiling);
        out.push(r.partition as u8);
    }
    for t in &g.tasks {
        for r in 0..g.resources.len() {
            out.push(t.resources.contains(&r) as u8);
        }
    }
    for p in &g.partitions {
        out.push(p.level.code());
        out.push(p.fault.code());
        out.push(p.overrun.code());
        out.push(p.deadline_miss.code());
        out.extend_from_slice(&p.mit_threshold.to_le_bytes());
    }
    out.extend_from_slice(&g.operating_duration_ticks.to_le_bytes());
    for t in &g.tasks {
        out.push(t.slot_release);
    }
    for t in &g.tasks {
        out.push(t.slot_deadline);
    }
    for t in &g.tasks {
        out.push(t.slot_budget);
    }
    out.push(g.slot_count as u8);
    out
}

/// The canonical image of the fixed PPI channels (docs/pacemaker PM33.4):
/// nothing when none is declared, so that the image and the checksum of a
/// configuration without channels are what they were; otherwise the count
/// as u8, then per channel its number u8 and the addresses of its event,
/// task and fork registers as u32 (0 for no fork). It is the tail of
/// `config_bytes`: the lengths of everything before it follow from the
/// counts at the head, so the tail cannot be read as part of them. The
/// Kernel hashes the same bytes from its copy of the table
/// (`rsk_kernel::arch::cm4::ppi::ppi_checksum`).
pub fn ppi_bytes(g: &Generated) -> Vec<u8> {
    let mut out = Vec::new();
    if g.ppi.is_empty() {
        return out;
    }
    out.push(g.ppi.len() as u8);
    for c in &g.ppi {
        out.push(c.channel);
        out.extend_from_slice(&c.event.address.to_le_bytes());
        out.extend_from_slice(&c.task.address.to_le_bytes());
        out.extend_from_slice(&c.fork.as_ref().map_or(0, |f| f.address).to_le_bytes());
    }
    out
}

pub fn checksum(g: &Generated) -> u32 {
    crc32(&config_bytes(g))
}

/// The canonical image of the Endpoint table (task 21.2; R26.4; task 21.7):
/// the count as u32, then per Endpoint capacity u8, payload u16, the role
/// count u8, `MAX_ROLES` role Tasks u8 (0xFF beyond the roles), their
/// Partitions u8, the arrival-release flags u8, and the storage offset
/// u32; then the storage bytes as u32. The Kernel does not
/// hash it at boot (the table is an arch table like the Release_Signals'
/// and the EasyDMA channels'); the Config_Checker compares it with the
/// Task_Model (`RSK_ENDPOINT_IMAGE`, `RSK_ENDPOINT_CHECKSUM`).
pub fn endpoint_bytes(g: &Generated) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(g.endpoints.len() as u32).to_le_bytes());
    for e in &g.endpoints {
        out.push(e.capacity as u8);
        out.extend_from_slice(&(e.payload as u16).to_le_bytes());
        out.push(e.roles.len() as u8);
        for r in 0..crate::validate::MAX_ROLES {
            out.push(e.roles.get(r).map_or(0xFF, |(_, t)| *t as u8));
        }
        for r in 0..crate::validate::MAX_ROLES {
            out.push(e.roles.get(r).map_or(0xFF, |(_, t)| g.tasks[*t].partition as u8));
        }
        for r in 0..crate::validate::MAX_ROLES {
            out.push(e.release.get(r).copied().unwrap_or(false) as u8);
        }
        out.extend_from_slice(&e.storage.to_le_bytes());
        // R42.4 (audit finding 2): validates[r][f], row by row.
        for r in 0..crate::validate::MAX_ROLES {
            for f in 0..crate::validate::MAX_ROLES {
                out.push(e.validates.get(r).and_then(|v| v.get(f)).copied().unwrap_or(false) as u8);
            }
        }
    }
    out.extend_from_slice(&g.endpoint_storage_bytes.to_le_bytes());
    out
}

/// The canonical image of the `LAYOUT` the system crate holds (R24.1), in
/// the field order `rsk_kernel::arch::layout_crc` hashes and the
/// Config_Checker decodes: the three Kernel intervals (base u32, size_log2,
/// srd), NP as u32, then per Partition code and RAM (base, size_log2, srd),
/// stack_size u32, window_count, and `MAX_WINDOWS` windows (base,
/// size_log2, read-only as 0 or 1 (DD-08); the disabled window is base 0,
/// size_log2 5, read-only 0).
pub fn layout_bytes(g: &Generated) -> Vec<u8> {
    fn region(out: &mut Vec<u8>, r: &crate::layout::Region) {
        out.extend_from_slice(&r.base.to_le_bytes());
        out.push(r.size_log2);
        out.push(r.srd);
    }
    let mut out = Vec::new();
    region(&mut out, &g.plan.kernel_flash);
    region(&mut out, &g.plan.shared_code);
    region(&mut out, &g.plan.kernel_ram);
    out.push(g.plan.kernel_windows.len() as u8);
    for k in 0..crate::layout::MAX_KERNEL_WINDOWS {
        match g.plan.kernel_windows.get(k) {
            Some(win) => {
                out.extend_from_slice(&win.base.to_le_bytes());
                out.push(win.size_log2);
            }
            None => {
                out.extend_from_slice(&0u32.to_le_bytes());
                out.push(5);
            }
        }
    }
    out.extend_from_slice(&(g.plan.partitions.len() as u32).to_le_bytes());
    for p in &g.plan.partitions {
        region(&mut out, &p.code);
        region(&mut out, &p.ram);
        out.extend_from_slice(&p.stack.to_le_bytes());
        out.push(p.windows.len() as u8);
        for w in 0..crate::layout::MAX_WINDOWS {
            match p.windows.get(w) {
                Some(win) => {
                    out.extend_from_slice(&win.base.to_le_bytes());
                    out.push(win.size_log2);
                    out.push(win.read_only as u8);
                }
                None => {
                    out.extend_from_slice(&0u32.to_le_bytes());
                    out.push(5);
                    out.push(0);
                }
            }
        }
    }
    out
}

pub fn layout_checksum(g: &Generated) -> u32 {
    crc32(&layout_bytes(g))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_matches_the_reference_vector() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn level_encoding_matches_dd02() {
        assert_eq!(encode_level(7), 0x20);
        assert_eq!(encode_level(1), 0xE0);
        assert_eq!(encode_level(0), 0);
    }
}
