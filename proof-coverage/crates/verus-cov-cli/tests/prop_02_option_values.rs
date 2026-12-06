// Feature: verus-cov, Property 2: Verus_Cov_Option value validation accepts exactly the documented sets
//
// For all option values, the validator accepts a value if and only if it is
// within the documented set for that option (Shrinking_Pass enabled/disabled,
// finite Cost_Multiplier > 0, positive Time_Budget duration, Solver_Seed
// integer in [0, 2147483647], non-empty report path).
// Validates: Requirements 1.11, 8.12, 9.5, 19.7
//
// The oracles below restate the documented sets of `args.rs` (a decimal
// number is digits, optionally `.` and digits; its nearest f64 must be finite
// and greater than 0; a duration is a decimal number and one of `s`, `m`,
// `h`) in code written apart from the parser.

use proptest::prelude::*;
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use verus_cov_cli::args::{OptionName, OptionValue, ProblemKind, parse_value, split_arguments};
use verus_cov_model::defaults::TimeBudgetSetting;
use verus_cov_testkit::gen_argv;

const SEED_MAX: u128 = 2_147_483_647;

fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())
}

/// The documented decimal number, as its f64 value.
fn oracle_decimal(s: &str) -> Option<f64> {
    let pieces: Vec<&str> = s.split('.').collect();
    if pieces.is_empty() || pieces.len() > 2 || !pieces.iter().all(|p| is_digits(p)) {
        return None;
    }
    let v: f64 = s.parse().ok()?;
    (v.is_finite() && v > 0.0).then_some(v)
}

fn oracle_duration(s: &str) -> Option<f64> {
    let mut chars = s.chars();
    let per_unit = match chars.next_back()? {
        's' => 1.0,
        'm' => 60.0,
        'h' => 3600.0,
        _ => return None,
    };
    let seconds = oracle_decimal(chars.as_str())? * per_unit;
    (seconds.is_finite() && seconds > 0.0).then_some(seconds)
}

fn oracle_seed(s: &str) -> Option<u32> {
    if !is_digits(s) {
        return None;
    }
    // Saturating, so any number of digits is handled.
    let v = s.bytes().fold(0u128, |acc, b| {
        (acc * 10 + u128::from(b - b'0')).min(SEED_MAX + 1)
    });
    (v <= SEED_MAX).then_some(v as u32)
}

/// A number of Jobs by the documented grammar: ASCII digits, 1 to 1024.
fn oracle_jobs(s: &str) -> Option<usize> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let v = s.bytes().fold(0u128, |acc, b| {
        (acc * 10 + u128::from(b - b'0')).min(1_000_000)
    });
    (1..=1024).contains(&v).then_some(v as usize)
}

/// The value the documented set gives `value` for `option`, or `None` if
/// `value` is outside it.
fn oracle(option: OptionName, value: &OsStr) -> Option<OptionValue> {
    if option == OptionName::Output {
        return (!value.is_empty()).then(|| OptionValue::Output(PathBuf::from(value)));
    }
    let s = value.to_str()?;
    match option {
        OptionName::Shrinking => match s {
            "enabled" => Some(OptionValue::Shrinking(true)),
            "disabled" => Some(OptionValue::Shrinking(false)),
            _ => None,
        },
        OptionName::CostMultiplier => oracle_decimal(s).map(OptionValue::CostMultiplier),
        OptionName::TimeBudget => oracle_duration(s).map(OptionValue::TimeBudget),
        OptionName::SolverSeed => oracle_seed(s).map(OptionValue::SolverSeed),
        OptionName::Jobs => oracle_jobs(s).map(OptionValue::Jobs),
        OptionName::Replaceable => match s {
            "enabled" => Some(OptionValue::Replaceable(true)),
            "disabled" => Some(OptionValue::Replaceable(false)),
            _ => None,
        },
        OptionName::Output => unreachable!(),
    }
}

/// Candidate values: near misses and members of every documented set.
fn value() -> BoxedStrategy<OsString> {
    let text = prop_oneof![
        // Short strings over the characters that matter to the grammars.
        3 => "[0-9.smhdeE+\\- ]{0,8}",
        // Members of the sets.
        2 => "[0-9]{1,6}(\\.[0-9]{1,6})?[smh]?",
        1 => prop::sample::select(vec![
            "enabled", "disabled", "Enabled", "enabled ", "on", "true", "",
            "0", "00", "0.0", "0s", "0.000h", "-1", "+1", "1e3", "1E3", "inf", "nan", "NaN",
            ".5", "5.", "1.2.3", "1,5", " 1", "1 ", "1s ", "1 s", "1ms", "1S",
            "2147483647", "2147483648", "002147483647", "1024", "1025", "01024", "4294967296", "18446744073709551616",
            "１", "٣",
        ])
        .prop_map(str::to_owned),
        // Overflow to infinity and underflow to 0.
        1 => "[1-9][0-9]{300,320}(\\.[0-9])?[smh]?",
        1 => "0\\.0{320,330}1[smh]?",
        // Leading zeros on seeds.
        1 => "0{1,6}[0-9]{1,10}",
        1 => gen_argv::text(),
    ]
    .prop_map(OsString::from);
    // Values that are not UTF-8 (Unix), accepted only as a report path.
    prop_oneof![10 => text, 1 => gen_argv::odd_bytes()].boxed()
}

fn option() -> impl Strategy<Value = OptionName> {
    prop::sample::select(OptionName::ALL.to_vec())
}

fn flag_with(option: OptionName, value: &OsStr) -> OsString {
    let mut t = OsString::from(option.flag());
    t.push("=");
    t.push(value);
    t
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    /// `parse_value` accepts exactly the documented set, with the documented
    /// value.
    #[test]
    fn validator_matches_the_documented_sets(o in option(), v in value()) {
        prop_assert_eq!(parse_value(o, &v), oracle(o, &v), "{:?} = {:?}", o, v);
    }

    /// The same holds through `split_arguments`: an accepted value is in
    /// effect; a rejected one is a Usage_Error that names the option and its
    /// accepted values (Requirements 1.4, 8.12, 19.7).
    #[test]
    fn split_arguments_accepts_and_reports_by_the_same_sets(
        o in option(),
        v in value(),
        verus in prop::collection::vec("[a-z./]{1,8}", 0..3),
    ) {
        let mut argv = vec![flag_with(o, &v)];
        argv.extend(verus.iter().map(OsString::from));
        match (split_arguments(&argv), oracle(o, &v)) {
            (Ok((opts, rest)), Some(expected)) => {
                let verus: Vec<OsString> = verus.iter().map(OsString::from).collect();
                prop_assert_eq!(rest, verus);
                match expected {
                    OptionValue::Shrinking(b) => prop_assert_eq!(opts.shrinking_enabled, b),
                    OptionValue::CostMultiplier(m) => prop_assert_eq!(opts.cost_multiplier, m),
                    OptionValue::TimeBudget(s) => prop_assert_eq!(
                        opts.time_budget,
                        TimeBudgetSetting::Seconds { seconds: s }
                    ),
                    OptionValue::SolverSeed(s) => prop_assert_eq!(opts.solver_seed, s),
                    OptionValue::Jobs(n) => prop_assert_eq!(opts.jobs, n),
                    OptionValue::Replaceable(b) => prop_assert_eq!(opts.replaceable, b),
                    OptionValue::Output(p) => prop_assert_eq!(opts.report_output_path, p),
                }
            }
            (Err(e), None) => {
                prop_assert_eq!(e.problems.len(), 1);
                let p = &e.problems[0];
                prop_assert_eq!(p.recognized, Some(o));
                prop_assert_eq!(&p.option, &o.flag());
                prop_assert!(matches!(p.kind, ProblemKind::InvalidValue(_)));
                let text = e.to_string();
                prop_assert!(text.contains(&o.flag()), "{}", text);
                prop_assert!(text.contains(o.accepted_values()), "{}", text);
            }
            (got, want) => prop_assert!(false, "{:?} = {:?}: got {:?}, documented {:?}", o, v, got, want),
        }
    }
}

/// Fixed cases at the edges of each set.
#[test]
fn boundary_values() {
    use OptionName::*;
    let accepts = |o, v: &str| parse_value(o, OsStr::new(v)).is_some();
    assert!(accepts(SolverSeed, "0"));
    assert!(accepts(SolverSeed, "2147483647"));
    assert!(!accepts(SolverSeed, "2147483648"));
    assert!(accepts(CostMultiplier, "0.0001"));
    assert!(!accepts(CostMultiplier, "0"));
    assert!(!accepts(CostMultiplier, &format!("1{}", "0".repeat(400))));
    assert!(accepts(TimeBudget, "0.5s"));
    assert!(!accepts(TimeBudget, "0h"));
    assert!(!accepts(TimeBudget, "5"));
    assert!(accepts(Output, " "));
    assert!(!accepts(Output, ""));
    assert!(!accepts(Shrinking, "ENABLED"));
    assert!(accepts(Jobs, "1"));
    assert!(accepts(Jobs, "1024"));
    assert!(accepts(Jobs, "0001"));
    assert!(!accepts(Jobs, "0"));
    assert!(!accepts(Jobs, "1025"));
    assert!(!accepts(Jobs, "00000"));
}
