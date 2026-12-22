//! The analysis report (R30): the schema-versioned JSON document
//! (`rsk-model::report`) and the human-readable rendering, with the
//! statements of R18.9 (Overrun handling assumed) and R27.5 (single core),
//! the input hashes (R30.2), and the provenance of every WCET used (R30.3).
//! No timestamp is written, so identical inputs give identical reports
//! (R30.5).

use rsk_model::report::{ChainResult, CrossCheck, Inputs, Interference, Profile, Report, TaskResult};

pub use rsk_model::report::SCHEMA;

/// The per-Task outcome of the fixed point, with the interference split.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskOutcome {
    pub r: u64,
    pub schedulable: bool,
    pub interference: Vec<Interference>,
}

pub fn build(
    result: &str,
    inputs: Inputs,
    profile: Profile,
    analyzer_version: &str,
    tasks: Vec<TaskResult>,
    utilization_percent: u64,
    cross_check: CrossCheck,
    omitted_terms: Vec<String>,
    rejections: Vec<String>,
    placeholders: &[String],
    measured_parameters: &[String],
    unprotected_partitions: &[String],
    chains: Vec<ChainResult>,
) -> Report {
    let mut statements = vec![
        "This analysis assumes a single core (R27.5): it is no evidence for a multi-core configuration.".to_string(),
        "Interference bounds assume the Overrun handling of R18 (R18.9): a Task of a Partition whose Overrun_Response stops overrunning Jobs is charged Budget + Δ_detect + Δ_enforce + its longest Critical_Section; other Tasks are charged their Budget.".to_string(),
        "Every offset is treated as zero (synchronous release, R29.1); release jitter J_rel applies to every Task.".to_string(),
        "O_i holds Δ_dispatch for each Task of a lower Priority (dispatch vectors deferred while a dispatch stub is at its entry instruction, R29.3); E_j holds one, Task j's own (R29.4). Both hold one more for the second entry of the Job's own vector and one with the Health_Monitor response (the stub entry a Job-ending response owes).".to_string(),
        "Every Kernel entry is charged its Kernel_Timing_Parameter and the entry's overhead outside it: Δ_entry and, in a set with an FPU-using Task, Δ_fp_save + Δ_fp_restore (R29.3, R19.2). The terms below hold the sums.".to_string(),
    ];
    if !unprotected_partitions.is_empty() {
        statements.push(format!(
            "R18.9: more than one Partition has the highest Criticality_Level and {} let(s) an overrunning Job continue (RECORD_AND_CONTINUE): R18.7 does not protect the Partitions {} from one another's Overruns.",
            unprotected_partitions.iter().filter(|p| p.ends_with(" (continues)")).count(),
            unprotected_partitions.join(", ")
        ));
    }
    if !measured_parameters.is_empty() {
        statements.push(format!(
            "MEASURED Kernel_Timing_Parameters (task 19.3; measurement-based with a margin, not a guaranteed bound, R34.6): {}.",
            measured_parameters.join("; ")
        ));
    }
    if !placeholders.is_empty() {
        statements.push(format!(
            "PLACEHOLDER TIMING DATA: {} input value(s) carry the method `placeholder` (no measurement or analysis): {}. This report is not timing evidence.",
            placeholders.len(),
            placeholders.join(", ")
        ));
    }
    Report {
        schema: SCHEMA.to_string(),
        result: result.to_string(),
        statements,
        inputs,
        analyzer: analyzer_version.to_string(),
        profile,
        tasks,
        utilization_percent,
        cross_check,
        omitted_terms,
        rejections,
        chains,
    }
}

/// The human-readable report (R30.1).
pub fn render_text(r: &Report) -> String {
    let mut s = String::new();
    s.push_str(&format!("rsk analysis report ({}) — result: {}\n", r.schema, r.result));
    s.push_str(&format!("Analyzer {}; Profile {} {}\n", r.analyzer, r.profile.version, r.profile.variant));
    s.push_str("Inputs:\n");
    s.push_str(&format!("  Task_Model              {}\n", r.inputs.task_model));
    s.push_str(&format!("  WCET_Records            {}\n", r.inputs.wcet_records));
    s.push_str(&format!("  Kernel_Timing_Parameters {}\n", r.inputs.kernel_timing));
    s.push_str(&format!("  Build_Manifest          {}\n", r.inputs.build_manifest));
    for st in &r.statements {
        s.push_str(&format!("Statement: {st}\n"));
    }
    if !r.rejections.is_empty() {
        s.push_str("Rejected inputs:\n");
        for x in &r.rejections {
            s.push_str(&format!("  {x}\n"));
        }
    }
    s.push_str(&format!("Utilization (Σ E_j/T_j): {}%\n", r.utilization_percent));
    s.push_str("Tasks:\n");
    // Audit of 2026-12-20 (low): for an over-utilized set (R29.9) no
    // recurrence is iterated, so no Task has a response time or a lower
    // bound on one: the R column's 0 is "not computed". Until 2026-12-22
    // such a row read "R=0 NOT schedulable (lower bound)".
    let not_iterated = r.rejections.iter().any(|x| x.starts_with("[R29.9]"));
    for t in &r.tasks {
        s.push_str(&format!(
            "  {} (Partition {}, level {}, Priority {}): T={} D={} C={} B={} (from {}) O={} J={} R={} {} slack={}\n",
            t.id,
            t.partition,
            t.level,
            t.priority,
            t.period_cycles,
            t.deadline_cycles,
            t.c_cycles,
            t.b_cycles,
            t.b_source,
            t.o_cycles,
            t.j_cycles,
            t.r_cycles,
            if t.schedulable {
                "schedulable"
            } else if not_iterated {
                "NOT schedulable (R29.9: not iterated, R is not computed)"
            } else {
                "NOT schedulable (lower bound)"
            },
            t.slack_cycles
        ));
        for i in &t.interference {
            s.push_str(&format!("      interference from {}: {} jobs × E={} = {} cycles\n", i.task, i.jobs, i.e_cycles, i.cycles));
        }
        for p in &t.wcet_provenance {
            s.push_str(&format!("      WCET {p}\n"));
        }
    }
    // Task 21.5 (R41.4): the end-to-end chains.
    if !r.chains.is_empty() {
        s.push_str("End-to-end chains (R41.4):\n");
        for c in &r.chains {
            let bound = if c.bound_cycles == u64::MAX { "no bound".to_string() } else { format!("bound {} cycles", c.bound_cycles) };
            s.push_str(&format!("  {}: {}: {bound}, deadline {} cycles: {}\n", c.id, c.tasks.join(" -> "), c.deadline_cycles, c.result));
            for t in &c.terms {
                s.push_str(&format!("      {t}\n"));
            }
        }
    }
    s.push_str(&format!("UPPAAL cross-check: {} ({})\n", r.cross_check.status, r.cross_check.detail));
    if !r.omitted_terms.is_empty() {
        s.push_str("Omitted or approximated terms:\n");
        for o in &r.omitted_terms {
            s.push_str(&format!("  {o}\n"));
        }
    }
    s
}

pub fn render_json(r: &Report) -> String {
    rsk_model::print(r)
}
