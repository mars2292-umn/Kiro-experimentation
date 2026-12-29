//! rsk-analyzer: the schedulability Analyzer (Component D; tasks 15.1 to
//! 16.2). Inputs (R28) are validated and cross-checked, the response-time
//! analysis of R29 runs on `u64` cycle arithmetic with the fixed point
//! verified in Verus (R32.1, `rta`), the report of R30 is produced in JSON
//! and text, and the UPPAAL export of R31 is written next to the report.
#![forbid(unsafe_code)]
#![cfg_attr(not(verus_keep_ghost), allow(unused_imports))]

pub mod copy_v;
pub mod front_v;
pub mod image_v;
pub mod inputs;
pub mod profile_version;
pub mod report;
pub mod rta;
pub mod terms;
pub mod uppaal;

use rsk_model::report::{ChainResult, CrossCheck, Inputs, Interference, Profile, Report, TaskResult};
use rsk_model::task_model::TaskModel;
use rsk_model::{KernelTiming, WcetSet};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Exit statuses (R30.4).
pub const EXIT_PASS: u8 = 0;
pub const EXIT_FAIL: u8 = 1;
pub const EXIT_REJECTED: u8 = 2;
pub const EXIT_INTERNAL: u8 = 3;

/// The result of one analysis: the report and the UPPAAL export.
pub struct Analysis {
    pub report: Report,
    pub uppaal_xml: String,
    pub uppaal_query: String,
    pub exit: u8,
}

/// Per-Task fixed-point results (used by the tests of R32 as well).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wcrt {
    pub id: String,
    pub r: u64,
    pub schedulable: bool,
    pub overflow: bool,
    pub interference: Vec<Interference>,
}

/// The four inputs read and validated against their schemas (R28.1): each
/// violated rule is reported with its JSON path (R25.6). The texts are the
/// file contents; the names are for the messages.
pub struct Loaded {
    pub model: TaskModel,
    pub wcet: WcetSet,
    pub timing: KernelTiming,
    pub manifest: serde_json::Value,
}

/// The configuration image of an ELF binary (R26.4): the bytes of its
/// `RSK_CONFIG_IMAGE` symbol, found by the verified reader of `rsk-elf`.
pub fn config_image_of(elf_bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    let elf = rsk_elf::Elf::parse(elf_bytes).map_err(|e| e.to_string())?;
    let sym = elf.symbol_named("RSK_CONFIG_IMAGE", true).map_err(|e| e.to_string())?.ok_or("no RSK_CONFIG_IMAGE symbol (is this a Flight_Build?)")?;
    elf.read_at(sym.address(), sym.size as usize).map_err(|e| format!("RSK_CONFIG_IMAGE: {e}"))
}

pub fn load(model: &str, wcet: &str, timing: &str, manifest: &str) -> Result<Loaded, Vec<String>> {
    let mut rejected = Vec::new();
    let model = rsk_model::read_task_model(model).map_err(|e| rejected.push(format!("Task_Model: {e}"))).ok();
    let wcet = rsk_model::read_wcet_set(wcet).map_err(|e| rejected.push(format!("WCET_Records: {e}"))).ok();
    let timing = rsk_model::read_kernel_timing(timing).map_err(|e| rejected.push(format!("Kernel_Timing_Parameters: {e}"))).ok();
    let manifest = rsk_model::read_build_manifest(manifest).map_err(|e| rejected.push(format!("Build_Manifest: {e}"))).ok();
    match (model, wcet, timing, manifest) {
        (Some(model), Some(wcet), Some(timing), Some(manifest)) if rejected.is_empty() => Ok(Loaded { model, wcet, timing, manifest }),
        _ => Err(rejected),
    }
}

/// Runs the recurrence of R29.1 for every prepared Task (R29.5, R29.7,
/// R29.9), with the intake terms of R19.2.
pub fn response_times(tasks: &[inputs::AnalysedTask]) -> Vec<Wcrt> {
    let mut out = Vec::new();
    // The arithmetic of each Task's verdict is `terms::response_of`
    // (verified since 2026-11-14: the terms, the fixed point from
    // C + B + O, and R = J + w against the deadline).
    let interferers = inputs::interferers(tasks);
    for (i, t) in tasks.iter().enumerate() {
        let (verdict, terms) = terms::response_of(&interferers, i, t.c, t.b, t.o, t.deadline_cycles, inputs::housekeeping(tasks));
        out.push(wcrt_of(tasks, i, verdict, &terms));
    }
    out
}

/// The results of a prepared analysis: the verdicts `terms::analyse_all`
/// computed from the Task set (verified end to end), with the report's
/// breakdown.
pub fn prepared_response_times(prepared: &inputs::Prepared) -> Vec<Wcrt> {
    (0..prepared.tasks.len()).map(|i| wcrt_of(&prepared.tasks, i, prepared.verdicts[i], &prepared.terms[i])).collect()
}

/// One Task's result with the breakdown of its interference by term (the
/// report's detail; the verdict itself is the verified one).
fn wcrt_of(tasks: &[inputs::AnalysedTask], i: usize, verdict: terms::Verdict, terms: &[terms::TermOf]) -> Wcrt {
    let (w, overflow) = (verdict.w, verdict.overflow);
    let interference = terms
        .iter()
        .map(|term| {
            let jobs = if overflow { 0 } else { (w.saturating_add(term.term.jitter)).div_ceil(term.term.period) };
            Interference {
                task: match term.kind {
                    terms::TERM_INTAKE => format!("{} (intake, R19.2)", tasks[term.task].id),
                    terms::TERM_EVENTS => format!("{} (timed events, R19.2)", tasks[term.task].id),
                    terms::TERM_HOUSEKEEPING => "Kernel housekeeping (R19.2)".to_string(),
                    _ => tasks[term.task].id.clone(),
                },
                e_cycles: term.term.bound,
                jobs,
                cycles: jobs.saturating_mul(term.term.bound),
            }
        })
        .collect();
    Wcrt { id: tasks[i].id.clone(), r: verdict.r, schedulable: verdict.schedulable, overflow, interference }
}

/// The whole analysis (R28 to R31). `names` are the input file names or
/// hashes recorded in the report (R30.2).
pub fn analyze(
    model: &TaskModel,
    wcet: &WcetSet,
    timing: &KernelTiming,
    manifest: &serde_json::Value,
    names: Inputs,
    options: &inputs::Options,
) -> Analysis {
    analyze_binary(model, wcet, timing, manifest, names, options, None)
}

/// `analyze`, with the configuration image of the analysed binary
/// (`RSK_CONFIG_IMAGE`) when the caller has it: the analysis is refused
/// unless the Tasks it ran on have the Priorities of that image
/// (`image_v::priorities_agree`, verified; 2026-12-15).
pub fn analyze_binary(
    model: &TaskModel,
    wcet: &WcetSet,
    timing: &KernelTiming,
    manifest: &serde_json::Value,
    names: Inputs,
    options: &inputs::Options,
    config_image: Option<&[u8]>,
) -> Analysis {
    let profile = Profile {
        version: model.profile.version.clone(),
        variant: model.profile.variant.clone(),
    };
    // A report without a result row: a rejected input, or a FAIL that is
    // found before the analysis.
    let stopped = |result: &str, exit: u8, detail: &str, lines: Vec<String>, names: Inputs, profile: Profile| Analysis {
        report: report::build(
            result,
            names,
            profile,
            VERSION,
            vec![],
            0,
            CrossCheck {
                status: "not_run".into(),
                detail: detail.into(),
            },
            vec![],
            lines,
            &[],
            &[],
            &[],
            vec![],
        ),
        uppaal_xml: String::new(),
        uppaal_query: String::new(),
        exit,
    };
    let prepared = match inputs::prepare(model, wcet, timing, manifest, options) {
        Ok(p) => p,
        Err(rejections) => {
            let lines = rejections.iter().map(ToString::to_string).collect();
            // R28.2, R28.4, R33.5 say "return FAIL" (the audit of
            // 2026-12-05, finding 66): when nothing else is refused the
            // result is FAIL with status 1; a rejected input beside them
            // keeps the rejection.
            return if rejections.iter().all(inputs::Rejection::is_fail) {
                stopped("FAIL", EXIT_FAIL, "no analysis: the WCET_Records fail the set (R28.2, R28.4, R33.5)", lines, names, profile)
            } else {
                stopped("REJECTED", EXIT_REJECTED, "input rejected", lines, names, profile)
            };
        }
    };
    if config_image.is_some_and(|image| !image_v::priorities_agree(&prepared.task_in, image)) {
        let line = "[R28.8] the binary's RSK_CONFIG_IMAGE does not hold the analysed Tasks' Priorities: the analysis is of another configuration".to_string();
        return stopped("REJECTED", EXIT_REJECTED, "input rejected", vec![line], names, profile);
    }
    // 2026-12-21 (audit of 2026-12-20, M9): and the Ceilings the blocking
    // terms were computed from (`image_v::ceilings_agree`, verified).
    let ceilings: Vec<u8> = model.resources.iter().map(|r| r.ceiling).collect();
    if config_image.is_some_and(|image| !image_v::ceilings_agree(prepared.task_in.len(), &ceilings, image)) {
        let line = "[R28.8] the binary's RSK_CONFIG_IMAGE does not hold the analysed Resources' Ceilings: the analysis is of another configuration".to_string();
        return stopped("REJECTED", EXIT_REJECTED, "input rejected", vec![line], names, profile);
    }
    let utilization_percent = inputs::utilization_percent(&prepared.tasks);
    // R29.9, R29.5 and the chains' verdicts are `front_v::judge`'s (verified,
    // 2026-11-29); this function words them.
    let judged = &prepared.judgement;
    let over_utilized = judged.over;
    let wcrts = if over_utilized { Vec::new() } else { prepared_response_times(&prepared) };
    let all_ok = judged.pass;
    let mut rejections = Vec::new();
    if over_utilized {
        rejections.push(format!("[R29.9] Σ E_j/T_j exceeds 1 ({utilization_percent}%): FAIL without fixed-point iteration"));
    }
    // R29.6 (the audit of 2026-12-05, finding 67): an overflow inside a
    // Task's recurrence is an error in place of a result. Until 2026-12-06
    // the report went on to print FAIL with that Task's row at
    // R = u64::MAX, labelled a lower bound, and status 1.
    let overflowed: Vec<String> = prepared.tasks.iter().zip(&wcrts).filter(|(_, w)| w.overflow).map(|(t, _)| format!("[R29.6] arithmetic overflow while analysing `{}`: no result", t.id)).collect();
    if !overflowed.is_empty() {
        return stopped("REJECTED", EXIT_REJECTED, "no result: arithmetic overflow (R29.6)", overflowed, names, profile);
    }
    let mut task_results = Vec::new();
    for (i, t) in prepared.tasks.iter().enumerate() {
        let (r, schedulable) = (judged.tasks[i].r, judged.tasks[i].schedulable);
        let interference = match wcrts.get(i) {
            Some(w) => w.interference.clone(),
            None => vec![],
        };
        task_results.push(TaskResult {
            id: t.id.clone(),
            partition: t.partition.clone(),
            level: t.level.clone(),
            priority: t.priority,
            period_cycles: t.period_cycles,
            deadline_cycles: t.deadline_cycles,
            c_cycles: t.c,
            b_cycles: t.b,
            b_source: t.b_source.clone(),
            o_cycles: t.o,
            j_cycles: t.j,
            interference,
            r_cycles: r,
            schedulable,
            slack_cycles: if schedulable { t.deadline_cycles - r } else { 0 },
            wcet_provenance: t.wcet_provenance.clone(),
        });
    }
    // Task 21.5 (R41.4): the end-to-end latency bound of each declared
    // chain: Δ_stamp when the chain starts at an interrupt event, then for
    // each Task its WCRT, preceded for a Periodic_Task after the first by
    // its period (it samples the Endpoint once per period) and for a
    // Sporadic_Task released by the hop's Endpoint under `defer` by its MIT
    // (an arrival inside the window is released at the window's end); a
    // Sporadic_Task released otherwise, or discarding arrivals, leaves the
    // chain unbounded. Since 2026-12-21 the period is taken ceil(k / r)
    // times, k the messages that can wait on the hop and r the receiving
    // role's operations per Job (`front_v::hop_waits`). Since 2026-12-29
    // a Sporadic_Task with k above r leaves the chain unbounded (only a
    // send releases it, so a message left over has no bound); with k at
    // most r its MIT is taken once. PASS only when every Task of the chain is
    // schedulable and the bound is within the deadline.
    let mut chain_results = Vec::new();
    for (c, cj) in prepared.chains.iter().zip(&judged.chains) {
        let mut named: Vec<(String, u64)> = cj
            .terms
            .iter()
            .map(|term| {
                let id = &prepared.tasks[term.task].id;
                let text = match term.kind {
                    0 => format!("Δ_stamp (the chain starts at the interrupt event that releases `{id}`)"),
                    1 => format!("MIT of `{id}` (`defer`: an arrival inside the MIT window is released at its end, R10.2)"),
                    2 if term.times > 1 => format!("{} × T of `{id}` (a Periodic_Task samples the Endpoint once per period; the channel can hold more messages than a Job of `{id}` takes, so a message can wait {} periods)", term.times, term.times),
                    2 => format!("T of `{id}` (a Periodic_Task samples the Endpoint once per period)"),
                    _ => format!("R of `{id}`{}", if judged.tasks[term.task].schedulable { "" } else { " (NOT schedulable: a lower bound)" }),
                };
                (text, term.value)
            })
            .collect();
        let (bound, result) = match cj.unbounded {
            Some((why, pos)) => {
                let id = &prepared.tasks[c.tasks[pos]].id;
                named.push((
                    match why {
                        front_v::Gap::Idle => format!("`{id}` does not take a message from Endpoint `{}`: its role declares no operation per Job", c.endpoints[pos - 1]),
                        front_v::Gap::LeftOver => format!("`{id}` takes fewer messages per Job than can wait in Endpoint `{}`: only a send releases `{id}`, so a message left over waits for the next send, which the chain does not bound (R41.4)", c.endpoints[pos - 1]),
                        front_v::Gap::Discards => format!("`{id}` discards arrivals inside its MIT (R10.8 keeps the message for a later Release the chain does not bound)"),
                        _ => format!("`{id}` is not released by its role of Endpoint `{}`, so when it reads the message is not bounded by the chain", c.endpoints[pos - 1]),
                    },
                    0,
                ));
                (u64::MAX, "UNBOUNDED")
            }
            None if !cj.fits => {
                named.push(("the sum of the terms exceeds u64 (R29.6)".to_string(), 0));
                (u64::MAX, "UNBOUNDED")
            }
            None => (cj.bound, if cj.pass { "PASS" } else { "FAIL" }),
        };
        chain_results.push(ChainResult {
            id: c.id.clone(),
            tasks: c.tasks.iter().map(|&i| prepared.tasks[i].id.clone()).collect(),
            bound_cycles: bound,
            deadline_cycles: c.deadline_cycles,
            result: result.to_string(),
            terms: named.iter().map(|(n, v)| if *v == 0 && n.contains("not ") || n.contains("exceeds u64") || n.contains("discards") { n.clone() } else { format!("{n}: {v} cycles") }).collect(),
        });
    }
    let (uppaal_xml, uppaal_query) = uppaal::export(&prepared.tasks);
    let result = if all_ok { "PASS" } else { "FAIL" };
    let report = report::build(
        result,
        names,
        profile,
        VERSION,
        task_results,
        utilization_percent,
        CrossCheck {
            status: "not_run".into(),
            detail: "run the UPPAAL cross-check with --uppaal".into(),
        },
        // The RTA's omitted terms and the UPPAAL export's approximations (R31.2).
        prepared.omitted_terms.iter().cloned().chain(uppaal::omissions()).collect(),
        rejections,
        &prepared.placeholders,
        &prepared.measured_parameters,
        &unprotected_partitions(model),
        chain_results,
    );
    Analysis {
        report,
        uppaal_xml,
        uppaal_query,
        exit: if all_ok { EXIT_PASS } else { EXIT_FAIL },
    }
}

/// R18.9: when more than one Partition has the highest Criticality_Level
/// (A before B before C) and any of them declares an Overrun_Response that
/// lets an overrunning Job continue, those Partitions, each marked
/// `(continues)` or `(stops)`, are not protected from one another by
/// R18.7; the report must say so.
pub fn unprotected_partitions(model: &TaskModel) -> Vec<String> {
    let Some(top) = model.partitions.iter().map(|p| p.level.as_str()).min() else { return vec![] };
    let highest: Vec<&rsk_model::task_model::Partition> = model.partitions.iter().filter(|p| p.level == top).collect();
    if highest.len() < 2 || !highest.iter().any(|p| p.overrun == "RECORD_AND_CONTINUE") {
        return vec![];
    }
    highest.iter().map(|p| format!("{} ({})", p.id, if p.overrun == "RECORD_AND_CONTINUE" { "continues" } else { "stops" })).collect()
}

/// Placeholder timing inputs for a binary without measurements (pre-
/// hardware development): one `placeholder` WCET_Record per Task entry and
/// Critical_Section site of the model, each equal to the Task's Budget
/// (a Critical_Section cannot outlast its Job's Budget, so this is the
/// conservative choice), and every Kernel_Timing_Parameter at a nominal
/// value. The Analyzer accepts them only with `allow_placeholders`, and
/// the report states that it is not timing evidence.
pub mod placeholders {
    use rsk_model::task_model::TaskModel;
    use rsk_model::wcet::{KernelTimingParameter, Measured, KERNEL_TIMING_SYMBOLS};
    use rsk_model::{KernelTiming, WcetRecord, WcetSet};

    pub const TOOL: &str = "rsk-analyzer placeholders";

    /// Task 19.1: the measured records of `measured` replace the placeholder
    /// records of their items (a placeholder is the Task's Budget, never a
    /// bound to keep); an item without a placeholder gains the record.
    /// Returns the number of items taken.
    pub fn overlay_wcet(set: &mut WcetSet, measured: &WcetSet) -> usize {
        // `copy_v::overlay_records` (proven, 2026-12-06: `recs_overlaid`).
        crate::copy_v::overlay_records(&mut set.records, measured.records.clone())
    }

    /// Task 19.3: the parameters of `measured` over the set's
    /// (`copy_v::overlay_parameters`, proven, 2026-12-06:
    /// `pars_overlaid`): a symbol `measured` carries replaces the set's
    /// entry when its bound is at least as large or the entry is a
    /// placeholder; the set's binary hash and build settings stay the
    /// set's. Returns the symbols taken.
    pub fn overlay_timing(set: &mut KernelTiming, measured: &KernelTiming) -> Vec<String> {
        crate::copy_v::overlay_parameters(&mut set.parameters, measured.parameters.clone())
    }

    pub fn make(model: &TaskModel, binary_hash: &str, icache: &str) -> (WcetSet, KernelTiming) {
        let target = format!("{}/{}", model.target, model.core_revision);
        let record = |item: String, cycles: u64| WcetRecord {
            item,
            wcet_cycles: cycles,
            method: "placeholder".into(),
            tool: TOOL.into(),
            binary_hash: binary_hash.to_string(),
            target: target.clone(),
            clock_hz: model.clock.cpu_hz,
            icache: icache.to_string(),
            conditions: vec!["placeholder: no measurement".into()],
            measured: None::<Measured>,
        };
        let mut records = Vec::new();
        for t in &model.tasks {
            records.push(record(t.id.clone(), t.budget_cycles as u64));
            for site in &t.cs_sites {
                records.push(record(site.clone(), t.budget_cycles as u64));
            }
        }
        let timing = KernelTiming {
            schema: rsk_model::wcet::KERNEL_TIMING_SCHEMA.into(),
            binary_hash: binary_hash.to_string(),
            target,
            clock_hz: model.clock.cpu_hz,
            icache: icache.to_string(),
            parameters: KERNEL_TIMING_SYMBOLS
                .iter()
                .map(|s| KernelTimingParameter {
                    symbol: s.to_string(),
                    // 2026-12-20 (the user's decision): the Analyzer charges
                    // every Kernel entry its parameter and the entry's
                    // overhead, Δ_entry and the floating-point pair
                    // (`front_v::charged`). The nominal values of a whole
                    // entry stay what they were (300 cycles, L_kernel 2000,
                    // a stop or restart 5000) in a set with an FPU-using
                    // Task: the overhead is 60 + 30 + 30, and the entry
                    // kinds' own parameters are lower by that.
                    cycles: match *s {
                        "l_kernel" => 1880,
                        "j_rel" => 500,
                        "delta_restart" | "delta_stop" => 4880,
                        "delta_entry" => 60,
                        "delta_fp_save" | "delta_fp_restore" => 30,
                        "delta_dispatch" | "delta_complete" | "delta_timer" | "delta_lock_in" | "delta_lock_out" | "delta_detect" | "delta_irq" | "delta_send" | "delta_recv" => 180,
                        _ => 300,
                    },
                    method: "placeholder".into(),
                    tool: TOOL.into(),
                    conditions: vec!["placeholder: nominal value".into()],
                    measured: None,
                })
                .collect(),
        };
        (
            WcetSet {
                schema: rsk_model::wcet::WCET_SCHEMA.into(),
                records,
            },
            timing,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEMO: &str = include_str!("../../../apps/p1-demo/gen/task_model.json");

    fn manifest_for(model: &TaskModel) -> serde_json::Value {
        serde_json::json!({
            "schema": "rsk-build-manifest/1",
            "generated_config_checksum": model.config_checksum,
            "build": {"icache": "off"},
            "binaries": [{"hash": "sha256:demo", "package": "p1-demo"}]
        })
    }

    /// R30.4, R30.1, R29.1: exit 0 only on PASS and a distinct status for
    /// rejected input; the JSON report conforms to its schema and round-trips;
    /// the lower-Priority Task suffers interference from the higher one's Jobs.
    #[test]
    fn the_demo_passes_with_placeholders_and_is_rejected_without() {
        let model = rsk_model::read_task_model(DEMO).unwrap();
        let (wcet, timing) = placeholders::make(&model, "sha256:demo", "off");
        let names = Inputs { task_model: "m".into(), wcet_records: "w".into(), kernel_timing: "k".into(), build_manifest: "b".into() };
        let strict = analyze(&model, &wcet, &timing, &manifest_for(&model), names.clone(), &inputs::Options::default());
        assert_eq!(strict.exit, EXIT_REJECTED);
        assert_eq!(strict.report.result, "REJECTED");
        let a = analyze(&model, &wcet, &timing, &manifest_for(&model), names, &inputs::Options { allow_placeholders: true, prefer_method: None, measured_on: Vec::new() });
        assert_eq!(a.exit, EXIT_PASS, "{}", report::render_text(&a.report));
        assert!(a.report.statements.iter().any(|s| s.contains("PLACEHOLDER")));
        // control (P7): R = J + C + B + O; sensor (P5) suffers interference from control.
        let control = &a.report.tasks[0];
        let sensor = &a.report.tasks[1];
        assert!(control.r_cycles < sensor.r_cycles);
        assert!(sensor.interference.iter().any(|i| i.task == "part0.control" && i.jobs >= 2));
        // The report round-trips through its schema.
        let json = report::render_json(&a.report);
        assert_eq!(rsk_model::read_report(&json).unwrap(), a.report);
        assert_eq!(rsk_model::read_report(&report::render_json(&a.report)).unwrap(), a.report);
    }

    #[test]
    fn a_checksum_mismatch_is_rejected_citing_r28_8() {
        let model = rsk_model::read_task_model(DEMO).unwrap();
        let (wcet, timing) = placeholders::make(&model, "sha256:demo", "off");
        let mut manifest = manifest_for(&model);
        manifest["generated_config_checksum"] = serde_json::json!("0xdeadbeef");
        let names = Inputs { task_model: "m".into(), wcet_records: "w".into(), kernel_timing: "k".into(), build_manifest: "b".into() };
        let a = analyze(&model, &wcet, &timing, &manifest, names, &inputs::Options { allow_placeholders: true, prefer_method: None, measured_on: Vec::new() });
        assert_eq!(a.exit, EXIT_REJECTED);
        assert!(a.report.rejections.iter().any(|r| r.contains("R28.8")), "{:?}", a.report.rejections);
    }
}
