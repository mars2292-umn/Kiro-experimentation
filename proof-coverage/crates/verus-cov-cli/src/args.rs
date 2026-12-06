//! Argument separation and Verus_Cov_Option validation (task 23.1;
//! Requirements 1.1 to 1.4, 1.11, 8.12, 9.5, 19.2, 19.7).
//!
//! # The assignment rule (D-9)
//!
//! The command line after the program name is read left to right:
//!
//! 1. The first token that is exactly `--` is consumed: it is not passed to
//!    Verus. Every token after it is a Verus_Argument, passed unchanged,
//!    including any later `--` and any token that looks like a Verus_Cov_Option.
//! 2. Before that token, a token whose bytes start with `--verus-cov-` is a
//!    Verus_Cov_Option, written `--verus-cov-<name>=<value>`.
//! 3. Every other token is a Verus_Argument.
//!
//! Verus_Arguments keep their bytes and their relative order. The rule does
//! not depend on which options the installed Verus accepts, and any text can
//! reach Verus by placing it after `--`.
//!
//! # The options
//!
//! | Option                                | Accepted values                          | Default           |
//! |---------------------------------------|------------------------------------------|-------------------|
//! | `--verus-cov-shrinking=<v>`           | `enabled` or `disabled`                  | `enabled`         |
//! | `--verus-cov-cost-multiplier=<n>`     | a decimal number greater than 0          | `3`               |
//! | `--verus-cov-time-budget=<d>`         | a decimal number greater than 0 and a unit `s`, `m` or `h` | 10 × the Verus time, at most 30 minutes |
//! | `--verus-cov-seed=<n>`                | an integer from 0 to 2147483647          | `0`               |
//! | `--verus-cov-jobs=<n>`                | an integer from 1 to 1024                | the number of CPUs |
//! | `--verus-cov-replaceable=<v>`         | `enabled` or `disabled`                  | `disabled`        |
//! | `--verus-cov-output=<path>`           | a non-empty path                         | `verus-cov-report.json` |
//!
//! A decimal number is one or more ASCII digits, optionally followed by `.`
//! and one or more ASCII digits (`3`, `0.5`, `2.50`); no sign, exponent,
//! `inf` or `nan`. Its value is the nearest `f64`, which must be finite and
//! greater than 0. A seed is one or more ASCII digits.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::path::PathBuf;
use verus_cov_model::defaults::{
    self, ARGUMENT_SEPARATOR, DURATION_UNITS, OPTION_VALUE_SEPARATOR, RESERVED_OPTION_PREFIX,
    TimeBudgetSetting,
};

/// A recognized Verus_Cov_Option.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OptionName {
    Shrinking,
    CostMultiplier,
    TimeBudget,
    SolverSeed,
    Jobs,
    Replaceable,
    Output,
}

impl OptionName {
    /// Every option, in the order the documentation lists them.
    pub const ALL: [OptionName; 7] = [
        OptionName::Shrinking,
        OptionName::CostMultiplier,
        OptionName::TimeBudget,
        OptionName::SolverSeed,
        OptionName::Jobs,
        OptionName::Replaceable,
        OptionName::Output,
    ];

    /// The name after the reserved prefix.
    pub const fn name(self) -> &'static str {
        match self {
            OptionName::Shrinking => "shrinking",
            OptionName::CostMultiplier => "cost-multiplier",
            OptionName::TimeBudget => "time-budget",
            OptionName::SolverSeed => "seed",
            OptionName::Jobs => "jobs",
            OptionName::Replaceable => "replaceable",
            OptionName::Output => "output",
        }
    }

    /// The option as written on the command line, without its value.
    pub fn flag(self) -> String {
        format!("{RESERVED_OPTION_PREFIX}{}", self.name())
    }

    /// The accepted values, as printed for a Usage_Error (Requirement 1.4).
    pub const fn accepted_values(self) -> &'static str {
        match self {
            OptionName::Shrinking => "enabled or disabled",
            OptionName::CostMultiplier => "a decimal number greater than 0, such as 3 or 2.5",
            OptionName::TimeBudget => {
                "a decimal number greater than 0 followed by s, m or h, such as 90s, 15m or 1.5h"
            }
            OptionName::SolverSeed => "an integer from 0 to 2147483647",
            OptionName::Jobs => "an integer from 1 to 1024",
            OptionName::Replaceable => "enabled or disabled",
            OptionName::Output => "a non-empty path",
        }
    }

    /// The option with this name (the text after the reserved prefix).
    pub fn from_name(name: &str) -> Option<OptionName> {
        OptionName::ALL.into_iter().find(|o| o.name() == name)
    }
}

/// A validated option value.
#[derive(Debug, Clone, PartialEq)]
pub enum OptionValue {
    Shrinking(bool),
    CostMultiplier(f64),
    /// Seconds.
    TimeBudget(f64),
    SolverSeed(u32),
    Jobs(usize),
    Replaceable(bool),
    Output(PathBuf),
}

/// The value of `option` given as `value`, or `None` if `value` is not one of
/// the accepted values (Requirement 1.11).
pub fn parse_value(option: OptionName, value: &OsStr) -> Option<OptionValue> {
    if option == OptionName::Output {
        return (!value.is_empty()).then(|| OptionValue::Output(PathBuf::from(value)));
    }
    let value = value.to_str()?;
    match option {
        OptionName::Shrinking => match value {
            "enabled" => Some(OptionValue::Shrinking(true)),
            "disabled" => Some(OptionValue::Shrinking(false)),
            _ => None,
        },
        OptionName::CostMultiplier => {
            parse_positive_decimal(value).map(OptionValue::CostMultiplier)
        }
        OptionName::TimeBudget => parse_duration(value).map(OptionValue::TimeBudget),
        OptionName::SolverSeed => parse_seed(value).map(OptionValue::SolverSeed),
        OptionName::Jobs => parse_jobs(value).map(OptionValue::Jobs),
        OptionName::Replaceable => match value {
            "enabled" => Some(OptionValue::Replaceable(true)),
            "disabled" => Some(OptionValue::Replaceable(false)),
            _ => None,
        },
        OptionName::Output => unreachable!("handled above"),
    }
}

/// A decimal number (see the module documentation) whose value is finite and
/// greater than 0.
pub fn parse_positive_decimal(s: &str) -> Option<f64> {
    let (int, frac) = match s.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (s, None),
    };
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    if !digits(int) || !frac.is_none_or(digits) {
        return None;
    }
    let v: f64 = s.parse().ok()?;
    (v.is_finite() && v > 0.0).then_some(v)
}

/// A Time_Budget duration, `<decimal number><unit>`, in seconds (D-2). The
/// number of seconds must be finite and greater than 0.
pub fn parse_duration(s: &str) -> Option<f64> {
    let unit = s.chars().next_back()?;
    let (_, per_unit) = DURATION_UNITS.iter().find(|(u, _)| *u == unit)?;
    let number = parse_positive_decimal(&s[..s.len() - unit.len_utf8()])?;
    let seconds = number * per_unit;
    (seconds.is_finite() && seconds > 0.0).then_some(seconds)
}

/// A Solver_Seed: one or more ASCII digits with a value from 0 to
/// [`defaults::SOLVER_SEED_MAX`].
pub fn parse_seed(s: &str) -> Option<u32> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // Leading zeros are allowed, so strip them before the range check.
    let trimmed = s.trim_start_matches('0');
    if trimmed.is_empty() {
        return Some(0);
    }
    let v: u32 = trimmed.parse().ok()?;
    (v <= defaults::SOLVER_SEED_MAX).then_some(v)
}

/// A number of Jobs: one or more ASCII digits with a value from 1 to
/// [`defaults::JOBS_MAX`].
pub fn parse_jobs(s: &str) -> Option<usize> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let trimmed = s.trim_start_matches('0');
    if trimmed.is_empty() || trimmed.len() > 4 {
        return None;
    }
    let v: usize = trimmed.parse().ok()?;
    (v <= defaults::JOBS_MAX).then_some(v)
}

/// The Verus_Cov_Options in effect for a run: supplied values, and the
/// Default_Settings for absent options (Requirement 1.3).
#[derive(Debug, Clone, PartialEq)]
pub struct VerusCovOptions {
    pub shrinking_enabled: bool,
    pub cost_multiplier: f64,
    /// The Time_Budget setting (Requirement 19.3): the supplied duration, or
    /// the D-2 default rule.
    pub time_budget: TimeBudgetSetting,
    pub solver_seed: u32,
    /// The number of Proof_Obligations checked at once.
    pub jobs: usize,
    /// Whether the Replacement_Pass runs (Requirement 28).
    pub replaceable: bool,
    pub report_output_path: PathBuf,
}

impl Default for VerusCovOptions {
    /// The Default_Settings.
    fn default() -> Self {
        Self {
            shrinking_enabled: defaults::SHRINKING_ENABLED,
            cost_multiplier: defaults::COST_MULTIPLIER,
            time_budget: defaults::TIME_BUDGET,
            solver_seed: defaults::SOLVER_SEED,
            jobs: defaults::jobs(),
            replaceable: false,
            report_output_path: PathBuf::from(defaults::REPORT_OUTPUT_PATH),
        }
    }
}

impl VerusCovOptions {
    fn set(&mut self, value: OptionValue) {
        match value {
            OptionValue::Shrinking(b) => self.shrinking_enabled = b,
            OptionValue::CostMultiplier(m) => self.cost_multiplier = m,
            OptionValue::TimeBudget(seconds) => {
                self.time_budget = TimeBudgetSetting::Seconds { seconds }
            }
            OptionValue::SolverSeed(s) => self.solver_seed = s,
            OptionValue::Jobs(n) => self.jobs = n,
            OptionValue::Replaceable(b) => self.replaceable = b,
            OptionValue::Output(p) => self.report_output_path = p,
        }
    }
}

/// The two sides of the assignment rule, before any value is checked.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Partition {
    /// The Verus_Cov_Option tokens, in order.
    pub options: Vec<OsString>,
    /// The Verus_Arguments, in order, with their bytes unchanged.
    pub verus_arguments: Vec<OsString>,
}

/// Apply the assignment rule (module documentation) to `argv`, which excludes
/// the program name.
pub fn partition_arguments(argv: &[OsString]) -> Partition {
    let mut p = Partition::default();
    let mut tokens = argv.iter();
    for token in tokens.by_ref() {
        if token == ARGUMENT_SEPARATOR {
            break;
        }
        if is_option_token(token) {
            p.options.push(token.clone());
        } else {
            p.verus_arguments.push(token.clone());
        }
    }
    p.verus_arguments.extend(tokens.cloned());
    p
}

/// Whether a token, appearing before the separator, is a Verus_Cov_Option.
pub fn is_option_token(token: &OsStr) -> bool {
    token
        .as_encoded_bytes()
        .starts_with(RESERVED_OPTION_PREFIX.as_bytes())
}

/// What is wrong with one Verus_Cov_Option token (Requirement 1.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProblemKind {
    /// The name after the reserved prefix is not a recognized option.
    Unrecognized,
    /// No `=<value>` part.
    MissingValue,
    /// The option was already given earlier on the command line.
    Duplicate,
    /// The value is not one of the accepted values. Holds the value as text
    /// (lossy if it was not UTF-8).
    InvalidValue(String),
}

/// One invalid Verus_Cov_Option.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionProblem {
    /// The option name as written, with the prefix and without the value
    /// (lossy if it was not UTF-8).
    pub option: String,
    /// Set when the option is recognized.
    pub recognized: Option<OptionName>,
    pub kind: ProblemKind,
}

/// Every invalid Verus_Cov_Option of one command line, in command-line order.
/// Printing it gives the Requirement 1.4 message: each option's name and,
/// for a recognized option, its accepted values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageError {
    pub problems: Vec<OptionProblem>,
}

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "invalid Verus_Cov options:")?;
        for p in &self.problems {
            let what = match &p.kind {
                ProblemKind::Unrecognized => "unrecognized option".to_string(),
                ProblemKind::MissingValue => format!(
                    "missing value; write {}{OPTION_VALUE_SEPARATOR}<value>",
                    p.option
                ),
                ProblemKind::Duplicate => "given more than once".to_string(),
                ProblemKind::InvalidValue(v) => format!("value {v:?} is not accepted"),
            };
            write!(f, "  {}: {what}", p.option)?;
            if let Some(o) = p.recognized {
                write!(f, "; accepted values: {}", o.accepted_values())?;
            }
            writeln!(f)?;
        }
        let names: Vec<String> = OptionName::ALL.iter().map(|o| o.flag()).collect();
        writeln!(f, "recognized options: {}", names.join(", "))?;
        write!(
            f,
            "to pass an argument that starts with {RESERVED_OPTION_PREFIX} to Verus, put it after {ARGUMENT_SEPARATOR}"
        )
    }
}

impl std::error::Error for UsageError {}

/// Separate `argv` (without the program name) into the Verus_Cov_Options in
/// effect and the Verus_Arguments, or report every invalid option
/// (Requirements 1.2 to 1.4).
pub fn split_arguments(argv: &[OsString]) -> Result<(VerusCovOptions, Vec<OsString>), UsageError> {
    let partition = partition_arguments(argv);
    let mut options = VerusCovOptions::default();
    let mut seen = Vec::new();
    let mut problems = Vec::new();
    for token in &partition.options {
        let (name, value) = split_option_token(token);
        let recognized = name.as_deref().and_then(OptionName::from_name);
        let option = match &name {
            Some(n) => format!("{RESERVED_OPTION_PREFIX}{n}"),
            None => lossy_name(token),
        };
        let mut problem = |kind| {
            problems.push(OptionProblem {
                option: option.clone(),
                recognized,
                kind,
            })
        };
        let Some(o) = recognized else {
            problem(ProblemKind::Unrecognized);
            continue;
        };
        if seen.contains(&o) {
            problem(ProblemKind::Duplicate);
            continue;
        }
        seen.push(o);
        let Some(value) = value else {
            problem(ProblemKind::MissingValue);
            continue;
        };
        match parse_value(o, &value) {
            Some(v) => options.set(v),
            None => problem(ProblemKind::InvalidValue(
                value.to_string_lossy().into_owned(),
            )),
        }
    }
    if problems.is_empty() {
        Ok((options, partition.verus_arguments))
    } else {
        Err(UsageError { problems })
    }
}

/// The name after the reserved prefix (`None` if it is not UTF-8) and the
/// value after the first `=` (`None` if there is no `=`).
fn split_option_token(token: &OsStr) -> (Option<String>, Option<OsString>) {
    let bytes = token.as_encoded_bytes();
    let rest = &bytes[RESERVED_OPTION_PREFIX.len()..];
    let eq = rest.iter().position(|&b| b == OPTION_VALUE_SEPARATOR as u8);
    let name_bytes = eq.map_or(rest, |i| &rest[..i]);
    let name = std::str::from_utf8(name_bytes).ok().map(str::to_owned);
    let value = eq.map(|_| value_after_separator(token));
    (name, value)
}

/// The part of `token` after its first `=`, with its bytes unchanged.
fn value_after_separator(token: &OsStr) -> OsString {
    if let Some(s) = token.to_str() {
        let (_, v) = s
            .split_once(OPTION_VALUE_SEPARATOR)
            .expect("caller found a separator");
        return OsString::from(v);
    }
    platform_value_after_separator(token)
}

#[cfg(unix)]
fn platform_value_after_separator(token: &OsStr) -> OsString {
    use std::os::unix::ffi::OsStrExt;
    let bytes = token.as_bytes();
    let i = bytes
        .iter()
        .position(|&b| b == OPTION_VALUE_SEPARATOR as u8)
        .expect("caller found a separator");
    OsStr::from_bytes(&bytes[i + 1..]).to_owned()
}

#[cfg(windows)]
fn platform_value_after_separator(token: &OsStr) -> OsString {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    let wide: Vec<u16> = token.encode_wide().collect();
    let i = wide
        .iter()
        .position(|&w| w == OPTION_VALUE_SEPARATOR as u16)
        .expect("caller found a separator");
    OsString::from_wide(&wide[i + 1..])
}

#[cfg(not(any(unix, windows)))]
fn platform_value_after_separator(token: &OsStr) -> OsString {
    // No byte-exact split is available; the value is then not accepted
    // unless it survives lossy conversion.
    let s = token.to_string_lossy();
    let (_, v) = s
        .split_once(OPTION_VALUE_SEPARATOR)
        .expect("caller found a separator");
    OsString::from(v)
}

fn lossy_name(token: &OsStr) -> String {
    let s = token.to_string_lossy();
    match s.split_once(OPTION_VALUE_SEPARATOR) {
        Some((n, _)) => n.to_owned(),
        None => s.into_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(tokens: &[&str]) -> Vec<OsString> {
        tokens.iter().map(OsString::from).collect()
    }

    fn ok(tokens: &[&str]) -> (VerusCovOptions, Vec<OsString>) {
        split_arguments(&argv(tokens)).unwrap()
    }

    fn problems(tokens: &[&str]) -> Vec<(String, ProblemKind)> {
        split_arguments(&argv(tokens))
            .unwrap_err()
            .problems
            .into_iter()
            .map(|p| (p.option, p.kind))
            .collect()
    }

    #[test]
    fn no_options_gives_the_default_settings() {
        let (o, v) = ok(&["src/lib.rs", "--crate-type=lib"]);
        assert_eq!(o, VerusCovOptions::default());
        assert_eq!(o.time_budget, defaults::TIME_BUDGET);
        assert_eq!(v, argv(&["src/lib.rs", "--crate-type=lib"]));
    }

    #[test]
    fn every_option_is_read() {
        let (o, v) = ok(&[
            "--verus-cov-shrinking=disabled",
            "a.rs",
            "--verus-cov-cost-multiplier=2.5",
            "--verus-cov-time-budget=1.5m",
            "--verus-cov-seed=0042",
            "--verus-cov-output=out dir/r.json",
            "--rlimit",
            "10",
        ]);
        assert!(!o.shrinking_enabled);
        assert_eq!(o.cost_multiplier, 2.5);
        assert_eq!(o.time_budget, TimeBudgetSetting::Seconds { seconds: 90.0 });
        assert_eq!(o.solver_seed, 42);
        assert_eq!(o.report_output_path, PathBuf::from("out dir/r.json"));
        assert_eq!(v, argv(&["a.rs", "--rlimit", "10"]));
    }

    #[test]
    fn separator_forces_everything_after_it_to_verus() {
        let (o, v) = ok(&[
            "--verus-cov-seed=7",
            "x",
            "--",
            "--verus-cov-seed=9",
            "--",
            "it's \"quoted\" $HOME; |",
        ]);
        assert_eq!(o.solver_seed, 7);
        assert_eq!(
            v,
            argv(&["x", "--verus-cov-seed=9", "--", "it's \"quoted\" $HOME; |"])
        );
        // An option value may contain '=' and the separator text.
        let (o, _) = ok(&["--verus-cov-output=a=b--"]);
        assert_eq!(o.report_output_path, PathBuf::from("a=b--"));
    }

    #[test]
    fn similar_tokens_are_verus_arguments() {
        let tokens = [
            "--verus-cov",
            "-verus-cov-seed=1",
            "--VERUS-COV-seed=1",
            "---",
            "x--verus-cov-seed=1",
        ];
        let (o, v) = ok(&tokens);
        assert_eq!(o, VerusCovOptions::default());
        assert_eq!(v, argv(&tokens));
    }

    #[test]
    fn every_problem_is_reported_in_order() {
        let got = problems(&[
            "--verus-cov-sed=1",
            "--verus-cov-seed",
            "--verus-cov-seed=3",
            "--verus-cov-cost-multiplier=0",
            "--verus-cov-shrinking=on",
            "--verus-cov-output=",
            "--verus-cov-",
        ]);
        assert_eq!(
            got,
            vec![
                ("--verus-cov-sed".into(), ProblemKind::Unrecognized),
                ("--verus-cov-seed".into(), ProblemKind::MissingValue),
                ("--verus-cov-seed".into(), ProblemKind::Duplicate),
                (
                    "--verus-cov-cost-multiplier".into(),
                    ProblemKind::InvalidValue("0".into())
                ),
                (
                    "--verus-cov-shrinking".into(),
                    ProblemKind::InvalidValue("on".into())
                ),
                (
                    "--verus-cov-output".into(),
                    ProblemKind::InvalidValue("".into())
                ),
                ("--verus-cov-".into(), ProblemKind::Unrecognized),
            ]
        );
    }

    #[test]
    fn a_valid_option_given_twice_is_a_duplicate() {
        assert_eq!(
            problems(&[
                "--verus-cov-shrinking=enabled",
                "--verus-cov-shrinking=enabled"
            ]),
            vec![("--verus-cov-shrinking".into(), ProblemKind::Duplicate)]
        );
    }

    #[test]
    fn message_names_each_option_and_its_accepted_values() {
        let err = split_arguments(&argv(&[
            "--verus-cov-seed=2147483648",
            "--verus-cov-nope=1",
        ]))
        .unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("--verus-cov-seed: value \"2147483648\" is not accepted"));
        assert!(msg.contains("an integer from 0 to 2147483647"));
        assert!(msg.contains("--verus-cov-nope: unrecognized option"));
        for o in OptionName::ALL {
            assert!(msg.contains(&o.flag()), "{o:?}");
        }
    }

    #[test]
    fn seed_range() {
        assert_eq!(parse_seed("0"), Some(0));
        assert_eq!(parse_seed("000"), Some(0));
        assert_eq!(parse_seed("2147483647"), Some(2_147_483_647));
        assert_eq!(parse_seed("002147483647"), Some(2_147_483_647));
        for bad in [
            "2147483648",
            "4294967295",
            "99999999999999999999",
            "-1",
            "+1",
            "1.0",
            "",
            " 1",
            "1e3",
        ] {
            assert_eq!(parse_seed(bad), None, "{bad}");
        }
        assert!(
            OptionName::SolverSeed
                .accepted_values()
                .contains(&defaults::SOLVER_SEED_MAX.to_string())
        );
    }

    #[test]
    fn decimal_numbers() {
        for (s, v) in [("3", 3.0), ("0.5", 0.5), ("2.50", 2.5), ("1000000", 1e6)] {
            assert_eq!(parse_positive_decimal(s), Some(v), "{s}");
        }
        let huge = "9".repeat(400);
        let tiny = format!("0.{}1", "0".repeat(400));
        for bad in [
            "0",
            "0.0",
            "-1",
            "+1",
            ".5",
            "5.",
            "1e3",
            "inf",
            "NaN",
            "",
            " 1",
            "1,5",
            "0x10",
            huge.as_str(),
            tiny.as_str(),
        ] {
            assert_eq!(parse_positive_decimal(bad), None, "{bad}");
        }
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration("90s"), Some(90.0));
        assert_eq!(parse_duration("15m"), Some(900.0));
        assert_eq!(parse_duration("1.5h"), Some(5400.0));
        assert_eq!(parse_duration("0.001s"), Some(0.001));
        let overflow = format!("{}h", "9".repeat(306));
        for bad in [
            "90",
            "s",
            "0s",
            "-1s",
            "1 s",
            "1S",
            "1d",
            "1ms",
            "inf s",
            "1e3s",
            "1.s",
            "",
            "é",
            overflow.as_str(),
        ] {
            assert_eq!(parse_duration(bad), None, "{bad}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_tokens_keep_their_bytes() {
        use std::os::unix::ffi::{OsStrExt, OsStringExt};
        let raw = OsString::from_vec(b"caf\xe9.rs".to_vec());
        let out = OsString::from_vec(b"--verus-cov-output=r\xff.json".to_vec());
        let bad_seed = OsString::from_vec(b"--verus-cov-seed=\xff".to_vec());
        let (o, v) = split_arguments(&[raw.clone(), out]).unwrap();
        assert_eq!(v, vec![raw.clone()]);
        assert_eq!(o.report_output_path.as_os_str().as_bytes(), b"r\xff.json");
        let err = split_arguments(&[bad_seed, raw]).unwrap_err();
        assert_eq!(err.problems.len(), 1);
        assert!(matches!(err.problems[0].kind, ProblemKind::InvalidValue(_)));
        assert_eq!(err.problems[0].option, "--verus-cov-seed");
    }
}
