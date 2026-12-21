//! Kernel_Timing_Parameter records from a rig run (task 19.3; R13.2,
//! R13.4, R33.1, R34.6): the Kernel's own release-timing record gives
//! J_rel (the lag from a periodic nominal instant to the Release becoming
//! effective, over every Release of the run) and, in the stress
//! configuration, Δ_irq (one run of the intake handler for the stormed
//! source). Each measured parameter states the runs, the maximum observed
//! value and the margin; its bound is the maximum times `1 + m`, rounded
//! up (R34.6), and the run fails when an observed value exceeds the
//! exported bound of `hil-rig.toml` (R13.4, the release-timing and storm
//! steps). The record is bound to the HIL build that produced it
//! (`binary_hash`), which the Build_Manifest lists among its
//! `hil_binaries`; the Analyzer takes it from there (R33.4).

use rsk_model::wcet::{KernelTimingParameter, Measured, KERNEL_TIMING_SCHEMA};
use rsk_model::KernelTiming;

use crate::release_timing::{Inputs, Outcome};

pub const TOOL: &str = "rsk-hil release-timing record";

fn instrumented_for_stamp() -> String {
    "HIL build (trace-ram, trace-pins): the instrumentation's cost is included".to_string()
}

/// What the record is bound to: the HIL build's hash, the Target and its
/// core revision as the Task_Model names them, and the build's icache
/// setting.
pub struct Binding<'a> {
    pub binary_hash: &'a str,
    pub target: &'a str,
    pub icache: &'a str,
    /// The configuration (declaration variant) the run used.
    pub configuration: &'a str,
}

/// The Kernel_Timing_Parameters of Table 13-1 that the Kernel-entry table
/// measures (task 19.3): symbol, the entry kinds whose maxima add up to
/// it, and the condition text. Δ_complete is the Job-end SVC plus the
/// unwind's epilogue; Δ_hm the fault entry (a Health_Monitor response
/// other than an Overrun_Response); Δ_enforce the entry that recorded an
/// Overrun and applied the response; Δ_detect is the time-base handling
/// of the Budget compare, the timer entry.
pub const ENTRY_PARAMETERS: &[(&str, &[usize], &str)] = &[
    ("delta_dispatch", &[0], "one dispatch entry: the Job selected, its view loaded, its frame built (the Rust half; the stub's cycles are Δ_entry)"),
    ("delta_timer", &[1], "one time-base entry: every due timed event served (the Rust half)"),
    ("delta_detect", &[1], "the time-base entry that serves a Budget or deadline event (the Rust half of a timer entry)"),
    ("delta_lock_in", &[3], "one lock SVC (the Rust half)"),
    ("delta_lock_out", &[4], "one unlock SVC (the Rust half)"),
    ("delta_complete", &[5, 10], "the Job-end SVC plus the unwind's epilogue (the Rust halves)"),
    ("delta_svc", &[6], "the now SVC, the service with the least work (the Rust half)"),
    ("delta_dma_write", &[8], "one EasyDMA request SVC, validation and the register writes (the Rust half)"),
    ("delta_hm", &[9], "one fault entry applying the Partition's fault response (the Rust half)"),
    // 2026-12-04: each of the three responses that end a Job carries the
    // stale supervisor call that may follow it (kind 18: the call of a Job
    // ended during the call's exception entry, at most one per ended Job;
    // 0 in a run that met none).
    ("delta_restart", &[11], "an entry that restarted a Partition (the Rust half, whole), and the stale supervisor call of a Job it ended"),
    ("delta_stop", &[12], "an entry that stopped a Partition (the Rust half, whole), and the stale supervisor call of a Job it ended"),
    ("delta_enforce", &[13], "an entry that recorded an Overrun and applied the Overrun_Response (the Rust half, whole), and the stale supervisor call of the Job it ended"),
    ("delta_stale", &[18], "one stale supervisor call: the call of a Job that a Kernel-level entry ended during the call's exception entry, served as nothing (the Rust half; exported for review, charged inside Δ_restart, Δ_stop and Δ_enforce)"),
    ("delta_view", &[15], "one MPU view load inside a dispatch (its own cycles; inside Δ_dispatch, exported for review, R13.6)"),
    // Task 21.5 (R40.2, R39.3): the Endpoint operations, the Rust halves of
    // the send and receive SVCs over the configuration's payload sizes.
    ("delta_send", &[16], "one Endpoint send SVC: the checks, the slot, the word copy into the channel, and the arrival release when declared (the Rust half)"),
    ("delta_recv", &[17], "one Endpoint receive SVC: the checks, the oldest slot, and the word copy into the Partition (the Rust half)"),
];

/// The entry kind of a stale supervisor call (the Kernel's `ENTRY_STALE`).
pub const STALE_KIND: usize = 18;
/// The parameters that carry a stale supervisor call's maximum: the
/// responses that end a Job (at most one stale call per ended Job).
pub const WITH_STALE: &[&str] = &["delta_restart", "delta_stop", "delta_enforce"];

/// The parameters of `ENTRY_PARAMETERS` the record `st` measured, and
/// L_kernel: the longest Kernel entry of any kind (every entry runs with
/// preemption masked), the stub's portion being Δ_entry where the run
/// measured it (`delta_entry_cycles`).
pub fn entry_parameters(st: &crate::stats::Stats, scenario: &str, margin_percent: u64, span: Option<&crate::release_timing::Span>, hold: Option<&crate::release_timing::Hold>) -> Vec<KernelTimingParameter> {
    entry_parameters_with(st, scenario, margin_percent, None, span, hold)
}

pub fn entry_parameters_with(st: &crate::stats::Stats, scenario: &str, margin_percent: u64, delta_entry_cycles: Option<u64>, span: Option<&crate::release_timing::Span>, hold: Option<&crate::release_timing::Hold>) -> Vec<KernelTimingParameter> {
    let instrumented = "HIL build (trace-ram, trace-pins): the instrumentation's cost is included".to_string();
    let mut out = Vec::new();
    // L_kernel: the longest masked span measured end to end (11.13,
    // 2026-11-07: a Kernel entry whose return tail-chains into another or
    // unwinds a Job masks for the sum, not the longest Rust half), or,
    // without the span record, the longest Rust half of any entry kind but
    // the view load plus the stub's cycles outside the charge points.
    let longest = st.entries.iter().enumerate().filter(|(k, _)| *k != 15).map(|(_, e)| e.max_cycles as u64).max().unwrap_or(0);
    let half = longest + delta_entry_cycles.unwrap_or(0);
    let span_max = span.map(|s| s.max_cycles as u64 + delta_entry_cycles.unwrap_or(0)).unwrap_or(0);
    let by_kind = span.map(|s| s.by_kind.iter().enumerate().filter(|(_, (n, _))| *n > 0).map(|(k, (n, m))| format!("{} {n} (longest {m})", crate::stats::ENTRY_NAMES.get(k).copied().unwrap_or("?"))).collect::<Vec<_>>().join(", ")).unwrap_or_default();
    // 2026-11-21: the hold, where the build records it. L_kernel is the
    // blocking term (R29.2): the longest section in which the Kernel cannot
    // be preempted, one handler with the unwind it runs. The entries that
    // follow it back to back in a span are each taken at an exception
    // return, where a pending Kernel-level interrupt is served first, and
    // each is charged by the Analyzer as the interference of its own event
    // (`rsk-analyzer`, `terms.rs`: O_j, the lower Tasks' Δ_irq and Δ_timer
    // terms, the housekeeping event, each with J_rel), so the span counted
    // them twice.
    let hold_max = hold.filter(|h| h.max_cycles > 0).map(|h| h.max_cycles as u64 + delta_entry_cycles.unwrap_or(0));
    if longest > 0 || span_max > 0 || hold_max.is_some() {
        let runs: u64 = match (hold, span) { (Some(h), _) if h.max_cycles > 0 => h.count as u64, (_, Some(s)) if s.max_cycles > 0 => s.count as u64, _ => st.entries.iter().map(|e| e.count as u64).sum() };
        let max = match hold_max { Some(h) => half.max(h), None => half.max(span_max) };
        let basis = match span {
            _ if hold_max.is_some() => {
                let h = hold.unwrap();
                format!("the longest hold of the run: the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler from its Rust half's beginning to its end with the unwind it runs before it returns ({} cycles over {} entries, closed by a {} entry; the longest single Rust half {longest}; the longest run of entries back to back, each taken at an exception return and charged by the Analyzer as its own event's interference, {} cycles){}", h.max_cycles, h.entries, crate::stats::ENTRY_NAMES.get(h.kind as usize).copied().unwrap_or("?"), span.map(|s| s.max_cycles).unwrap_or(0), match delta_entry_cycles { Some(d) => format!(" plus the stub's measured {d} cycles outside the charge points (Δ_entry)"), None => String::new() })
            }
            Some(s) if s.max_cycles as u64 + delta_entry_cycles.unwrap_or(0) >= half => format!("the longest masked span of the run measured end to end, from the first Rust half of a Kernel entry to the last one returning to a context in which a Kernel-level interrupt is taken (tail-chained entries and unwinds inside one span; {} cycles, closed by a {} entry; the spans by closing entry: {by_kind}; the longest single Rust half {longest}){}", s.max_cycles, crate::stats::ENTRY_NAMES.get(s.kind as usize).copied().unwrap_or("?"), match delta_entry_cycles { Some(d) => format!(" plus the stub's measured {d} cycles outside the charge points (Δ_entry)"), None => String::new() }),
            _ => format!("the longest Kernel entry of the run (every entry masks preemption, DD-01): the largest Rust half of any kind{}", match delta_entry_cycles { Some(d) => format!(" plus the stub's measured {d} cycles outside the charge points (Δ_entry)"), None => " (the stub's cycles outside the charge points, Δ_entry, come from the cycle configuration's record)".to_string() }),
        };
        out.push(KernelTimingParameter {
            symbol: "l_kernel".into(),
            cycles: bound(max, margin_percent),
            method: "measured".into(),
            tool: TOOL.into(),
            conditions: vec![
                format!("{basis} (task 19.3, 11.13; a static cycle bound needs a timing model the loop-bound report of PR-16 does not give)"),
                instrumented.clone(),
            ],
            measured: Some(Measured { runs, max_observed: max, margin_percent, coverage_branch_percent: 0, scenarios: vec![scenario.to_string()] }),
        });
    }
    // The stale supervisor call, where the run met one (2026-12-04): its
    // maximum is added to each response that ends a Job.
    let stale = st.entries.get(STALE_KIND).filter(|e| e.count > 0).map(|e| e.max_cycles as u64).unwrap_or(0);
    for (symbol, kinds, what) in ENTRY_PARAMETERS {
        let parts: Vec<&crate::stats::EntryStats> = kinds.iter().filter_map(|k| st.entries.get(*k)).collect();
        if parts.is_empty() || parts.iter().any(|e| e.count == 0) {
            continue;
        }
        let carried = if WITH_STALE.contains(symbol) { stale } else { 0 };
        let max: u64 = parts.iter().map(|e| e.max_cycles as u64).sum::<u64>() + carried;
        let runs = parts.iter().map(|e| e.count as u64).min().unwrap_or(0);
        out.push(KernelTimingParameter {
            symbol: symbol.to_string(),
            cycles: bound(max, margin_percent),
            method: "measured".into(),
            tool: TOOL.into(),
            conditions: if carried > 0 {
                vec![format!("{what}, the Kernel's entry record (task 19.3)"), format!("with the stale supervisor call that may follow the Job's end: {carried} cycles, the longest the run met (at most one per ended Job)"), instrumented.clone()]
            } else {
                vec![format!("{what}, the Kernel's entry record (task 19.3)"), instrumented.clone()]
            },
            measured: Some(Measured { runs, max_observed: max, margin_percent, coverage_branch_percent: 0, scenarios: vec![scenario.to_string()] }),
        });
    }
    out
}

/// A record from a record of any run: the entry parameters, plus the
/// parameters given (`extra`, such as Δ_entry from the cycle test).
pub fn record_from_stats(st: &crate::stats::Stats, binding: &Binding<'_>, cpu_hz: u64, scenario: &str, margin_percent: u64, extra: Vec<KernelTimingParameter>) -> Option<KernelTiming> {
    let delta_entry = extra.iter().find(|p| p.symbol == "delta_entry").and_then(|p| p.measured.as_ref()).map(|m| m.max_observed);
    let mut parameters = entry_parameters_with(st, scenario, margin_percent, delta_entry, None, None);
    parameters.extend(extra);
    if parameters.is_empty() {
        return None;
    }
    Some(KernelTiming { schema: KERNEL_TIMING_SCHEMA.into(), binary_hash: binding.binary_hash.to_string(), target: binding.target.to_string(), clock_hz: cpu_hz, icache: binding.icache.to_string(), parameters })
}

/// Δ_wake from the Tasks' wake-up records: the largest lag, in cycles,
/// from a latched Release_Source edge to the intake handler's timestamp
/// among the edges that found the processor idle. It bounds the wake-up
/// from above: the exception entry and the handler's read of the time base
/// are inside it, as they are inside Δ_stamp.
pub fn wake_parameter(woken: &[&crate::stats::TaskStats], cycles_per_tick: u64, margin_percent: u64, scenario: &str) -> Option<KernelTimingParameter> {
    let max_ticks = woken.iter().filter(|t| t.wake_count > 0).map(|t| t.wake_max_ticks as u64).max()?;
    let runs: u64 = woken.iter().map(|t| t.wake_count as u64).sum();
    let max = max_ticks * cycles_per_tick;
    Some(KernelTimingParameter {
        symbol: "delta_wake".into(),
        cycles: bound(max, margin_percent),
        method: "measured".into(),
        tool: TOOL.into(),
        conditions: vec![
            "from a Release_Source edge that arrived with no Job executing (the processor in the idle activity's WFI), latched by the time base through PPI, to the intake handler's timestamp: the wake-up from sleep, with the exception entry and the handler's read of the time base after it (an upper bound of the wake-up alone)".to_string(),
            instrumented_for_stamp(),
        ],
        measured: Some(Measured { runs, max_observed: max, margin_percent, coverage_branch_percent: 0, scenarios: vec![scenario.to_string()] }),
    })
}

/// Δ_stamp or Δ_wake raised to the sum of its parts (2026-12-06). A
/// run's largest lag from an edge to the intake handler's timestamp
/// depends on whether one of its edges met the longest hold near that
/// hold's beginning, which the edges of a short run seldom do: the same
/// binary read 3,780 to 6,084 cycles over 180 s runs and about 7,000 over
/// an hour. The parts do not depend on that meeting: the longest hold is
/// taken over every Kernel entry of the run, and the clear path is the
/// largest lag among the edges that arrived with no hold in progress (the
/// exception entry, after the exit of a handler that was ending, and the
/// handler's read). When the binary records the clear path, the parameter
/// is the larger of the run's own largest lag and the two parts' sum, with
/// the margin; the conditions say which and give both. Not in the sum:
/// the cycles of a handler's stub before its Rust half begins (an edge in
/// them is counted as masked; the stub is the one the clear path runs
/// through), and a second Kernel-level entry taken ahead of the intake.
/// The margin stands for those. `p` is left as it is without the record.
pub fn raise_to_parts(p: &mut KernelTimingParameter, hold: Option<&crate::release_timing::Hold>, cycles_per_tick: u64) {
    let Some(h) = hold.filter(|h| h.clear_count > 0 && h.max_cycles > 0) else { return };
    let Some(m) = p.measured.as_mut() else { return };
    let clear = h.clear_max_ticks as u64 * cycles_per_tick;
    let parts = h.max_cycles as u64 + clear;
    let own = m.max_observed;
    p.conditions.push(format!(
        "the parts (2026-12-06): the longest hold of the run, {} cycles over {} holds, plus the clear path, {clear} cycles, the largest lag of the {} edges that arrived with no hold in progress: {parts} cycles; the run's own largest lag: {own} cycles; the record's value is the larger, {}",
        h.max_cycles,
        h.count,
        h.clear_count,
        if parts > own { "the parts' sum" } else { "the run's own lag" }
    ));
    if parts > own {
        m.max_observed = parts;
        p.cycles = bound(parts, m.margin_percent);
    }
}

/// The margin-applied bound of R34.6: `max * (1 + m / 100)`, rounded up.
pub fn bound(max_observed: u64, margin_percent: u64) -> u64 {
    let scaled = max_observed as u128 * (100 + margin_percent as u128);
    u64::try_from(scaled.div_ceil(100)).unwrap_or(u64::MAX)
}

/// The record of a passed run: J_rel from every periodic Release, and
/// Δ_irq from the stormed source's intakes when the run was the stress
/// configuration. `None` when the run recorded nothing.
pub fn record(inputs: &Inputs<'_>, out: &Outcome, binding: &Binding<'_>, margin_percent: u64) -> Option<KernelTiming> {
    let st = out.stats.as_ref()?;
    let mut parameters = Vec::new();
    let releases = st.total() as u64;
    let scenario = format!("{} ({} s)", binding.configuration, inputs.duration_secs);
    let instrumented = "HIL build (trace-ram, trace-pins): the instrumentation's cost is included".to_string();
    if releases > 0 {
        let max = st.max_cycles() as u64;
        parameters.push(KernelTimingParameter {
            symbol: "j_rel".into(),
            cycles: bound(max, margin_percent),
            method: "measured".into(),
            tool: TOOL.into(),
            conditions: vec![
                "the lag from a periodic nominal instant to the Release becoming effective, the Kernel's own record (R9.10)".into(),
                instrumented.clone(),
            ],
            measured: Some(Measured {
                runs: releases,
                max_observed: max,
                margin_percent,
                coverage_branch_percent: 0,
                scenarios: vec![scenario.clone()],
            }),
        });
    }
    if let Some(spec) = &inputs.stress {
        if let Some(ts) = st.tasks.get(spec.storm_task as usize) {
            if ts.intake_count > 0 {
                let max = ts.intake_max_cycles as u64;
                parameters.push(KernelTimingParameter {
                    symbol: "delta_irq".into(),
                    cycles: bound(max, margin_percent),
                    method: "measured".into(),
                    tool: TOOL.into(),
                    conditions: vec![
                        format!("one run of the intake handler for Task {}'s source under the interrupt storm (R19.3), the Kernel's own record", spec.storm_task),
                        instrumented,
                    ],
                    measured: Some(Measured {
                        runs: ts.intake_count as u64,
                        max_observed: max,
                        margin_percent,
                        coverage_branch_percent: 0,
                        scenarios: vec![format!("{scenario}, interrupt storm")],
                    }),
                });
            }
        }
    }
    // Δ_stamp (Table 13-1): the probe's lag from the stimulus edge to the
    // intake handler's timestamp, over every latched edge of the run.
    // Not under the storm: there the source is masked for most of each MIT
    // window (DD-06) and GPIOTE's IN event, set at the window's first edge
    // and cleared by the Partition's acknowledge, is what the probe
    // latches, so the lag measured is the policy's deferral (up to the MIT),
    // not the Kernel's stamp latency; the storm-free configurations
    // measure it (2026-11-06: 2.5 ms under the storm against 77 µs).
    let cycles_per_tick = inputs.cpu_hz / inputs.tick_hz;
    let stamped: Vec<&crate::stats::TaskStats> = if inputs.stress.is_some() { vec![] } else { st.tasks.iter().filter(|t| t.stamp_count > 0).collect() };
    if let Some(max_ticks) = stamped.iter().map(|t| t.stamp_max_ticks as u64).max() {
        let runs: u64 = stamped.iter().map(|t| t.stamp_count as u64).sum();
        let max = max_ticks * cycles_per_tick;
        parameters.push(KernelTimingParameter {
            symbol: "delta_stamp".into(),
            cycles: bound(max, margin_percent),
            method: "measured".into(),
            tool: TOOL.into(),
            conditions: vec![
                format!("from the Release_Source edge, latched by the time base through PPI (GPIOTE IN[0] to TIMER0 CAPTURE[3]), to the intake handler's timestamp of the event: the masking of any Kernel entry in progress, the exception entry, and the handler's own read ({max_ticks} ticks at {} per cycle group of {cycles_per_tick}; the Kernel's record, task 19.3)", inputs.tick_hz),
                instrumented_for_stamp(),
            ],
            measured: Some(Measured { runs, max_observed: max, margin_percent, coverage_branch_percent: 0, scenarios: vec![scenario.clone()] }),
        });
        if let Some(p) = parameters.last_mut() {
            raise_to_parts(p, out.hold.as_ref(), cycles_per_tick);
        }
    }
    // Δ_wake (Table 13-1, R7.8): the same lag over the edges whose intake
    // found no Job executing, the processor in the idle activity's WFI. A
    // Kernel entry (the time base's) may be in progress then too, so the
    // parts are the same.
    let woken: Vec<&crate::stats::TaskStats> = stamped.iter().copied().filter(|t| t.wake_count > 0).collect();
    if let Some(mut p) = wake_parameter(&woken, cycles_per_tick, margin_percent, &scenario) {
        raise_to_parts(&mut p, out.hold.as_ref(), cycles_per_tick);
        parameters.push(p);
    }
    parameters.extend(entry_parameters(st, &scenario, margin_percent, out.span.as_ref(), out.hold.as_ref()));
    if parameters.is_empty() {
        return None;
    }
    // The interference scenarios of R34.5 as the run observed them (task
    // 19.2), after the configuration the records fold on.
    let extra: Vec<String> = crate::release_timing::scenarios(inputs, out).into_iter().skip(1).collect();
    for p in &mut parameters {
        if let Some(m) = &mut p.measured {
            for s in &extra {
                if !m.scenarios.contains(s) {
                    m.scenarios.push(s.clone());
                }
            }
        }
    }
    Some(KernelTiming {
        schema: KERNEL_TIMING_SCHEMA.into(),
        binary_hash: binding.binary_hash.to_string(),
        target: binding.target.to_string(),
        clock_hz: inputs.cpu_hz,
        icache: binding.icache.to_string(),
        parameters,
    })
}

/// Folds a new run's record into the record kept for the same binary: per
/// symbol the runs add up, the maximum and the bound are the larger, and
/// the scenarios are joined. A record of another binary replaces the kept
/// one (the measurements of a binary no longer built are stale, R33.4).
/// Returns whether the kept record was replaced rather than extended.
pub fn fold(kept: Option<KernelTiming>, new: KernelTiming) -> (KernelTiming, bool) {
    let Some(mut kept) = kept else { return (new, true) };
    if kept.binary_hash != new.binary_hash || kept.clock_hz != new.clock_hz || kept.icache != new.icache || kept.target != new.target {
        return (new, true);
    }
    for p in new.parameters {
        match kept.parameters.iter_mut().find(|q| q.symbol == p.symbol) {
            Some(q) => match (&mut q.measured, &p.measured) {
                (Some(a), Some(b)) => {
                    a.runs = a.runs.saturating_add(b.runs);
                    a.max_observed = a.max_observed.max(b.max_observed);
                    a.margin_percent = a.margin_percent.max(b.margin_percent);
                    for s in &b.scenarios {
                        if !a.scenarios.contains(s) {
                            a.scenarios.push(s.clone());
                        }
                    }
                    // As `wcet_records::fold` (R34.6; 2026-12-21).
                    q.cycles = q.cycles.max(p.cycles).max(bound(a.max_observed, a.margin_percent));
                }
                _ => {
                    if p.cycles >= q.cycles {
                        *q = p;
                    }
                }
            },
            None => kept.parameters.push(p),
        }
    }
    (kept, false)
}

#[cfg(test)]
mod tests {
    /// R7.8, Table 13-1: Δ_wake is the largest lag among the edges that
    /// found the processor idle, in cycles with the margin, and is absent
    /// when no edge did.
    #[test]
    fn r7_8_delta_wake_is_the_largest_idle_lag_with_the_margin() {
        use crate::stats::TaskStats;
        let a = TaskStats { wake_count: 3, wake_max_ticks: 100, ..TaskStats::default() };
        let b = TaskStats { wake_count: 5, wake_max_ticks: 250, ..TaskStats::default() };
        let none = TaskStats::default();
        let p = super::wake_parameter(&[&a, &b, &none], 4, 25, "s").expect("measured");
        assert_eq!(p.symbol, "delta_wake");
        let m = p.measured.as_ref().unwrap();
        assert_eq!((m.runs, m.max_observed), (8, 1000));
        assert_eq!(p.cycles, 1250);
        assert!(super::wake_parameter(&[&none], 4, 25, "s").is_none());
    }

    use super::*;

    /// 2026-12-06: Δ_stamp is the larger of the run's own largest lag and
    /// the longest hold plus the clear path; it is never lowered, and a
    /// binary without the clear path's record leaves it as measured.
    #[test]
    fn the_stamp_term_is_raised_to_the_sum_of_its_parts_and_never_lowered() {
        use crate::release_timing::Hold;
        let lag = |max: u64| {
            let t = crate::stats::TaskStats { wake_count: 1, wake_max_ticks: (max / 4) as u32, ..Default::default() };
            wake_parameter(&[&t], 4, 25, "s").unwrap()
        };
        let hold = Hold { max_cycles: 5886, count: 9, clear_count: 7, clear_max_ticks: 300, ..Hold::default() };
        // The parts' sum is the larger: 5886 + 300 * 4 = 7086.
        let mut p = lag(4972);
        raise_to_parts(&mut p, Some(&hold), 4);
        assert_eq!((p.measured.as_ref().unwrap().max_observed, p.cycles), (7086, bound(7086, 25)));
        assert!(p.conditions.last().unwrap().contains("7086 cycles; the run's own largest lag: 4972 cycles"));
        // The run's own lag is the larger: kept.
        let mut p = lag(8000);
        raise_to_parts(&mut p, Some(&hold), 4);
        assert_eq!((p.measured.as_ref().unwrap().max_observed, p.cycles), (8000, 10000));
        // No clear-path record (an older binary), or no hold record: as measured.
        let mut p = lag(4972);
        raise_to_parts(&mut p, Some(&Hold { clear_count: 0, ..hold.clone() }), 4);
        raise_to_parts(&mut p, None, 4);
        assert_eq!((p.measured.as_ref().unwrap().max_observed, p.cycles, p.conditions.len()), (4972, 6215, 2));
    }

    /// 2026-12-06: the hold record's reader takes the clear path's words
    /// when the binary has them and zeros when it does not.
    #[test]
    fn the_hold_record_is_read_with_and_without_the_clear_path() {
        use crate::release_timing::Hold;
        let kinds = crate::stats::ENTRY_NAMES.len();
        let mut w = vec![0x5253_4b41, 5886, 9, 0, 0, 1, 1, 7, 8, 0];
        w.extend((0..kinds as u32).map(|k| 100 + k));
        let old = Hold::from_words(&w).unwrap();
        assert_eq!((old.max_cycles, old.count, old.by_kind.len(), old.clear_count, old.clear_max_ticks), (5886, 9, kinds, 0, 0));
        w.extend([123_456, 7, 300]);
        let new = Hold::from_words(&w).unwrap();
        assert_eq!((new.by_kind.clone(), new.clear_count, new.clear_max_ticks), (old.by_kind, 7, 300));
        assert!(Hold::from_words(&w[..9]).is_none());
        w[0] = 0;
        assert!(Hold::from_words(&w).is_none());
    }

    /// 2026-12-04: a stale supervisor call's longest entry is carried by
    /// each response that ends a Job, and by no other parameter; a run that
    /// met none measures the responses as before.
    #[test]
    fn a_stale_supervisor_call_is_carried_by_the_responses_that_end_a_job() {
        use crate::stats::{EntryStats, Stats, ENTRY_KINDS};
        let mut st = Stats { entries: vec![EntryStats::default(); ENTRY_KINDS], ..Stats::default() };
        for k in [0usize, 11, 12, 13] {
            st.entries[k] = EntryStats { count: 2, max_cycles: 1_000 + k as u32, sum_cycles: 2_000 };
        }
        let of = |st: &Stats, sym: &str| entry_parameters(st, "s", 0, None, None).into_iter().find(|p| p.symbol == sym).map(|p| p.cycles);
        assert_eq!((of(&st, "delta_dispatch"), of(&st, "delta_restart"), of(&st, "delta_stop"), of(&st, "delta_enforce"), of(&st, "delta_stale")), (Some(1_000), Some(1_011), Some(1_012), Some(1_013), None));
        st.entries[STALE_KIND] = EntryStats { count: 1, max_cycles: 400, sum_cycles: 400 };
        assert_eq!((of(&st, "delta_dispatch"), of(&st, "delta_restart"), of(&st, "delta_stop"), of(&st, "delta_enforce"), of(&st, "delta_stale")), (Some(1_000), Some(1_411), Some(1_412), Some(1_413), Some(400)));
        assert_eq!(crate::stats::ENTRY_NAMES[STALE_KIND], "stale");
    }

    fn timing(hash: &str, runs: u64, max: u64) -> KernelTiming {
        KernelTiming {
            schema: KERNEL_TIMING_SCHEMA.into(),
            binary_hash: hash.into(),
            target: "nrf52840/r0p1".into(),
            clock_hz: 64_000_000,
            icache: "off".into(),
            parameters: vec![KernelTimingParameter {
                symbol: "j_rel".into(),
                cycles: bound(max, 25),
                method: "measured".into(),
                tool: TOOL.into(),
                conditions: vec![],
                measured: Some(Measured { runs, max_observed: max, margin_percent: 25, coverage_branch_percent: 0, scenarios: vec![format!("run of {max}")] }),
            }],
        }
    }

    #[test]
    fn the_bound_applies_the_margin_rounded_up() {
        assert_eq!(bound(8467, 25), 10584);
        assert_eq!(bound(1, 25), 2);
        assert_eq!(bound(0, 25), 0);
        assert_eq!(bound(100, 0), 100);
    }

    #[test]
    fn folding_runs_of_one_binary_adds_up_and_another_binary_replaces() {
        let (a, replaced) = fold(None, timing("sha256:a", 1000, 8000));
        assert!(replaced);
        let (b, replaced) = fold(Some(a), timing("sha256:a", 500, 8467));
        assert!(!replaced);
        let m = b.parameters[0].measured.as_ref().unwrap();
        assert_eq!((m.runs, m.max_observed), (1500, 8467));
        assert_eq!(b.parameters[0].cycles, 10584);
        assert_eq!(m.scenarios.len(), 2);
        let (c, replaced) = fold(Some(b), timing("sha256:b", 10, 100));
        assert!(replaced);
        assert_eq!(c.parameters[0].measured.as_ref().unwrap().runs, 10);
        // The record round-trips through the model's schema.
        let text = rsk_model::print(&c);
        assert_eq!(rsk_model::read_kernel_timing(&text).unwrap(), c);
    }
}
