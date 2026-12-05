//! The Kernel's release-timing record (rsk-kernel feature `trace-ram`,
//! R9.10): `RELEASE_STATS` holds, per Task, the count, maximum, sum, and a
//! log2 histogram of the lag from each periodic nominal instant to the
//! Release becoming effective, in CPU cycles, a count of due instants
//! that were not `O + k*T`, and a ring of the last 256 Releases.

pub const MAGIC: u32 = 0x5253_4b53;
const HEADER: usize = 4;
const PER_TASK: usize = 63;
/// Kernel-entry kinds of the entry table (the Kernel's `ENTRY_*`).
pub const ENTRY_KINDS: usize = 19;
pub const ENTRY_NAMES: [&str; 19] = ["dispatch", "timer", "intake", "lock", "unlock", "job_end", "now", "raise", "dma", "fault", "epilogue", "restart", "stop", "enforce", "panic", "view", "send", "recv", "stale"];
/// Resource slots of the Critical_Section table (the Kernel's `STATS_RES`).
const RES: usize = 16;
const RING: usize = 256;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskStats {
    pub count: u32,
    pub max_cycles: u32,
    pub sum_cycles: u64,
    /// Bucket b counts lags below `2^b` cycles (bucket 15: the rest).
    pub histogram: [u32; 16],
    /// Jobs completed and the largest response time (Release due to Job
    /// end) in ticks (R18.8).
    pub resp_count: u32,
    pub resp_max_ticks: u32,
    /// Runs of the intake handler for the Task's interrupt source, the
    /// largest and the summed cycles (R19.3).
    pub intake_count: u32,
    pub intake_max_cycles: u32,
    pub intake_sum_cycles: u64,
    /// Jobs completed and the largest execution of one Job in cycles, from
    /// the Budget accounting (task 19.1).
    pub exec_count: u32,
    pub exec_max_cycles: u32,
    /// Completions above the Task's Budget, and a log2 histogram of the
    /// executions (bucket b counts executions below `2^b` cycles).
    pub exec_over_count: u32,
    pub exec_histogram: [u32; 16],
    /// The smallest execution and the sum of all (the mean), in cycles
    /// (task 7.5's cycle test, R18.1).
    pub exec_min_cycles: u32,
    pub exec_sum_cycles: u64,
    /// Kernel entries that interrupted the Task's executing Job (task 19.3).
    pub interrupted: u32,
    /// The Kernel entries that interrupted the Task's longest Job (the one
    /// `exec_max_cycles` is of): how many, their Rust halves' summed cycles,
    /// and their kinds (bit k: `ENTRY_NAMES[k]`). The Budget accounting
    /// charges them to the Job (2026-11-16).
    pub exec_max_entries: u32,
    pub exec_max_entry_cycles: u32,
    pub exec_max_entry_kinds: u32,
    /// The cycles of the Kernel entries that interrupted the Task's
    /// completed Jobs and switched nothing (the Budget accounting charges
    /// them to the Job in full; the cycle test subtracts them, 2026-12-04).
    pub quiet_sum_cycles: u64,
    /// Δ_stamp (Table 13-1): latched stimulus edges and the largest lag, in
    /// ticks, from the edge to the intake handler's timestamp.
    pub stamp_count: u32,
    pub stamp_max_ticks: u32,
    /// Δ_wake (Table 13-1, R7.8): the latched edges whose intake found no
    /// Job executing (the processor in the idle activity), and the largest
    /// lag of those, in ticks.
    pub wake_count: u32,
    pub wake_max_ticks: u32,
}

/// One Kernel-entry kind's record: runs, the largest, the sum (task 19.3).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntryStats {
    pub count: u32,
    pub max_cycles: u32,
    pub sum_cycles: u64,
}

impl EntryStats {
    pub fn mean_cycles(&self) -> f64 {
        if self.count == 0 { 0.0 } else { self.sum_cycles as f64 / self.count as f64 }
    }
}

/// One Critical_Section site's record: Task, Resource, sections closed,
/// and the largest execution of one (lock to unlock, less the counter
/// read cost), in cycles (task 19.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CsStats {
    pub task: u8,
    pub resource: u8,
    pub count: u32,
    pub max_cycles: u32,
}

impl TaskStats {
    pub fn mean_cycles(&self) -> f64 {
        if self.count == 0 { 0.0 } else { self.sum_cycles as f64 / self.count as f64 }
    }
    /// The mean execution of a Job in cycles.
    /// The mean execution less the mean of the entries that interrupted
    /// the Jobs and switched nothing: what the Job itself executed, with
    /// the stubs' cycles around each interrupting entry.
    pub fn exec_mean_own_cycles(&self) -> f64 {
        if self.exec_count == 0 { 0.0 } else { (self.exec_sum_cycles.saturating_sub(self.quiet_sum_cycles)) as f64 / self.exec_count as f64 }
    }

    pub fn exec_mean_cycles(&self) -> f64 {
        if self.exec_count == 0 { 0.0 } else { self.exec_sum_cycles as f64 / self.exec_count as f64 }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub task: u8,
    pub due: u64,
    pub lag_cycles: u32,
}

/// The time-base driver's compares of the run (HW-12, ASM-19): those left
/// to the hardware, with the smallest distance in ticks from the counter
/// captured after the write to the compare instant, and those pended by
/// software because the instant was already reached.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ArmStats {
    pub left: u32,
    pub pended: u32,
    pub margin_min_ticks: u32,
    pub below_4: u32,
    pub below_8: u32,
    pub below_16: u32,
}

impl ArmStats {
    pub fn summary(&self) -> String {
        if self.left == 0 {
            return format!("no compare left to the hardware ({} pended by software)", self.pended);
        }
        format!(
            "{} compares left to the hardware, the closest {} ticks ahead of the counter captured after the write ({} below 4 ticks, {} below 8, {} below 16); {} pended by software, the instant reached",
            self.left, self.margin_min_ticks, self.below_4, self.below_8, self.below_16, self.pended
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub tasks: Vec<TaskStats>,
    /// The Critical_Section sites with closed sections.
    pub cs: Vec<CsStats>,
    /// R34.3: the smallest cycle count between two consecutive reads of
    /// the cycle counter, measured at instant 0.
    pub calibration_cycles: u32,
    /// Due instants that were not `offset + k * period`.
    pub nominal_mismatches: u32,
    /// The Releases the ring holds, oldest first.
    pub recent: Vec<Release>,
    /// The Kernel-entry table by kind (`ENTRY_NAMES`).
    pub entries: Vec<EntryStats>,
    pub releases_recorded: u32,
    /// The compare-arm record after the ring; `None` for a build without it.
    pub arm: Option<ArmStats>,
}

impl TaskStats {
    /// The entries that interrupted the Task's longest Job, in words.
    pub fn exec_max_interruptions(&self) -> String {
        if self.exec_max_entries == 0 {
            return "none".to_string();
        }
        let kinds: Vec<&str> = ENTRY_NAMES.iter().enumerate().filter(|(k, _)| (self.exec_max_entry_kinds >> k) & 1 == 1).map(|(_, n)| *n).collect();
        format!("{} ({}), {} cycles", self.exec_max_entries, kinds.join(", "), self.exec_max_entry_cycles)
    }
}

impl Stats {
    pub fn decode(words: &[u32]) -> Result<Stats, String> {
        if words.len() < HEADER || words[0] != MAGIC {
            return Err("RELEASE_STATS: no record (the magic word is absent: the Kernel never ran this build)".into());
        }
        let n = words[1] as usize;
        let need = HEADER + n * PER_TASK + n * RES * 3 + 4 * ENTRY_KINDS + 1;
        if words.len() < need {
            return Err(format!("RELEASE_STATS: {} words, fewer than the {need} the header announces", words.len()));
        }
        let mut tasks = Vec::with_capacity(n);
        for t in 0..n {
            let b = HEADER + t * PER_TASK;
            let mut histogram = [0u32; 16];
            histogram.copy_from_slice(&words[b + 4..b + 20]);
            tasks.push(TaskStats {
                count: words[b],
                max_cycles: words[b + 1],
                sum_cycles: (words[b + 3] as u64) << 32 | words[b + 2] as u64,
                histogram,
                resp_count: words[b + 20],
                resp_max_ticks: words[b + 21],
                intake_count: words[b + 22],
                intake_max_cycles: words[b + 23],
                intake_sum_cycles: (words[b + 25] as u64) << 32 | words[b + 24] as u64,
                exec_count: words[b + 26],
                exec_max_cycles: words[b + 27],
                exec_over_count: words[b + 28],
                exec_histogram: {
                    let mut h = [0u32; 16];
                    h.copy_from_slice(&words[b + 29..b + 45]);
                    h
                },
                exec_min_cycles: words[b + 45],
                exec_sum_cycles: (words[b + 47] as u64) << 32 | words[b + 46] as u64,
                interrupted: words[b + 48],
                stamp_count: words[b + 49],
                stamp_max_ticks: words[b + 50],
                exec_max_entries: words[b + 55],
                exec_max_entry_cycles: words[b + 56],
                exec_max_entry_kinds: words[b + 57],
                quiet_sum_cycles: (words[b + 62] as u64) << 32 | words[b + 61] as u64,
                wake_count: words[b + 58],
                wake_max_ticks: words[b + 59],
            });
        }
        let cs_at = HEADER + n * PER_TASK;
        let mut cs = Vec::new();
        for t in 0..n {
            for r in 0..RES {
                let v = cs_at + (t * RES + r) * 2;
                if words[v] > 0 {
                    cs.push(CsStats { task: t as u8, resource: r as u8, count: words[v], max_cycles: words[v + 1] });
                }
            }
        }
        let entry_at = cs_at + n * RES * 3;
        let entries: Vec<EntryStats> = (0..ENTRY_KINDS)
            .map(|k| {
                let e = entry_at + 4 * k;
                EntryStats { count: words[e], max_cycles: words[e + 1], sum_cycles: (words[e + 3] as u64) << 32 | words[e + 2] as u64 }
            })
            .collect();
        let ring = entry_at + 4 * ENTRY_KINDS;
        let written = words[ring];
        let slots = ((words.len() - ring - 1) / 4).min(RING);
        let mut recent = Vec::new();
        if slots > 0 {
            let first = (written as usize).saturating_sub(slots);
            for k in first..written as usize {
                let s = ring + 1 + 4 * (k % slots);
                recent.push(Release { task: words[s] as u8, due: (words[s + 2] as u64) << 32 | words[s + 1] as u64, lag_cycles: words[s + 3] });
            }
        }
        // The compare-arm record follows a full ring (a shorter record has none).
        let arm_at = ring + 1 + 4 * RING;
        let arm = words.get(arm_at..arm_at + 8).map(|a| ArmStats { left: a[0], pended: a[1], margin_min_ticks: a[2], below_4: a[3], below_8: a[4], below_16: a[5] });
        Ok(Stats { tasks, cs, calibration_cycles: words[3], nominal_mismatches: words[2], recent, entries, releases_recorded: written, arm })
    }

    /// The response-time table (Tasks with completed Jobs): `(task, jobs, max ms)`.
    pub fn responses(&self, tick_hz: u64) -> Vec<(usize, u32, f64)> {
        self.tasks.iter().enumerate().filter(|(_, t)| t.resp_count > 0).map(|(i, t)| (i, t.resp_count, t.resp_max_ticks as f64 * 1000.0 / tick_hz as f64)).collect()
    }

    /// The largest lag over every Task.
    pub fn max_cycles(&self) -> u32 {
        self.tasks.iter().map(|t| t.max_cycles).max().unwrap_or(0)
    }

    pub fn total(&self) -> u64 {
        self.tasks.iter().map(|t| t.count as u64).sum()
    }

    /// The record as a Markdown table (one row per Task with Releases).
    pub fn render(&self, cpu_hz: u64, tick_hz: u64) -> String {
        let mut s = format!(
            "| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |\n|---|---|---|---|---|\n"
        );
        for (t, st) in self.tasks.iter().enumerate() {
            if st.count == 0 {
                continue;
            }
            let lo = st.histogram.iter().position(|c| *c > 0).unwrap_or(0);
            let hi = st.histogram.iter().rposition(|c| *c > 0).unwrap_or(0);
            let hist: Vec<String> = (lo..=hi).map(|b| format!("2^{b}:{}", st.histogram[b])).collect();
            s.push_str(&format!(
                "| {t} | {} | {} / {:.1} | {:.0} | {} |\n",
                st.count,
                st.max_cycles,
                st.max_cycles as f64 * 1e6 / cpu_hz as f64,
                st.mean_cycles(),
                hist.join(" ")
            ));
        }
        s.push_str(&format!(
            "\nReleases recorded: {}; nominal instants not `O + k*T`: {}.\n",
            self.releases_recorded, self.nominal_mismatches
        ));
        if self.tasks.iter().any(|t| t.resp_count > 0) {
            s.push_str("\n| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |\n|---|---|---|---|---|---|\n");
            for (t, st) in self.tasks.iter().enumerate() {
                if st.resp_count == 0 && st.intake_count == 0 {
                    continue;
                }
                s.push_str(&format!(
                    "| {t} | {} | {:.3} | {} | {} | {:.0} |\n",
                    st.resp_count,
                    st.resp_max_ticks as f64 * 1000.0 / tick_hz as f64,
                    st.intake_count,
                    st.intake_max_cycles,
                    if st.intake_count == 0 { 0.0 } else { st.intake_sum_cycles as f64 / st.intake_count as f64 }
                ));
            }
        }
        if self.tasks.iter().any(|t| t.exec_count > 0) || !self.cs.is_empty() {
            s.push_str(&format!(
                "\nExecution from the Budget accounting (task 19.1; cycle-counter read cost {} cycles, R34.3):\n\n| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |\n|---|---|---|---|\n",
                self.calibration_cycles
            ));
            for (t, st) in self.tasks.iter().enumerate() {
                if st.exec_count > 0 {
                    let lo = st.exec_histogram.iter().position(|c| *c > 0).unwrap_or(0);
                    let hi = st.exec_histogram.iter().rposition(|c| *c > 0).unwrap_or(0);
                    let hist: Vec<String> = (lo..=hi).map(|b| format!("2^{b}:{}", st.exec_histogram[b])).collect();
                    s.push_str(&format!(
                        "| Task {t} entry | {} | {} / {:.3} (min {}, mean {:.0}) | {} above the Budget; {} |\n",
                        st.exec_count,
                        st.exec_max_cycles,
                        st.exec_max_cycles as f64 * 1000.0 / cpu_hz as f64,
                        st.exec_min_cycles,
                        st.exec_mean_cycles(),
                        st.exec_over_count,
                        hist.join(" ")
                    ));
                }
            }
            for c in &self.cs {
                s.push_str(&format!("| Task {} on Resource {} | {} | {} / {:.3} | |\n", c.task, c.resource, c.count, c.max_cycles, c.max_cycles as f64 * 1000.0 / cpu_hz as f64));
            }
            if self.entries.iter().any(|e| e.count > 0) {
                s.push_str("\nKernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):\n\n| Entry | Runs | Max (cycles / µs) | Mean (cycles) |\n|---|---|---|---|\n");
                for (k, e) in self.entries.iter().enumerate() {
                    if e.count > 0 {
                        s.push_str(&format!("| {} | {} | {} / {:.2} | {:.0} |\n", ENTRY_NAMES[k], e.count, e.max_cycles, e.max_cycles as f64 * 1_000_000.0 / cpu_hz as f64, e.mean_cycles()));
                    }
                }
                let interrupted: Vec<String> = self.tasks.iter().enumerate().filter(|(_, t)| t.interrupted > 0).map(|(t, st)| format!("Task {t}: {}", st.interrupted)).collect();
                if !interrupted.is_empty() {
                    s.push_str(&format!("\nEntries that interrupted an executing Job: {}\n", interrupted.join(", ")));
                }
                let longest: Vec<String> = self.tasks.iter().enumerate().filter(|(_, t)| t.exec_count > 0).map(|(t, st)| format!("Task {t}: {}", st.exec_max_interruptions())).collect();
                if !longest.is_empty() {
                    s.push_str(&format!("\nEntries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): {}\n", longest.join("; ")));
                }
            }
        }
        if !self.recent.is_empty() {
            s.push_str("\nThe last recorded Releases (Task, nominal instant, lag):\n\n");
            for r in self.recent.iter().rev().take(12).collect::<Vec<_>>().into_iter().rev() {
                s.push_str(&format!("- Task {} at {:.3} ms, {} cycles\n", r.task, r.due as f64 * 1000.0 / tick_hz as f64, r.lag_cycles));
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_the_record() {
        let n = 2;
        let mut w = vec![0u32; HEADER + n * PER_TASK + n * RES * 3 + 4 * ENTRY_KINDS + 1 + 12];
        w[0] = MAGIC;
        w[1] = n as u32;
        w[2] = 1;
        let b = HEADER + PER_TASK;
        w[b] = 3;
        w[b + 1] = 3000;
        w[b + 2] = 7500;
        w[b + 4 + 12] = 3;
        w[b + 20] = 3;
        w[b + 21] = 160_000;
        w[b + 22] = 2;
        w[b + 23] = 900;
        w[b + 24] = 1500;
        w[b + 26] = 3;
        w[b + 27] = 20_000;
        w[b + 28] = 1;
        w[b + 29 + 15] = 3;
        // Δ_wake: the last two words of the Task's record.
        w[b + 58] = 4;
        w[b + 59] = 310;
        w[3] = 2;
        let cs = HEADER + n * PER_TASK + (1 * RES + 2) * 2;
        w[cs] = 5;
        w[cs + 1] = 16_000;
        let ring = HEADER + n * PER_TASK + n * RES * 3 + 4 * ENTRY_KINDS;
        w[ring] = 4; // four written into three slots: entries 1, 2, 3 remain
        for k in 0..4u32 {
            let s = ring + 1 + 4 * (k as usize % 3);
            w[s] = 1;
            w[s + 1] = 160_000 * (k + 1);
            w[s + 3] = 2500 + k;
        }
        let st = Stats::decode(&w).unwrap();
        assert_eq!(st.tasks[1].count, 3);
        assert_eq!(st.tasks[1].max_cycles, 3000);
        assert_eq!(st.tasks[1].mean_cycles(), 2500.0);
        assert_eq!(st.nominal_mismatches, 1);
        assert_eq!(st.max_cycles(), 3000);
        assert_eq!(st.recent.len(), 3);
        assert_eq!(st.recent[0].due, 320_000);
        assert_eq!(st.recent[2].lag_cycles, 2503);
        assert!(st.render(64_000_000, 16_000_000).contains("| 1 | 3 | 3000 / 46.9 | 2500 |"));
        assert_eq!(st.tasks[1].resp_max_ticks, 160_000);
        assert_eq!(st.responses(16_000_000), vec![(1, 3, 10.0)]);
        assert!(st.render(64_000_000, 16_000_000).contains("| 1 | 3 | 10.000 | 2 | 900 | 750 |"));
        assert_eq!((st.tasks[1].exec_count, st.tasks[1].exec_max_cycles, st.calibration_cycles), (3, 20_000, 2));
        assert_eq!(st.cs, vec![CsStats { task: 1, resource: 2, count: 5, max_cycles: 16_000 }]);
        assert_eq!((st.tasks[1].exec_over_count, st.tasks[1].exec_histogram[15]), (1, 3));
        assert!(st.render(64_000_000, 16_000_000).contains("| Task 1 entry | 3 | 20000 / 0.312 (min 0, mean 0) | 1 above the Budget; 2^15:3 |"), "{}", st.render(64_000_000, 16_000_000));
        assert!(st.render(64_000_000, 16_000_000).contains("| Task 1 on Resource 2 | 5 | 16000 / 0.250 |"));
        assert!(Stats::decode(&[0, 0, 0, 0]).is_err());
        // The record's last two words per Task (Table 13-1's Δ_wake).
        assert_eq!((st.tasks[1].wake_count, st.tasks[1].wake_max_ticks), (4, 310));
        assert_eq!((st.tasks[0].wake_count, st.tasks[0].wake_max_ticks), (0, 0));
    }

    /// The compare-arm record sits after a full ring; a record that ends
    /// with the ring (a build before 2026-11-18) has none.
    #[test]
    fn decodes_the_compare_arm_record_after_a_full_ring() {
        let n = 1;
        let ring = HEADER + n * PER_TASK + n * RES * 3 + 4 * ENTRY_KINDS;
        let mut w = vec![0u32; ring + 1 + 4 * RING];
        w[0] = MAGIC;
        w[1] = n as u32;
        assert_eq!(Stats::decode(&w).unwrap().arm, None);
        w.extend_from_slice(&[1000, 7, 5, 0, 12, 40, 0, 0]);
        let arm = Stats::decode(&w).unwrap().arm.unwrap();
        assert_eq!(arm, ArmStats { left: 1000, pended: 7, margin_min_ticks: 5, below_4: 0, below_8: 12, below_16: 40 });
        assert!(arm.summary().contains("the closest 5 ticks"));
    }
}
