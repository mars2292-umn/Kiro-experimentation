//! The one place for the Default_Settings and for the values of the open
//! Decisions Needed (task 1.2).
//!
//! Each item names the requirement or Decision Needed (D-n) it implements. The
//! decisions marked "adopted 2026-12-03" were settled by the user after the
//! integration spikes (`spikes/*/FINDINGS.md`); the others are the design's
//! defaults and can be changed here without touching any other module.

use crate::span::ColumnUnit;
use serde::{Deserialize, Serialize};
use std::time::Duration;

// ---------------------------------------------------------------------------
// Default_Settings (Requirement 1.3)
// ---------------------------------------------------------------------------

/// Whether the Shrinking_Pass runs when the option is absent (Requirement 9.6).
pub const SHRINKING_ENABLED: bool = true;

/// The Cost_Multiplier when the option is absent (Requirements 7.4, 8.4).
pub const COST_MULTIPLIER: f64 = 3.0;

/// The Solver_Seed when the option is absent (Requirement 19.2). A constant,
/// never derived from the time, the process or the machine. 0 is also the seed
/// of the Normal_Verus_Run, since Verus sets none (Spike 3).
pub const SOLVER_SEED: u32 = 0;

/// The largest accepted Solver_Seed (Requirements 1.11, 19.7). Z3 accepts any
/// 32-bit value, but seeds `s` and `s + 2^31` give identical runs, so the range
/// stops at 2^31 − 1 (Spike 3, adopted 2026-12-03).
pub const SOLVER_SEED_MAX: u32 = 2_147_483_647;

/// The largest accepted number of Jobs (Requirement 1.11).
pub const JOBS_MAX: usize = 1024;

/// The number of Jobs when the option is absent: the machine's available
/// parallelism, as Verus's own `--num-threads` default, and 1 when it cannot
/// be read. Results do not depend on it unless the Time_Budget runs out
/// (Spike 3), so it is not recorded in the Coverage_Report.
pub fn jobs() -> usize {
    std::thread::available_parallelism()
        .map_or(1, std::num::NonZero::get)
        .min(JOBS_MAX)
}

/// The report output path when the option is absent (Requirement 1.3).
pub const REPORT_OUTPUT_PATH: &str = "verus-cov-report.json";

// ---------------------------------------------------------------------------
// D-2: Time_Budget
// ---------------------------------------------------------------------------

/// The Time_Budget setting of a run, as the Coverage_Report records it
/// (Requirement 19.3). It is equal in two runs with the same options, unlike
/// the Time_Budget in effect, which is a Timing_Field (Requirement 19.8).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TimeBudgetSetting {
    /// A supplied duration, or an absolute Default_Settings value.
    Seconds { seconds: f64 },
    /// The D-2 default rule: `multiple` times the measured wall-clock time of
    /// the Verus invocation, capped at `cap_seconds`.
    DerivedFromVerusTime { multiple: f64, cap_seconds: f64 },
}

impl TimeBudgetSetting {
    /// The Time_Budget in effect, in seconds, given the measured wall-clock
    /// time of the Verus invocation.
    pub fn in_effect_seconds(self, verus_wall_seconds: f64) -> f64 {
        match self {
            TimeBudgetSetting::Seconds { seconds } => seconds,
            TimeBudgetSetting::DerivedFromVerusTime {
                multiple,
                cap_seconds,
            } => (multiple * verus_wall_seconds).min(cap_seconds),
        }
    }
}

/// The D-2 default Time_Budget: 10 times the Verus wall-clock time, capped at
/// 30 minutes (design, Design Decisions and Rationale). Until 2026-12-05 it
/// was 6 times and 15 minutes, which ran out on most of the real crates
/// measured: their Shrinking_Passes need 4 to 9 times the Verus time.
pub const TIME_BUDGET: TimeBudgetSetting = TimeBudgetSetting::DerivedFromVerusTime {
    multiple: 10.0,
    cap_seconds: 1800.0,
};

/// The duration syntax of the Time_Budget option (D-2): a positive number
/// followed by one of these unit suffixes, with the number of seconds per unit.
/// The parser is `verus-cov-cli::args` (task 23.1).
pub const DURATION_UNITS: [(char, f64); 3] = [('s', 1.0), ('m', 60.0), ('h', 3600.0)];

/// The longest time between Time_Budget exhaustion and the end of every
/// running Shrink_Check (Requirement 9.2, D-2).
pub const TIME_BUDGET_STOP_LATENCY: Duration = Duration::from_secs(1);

// ---------------------------------------------------------------------------
// D-3: obligation processing order
// ---------------------------------------------------------------------------

/// How the Core_Analyzer orders Proof_Obligations, which matters when the
/// Time_Budget runs out (D-3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObligationOrder {
    /// One after another, in ascending Proof_Obligation identifier order.
    SequentialAscendingId,
}

/// The D-3 default.
pub const OBLIGATION_ORDER: ObligationOrder = ObligationOrder::SequentialAscendingId;

// ---------------------------------------------------------------------------
// D-5, D-17: spans
// ---------------------------------------------------------------------------

/// The column unit of every Source_Span (Requirement 17.3). Adopted
/// 2026-12-03 (D-5): Unicode scalar values, the unit rustc and Verus report,
/// so Verus spans need no conversion (Spike 7).
pub const COLUMN_UNIT: ColumnUnit = ColumnUnit::UnicodeScalarValues;

/// How the Target_Crate_Root is found (D-17, still a placeholder).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetCrateRootRule {
    /// The directory that contains the crate root file.
    CrateRootFileDirectory,
}

/// The D-17 Target_Crate_Root placeholder.
pub const TARGET_CRATE_ROOT_RULE: TargetCrateRootRule = TargetCrateRootRule::CrateRootFileDirectory;

// ---------------------------------------------------------------------------
// D-9: argument separation and locating Verus
// ---------------------------------------------------------------------------

/// Tokens before [`ARGUMENT_SEPARATOR`] that start with this prefix are
/// Verus_Cov_Options; every other token is a Verus_Argument (Requirement 1.2).
pub const RESERVED_OPTION_PREFIX: &str = "--verus-cov-";

/// A Verus_Cov_Option takes its value in the `--verus-cov-<name>=<value>` form.
pub const OPTION_VALUE_SEPARATOR: char = '=';

/// Every token after the first occurrence of this token is a Verus_Argument.
pub const ARGUMENT_SEPARATOR: &str = "--";

/// The Verus executable, looked up on the search path.
pub const VERUS_EXECUTABLE: &str = "verus";

// ---------------------------------------------------------------------------
// D-13, D-25: Resource_Limits
// ---------------------------------------------------------------------------

/// The Minimum_Resource_Limit, in Z3 rlimit units (D-13, adopted 2026-12-03).
/// Without it a Baseline_Cost of 0 would give a limit of 0, which Z3 reads as
/// "unlimited"; the floor also absorbs the session-history noise that Spike 2
/// measured at small baselines.
pub const MINIMUM_RESOURCE_LIMIT: u64 = 10_000;

/// The Maximum_Resource_Limit: the largest limit Z3 accepts. Z3's `rlimit`
/// option is a 32-bit unsigned number; a larger value is not refused but
/// taken modulo 2^32 (Z3 4.16.0), so `4294967297` stops a Check after one
/// unit. Every computed Resource_Limit is capped here.
pub const MAXIMUM_RESOURCE_LIMIT: u64 = u32::MAX as u64;

/// The additive headroom of the Initial_Check limit (D-25).
pub const INITIAL_CHECK_ADDED_HEADROOM: u64 = 100_000;

/// The multiplicative headroom of the Initial_Check limit (D-25).
pub const INITIAL_CHECK_HEADROOM_FACTOR: u64 = 2;

/// The Resource_Limit of an Initial_Check (Requirement 7.2, D-25 adopted
/// 2026-12-03): the larger of 2 × L and L + 100,000, where L is the limit the
/// Normal_Verus_Run applied to the query that checks the goal.
///
/// `None` in, or a limit of 0 (Z3's "unlimited"), gives `None`: the
/// Initial_Check runs without a Resource_Limit. The result is capped at
/// [`MAXIMUM_RESOURCE_LIMIT`].
pub fn initial_check_limit(normal_verus_run_limit: Option<u64>) -> Option<u64> {
    match normal_verus_run_limit {
        None | Some(0) => None,
        Some(l) => Some(
            l.saturating_mul(INITIAL_CHECK_HEADROOM_FACTOR)
                .max(l.saturating_add(INITIAL_CHECK_ADDED_HEADROOM))
                .min(MAXIMUM_RESOURCE_LIMIT),
        ),
    }
}

/// The Resource_Limit of a Confirmation_Check or Shrink_Check (glossary
/// Resource_Limit, D-13): the larger of [`MINIMUM_RESOURCE_LIMIT`] and the
/// Cost_Multiplier times the Baseline_Cost rounded up to the next integer.
///
/// The product is computed in `f64` and rounded up, so a reader of the
/// Coverage_Report can recompute every limit from the recorded Cost_Multiplier
/// and Baseline_Cost with ordinary double arithmetic. The result is never 0
/// and is capped at [`MAXIMUM_RESOURCE_LIMIT`].
///
/// `cost_multiplier` must be finite and greater than 0, which the CLI
/// guarantees (Requirement 1.11).
pub fn check_limit(cost_multiplier: f64, baseline_cost: u64) -> u64 {
    debug_assert!(cost_multiplier.is_finite() && cost_multiplier > 0.0);
    let product = (cost_multiplier * baseline_cost as f64).ceil();
    // `as` saturates for values at or above 2^64; the product is never NaN or
    // negative for a finite, positive multiplier.
    (product as u64).clamp(MINIMUM_RESOURCE_LIMIT, MAXIMUM_RESOURCE_LIMIT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_check_limit_follows_d25() {
        assert_eq!(initial_check_limit(None), None);
        assert_eq!(initial_check_limit(Some(0)), None);
        // Small limits: the additive term wins.
        assert_eq!(initial_check_limit(Some(300)), Some(100_300));
        assert_eq!(initial_check_limit(Some(100_000)), Some(200_000));
        // Large limits: doubling wins (Verus's default 30,000,000).
        assert_eq!(initial_check_limit(Some(30_000_000)), Some(60_000_000));
        // Capped at Z3's largest limit: Verus's own limit is a u32, so
        // doubling it can pass 2^32.
        assert_eq!(
            initial_check_limit(Some(3_000_000_000)),
            Some(MAXIMUM_RESOURCE_LIMIT)
        );
        assert_eq!(
            initial_check_limit(Some(u64::MAX)),
            Some(MAXIMUM_RESOURCE_LIMIT)
        );
        // Never below the Normal_Verus_Run limit, which is a u32.
        for l in [1, 7, 99_999, 100_001, 1 << 31, MAXIMUM_RESOURCE_LIMIT] {
            assert!(initial_check_limit(Some(l)).unwrap() >= l);
        }
    }

    #[test]
    fn check_limit_has_the_d13_floor() {
        assert_eq!(check_limit(3.0, 0), MINIMUM_RESOURCE_LIMIT);
        assert_eq!(check_limit(3.0, 2), MINIMUM_RESOURCE_LIMIT);
        assert_eq!(check_limit(3.0, 3_333), MINIMUM_RESOURCE_LIMIT);
        assert_eq!(check_limit(3.0, 3_334), 10_002);
        assert_eq!(check_limit(3.0, 469_723), 1_409_169);
        assert_eq!(check_limit(0.5, 1), MINIMUM_RESOURCE_LIMIT);
    }

    #[test]
    fn check_limit_rounds_up() {
        assert_eq!(check_limit(2.5, 10_001), 25_003); // 25,002.5
        assert_eq!(check_limit(1.0, 123_456), 123_456);
        assert_eq!(check_limit(0.1, 1_000_000), 100_000);
        assert_eq!(check_limit(1e300, 1), MAXIMUM_RESOURCE_LIMIT);
        // A product past 2^32 is capped, not wrapped by Z3.
        assert_eq!(check_limit(1_000.0, 4_300_000), MAXIMUM_RESOURCE_LIMIT);
        assert_eq!(
            check_limit(1.0, MAXIMUM_RESOURCE_LIMIT),
            MAXIMUM_RESOURCE_LIMIT
        );
    }

    #[test]
    fn time_budget_setting() {
        assert_eq!(TIME_BUDGET.in_effect_seconds(10.0), 100.0);
        assert_eq!(TIME_BUDGET.in_effect_seconds(1_000.0), 1_800.0);
        assert_eq!(
            TimeBudgetSetting::Seconds { seconds: 42.0 }.in_effect_seconds(1.0),
            42.0
        );
        let json = serde_json::to_string(&TIME_BUDGET).unwrap();
        assert_eq!(
            json,
            r#"{"kind":"derived_from_verus_time","multiple":10.0,"cap_seconds":1800.0}"#
        );
        assert_eq!(
            serde_json::from_str::<TimeBudgetSetting>(&json).unwrap(),
            TIME_BUDGET
        );
    }

    #[test]
    fn default_settings() {
        assert_eq!(SOLVER_SEED_MAX, (1u32 << 31) - 1);
        assert!(COST_MULTIPLIER.is_finite() && COST_MULTIPLIER > 0.0);
        assert!(REPORT_OUTPUT_PATH.ends_with(".json"));
        assert!(RESERVED_OPTION_PREFIX.starts_with(ARGUMENT_SEPARATOR));
    }
}
