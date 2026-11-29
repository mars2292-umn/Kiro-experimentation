//! Analyzer inputs (R28): the Task_Model, the WCET_Record set, the
//! Kernel_Timing_Parameters and the Build_Manifest, each validated against
//! its schema (R28.1) and cross-checked (R28.2 to R28.8); then the terms
//! of the response-time analysis (R29.2 to R29.4, R29.8) in CPU cycles,
//! derived by the verified `terms` module from the resolved values this
//! module takes out of the Task_Model (2026-11-06).

use rsk_model::task_model::{Source, Task, TaskModel};
use rsk_model::{KernelTiming, WcetSet};

use crate::{front_v, terms};

/// Why an input was rejected (exit status 2, R30.4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rejection {
    pub rule: String,
    pub message: String,
}

impl std::fmt::Display for Rejection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.rule, self.message)
    }
}

fn reject(rule: &str, message: impl Into<String>) -> Rejection {
    Rejection {
        rule: rule.into(),
        message: message.into(),
    }
}

/// Analysis configuration.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Accept WCET_Records and Kernel_Timing_Parameters of method
    /// `placeholder` (pre-hardware development); the report says so.
    pub allow_placeholders: bool,
    /// R28.7: designate a method when both exist (`measured` or `static`);
    /// `None` takes the larger value.
    pub prefer_method: Option<String>,
}

/// One analysed Task with every term of R29.1 in CPU cycles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnalysedTask {
    pub id: String,
    pub partition: String,
    pub level: String,
    pub priority: u8,
    /// Period or MIT (R29.8: rounded down).
    pub period_cycles: u64,
    pub deadline_cycles: u64,
    /// C_i: the Budget.
    pub c: u64,
    /// B_i (R29.2) and the site that determines it.
    pub b: u64,
    pub b_source: String,
    /// O_i: the Kernel overhead of the Task's own Job (R29.3).
    pub o: u64,
    /// J: the release jitter (J_rel).
    pub j: u64,
    /// E_i: the interference bound this Task imposes on lower ones (R29.4).
    pub e: u64,
    /// The Kernel-level cost of one arrival of the Task (Δ_irq for a
    /// Sporadic_Task's Release_Source, Δ_timer for a Periodic_Task's
    /// release event): interference on every Task its Jobs cannot preempt
    /// (R19.2).
    pub intake: u64,
    /// The Kernel-level cost of a Job's other timed events
    /// (`terms::lower_events` · Δ_timer: unmask and deferral of a
    /// Sporadic_Task, and the deadline event unless the analysis shows the
    /// Task schedulable), charged to every Task its Jobs cannot preempt
    /// (R19.2).
    pub events: u64,
    /// The Kernel's housekeeping event, charged to every Task: its period
    /// in cycles and its cost (Δ_timer). The same for every Task of a set.
    pub hk_period: u64,
    pub hk_cost: u64,
    pub stops_overruns: bool,
    /// A Sporadic_Task (its period is the MIT), for the UPPAAL release generator (R31.2).
    pub sporadic: bool,
    pub longest_cs: u64,
    /// Task 21.5 (R40.2): the Endpoint operation cost per Job charged in O_i.
    pub endpoint_cost: u64,
    /// Task 21.5 (R41.4): the Release_Source's kind for the chain terms: an
    /// interrupt (Δ_stamp at the chain's start), an Endpoint (the arrival
    /// releases the Task), and the `defer` MIT policy.
    pub source_interrupt: bool,
    pub source_endpoint: Option<String>,
    pub defer: bool,
    pub wcet_provenance: Vec<String>,
    /// The WCET used for the Task entry (R28.4: at most C_i).
    pub wcet: u64,
}

/// The prepared analysis.
#[derive(Clone, Debug)]
pub struct Prepared {
    pub tasks: Vec<AnalysedTask>,
    /// Each Task's verdict and the terms of its recurrence, from
    /// `terms::analyse_all` (verified): what the report states.
    pub verdicts: Vec<terms::Verdict>,
    pub terms: Vec<Vec<terms::TermOf>>,
    /// Task 21.5 (R41.4): the declared chains, resolved to Task indices.
    pub chains: Vec<AnalysedChain>,
    /// Δ_stamp in cycles, the first term of a chain that starts at an
    /// interrupt event (R41.4).
    pub stamp_cycles: u64,
    /// Overhead terms the model omits or approximates (R31.2, reported).
    pub omitted_terms: Vec<String>,
    pub placeholders: Vec<String>,
    /// The measured Kernel_Timing_Parameters used, with their provenance
    /// (task 19.3), and the manifest entry their binary hash matched.
    pub measured_parameters: Vec<String>,
}

/// An end-to-end chain (task 21.5; R41.4): the Tasks in order (indices into
/// the analysed set), the Endpoint of each hop, and the deadline in cycles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnalysedChain {
    pub id: String,
    pub tasks: Vec<usize>,
    pub endpoints: Vec<String>,
    pub deadline_cycles: u64,
}

/// The Task_Model's fields the verified front end reads (`front_v::Front`),
/// copied one for one.
fn front_of(model: &TaskModel) -> front_v::Front {
    front_v::Front {
        profile_version: model.profile.version.clone(),
        profile_variant: model.profile.variant.clone(),
        cpu_hz: model.clock.cpu_hz,
        tick_hz: model.clock.tick_hz,
        config_checksum: model.config_checksum.clone(),
        partitions: model.partitions.iter().map(|p| front_v::PartF { id: p.id.clone(), overrun: p.overrun.clone() }).collect(),
        tasks: model
            .tasks
            .iter()
            .map(|t| front_v::TaskF {
                id: t.id.clone(),
                core: t.core,
                partition: t.partition.clone(),
                priority: t.priority,
                kind: t.kind.clone(),
                period_ticks: t.period_ticks,
                mit_ticks: t.mit_ticks,
                mit_policy: t.mit_policy.clone(),
                deadline_ticks: t.deadline_ticks,
                budget_cycles: t.budget_cycles,
                fpu: t.fpu,
                endpoint_roles: t.endpoint_roles.clone(),
                cs_sites: t.cs_sites.clone(),
            })
            .collect(),
        resources: model
            .resources
            .iter()
            .map(|r| front_v::ResF { id: r.id.clone(), partition: r.partition.clone(), ceiling: r.ceiling, core0: r.core == serde_json::json!(0) })
            .collect(),
        endpoints: model
            .endpoints
            .iter()
            .map(|e| front_v::EpF {
                id: e.id.clone(),
                cores: e.cores.clone(),
                roles: e.roles.iter().map(|r| front_v::RoleF { role: r.role.clone(), task: r.task.clone(), ops: r.ops }).collect(),
            })
            .collect(),
        chains: model
            .chains
            .iter()
            .map(|c| front_v::ChainF {
                hops: c.hops.iter().map(|h| front_v::HopF { from: h.from.clone(), to: h.to.clone(), endpoint: h.endpoint.clone() }).collect(),
                deadline_ticks: c.deadline_ticks,
            })
            .collect(),
    }
}

/// R28.2 to R28.8 and the term derivation. The Build_Manifest is a
/// validated JSON value (its type belongs to the Build_System).
///
/// Since 2026-11-29 what is refused, which record an item gets and how
/// the model's names are resolved are `front_v`'s (verified): this
/// function copies the inputs' fields into its structures, words what it
/// returns, and assembles the result.
pub fn prepare(
    model: &TaskModel,
    wcet: &WcetSet,
    timing: &KernelTiming,
    manifest: &serde_json::Value,
    options: &Options,
) -> Result<Prepared, Vec<Rejection>> {
    let mut placeholders = Vec::new();
    let cpu_hz = model.clock.cpu_hz;

    // The inputs as the verified front end reads them.
    let front = front_of(model);
    let recs: Vec<front_v::Rec> = wcet
        .records
        .iter()
        .map(|r| front_v::Rec {
            item: r.item.clone(),
            wcet: r.wcet_cycles,
            method: r.method.clone(),
            binary_hash: r.binary_hash.clone(),
            clock_hz: r.clock_hz,
            icache: r.icache.clone(),
            observed: r.measured.as_ref().map(|m| m.max_observed),
        })
        .collect();
    let binaries = manifest.get("binaries").and_then(|b| b.as_array()).cloned().unwrap_or_default();
    // A measured record of a HIL build the manifest lists (`hil_binaries`,
    // task 19.1) is accepted as a Kernel_Timing_Parameter set of one is.
    let hil_binaries = manifest.get("hil_binaries").and_then(|b| b.as_array()).cloned().unwrap_or_default();
    let icache = manifest.pointer("/build/icache").and_then(|v| v.as_str()).unwrap_or("off").to_string();
    let build = front_v::Build {
        hashes: binaries.iter().filter_map(|b| b.get("hash").and_then(|h| h.as_str()).map(str::to_string)).collect(),
        hil_hashes: hil_binaries.iter().filter_map(|b| b.get("hash").and_then(|h| h.as_str()).map(str::to_string)).collect(),
        icache: icache.clone(),
        checksum: manifest.get("generated_config_checksum").and_then(|c| c.as_str()).map(str::to_string),
    };
    let tim = front_v::Timing {
        binary_hash: timing.binary_hash.clone(),
        clock_hz: timing.clock_hz,
        icache: timing.icache.clone(),
        parameters: timing
            .parameters
            .iter()
            .map(|p| front_v::Par { symbol: p.symbol.clone(), cycles: p.cycles, method: p.method.clone(), observed: p.measured.as_ref().map(|m| m.max_observed) })
            .collect(),
    };
    let opts = front_v::Opts { allow_placeholders: options.allow_placeholders, prefer: options.prefer_method.clone() };
    let required: Vec<String> = rsk_model::wcet::KERNEL_TIMING_SYMBOLS.iter().map(|s| s.to_string()).collect();
    let hil_name = |hash: &str| hil_binaries.iter().find(|b| b.get("hash").and_then(|h| h.as_str()) == Some(hash)).and_then(|b| b.get("target")).and_then(|t| t.as_str()).unwrap_or("?").to_string();

    // The first gate (`front_v::screen`, proven: no finding exactly when
    // `screen_ok`, and every finding true): R28.6 constructs and versions
    // (the Analyzer implements one Profile version, profile_version.rs);
    // R28.5 / R27.2 single core, an Endpoint's core pair as well; R28.8
    // the model's checksum is the binary's; R28.3 / R33.4 each record
    // matches the binary and its configuration; R33.5 measured maxima
    // never exceed static bounds for the same item; R13.2 to R13.4 the
    // Kernel_Timing_Parameters, whose binary is the analysed Flight_Build
    // or, for parameters the HIL_Rig measured (task 19.3), a HIL build the
    // Build_Manifest lists.
    let rejections: Vec<Rejection> = front_v::screen(&front, &recs, &tim, &build, &opts, &required, crate::profile_version::PROFILE_VERSION)
        .iter()
        .map(|finding| match *finding {
            front_v::Finding::Version => reject(
                "R28.6",
                format!("the Task_Model records Profile {}; this Analyzer implements Profile {} (R3.5)", model.profile.version, crate::profile_version::PROFILE_VERSION),
            ),
            front_v::Finding::Variant => reject("R28.6", format!("Profile_Variant `{}` is not supported by this Analyzer", model.profile.variant)),
            front_v::Finding::TaskCore(i) => reject("NG-01", format!("Task `{}` is assigned to core {} (R27.2)", model.tasks[i].id, model.tasks[i].core)),
            front_v::Finding::ResourceCore(i) => reject("NG-01", format!("Resource `{}` is not on core 0 (R27.2)", model.resources[i].id)),
            front_v::Finding::EndpointCore(i) => reject("NG-01", format!("Endpoint `{}` spans cores {:?} (R27.2)", model.endpoints[i].id, model.endpoints[i].cores)),
            front_v::Finding::ChecksumDiffers => reject(
                "R28.8",
                format!("the Task_Model's Generated_Config checksum {} differs from the Build_Manifest's {}", model.config_checksum, build.checksum.as_deref().unwrap_or("")),
            ),
            front_v::Finding::ChecksumAbsent => reject("R28.8", "the Build_Manifest records no Generated_Config checksum for the analysed binary"),
            front_v::Finding::Record(i, w) => {
                let r = &wcet.records[i];
                let mut why = Vec::new();
                if w.hash {
                    why.push(format!("binary hash {} is not in the Build_Manifest", r.binary_hash));
                }
                if w.clock {
                    why.push(format!("clock {} Hz differs from the model's {cpu_hz} Hz", r.clock_hz));
                }
                if w.icache {
                    why.push(format!("icache `{}` differs from the build's `{icache}`", r.icache));
                }
                if w.placeholder {
                    why.push("method `placeholder` (no measurement or analysis; pass --allow-placeholders for development runs)".to_string());
                }
                reject("R28.3", format!("WCET_Record `{}` rejected: {}", r.item, why.join("; ")))
            }
            front_v::Finding::Inconsistent(i, m) => reject(
                "R33.5",
                format!(
                    "WCET inconsistency for `{}`: observed {} cycles exceed the static bound {} cycles",
                    wcet.records[i].item,
                    recs[m].observed.unwrap_or(0),
                    wcet.records[i].wcet_cycles
                ),
            ),
            front_v::Finding::TimingBinary => reject("R28.3", format!("the Kernel_Timing_Parameters' binary hash {} is not in the Build_Manifest", timing.binary_hash)),
            front_v::Finding::TimingIcache => reject("R28.3", format!("the Kernel_Timing_Parameters' icache `{}` differs from the build's `{icache}`", timing.icache)),
            front_v::Finding::Observed(i) => {
                let p = &timing.parameters[i];
                reject("R13.4", format!("Kernel_Timing_Parameter `{}`: observed {} cycles exceed its bound {} cycles", p.symbol, p.measured.as_ref().map_or(0, |m| m.max_observed), p.cycles))
            }
            front_v::Finding::TimingClock => reject("R28.3", format!("the Kernel_Timing_Parameters' clock {} Hz differs from the model's {cpu_hz} Hz", timing.clock_hz)),
            front_v::Finding::Missing => reject("R13.3", format!("Kernel_Timing_Parameters without a WCET_Record: {}", timing.missing().join(", "))),
            front_v::Finding::Placeholder(i) => reject("R13.2", format!("Kernel_Timing_Parameter `{}` is a placeholder (no measurement or analysis)", timing.parameters[i].symbol)),
        })
        .collect();
    if !rejections.is_empty() {
        return Err(rejections);
    }

    // What the report names beside the verdicts: the HIL builds whose
    // records and parameters were taken, the measured parameters, and the
    // placeholders accepted.
    let mut measured_parameters = Vec::new();
    for (r, v) in wcet.records.iter().zip(&recs) {
        let w = front_v::rec_why(v, &build, cpu_hz, options.allow_placeholders);
        if w.via_hil && measured_parameters.is_empty() {
            measured_parameters.push(format!("measured WCET_Records of the HIL build `{}` ({}) of the Build_Manifest, not the analysed Flight_Build", hil_name(&r.binary_hash), r.binary_hash));
        }
        if r.method == "placeholder" {
            placeholders.push(r.item.clone());
        }
    }
    if !build.hashes.contains(&timing.binary_hash) {
        measured_parameters.push(format!("the Kernel_Timing_Parameters' binary {} is the HIL build `{}` of the Build_Manifest, not the analysed Flight_Build", timing.binary_hash, hil_name(&timing.binary_hash)));
    }
    for p in &timing.parameters {
        if p.method == "measured" {
            measured_parameters.push(p.provenance());
        }
    }
    for p in &timing.parameters {
        if p.method == "placeholder" {
            placeholders.push(p.symbol.clone());
        }
    }

    // The Kernel_Timing_Parameters of Table 13-1 the terms use (R29.3),
    // each the bound of its symbol's parameter (`front_v::params`, proven).
    // Δ_entry (R13.6, measured by the cycle test of 11.11): the cycles a
    // Kernel entry charges the Job it interrupts; charged once per Job
    // instance, so that every interfering instance carries it.
    let params = front_v::params(&tim.parameters, HOUSEKEEPING_PERIOD_CYCLES);

    // The resolved inputs of the term derivation (`front_v::resolve`,
    // proven: `resolved_ok`, or a refusal that is true of the inputs):
    // each Task (R29.1's C_i, its Priority and Partition, its Partition's
    // Overrun_Response, its kind), its entry's WCET_Record (R28.2, R28.7;
    // R28.4: at most the Budget), each Critical_Section site with its
    // holder, the Ceiling of its Resource and its WCET (R29.2), and for
    // each Endpoint role of the Task two Critical_Sections at the Kernel
    // level, a send and a receive of Δ_send and Δ_recv, with the role's
    // declared operations per Job in the Task's O_i (task 21.5, R40.2).
    let resolved = front_v::resolve(&front, &recs, &build, &opts, params).map_err(|e| {
        let id = |i: usize| model.tasks[i].id.as_str();
        vec![match e {
            front_v::Refusal::TickZero => reject("R29.8", "the Task_Model's tick_hz is 0: no clock ratio"),
            front_v::Refusal::Partition(i) => reject("R28.1", format!("Task `{}` names an unknown Partition", id(i))),
            front_v::Refusal::NoEntry(i) => reject("R28.2", format!("no WCET_Record for Task entry `{}`", id(i))),
            front_v::Refusal::OverBudget(i, k) => reject(
                "R28.4",
                format!("the WCET of Task `{}` ({} cycles) exceeds its Budget ({} cycles)", id(i), wcet.records[k].wcet_cycles, model.tasks[i].budget_cycles),
            ),
            front_v::Refusal::NoSiteRecord(i, s) => reject("R28.2", format!("no WCET_Record for Critical_Section site `{}`", model.tasks[i].cs_sites[s])),
            front_v::Refusal::NoResource(i, s) => {
                reject("R28.1", format!("Critical_Section site `{}` names no Resource of Partition `{}`", model.tasks[i].cs_sites[s], model.tasks[i].partition))
            }
            front_v::Refusal::EndpointCost(i) => reject("R29.6", format!("the Endpoint operation cost of `{}` exceeds u64", id(i))),
            front_v::Refusal::Period(i) => reject("R29.6", format!("period overflow for `{}`", id(i))),
            front_v::Refusal::Deadline(i) => reject("R29.6", format!("deadline overflow for `{}`", id(i))),
        }]
    })?;
    let any_fpu = resolved.any_fpu;
    let (task_in, sites_in, windows) = (&resolved.tasks, &resolved.sites, &resolved.windows);
    // The sites' names in the order of the flat list, and each Task's
    // level and records, for the report.
    let mut site_names: Vec<String> = Vec::new();
    let mut per_task = Vec::new();
    for (t, x) in model.tasks.iter().zip(&resolved.per) {
        let mut provenance = vec![wcet.records[x.entry].provenance()];
        for (site, &k) in t.cs_sites.iter().zip(&x.site_rec) {
            provenance.push(wcet.records[k].provenance());
            site_names.push(site.clone());
        }
        for er in &t.endpoint_roles {
            for what in ["send", "recv"] {
                site_names.push(format!("{}:endpoint:{er}:{what} (Δ_{what}, R40.2)", t.id));
            }
        }
        per_task.push((model.partitions[x.part].level.clone(), provenance, wcet.records[x.entry].wcet_cycles));
    }
    // The terms (R29.2 to R29.4; `terms::derive_all`, proven): O_i, E_i,
    // L_i, B_i with the site that attains it, and J_i = J_rel.
    // Since 2026-11-14 the derivation, the Tasks as each other's
    // interferers, and every Task's recurrence and verdict are one verified
    // function (`terms::analyse_all`): nothing of the numbers passes
    // through this function's own arithmetic between the terms and the
    // verdicts.
    // What the analysis's statements ask of these inputs is checked by a
    // proven function before it runs (`terms::check_inputs`, 2026-11-22):
    // the Analyzer analyses nothing else.
    if let Some((rule, at)) = terms::check_inputs(task_in, sites_in, windows) {
        let name = |i: usize| model.tasks.get(i).map_or("?", |t| t.id.as_str());
        return Err(vec![match rule {
            1 => reject("R28.1", format!("Critical_Section site `{}` names no Task of the model", site_names.get(at).map_or("?", |s| s.as_str()))),
            2 => reject("R28.1", "the Tasks and their periods and deadlines do not correspond one to one"),
            3 => reject("R28.1", format!("Task `{}` has no Budget or no Priority above the idle level (R22.1)", name(at))),
            _ => reject("R28.1", format!("the relative deadline of Task `{}` is later than its period or MIT (R22.1)", name(at))),
        }]);
    }
    let overflow = || vec![reject("R29.6", "a term of the response-time analysis exceeds u64 (overflow)")];
    let (derived, verdicts, own_terms, quiet) = terms::analyse_all(task_in, sites_in, params, any_fpu, windows).ok_or_else(overflow)?;
    // Each Task as an interferer of the others, for the report, the UPPAAL
    // export and the chains (`front_v::rows`, proven: the rows are the
    // interferers the verified recurrences used).
    let rows = front_v::rows(task_in, sites_in, params, any_fpu, windows, &derived, &quiet).ok_or_else(overflow)?;
    let restart_work = params.restart.max(params.stop);
    let floor_source = if restart_work > params.l_kernel { "Partition stop/restart work (R14.10)" } else { "L_kernel" };
    let mut tasks = Vec::new();
    for (i, t) in model.tasks.iter().enumerate() {
        let d = derived[i];
        let (level, provenance, wcet) = per_task[i].clone();
        tasks.push(AnalysedTask {
            id: t.id.clone(),
            partition: t.partition.clone(),
            level,
            priority: t.priority,
            period_cycles: windows[i].period,
            deadline_cycles: windows[i].deadline,
            c: task_in[i].budget,
            b: d.b,
            b_source: match d.b_site {
                Some(k) => site_names[k].clone(),
                None => floor_source.to_string(),
            },
            o: d.o,
            j: d.j,
            e: d.e,
            intake: rows[i].intake,
            events: rows[i].events,
            hk_period: params.hk_period,
            hk_cost: params.timer,
            stops_overruns: task_in[i].stops_overruns,
            sporadic: !task_in[i].periodic,
            longest_cs: d.longest_cs,
            endpoint_cost: task_in[i].endpoint_cost,
            source_interrupt: matches!(t.source, Some(Source::Interrupt { .. })),
            source_endpoint: match &t.source {
                Some(Source::Endpoint { endpoint, .. }) => Some(endpoint.clone()),
                _ => None,
            },
            defer: task_in[i].defer,
            wcet_provenance: provenance,
            wcet,
        });
    }
    // Task 21.5 (R41.4): the chains, each hop's Tasks and Endpoint resolved
    // against the model (the Generator validated the declaration; a model
    // edited by hand is rejected here). `front_v::resolve_chains`, proven.
    let resolved_chains = front_v::resolve_chains(&front).map_err(|e| {
        let hop = |c: usize, h: usize| &model.chains[c].hops[h];
        let id = |c: usize| model.chains[c].id.as_str();
        vec![match e {
            front_v::ChainRefusal::TickZero => reject("R29.8", "the Task_Model's tick_hz is 0: no clock ratio"),
            front_v::ChainRefusal::From(c, h) => reject("R41.4", format!("chain `{}` names `{}`, which is no Task of the model", id(c), hop(c, h).from)),
            front_v::ChainRefusal::To(c, h) => reject("R41.4", format!("chain `{}` names `{}`, which is no Task of the model", id(c), hop(c, h).to)),
            front_v::ChainRefusal::Endpoint(c, h) => reject("R41.4", format!("chain `{}` names Endpoint `{}`, which the model does not declare", id(c), hop(c, h).endpoint)),
            front_v::ChainRefusal::NotConnected(c, h) => {
                reject("R41.4", format!("chain `{}`: Endpoint `{}` does not connect `{}` to `{}`", id(c), hop(c, h).endpoint, hop(c, h).from, hop(c, h).to))
            }
            front_v::ChainRefusal::Broken(c, h) => reject("R41.4", format!("chain `{}`: hop {} starts at `{}`, not where the previous hop ends", id(c), h, hop(c, h).from)),
            front_v::ChainRefusal::NoHop(c) => reject("R41.4", format!("chain `{}` has no hop", id(c))),
            front_v::ChainRefusal::Deadline(c) => reject("R29.6", format!("deadline overflow for chain `{}`", id(c))),
        }]
    })?;
    let chains: Vec<AnalysedChain> = model
        .chains
        .iter()
        .zip(resolved_chains)
        .map(|(c, x)| AnalysedChain { id: c.id.clone(), tasks: x.tasks, endpoints: c.hops.iter().map(|h| h.endpoint.clone()).collect(), deadline_cycles: x.deadline })
        .collect();
    let mut omitted_terms = Vec::new();
    if model.endpoints.is_empty() {
        omitted_terms.push("Endpoint operations (Phase P4) are not modelled".to_string());
    } else {
        omitted_terms.push(format!(
            "Endpoint operations (R40.2, task 21.5) are approximated: for each of the {} declared Endpoint(s) ({}) a role's send and receive are Critical_Sections of Δ_send and Δ_recv at the Kernel level in every blocking term, and each role's declared operations per Job (`ops`, 1 unless declared) × the larger of the two is charged in its Task's O_i; the count per Job is the declaration's, not measured, and Δ_send and Δ_recv are the measured maxima over the configuration's payload sizes (R33.2)",
            model.endpoints.len(),
            model.endpoints.iter().map(|e| e.id.as_str()).collect::<Vec<_>>().join(", ")
        ));
    }
    if !any_fpu {
        omitted_terms.push("no FPU-using Task: Δ_fp_save and Δ_fp_restore are not charged".to_string());
    }
    if tasks.iter().any(|t| t.intake > 0 || t.events > 0 || t.hk_cost > 0) {
        omitted_terms.push("the Kernel-level work of a lower-Priority Task's arrivals and timed events and of the housekeeping event (R19.2) interferes with every Task in the RTA; the UPPAAL model carries a Task's own in E_j only, on the Tasks the Task's Jobs preempt".to_string());
    }
    Ok(Prepared {
        tasks,
        verdicts,
        terms: own_terms,
        chains,
        stamp_cycles: params.stamp,
        omitted_terms,
        placeholders,
        measured_parameters,
    })
}

/// The period of the Kernel's housekeeping event in CPU cycles:
/// `rsk_logic::logic::kernel::HOUSEKEEPING_PERIOD` ticks (16,000,000 / 8)
/// of `CYCLES_PER_TICK` = 4 cycles. `tests/rules.rs` reads both constants
/// from the Kernel's source and compares.
pub const HOUSEKEEPING_PERIOD_CYCLES: u64 = 16_000_000 / 8 * 4;

/// The terms of Task `i`'s recurrence, each with its origin
/// (`terms::terms_for`, proven): every j in hep(i), j ≠ i, by its Jobs
/// (R29.1), every lower-Priority Task by its Kernel-level work, and the
/// housekeeping event (R19.2).
pub fn terms_for(tasks: &[AnalysedTask], i: usize) -> Vec<terms::TermOf> {
    terms::terms_for(&interferers(tasks), i, housekeeping(tasks))
}

/// The housekeeping event's term of a prepared set (`terms::spec_hk`).
pub fn housekeeping(tasks: &[AnalysedTask]) -> crate::rta::Term {
    let (jitter, period, cost) = tasks.first().map(|t| (t.j, t.hk_period, t.hk_cost)).unwrap_or((0, 1, 0));
    crate::rta::Term { jitter, period: period.max(1), bound: cost }
}

/// Every Task as an interferer of the others' recurrences: its Priority,
/// J_j, T_j (at least 1), E_j, and its intake cost.
pub fn interferers(tasks: &[AnalysedTask]) -> Vec<terms::Interferer> {
    tasks
        .iter()
        .map(|t| terms::Interferer { priority: t.priority, jitter: t.j, period: t.period_cycles.max(1), bound: t.e, intake: t.intake, events: t.events })
        .collect()
}

/// R29.9: Σ E_j / T_j > 1 fails without iteration (`terms::utilization_exceeds_one`,
/// proven: the sum on the scale `terms::SCALE`, each term rounded up).
pub fn utilization_exceeds_one(tasks: &[AnalysedTask]) -> bool {
    let loads: Vec<terms::Load> = tasks.iter().map(|t| terms::Load { e: t.e, period: t.period_cycles.max(1) }).collect();
    assert!(loads.len() < 1 << 32);
    terms::utilization_exceeds_one(&loads)
}

/// Utilization in percent (rounded up), for the report.
pub fn utilization_percent(tasks: &[AnalysedTask]) -> u64 {
    let mut sum: u128 = 0;
    for t in tasks {
        let tp = t.period_cycles.max(1) as u128;
        sum += (t.e as u128 * 100_000).div_ceil(tp);
    }
    (sum.div_ceil(1000)) as u64
}

/// The Task_Model's Tasks in the analysed order (for the UPPAAL export).
pub fn model_tasks(model: &TaskModel) -> &[Task] {
    &model.tasks
}
