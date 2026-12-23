//! Analyzer inputs (R28): the Task_Model, the WCET_Record set, the
//! Kernel_Timing_Parameters and the Build_Manifest, each validated against
//! its schema (R28.1) and cross-checked (R28.2 to R28.8); then the terms
//! of the response-time analysis (R29.2 to R29.4, R29.8) in CPU cycles,
//! derived by the verified `terms` module from the resolved values this
//! module takes out of the Task_Model (2026-11-06).

use rsk_model::task_model::{Source, Task, TaskModel};
use rsk_model::{KernelTiming, WcetSet};

use crate::{copy_v, front_v, terms};

/// Why the analysis stopped before a result: a rejected input (exit
/// status 2, R30.4) or one of the three failures of `is_fail` (status 1).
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

impl Rejection {
    /// The three refusals the requirements word as "return FAIL" (R28.2 an
    /// item without a WCET_Record, R28.4 a WCET above the Budget, R33.5 an
    /// observed maximum above a static bound): the inputs are usable and
    /// the set fails on them, exit status 1, where every other refusal is
    /// a rejected input, exit status 2 (R30.4). Until 2026-12-06 the three
    /// ended as rejected inputs (the audit of 2026-12-05, finding 66).
    pub fn is_fail(&self) -> bool {
        matches!(self.rule.as_str(), "R28.2" | "R28.4" | "R33.5")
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
    /// R28.3, R33.4 (audit of 2026-12-03): the Generated_Config checksums
    /// of the HIL builds whose measured WCET_Records are accepted beside
    /// those of the analysed configuration's own builds (`--measured-on`).
    /// A measurement build of another configuration has the same item
    /// names, so nothing else told its records from the analysed one's.
    pub measured_on: Vec<String>,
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
    /// The Task list `terms::analyse_all` ran on, as it was given it: what
    /// `image_v::priorities_agree` compares with the binary.
    pub task_in: Vec<terms::TaskIn>,
    /// The rest of what `terms::analyse_all` ran on (audit of 2026-12-20, a
    /// low item of the Lean tree): the Critical_Section sites, each Task's
    /// period and deadline, the Kernel_Timing_Parameters as charged, and
    /// whether a Task uses the FPU. Nothing of the report reads them; the
    /// test `tests/lean_copy.rs` compares them with the copies the Lean
    /// tree evaluates the analysis on.
    pub sites: Vec<terms::Site>,
    pub windows: Vec<terms::Window>,
    pub params: terms::Params,
    pub any_fpu: bool,
    /// The results the report states: over-utilization (R29.9), each
    /// Task's response and verdict, each chain's bound and verdict (R41.4)
    /// and PASS or FAIL (R29.5), from `front_v::judge` (verified).
    pub judgement: front_v::Judgement,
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

/// R28.2 to R28.8 and the term derivation. The Build_Manifest is a
/// validated JSON value (its type belongs to the Build_System).
///
/// Since 2026-11-29 what is refused, which record an item gets, how the
/// model's names are resolved and the order of the steps are `front_v`'s
/// (verified, `front_v::run`), on structures `copy_v` fills from the
/// parsed inputs (verified): this function reads the Build_Manifest's
/// JSON, words what `run` returns, and assembles the result.
pub fn prepare(
    model: &TaskModel,
    wcet: &WcetSet,
    timing: &KernelTiming,
    manifest: &serde_json::Value,
    options: &Options,
) -> Result<Prepared, Vec<Rejection>> {
    let cpu_hz = model.clock.cpu_hz;

    // The inputs as the verified front end reads them (`copy_v`, proven
    // field for field).
    let front = copy_v::front_of(model);
    let recs = copy_v::recs_of(wcet);
    let tim = copy_v::timing_of(timing);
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
    // Before the verified gate, three refusals it does not make (audit of
    // 2026-12-03). Each only refuses: what passes here is judged by
    // `front_v::screen` as before.
    let mut early = Vec::new();
    // R28.7: two records of one item by one method, or a symbol given
    // twice, have no rule that says which is meant (the gate would take
    // the first of a designated method, and compare a static bound with
    // the first measured record only, R33.5).
    // The two scans are `copy_v::repeated_records` and
    // `copy_v::repeated_parameters` (verified, 2026-12-06): every position
    // that repeats an earlier one, in order, and no other.
    for i in copy_v::repeated_records(&wcet.records) {
        let r = &wcet.records[i];
        early.push(reject("R28.7", format!("WCET_Records: `{}` has two records of method `{}`; one record an item and method", r.item, r.method)));
    }
    for i in copy_v::repeated_parameters(&timing.parameters) {
        early.push(reject("R13.3", format!("Kernel_Timing_Parameter `{}` is given twice", timing.parameters[i].symbol)));
    }
    // R28.3, R33.4: a measured record of a HIL build is of the analysed
    // configuration (that build's Generated_Config checksum is the
    // Task_Model's) or of a configuration named with `--measured-on`.
    for r in &wcet.records {
        if r.method != "measured" || build.hashes.contains(&r.binary_hash) {
            continue;
        }
        let of = hil_binaries.iter().find(|b| b.get("hash").and_then(|h| h.as_str()) == Some(r.binary_hash.as_str()));
        // Audit of 2026-12-20 (M3): a HIL build with no Generated_Config
        // checksum in the Build_Manifest (the field absent or null) cannot
        // be shown to be of any configuration; its record is refused.
        // Until 2026-12-21 such a record passed this check unexamined. A
        // hash that is no build of the manifest at all is `front_v::screen`'s.
        let Some(of_build) = of else { continue };
        match of_build.get("config_checksum").and_then(|c| c.as_str()) {
            None => early.push(reject(
                "R28.3",
                format!(
                    "WCET_Record `{}` was measured on the HIL build `{}`, for which the Build_Manifest gives no Generated_Config checksum: the record cannot be shown to be of the analysed configuration ({})",
                    r.item,
                    of_build.get("target").and_then(|t| t.as_str()).unwrap_or("?"),
                    model.config_checksum
                ),
            )),
            Some(c) => {
            if c != model.config_checksum && !options.measured_on.iter().any(|m| m == c) {
                early.push(reject(
                    "R28.3",
                    format!(
                        "WCET_Record `{}` was measured on the HIL build `{}`, whose Generated_Config checksum {c} is not the Task_Model's {} (a build of another configuration is accepted only when named: --measured-on {c})",
                        r.item,
                        of.and_then(|b| b.get("target")).and_then(|t| t.as_str()).unwrap_or("?"),
                        model.config_checksum
                    ),
                ));
            }
            }
        }
    }
    // The same of the Kernel_Timing_Parameters (audit of 2026-12-20, M9;
    // 2026-12-21): until then a set measured on any HIL build of the
    // manifest was taken, whatever configuration that build was of. With
    // several `--timing` files the set carries the last file's binary;
    // `main` asks this of each file that gives a value.
    if timing.parameters.iter().any(|p| p.method == "measured") && !build.hashes.contains(&timing.binary_hash) {
        if let Err(why) = timing_configuration(manifest, &timing.binary_hash, &model.config_checksum, &options.measured_on) {
            early.push(reject("R28.3", why));
        }
    }
    if !early.is_empty() {
        return Err(early);
    }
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
    let word_finding = |finding: &front_v::Finding| match *finding {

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
            // The audit of 2026-12-05, finding 64: a record that states an
            // observed maximum above its own bound is not a usable input
            // (R34.6: a measured WCET is the maximum observed and a margin).
            front_v::Finding::RecObserved(i) => {
                let r = &wcet.records[i];
                reject("R34.6", format!("WCET_Record `{}` ({}): observed {} cycles with its stated margin of {} % exceed its own bound {} cycles", r.item, r.method, r.measured.as_ref().map_or(0, |m| m.max_observed), r.measured.as_ref().map_or(0, |m| m.margin_percent), r.wcet_cycles))
            }
            front_v::Finding::TimingBinary => reject("R28.3", format!("the Kernel_Timing_Parameters' binary hash {} is not in the Build_Manifest", timing.binary_hash)),
            front_v::Finding::TimingIcache => reject("R28.3", format!("the Kernel_Timing_Parameters' icache `{}` differs from the build's `{icache}`", timing.icache)),
            front_v::Finding::Observed(i) => {
                let p = &timing.parameters[i];
                reject("R13.4", format!("Kernel_Timing_Parameter `{}`: observed {} cycles with its stated margin of {} % exceed its bound {} cycles", p.symbol, p.measured.as_ref().map_or(0, |m| m.max_observed), p.measured.as_ref().map_or(0, |m| m.margin_percent), p.cycles))
            }
            front_v::Finding::TimingClock => reject("R28.3", format!("the Kernel_Timing_Parameters' clock {} Hz differs from the model's {cpu_hz} Hz", timing.clock_hz)),
            front_v::Finding::Missing => reject("R13.3", format!("Kernel_Timing_Parameters without a WCET_Record: {}", timing.missing().join(", "))),
            front_v::Finding::Placeholder(i) => reject("R13.2", format!("Kernel_Timing_Parameter `{}` is a placeholder (no measurement or analysis)", timing.parameters[i].symbol)),
    };
    // What the report names beside the verdicts: the HIL builds whose
    // records and parameters were taken, the measured parameters, and the
    // placeholders accepted.
    let mut measured_parameters = Vec::new();
    if let Some(k) = front_v::first_via_hil(&recs, &build, cpu_hz, options.allow_placeholders) {
        let r = &wcet.records[k];
        measured_parameters.push(format!("measured WCET_Records of the HIL build `{}` ({}) of the Build_Manifest, not the analysed Flight_Build", hil_name(&r.binary_hash), r.binary_hash));
    }
    if !build.hashes.contains(&timing.binary_hash) {
        measured_parameters.push(format!("the Kernel_Timing_Parameters' binary {} is the HIL build `{}` of the Build_Manifest, not the analysed Flight_Build", timing.binary_hash, hil_name(&timing.binary_hash)));
    }
    measured_parameters.extend(front_v::pars_of_method(&tim.parameters, "measured").iter().map(|&i| timing.parameters[i].provenance()));
    let mut placeholders: Vec<String> = front_v::placeholder_recs(&recs).iter().map(|&i| wcet.records[i].item.clone()).collect();
    placeholders.extend(front_v::pars_of_method(&tim.parameters, "placeholder").iter().map(|&i| timing.parameters[i].symbol.clone()));

    // The wording of a refusal of the resolution (`front_v::resolve`,
    // proven: `resolved_ok`, or a refusal that is true of the inputs). It
    // resolves
    // each Task (R29.1's C_i, its Priority and Partition, its Partition's
    // Overrun_Response, its kind), its entry's WCET_Record (R28.2, R28.7;
    // R28.4: at most the Budget), each Critical_Section site with its
    // holder, the Ceiling of its Resource and its WCET (R29.2), and for
    // each Endpoint role of the Task two Critical_Sections at the Kernel
    // level, a send and a receive of Δ_send and Δ_recv, with the role's
    // declared operations per Job in the Task's O_i (task 21.5, R40.2).
    let word_refusal = |e: front_v::Refusal| {
        let id = |i: usize| model.tasks[i].id.as_str();
        match e {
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
            front_v::Refusal::SiteCost(i, s) => reject("R29.6", format!("the Critical_Section site `{}` of `{}` with Δ_lock_in and Δ_lock_out exceeds u64", model.tasks[i].cs_sites.get(s).map(String::as_str).unwrap_or("?"), id(i))),
            front_v::Refusal::EndpointCost(i) => reject("R29.6", format!("the Endpoint operation cost of `{}` exceeds u64", id(i))),
            front_v::Refusal::Period(i) => reject("R29.6", format!("period overflow for `{}`", id(i))),
            front_v::Refusal::Deadline(i) => reject("R29.6", format!("deadline overflow for `{}`", id(i))),
        }
    };
    let word_chain = |e: front_v::ChainRefusal| {
        let hop = |c: usize, h: usize| &model.chains[c].hops[h];
        let id = |c: usize| model.chains[c].id.as_str();
        match e {
            front_v::ChainRefusal::TickZero => reject("R29.8", "the Task_Model's tick_hz is 0: no clock ratio"),
            front_v::ChainRefusal::From(c, h) => reject("R41.4", format!("chain `{}` names `{}`, which is no Task of the model", id(c), hop(c, h).from)),
            front_v::ChainRefusal::To(c, h) => reject("R41.4", format!("chain `{}` names `{}`, which is no Task of the model", id(c), hop(c, h).to)),
            front_v::ChainRefusal::Endpoint(c, h) => reject("R41.4", format!("chain `{}` names Endpoint `{}`, which the model does not declare", id(c), hop(c, h).endpoint)),
            front_v::ChainRefusal::NotConnected(c, h) => {
                reject("R41.4", format!("chain `{}`: Endpoint `{}` does not connect `{}` to `{}`", id(c), hop(c, h).endpoint, hop(c, h).from, hop(c, h).to))
            }
            front_v::ChainRefusal::Against(c, h) => reject("R41.4", format!("chain `{}`: Endpoint `{}` carries no message from `{}` to `{}` (the model lists no channel with a bound above zero in that direction)", id(c), hop(c, h).endpoint, hop(c, h).from, hop(c, h).to)),
            front_v::ChainRefusal::Broken(c, h) => reject("R41.4", format!("chain `{}`: hop {} starts at `{}`, not where the previous hop ends", id(c), h, hop(c, h).from)),
            front_v::ChainRefusal::NoHop(c) => reject("R41.4", format!("chain `{}` has no hop", id(c))),
            front_v::ChainRefusal::Deadline(c) => reject("R29.6", format!("deadline overflow for chain `{}`", id(c))),
        }
    };
    // The sites' names in the order of the flat list, and each Task's
    // level and records, for the report.
    let names_of = |resolved: &front_v::Resolved| {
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
        (site_names, per_task)
    };
    // The front end (`front_v::run`, proven: `outcome_ok`): the first gate,
    // the parameters each by its symbol (Δ_entry, R13.6, measured by the
    // cycle test of 11.11, is the cycles a Kernel entry charges the Job it
    // interrupts, once per Job instance), the resolution, the check of
    // what the analysis's statements ask of its inputs
    // (`terms::check_inputs`), the terms, recurrences and verdicts
    // (`terms::analyse_all`), each Task as an interferer for the report,
    // the UPPAAL export and the chains (`front_v::rows`), and the chains
    // (task 21.5, R41.4: the Generator validated the declaration; a model
    // edited by hand is rejected here).
    // The housekeeping period in this model's CPU cycles. A `tick_hz` of 0
    // is refused by `run` (R29.8) before the period is read.
    let housekeeping = if model.clock.tick_hz == 0 {
        0
    } else {
        match terms::ticks_to_cycles_down(HOUSEKEEPING_PERIOD_TICKS, model.clock.tick_hz, cpu_hz) {
            Some(v) => v,
            None => return Err(vec![reject("R29.8", "the Kernel's housekeeping period does not fit 64 bits in CPU cycles")]),
        }
    };
    let done = match front_v::run(&front, &recs, &tim, &build, &opts, &required, crate::profile_version::PROFILE_VERSION, housekeeping) {
        front_v::Outcome::Findings(findings) => return Err(findings.iter().map(word_finding).collect()),
        // R28.2, R28.4 (the audit of 2026-12-05, finding 66): when the
        // resolution stops at an item without a record or a Task above its
        // Budget, the report lists every such item
        // (`front_v::shortfalls`, proven: each true, the list complete),
        // not the first alone as until 2026-12-06.
        front_v::Outcome::Refused(e @ (front_v::Refusal::NoEntry(_) | front_v::Refusal::OverBudget(..) | front_v::Refusal::NoSiteRecord(..))) => {
            let mut all = front_v::shortfalls(&front, &recs, &build, &opts);
            if !all.contains(&e) {
                all.insert(0, e);
            }
            return Err(all.into_iter().map(word_refusal).collect());
        }
        front_v::Outcome::Refused(e) => return Err(vec![word_refusal(e)]),
        // The model's own fields disagree (`front_v::ties`, proven; audit
        // of 2026-11-29): the Generator writes them from one declaration,
        // so this is a model edited by hand or by a defect.
        front_v::Outcome::Untied(u) => {
            let task = |i: usize| model.tasks[i].id.as_str();
            return Err(vec![match u {
                front_v::Untied::Role(i, r) => reject(
                    "R28.1",
                    format!("Task `{}` lists the Endpoint role `{}`, which is no role the model's Endpoints give that Task (R40.2)", task(i), model.tasks[i].endpoint_roles[r]),
                ),
                front_v::Untied::Unlisted(x, y) => reject(
                    "R28.1",
                    format!(
                        "role `{}` of Endpoint `{}` is played by Task `{}`, which does not list it in `endpoint_roles` (R40.2)",
                        model.endpoints[x].roles[y].role, model.endpoints[x].id, model.endpoints[x].roles[y].task
                    ),
                ),
                front_v::Untied::NoSite(i, q) => {
                    reject("R28.1", format!("Task `{}` accesses Resource `{}` and has no Critical_Section site for it (R29.2)", task(i), model.tasks[i].resources[q]))
                }
                front_v::Untied::Source(i) => reject("R28.1", format!("Task `{}` is released by an Endpoint of which the model gives it no role (R41.4)", task(i))),
            }]);
        }
        front_v::Outcome::Inadmissible(resolved, rule, at) => {
            let (site_names, _) = names_of(&resolved);
            let name = |i: usize| model.tasks.get(i).map_or("?", |t| t.id.as_str());
            return Err(vec![match rule {
                1 => reject("R28.1", format!("Critical_Section site `{}` names no Task of the model", site_names.get(at).map_or("?", |s| s.as_str()))),
                2 => reject("R28.1", "the Tasks and their periods and deadlines do not correspond one to one"),
                3 => reject("R28.1", format!("Task `{}` has no Budget or no Priority above the idle level (R22.1)", name(at))),
                _ => reject("R28.1", format!("the relative deadline of Task `{}` is later than its period or MIT (R22.1)", name(at))),
            }]);
        }
        front_v::Outcome::DispatchOverHold => return Err(vec![reject("R29.2", "Δ_dispatch is longer than L_kernel: the blocking term B_i would not cover a lower Task's dispatch begun after a Release (Verification_Plan 5.8a)")]),
        front_v::Outcome::Overflow => return Err(vec![reject("R29.6", "a term of the response-time analysis exceeds u64 (overflow)")]),
        front_v::Outcome::Chain(e) => return Err(vec![word_chain(e)]),
        front_v::Outcome::Done(a) => a,
    };
    // The results the report states (`front_v::judge`, proven: R29.5,
    // R29.9, R41.4). It answers for every analysis of fewer than 2^32 Tasks.
    let judgement = front_v::judge(&front, &done).expect("an analysis of fewer than 2^32 Tasks");
    let front_v::Analysed { params, resolved, derived, verdicts, terms: own_terms, rows, chains: resolved_chains, .. } = done;
    let (site_names, per_task) = names_of(&resolved);
    let any_fpu = resolved.any_fpu;
    let (task_in, windows) = (&resolved.tasks, &resolved.windows);
    // The terms (R29.2 to R29.4; `terms::derive_all`, proven): O_i, E_i,
    // L_i, B_i with the site that attains it, and J_i = J_rel.
    // Since 2026-11-14 the derivation, the Tasks as each other's
    // interferers, and every Task's recurrence and verdict are one verified
    // function (`terms::analyse_all`): nothing of the numbers passes
    // through this function's own arithmetic between the terms and the
    // verdicts.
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
        task_in: task_in.clone(),
        sites: resolved.sites.clone(),
        windows: windows.clone(),
        params,
        any_fpu,
        judgement,
        verdicts,
        terms: own_terms,
        chains,
        stamp_cycles: params.stamp,
        omitted_terms,
        placeholders,
        measured_parameters,
    })
}

/// The period of the Kernel's housekeeping event in time-base ticks:
/// `rsk_logic::logic::kernel::HOUSEKEEPING_PERIOD` (`tests/rules.rs` reads
/// the Kernel's source and compares). `prepare` converts it to CPU cycles
/// by the Task_Model's clock ratio, rounded down (a shorter period is the
/// pessimistic one). Until 2026-11-29 the period was a constant in cycles
/// at 4 cycles per tick, four times too long for a Target whose time base
/// runs at the CPU clock (the QEMU board).
pub const HOUSEKEEPING_PERIOD_TICKS: u64 = 16_000_000 / 8;

/// The terms of Task `i`'s recurrence, each with its origin
/// (`terms::terms_for`, proven): every j in hep(i), j ≠ i, by its Jobs
/// (R29.1), every lower-Priority Task by its Kernel-level work, and the
/// housekeeping event (R19.2).
pub fn terms_for(tasks: &[AnalysedTask], i: usize) -> Vec<terms::TermOf> {
    terms::terms_for(&interferers(tasks), i, housekeeping(tasks))
}

/// The housekeeping event's term of a prepared set (`terms::spec_hk`).
///
/// Its jitter is J_rel, which a prepared set carries as every Task's `j`
/// (`prepare`); the verified path takes `j_rel` itself. Audit of
/// 2026-12-20 (low): until 2026-12-22 the jitter here was the first Task's
/// `j`, which is J_rel only for such a set. For a set whose Tasks differ
/// (the property tests build them) it is now the largest `j`, which is
/// the same value on a prepared set and the larger term otherwise.
pub fn housekeeping(tasks: &[AnalysedTask]) -> crate::rta::Term {
    let (period, cost) = tasks.first().map(|t| (t.hk_period, t.hk_cost)).unwrap_or((1, 0));
    let jitter = tasks.iter().map(|t| t.j).max().unwrap_or(0);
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

/// R28.3, R33.4: whether Kernel_Timing_Parameters measured on the binary
/// `hash` may be taken for the configuration `model_checksum`: when the
/// binary is a HIL build the Build_Manifest lists, that build's
/// Generated_Config checksum is the Task_Model's, or is one of those
/// named with `--measured-on`. A binary the manifest does not list as a
/// HIL build is not judged here (`front_v::screen` refuses one that is
/// no build of the manifest).
pub fn timing_configuration(manifest: &serde_json::Value, hash: &str, model_checksum: &str, measured_on: &[String]) -> Result<(), String> {
    let hil = manifest.get("hil_binaries").and_then(|b| b.as_array());
    let Some(of_build) = hil.into_iter().flatten().find(|b| b.get("hash").and_then(|h| h.as_str()) == Some(hash)) else { return Ok(()) };
    let name = of_build.get("target").and_then(|t| t.as_str()).unwrap_or("?");
    match of_build.get("config_checksum").and_then(|c| c.as_str()) {
        None => Err(format!("the Kernel_Timing_Parameters were measured on the HIL build `{name}`, for which the Build_Manifest gives no Generated_Config checksum: they cannot be shown to be of the analysed configuration ({model_checksum})")),
        Some(c) if c != model_checksum && !measured_on.iter().any(|m| m == c) => Err(format!(
            "the Kernel_Timing_Parameters were measured on the HIL build `{name}`, whose Generated_Config checksum {c} is not the Task_Model's {model_checksum} (a build of another configuration is accepted only when named: --measured-on {c})"
        )),
        Some(_) => Ok(()),
    }
}
