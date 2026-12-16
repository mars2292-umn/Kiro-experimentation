//! Per-region worst-case stack bounds (R37.2) from the per-function usage,
//! the Task_Model's preemption relation, and the Design_Document's
//! assignment of Tasks and Kernel entry points to stack regions (DD-01,
//! DD-07):
//!
//! - A Partition's stack region holds its Jobs nested last-in first-out,
//!   one per Priority, so every Task of the Partition can be in progress at
//!   once (only strictly higher Priorities preempt, R7.1). Each Job costs
//!   its initial exception frame (32 bytes, HW-06), the worst-case usage of
//!   its Job wrapper, and the frame the hardware stacks on its PSP when it
//!   is preempted or enters the Kernel: 32 bytes, or 104 with an active
//!   floating-point context (R11.4, eager stacking).
//! - The Kernel runs on the MSP in Kernel RAM: the worst Kernel entry point
//!   (the vector-table handlers, naked stubs included) plus one level record
//!   per Job level in progress (the stub's 40-byte push, 104 with S16-S31)
//!   plus the hardware frame of an exception taken from the idle loop (32),
//!   against the Kernel RAM left above the Kernel's data, bss and no-init
//!   records.
//! - Since 2026-11-26 the MSP bound also counts a handler that preempts a
//!   handler (`msp_bound`). A dispatch stub can be preempted at its entry
//!   instruction, before it masks, by a vector of higher priority or a
//!   Kernel-level entry (Verification_Plan 5.8a): the hardware stacks a
//!   basic frame on the MSP and the preempting handler runs to its full
//!   depth above it, once per Job level at most. And a HardFault or an NMI
//!   can be taken inside any handler or the start: its frame (the extended
//!   one when a Task has a floating-point context, since `vpusheq` in the
//!   dispatch stub sets CONTROL.FPCA) and its handler's own usage, which
//!   the path to the safe state needs. Since 2026-12-15 the nested case
//!   also counts the reset handler, inside which the idle activity runs.
//!   The bound is never below the one of the earlier rule.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::demangle::demangle;
use crate::graph::FunctionReport;
use crate::Violation;

pub use crate::bound_v::{MspInputs, BASIC_FRAME, FP_FRAME};
/// The dispatch stub's level record: R3-R11 and LR (10 words).
pub const LEVEL_RECORD: u32 = 40;
/// The level record with S16-S31.
pub const LEVEL_RECORD_FP: u32 = LEVEL_RECORD + 64;

#[derive(Debug, Clone)]
pub struct TaskInput {
    pub id: String,
    pub partition: String,
    pub priority: u64,
    pub fpu: bool,
    /// `::crate::rsk_jobs::name`
    pub entry: String,
}

#[derive(Debug, Clone)]
pub struct PartitionInput {
    pub id: String,
    pub stack: u64,
}

#[derive(Debug, Clone)]
pub struct ModelInputs {
    pub tasks: Vec<TaskInput>,
    pub partitions: Vec<PartitionInput>,
    pub kernel_ram_base: u64,
    pub kernel_ram_size: u64,
}

impl ModelInputs {
    /// Reads the fields the stack bound uses. A field that is absent or of
    /// another JSON type is a refusal (the audit of 2026-12-05, finding 76:
    /// until 2026-12-06 a present field of the wrong type became `""`, 0 or
    /// `false`, and for `fpu` and `priority` that made the bound smaller).
    pub fn parse(text: &str) -> Result<ModelInputs, String> {
        let json: Value = serde_json::from_str(text).map_err(|e| format!("Task_Model: {e}"))?;
        let get = |v: &Value, k: &str| v.get(k).cloned().ok_or_else(|| format!("Task_Model: missing `{k}`"));
        let text_of = |v: &Value, k: &str, of: &str| -> Result<String, String> {
            get(v, k)?.as_str().map(str::to_string).ok_or_else(|| format!("Task_Model: `{k}` of {of} is not a string"))
        };
        let number_of = |v: &Value, k: &str, of: &str| -> Result<u64, String> {
            get(v, k)?.as_u64().ok_or_else(|| format!("Task_Model: `{k}` of {of} is not a whole number from 0 to 2^64 - 1"))
        };
        let mut tasks = Vec::new();
        for (n, t) in get(&json, "tasks")?.as_array().ok_or("Task_Model: tasks is not a list")?.iter().enumerate() {
            let id = text_of(t, "id", &format!("Task {n}"))?;
            let of = format!("Task `{id}`");
            tasks.push(TaskInput {
                partition: text_of(t, "partition", &of)?,
                priority: number_of(t, "priority", &of)?,
                fpu: get(t, "fpu")?.as_bool().ok_or_else(|| format!("Task_Model: `fpu` of {of} is not true or false"))?,
                entry: text_of(t, "entry", &of)?,
                id,
            });
        }
        let mut partitions = Vec::new();
        for (n, p) in get(&json, "partitions")?.as_array().ok_or("Task_Model: partitions is not a list")?.iter().enumerate() {
            let id = text_of(p, "id", &format!("Partition {n}"))?;
            let regions = get(p, "regions")?;
            let stack = number_of(&regions, "stack", &format!("the regions of Partition `{id}`"))?;
            partitions.push(PartitionInput { id, stack });
        }
        let layout = get(&json, "layout")?;
        let kram = get(&layout, "kernel_ram")?;
        let base = number_of(&kram, "base", "layout.kernel_ram")?;
        let size_log2 = number_of(&kram, "size_log2", "layout.kernel_ram")?;
        // An address space of 32 bits: a region of 2^32 bytes or more is no
        // Kernel RAM region, and `1 << 64` is no number.
        if size_log2 >= 32 {
            return Err(format!("Task_Model: `size_log2` of layout.kernel_ram is {size_log2}; a region of 2^{size_log2} bytes does not exist on a 32-bit Target"));
        }
        Ok(ModelInputs { tasks, partitions, kernel_ram_base: base, kernel_ram_size: 1u64 << size_log2 })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskUsage {
    pub id: String,
    pub entry: String,
    /// Worst-case usage of the Job wrapper and everything it calls.
    pub usage: u32,
    /// Initial frame plus the frame stacked on preemption.
    pub frame_bytes: u32,
    pub bounded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionBound {
    pub name: String,
    /// `partition` or `msp`.
    pub kind: &'static str,
    pub bound: u64,
    pub available: u64,
    pub ok: bool,
    pub terms: Vec<String>,
}

/// The function whose demangled name is `path` (with or without a leading `::`).
fn find_entry<'a>(functions: &'a [FunctionReport], path: &str) -> Option<&'a FunctionReport> {
    let want = path.trim_start_matches("::");
    functions.iter().find(|f| demangle(&f.name) == want)
}

/// The handler of exception `number` (word `number` of `.vector_table`;
/// 1 is the reset, 2 the NMI, 3 the HardFault), as a function.
fn vector_handler<'a>(elf: &rsk_elf::Elf, functions: &'a [FunctionReport], number: usize) -> Result<Option<&'a FunctionReport>, String> {
    let section = elf.section_by_name(".vector_table").ok_or("binary: no .vector_table section")?;
    let data = elf.section_data(section).map_err(|e| format!("binary: .vector_table: {e}"))?;
    let Some(word) = data.chunks_exact(4).nth(number) else { return Ok(None) };
    let addr = u32::from_le_bytes([word[0], word[1], word[2], word[3]]) & !1;
    Ok(functions.iter().find(|f| f.address == addr))
}

/// The MSP bound and its terms (R37.2). The largest of three cases:
///
/// 1. the rule before 2026-11-26: the worst entry, one level record per
///    Job level, the frame of an exception taken from the idle loop;
/// 2. the start with a HardFault or NMI taken in it: the reset handler,
///    a basic frame, the fatal handler;
/// 3. handlers nested: the reset handler (since 2026-12-15: the idle
///    activity runs inside it, so what it holds stays on the main stack
///    for the whole run), the worst handler, the level records, the idle
///    frame, a basic frame per Job level for a handler preempted at its
///    entry instruction, and a HardFault or NMI taken in the innermost
///    handler (an extended frame when a Task has a floating-point
///    context) with the fatal handler's usage.
pub fn msp_bound(i: &MspInputs) -> (u64, Vec<String>) {
    // The three cases and the bound are the verified `bound_v::msp_value`
    // (2026-11-26); a term that does not fit 64 bits is a bound no region holds.
    let records = i.levels.saturating_mul(i.record);
    let fatal_frame = if i.any_fp { FP_FRAME } else { BASIC_FRAME } as u64;
    let al = crate::bound_v::FRAME_ALIGN;
    let (before, start, nested, bound) = crate::bound_v::msp_value(i).unwrap_or((u64::MAX, u64::MAX, u64::MAX, u64::MAX));
    let terms = vec![
        format!("worst entry {} + {} Job levels x {} (level records) + {BASIC_FRAME} + {al} (exception frame from the idle loop and its alignment word) = {before}", i.worst, i.levels, i.record),
        format!("the start with a HardFault or NMI in it: {} + {BASIC_FRAME} + {al} (alignment word) + {} = {start}", i.reset, i.fatal),
        format!(
            "handlers nested: the reset handler {} (the idle activity runs inside it) + worst handler {} + {records} (level records) + {BASIC_FRAME} + {al} (idle frame and its alignment word) + {} x {BASIC_FRAME} (a handler preempted at its entry instruction) + {fatal_frame} + {al} + {} (a HardFault or NMI in it, with its alignment word) = {nested}",
            i.reset, i.worst_handler, i.levels, i.fatal
        ),
    ];
    (bound, terms)
}

/// The Kernel entry points: the handlers of the vector table (words 1.. of
/// `.vector_table`), mapped to functions.
fn kernel_entries<'a>(elf: &rsk_elf::Elf, functions: &'a [FunctionReport]) -> Result<Vec<&'a FunctionReport>, String> {
    let section = elf.section_by_name(".vector_table").ok_or("binary: no .vector_table section")?;
    let data = elf.section_data(section).map_err(|e| format!("binary: .vector_table: {e}"))?;
    let by_address: BTreeMap<u32, &FunctionReport> = functions.iter().map(|f| (f.address, f)).collect();
    let mut out: Vec<&FunctionReport> = Vec::new();
    for word in data.chunks_exact(4).skip(1) {
        let addr = u32::from_le_bytes([word[0], word[1], word[2], word[3]]) & !1;
        if let Some(f) = by_address.get(&addr) {
            if !out.iter().any(|g| g.address == f.address) {
                out.push(f);
            }
        }
    }
    if out.is_empty() {
        return Err("binary: no vector-table handler matches a function symbol".to_string());
    }
    Ok(out)
}

/// The words of `.vector_table` from word 1 that are neither 0 nor a
/// function's address with the Thumb bit, as (exception number, word)
/// (`targets_v::unnamed_vectors`, verified). Such a handler is no Kernel
/// entry point of `kernel_entries`, so the MSP bound would not count it.
fn unnamed_vectors(elf: &rsk_elf::Elf, functions: &[FunctionReport]) -> Result<Vec<(usize, u32)>, String> {
    let section = elf.section_by_name(".vector_table").ok_or("binary: no .vector_table section")?;
    let data = elf.section_data(section).map_err(|e| format!("binary: .vector_table: {e}"))?;
    let words: Vec<u32> = data.chunks_exact(4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]])).collect();
    let starts: Vec<u32> = functions.iter().map(|f| f.address).collect();
    Ok(crate::targets_v::unnamed_vectors(&words, &starts).into_iter().map(|n| (n, words[n])).collect())
}

/// The per-Task usages and per-region bounds, with the violations of
/// R37.2 and R37.3 and explanatory notes.
/// A Task of no Partition of the model would be in no region's sum (the
/// audit of 2026-12-05, finding 76): a violation for each.
fn tasks_of_no_partition(model: &ModelInputs) -> Vec<Violation> {
    let mut out = Vec::new();
    for t in &model.tasks {
        if !model.partitions.iter().any(|p| p.id == t.partition) {
            out.push(Violation { rule: "R37.2", message: format!("Task `{}`: its Partition `{}` is not a Partition of the Task_Model, so its stack usage is counted in no region", t.id, t.partition) });
        }
    }
    out
}

pub fn bounds(elf: &rsk_elf::Elf, model: &ModelInputs, functions: &[FunctionReport]) -> Result<(Vec<TaskUsage>, Vec<RegionBound>, Vec<Violation>, Vec<String>), String> {
    let mut tasks = Vec::new();
    let mut violations = Vec::new();
    let mut notes = Vec::new();
    for t in &model.tasks {
        match find_entry(functions, &t.entry) {
            Some(f) => {
                // The initial frame and the frame stacked on preemption.
                // No alignment word is added (the audit of 2026-12-05,
                // finding 72, which concerns the main stack): the initial
                // frame is popped before the wrapper's first instruction,
                // so its 32 bytes lie under the wrapper's usage and cover
                // the 4 bytes a frame stacked at an arbitrary instruction
                // may take beyond its size.
                let frame_bytes = BASIC_FRAME + if t.fpu { FP_FRAME } else { BASIC_FRAME };
                if let Some(r) = &f.unbounded {
                    violations.push(Violation { rule: "R37.3", message: format!("Task `{}`: its Job wrapper `{}` has no stack bound: {r}", t.id, f.name) });
                }
                tasks.push(TaskUsage { id: t.id.clone(), entry: t.entry.clone(), usage: f.usage, frame_bytes, bounded: f.unbounded.is_none() });
            }
            None => violations.push(Violation { rule: "R37.1", message: format!("Task `{}`: no function named `{}` in the binary", t.id, t.entry) }),
        }
    }
    violations.extend(tasks_of_no_partition(model));
    let mut regions = Vec::new();
    for p in &model.partitions {
        let mut jobs: Vec<(u32, u32)> = Vec::new();
        let mut terms = Vec::new();
        let mut ps: Vec<&TaskUsage> = tasks.iter().filter(|u| model.tasks.iter().any(|t| t.id == u.id && t.partition == p.id)).collect();
        ps.sort_by_key(|u| model.tasks.iter().find(|t| t.id == u.id).map_or(0, |t| t.priority));
        for u in ps {
            terms.push(format!("{}: {} (wrapper) + {} (initial and stacked frames)", u.id, u.usage, u.frame_bytes));
            jobs.push((u.usage, u.frame_bytes));
        }
        // The sum is the verified `bound_v::jobs_bound` (2026-11-26).
        let bound = crate::bound_v::jobs_bound(&jobs).unwrap_or(u64::MAX);
        let ok = bound <= p.stack;
        if !ok {
            violations.push(Violation { rule: "R37.2", message: format!("Partition `{}`: stack region {} bytes, worst case {bound} bytes ({})", p.id, p.stack, terms.join("; ")) });
        }
        regions.push(RegionBound { name: p.id.clone(), kind: "partition", bound, available: p.stack, ok, terms });
    }
    // The Kernel's MSP.
    let entries = kernel_entries(elf, functions)?;
    let worst = entries.iter().max_by_key(|f| f.usage).map(|f| (f.name.clone(), f.usage)).unwrap_or_default();
    for f in &entries {
        if let Some(r) = &f.unbounded {
            violations.push(Violation { rule: "R37.3", message: format!("Kernel entry point `{}` has no stack bound: {r}", f.name) });
        }
    }
    // 2026-11-29: a vector that names no function is not among `entries`.
    for (n, word) in unnamed_vectors(elf, functions)? {
        violations.push(Violation {
            rule: "R37.2",
            message: format!("vector {n} of the vector table is {word:#010x}, which is neither 0 nor the address of a function with the Thumb bit: its handler is not counted in the Kernel MSP bound"),
        });
    }
    let mut levels: Vec<u64> = model.tasks.iter().map(|t| t.priority).collect();
    levels.sort_unstable();
    levels.dedup();
    let any_fp = model.tasks.iter().any(|t| t.fpu);
    let record = if any_fp { LEVEL_RECORD_FP } else { LEVEL_RECORD } as u64;
    let reset = vector_handler(elf, functions, 1)?;
    let usage_of = |n: usize| -> Result<u64, String> { Ok(vector_handler(elf, functions, n)?.map_or(0, |f| f.usage as u64)) };
    let fatal = usage_of(2)?.max(usage_of(3)?);
    if vector_handler(elf, functions, 3)?.is_none() {
        violations.push(Violation { rule: "R37.2", message: "the HardFault vector names no function: the Kernel MSP bound has no fatal-path term".to_string() });
    }
    let worst_handler = entries.iter().filter(|f| reset.is_none_or(|r| r.address != f.address)).map(|f| f.usage as u64).max().unwrap_or(0);
    let inputs = MspInputs { worst: worst.1 as u64, reset: reset.map_or(0, |f| f.usage as u64), worst_handler, fatal, levels: levels.len() as u64, record, any_fp };
    let (msp_bound, bound_terms) = msp_bound(&inputs);
    // Kernel RAM in use: every allocated section with a byte in it
    // (`targets_v::occupied_of`, verified). The no-init records of a HIL
    // build (`.kernel.noinit`: the trace ring, the event mirror, the
    // release-timing record) occupy Kernel RAM too; a 1,024-entry mirror
    // beside the record of task 19.1 left the MSP under 1 KiB and the
    // Kernel crashed within a second (2026-11-02). Until 2026-11-29 the
    // data, bss and no-init sections were summed by name, which left out
    // the coverage counters of a coverage build (`.kernel.cov`).
    let sections: Vec<crate::targets_v::Sect> = elf.sections.iter().map(|x| crate::targets_v::Sect { addr: x.addr as u64, size: x.size as u64, alloc: x.is_alloc() }).collect();
    let occupied = crate::targets_v::occupied_of(&sections, model.kernel_ram_base, model.kernel_ram_size).unwrap_or(u64::MAX);
    // The main stack's place (R16.5, 2026-12-03): below `_stack_start`,
    // down to the bottom of the Kernel's RAM, with every section of the
    // Kernel's RAM at or above `_stack_start`, so that an overflow leaves
    // the Kernel's RAM at its bottom instead of running into the Kernel's
    // data. The room is then the distance from the bottom to the symbol
    // (a few bytes less than the RAM the sections leave: the alignment).
    let stack_top = elf.symbol_named("_stack_start", false).ok().flatten().map(|s| s.value as u64);
    let mut available = model.kernel_ram_size.saturating_sub(occupied);
    if let Some(top) = stack_top {
        if top >= model.kernel_ram_base && top <= model.kernel_ram_base + model.kernel_ram_size {
            available = available.min(top - model.kernel_ram_base);
        }
        let end = model.kernel_ram_base + model.kernel_ram_size;
        if let Some(below) = elf.sections.iter().find(|x| x.is_alloc() && x.size > 0 && (x.addr as u64) >= model.kernel_ram_base && (x.addr as u64) < end && (x.addr as u64) < top) {
            violations.push(Violation {
                rule: "R16.5",
                message: format!("the Kernel's main stack is not at the bottom of the Kernel's RAM: section `{}` at 0x{:08x} lies below `_stack_start` (0x{top:08x}), where an overflow of the stack would overwrite it", below.name, below.addr),
            });
        }
    } else {
        notes.push("the binary has no symbol `_stack_start`: the place of the Kernel's main stack was not checked (R16.5)".to_string());
    }
    let ok = msp_bound <= available;
    let mut terms = vec![format!("worst Kernel entry point `{}`: {}", worst.0, worst.1)];
    terms.extend(bound_terms);
    terms.push(format!("Kernel RAM {} minus {occupied} of the sections placed in it", model.kernel_ram_size));
    if let Some(top) = stack_top {
        terms.push(format!("the main stack below `_stack_start` (0x{top:08x}), down to the bottom of the Kernel's RAM"));
    }
    if !ok {
        violations.push(Violation { rule: "R37.2", message: format!("Kernel MSP: {available} bytes available, worst case {msp_bound} ({})", terms.join("; ")) });
    }
    regions.push(RegionBound { name: "kernel".to_string(), kind: "msp", bound: msp_bound, available, ok, terms });
    notes.push(format!("{} Kernel entry points from the vector table; worst `{}` at {} bytes", entries.len(), worst.0, worst.1));
    Ok((tasks, regions, violations, notes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs() -> MspInputs {
        MspInputs { worst: 3120, reset: 3120, worst_handler: 1944, fatal: 1528, levels: 7, record: 104, any_fp: true }
    }

    #[test]
    fn the_msp_bound_counts_the_start_and_nested_handlers() {
        // Handlers nested over the reset handler: 3120 + 1944 + 728 + 32 + 4
        // + 224 + 104 + 4 + 1528 (until 2026-12-15 the nested case had no
        // term for the reset handler, and the start with a fault in it, 4,684,
        // was the largest).
        let (bound, terms) = msp_bound(&inputs());
        assert_eq!(bound, 7688);
        // The start with a fault in it is still reported: 3120 + 32 + 4 + 1528.
        assert!(terms[1].ends_with("= 4684"), "{}", terms[1]);
        assert_eq!(terms.len(), 3);
        // The same with a small reset handler: 100 more than the handlers' 4,568.
        let (bound, _) = msp_bound(&MspInputs { reset: 100, ..inputs() });
        assert_eq!(bound, 4668);
        // Without a floating-point context the fatal frame is the basic one.
        let (bound, _) = msp_bound(&MspInputs { reset: 100, any_fp: false, record: 40, ..inputs() });
        assert_eq!(bound, 100 + 1944 + 280 + 32 + 4 + 224 + 32 + 4 + 1528);
    }

    #[test]
    fn the_msp_bound_is_never_below_the_earlier_rule() {
        for (worst, reset, handler, fatal, levels) in [(3120, 3120, 1944, 1528, 7), (5000, 5000, 10, 0, 1), (900, 100, 900, 0, 0), (2000, 50, 2000, 3, 8)] {
            let i = MspInputs { worst, reset, worst_handler: handler, fatal, levels, record: 104, any_fp: true };
            assert!(msp_bound(&i).0 >= worst + levels * 104 + 32 + 4, "{i:?}");
        }
    }

    fn model_text(task: &str, kram: &str) -> String {
        format!(r#"{{"tasks":[{task}],"partitions":[{{"id":"p","regions":{{"stack":1024}}}}],"layout":{{"kernel_ram":{kram}}}}}"#)
    }

    const TASK: &str = r#"{"id":"t","partition":"p","priority":3,"fpu":true,"entry":"::app::rsk_jobs::t"}"#;
    const KRAM: &str = r#"{"base":536870912,"size_log2":13}"#;

    /// Finding 76 of the audit of 2026-12-05: a field of another type is a
    /// refusal that names it, not a default.
    #[test]
    fn a_field_of_another_type_is_refused() {
        let m = ModelInputs::parse(&model_text(TASK, KRAM)).unwrap();
        assert_eq!((m.tasks[0].priority, m.tasks[0].fpu, m.partitions[0].stack, m.kernel_ram_size), (3, true, 1024, 8192));
        for (from, to, names) in [
            (r#""fpu":true"#, r#""fpu":"true""#, "`fpu` of Task `t`"),
            (r#""priority":3"#, r#""priority":-3"#, "`priority` of Task `t`"),
            (r#""priority":3"#, r#""priority":3.5"#, "`priority` of Task `t`"),
            (r#""partition":"p""#, r#""partition":7"#, "`partition` of Task `t`"),
            (r#""entry":"::app::rsk_jobs::t""#, r#""entry":null"#, "`entry` of Task `t`"),
            (r#""id":"t""#, r#""id":1"#, "`id` of Task 0"),
        ] {
            let e = ModelInputs::parse(&model_text(&TASK.replace(from, to), KRAM)).unwrap_err();
            assert!(e.contains(names), "{to}: {e}");
        }
        let e = ModelInputs::parse(&model_text(TASK, KRAM).replace(r#""stack":1024"#, r#""stack":"1024""#)).unwrap_err();
        assert!(e.contains("`stack` of the regions of Partition `p`"), "{e}");
        let e = ModelInputs::parse(&model_text(TASK, r#"{"base":"0x20000000","size_log2":13}"#)).unwrap_err();
        assert!(e.contains("`base` of layout.kernel_ram"), "{e}");
        for n in [32u64, 64, 4096] {
            let e = ModelInputs::parse(&model_text(TASK, &format!(r#"{{"base":0,"size_log2":{n}}}"#))).unwrap_err();
            assert!(e.contains("size_log2"), "{e}");
        }
    }

    #[test]
    fn a_task_of_no_partition_is_a_violation() {
        let mut m = ModelInputs::parse(&model_text(TASK, KRAM)).unwrap();
        assert!(tasks_of_no_partition(&m).is_empty());
        m.tasks[0].partition = "q".to_string();
        let v = tasks_of_no_partition(&m);
        assert_eq!(v.len(), 1);
        assert!(v[0].rule == "R37.2" && v[0].message.contains("Task `t`") && v[0].message.contains("`q`"), "{}", v[0].message);
    }
}
