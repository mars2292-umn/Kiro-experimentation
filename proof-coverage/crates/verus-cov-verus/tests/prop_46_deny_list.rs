// Feature: verus-cov, Property 46: Unsupported-argument deny-list membership
//
// For all Verus_Arguments, the preflight rejects the run with
// Unsupported_Configuration exactly when at least one argument is on the
// documented unsupported list.
// Validates: Requirements 20.2
//
// The command lines are built from segments whose findings are known by
// construction: every spelling of every deny-list entry (`--opt`,
// `--opt=v`, `--opt v`; `-V key`, `-Vkey`, comma lists, `key=value`;
// `--smt-option NAME=V` and `--smt-option=NAME=V` with the seed name in
// any case and with `-` for `_`), allowed arguments including near misses
// of denied ones, non-UTF-8 tokens, and a tail after a bare `--` where
// nothing is denied. The oracle reads only the entries of
// `pinned::DENY_LIST`; it shares no code with `unsupported_args.rs`, whose
// `find_denied_arguments` and the preflight entry point are under test.

use proptest::prelude::*;
use std::ffi::OsString;
use verus_cov_verus::pinned::{DENY_LIST, DeniedArgument, DeniedForm};
use verus_cov_verus::preflight::{PreflightFailure, ToolEnv, preflight};
use verus_cov_verus::unsupported_args::find_denied_arguments;

/// One expected finding: position, deny-list entry, text.
type Expected = (usize, DeniedForm, String);

fn long_options() -> Vec<&'static str> {
    forms()
        .filter_map(|f| match f {
            DeniedForm::LongOption(n) => Some(n),
            _ => None,
        })
        .collect()
}

fn extended_keys() -> Vec<&'static str> {
    forms()
        .filter_map(|f| match f {
            DeniedForm::Extended(k) => Some(k),
            _ => None,
        })
        .collect()
}

fn forms() -> impl Iterator<Item = DeniedForm> {
    DENY_LIST.iter().map(|e| e.form)
}

fn entry_index(form: DeniedForm) -> usize {
    DENY_LIST.iter().position(|e| e.form == form).unwrap()
}

/// Extended keys Verus has that are not denied, and values of allowed
/// options (some spelled like denied keys).
const ALLOWED_EXTENDED: &[&str] = &["spinoff-all", "debugger", "no-auto-recommends-check", "x"];
const VALUES: &[&str] = &[
    "d",
    "src/lib.rs",
    "out dir",
    "10",
    "debug",
    "cvc5",
    "-",
    "=",
    "",
];
/// Allowed tokens, many of them near misses of denied spellings.
const NEAR_MISSES: &[&str] = &[
    "src/lib.rs",
    "--log-dirs",
    "--profiles",
    "--profile-alls",
    "--no-lifetimes",
    "--LOG-DIR",
    "--error-formats=json",
    "-Vdebugger",
    "-Vspinoff-all,debugger",
    "-vdebug",
    "--smt-optionx=random_seed=1",
    "--smt-option=random_seedx=1",
    "--smt-option=seed_random=1",
    "--smt-option=smt.arith.nl=false",
    "--rlimit",
    "--crate-type=lib",
    "debug",
    "cvc5",
    "random_seed=1",
];

/// A part of a command line: its tokens and the findings expected for
/// them, positions relative to the segment.
#[derive(Debug, Clone)]
struct Segment {
    tokens: Vec<OsString>,
    expected: Vec<(usize, DeniedForm, String)>,
}

fn seg(tokens: Vec<String>, expected: Vec<(usize, DeniedForm, String)>) -> Segment {
    Segment {
        tokens: tokens.into_iter().map(OsString::from).collect(),
        expected,
    }
}

fn denied_long() -> impl Strategy<Value = Segment> {
    (
        prop::sample::select(long_options()),
        0u8..3,
        prop::sample::select(VALUES),
    )
        .prop_map(|(name, spelling, value)| {
            let form = DeniedForm::LongOption(name);
            match spelling {
                0 => seg(vec![name.into()], vec![(0, form, name.into())]),
                1 => {
                    let t = format!("{name}={value}");
                    seg(vec![t.clone()], vec![(0, form, t)])
                }
                // A separate value token, which is not itself an option.
                _ => seg(
                    vec![name.into(), format!("v{value}")],
                    vec![(0, form, name.into())],
                ),
            }
        })
}

/// One item of a `-V` value: a key with an optional `=setting`.
fn extended_item(denied: bool) -> impl Strategy<Value = (Option<&'static str>, String)> {
    let keys = if denied {
        extended_keys()
    } else {
        ALLOWED_EXTENDED.to_vec()
    };
    (
        prop::sample::select(keys),
        prop::option::of(prop::sample::select(VALUES)),
    )
        .prop_map(move |(key, setting)| {
            let text = match setting {
                Some(s) => format!("{key}={s}"),
                None => key.to_owned(),
            };
            (denied.then_some(key), text)
        })
}

fn extended(denied: bool) -> impl Strategy<Value = Segment> {
    let items = (
        prop::collection::vec(extended_item(true), usize::from(denied)..3),
        prop::collection::vec(extended_item(false), usize::from(!denied)..3),
    )
        .prop_flat_map(|(d, a)| Just([d, a].concat()).prop_shuffle());
    (items, any::<bool>()).prop_map(|(items, attached)| {
        let value = items.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>();
        let value = value.join(",");
        let (tokens, text) = if attached {
            let t = format!("-V{value}");
            (vec![t.clone()], t)
        } else {
            (vec!["-V".to_owned(), value.clone()], format!("-V {value}"))
        };
        // One finding per denied key present, in deny-list order.
        let mut keys: Vec<&str> = items.iter().filter_map(|(k, _)| *k).collect();
        keys.sort_by_key(|k| entry_index(DeniedForm::Extended(k)));
        keys.dedup();
        let expected = keys
            .into_iter()
            .map(|k| (0, DeniedForm::Extended(k), text.clone()))
            .collect();
        seg(tokens, expected)
    })
}

/// An SMT option NAME: the seed name in any case, `-` for `_` at will,
/// after a prefix, when `denied`; otherwise a name that is not one.
fn smt_name(denied: bool) -> impl Strategy<Value = String> {
    let seed = "random_seed";
    (
        prop::sample::select(vec!["", "smt.", "sat.", "smt.arith."]),
        prop::collection::vec((any::<bool>(), any::<bool>()), seed.len()),
        prop::sample::select(vec![
            "random_seedx",
            "seed",
            "smt.arith.nl",
            "random",
            "seed_random",
        ]),
    )
        .prop_map(move |(prefix, flips, other)| {
            if !denied {
                return format!("{prefix}{other}");
            }
            let name: String = seed
                .chars()
                .zip(flips)
                .map(|(c, (upper, dash))| match c {
                    '_' if dash => '-',
                    c if upper => c.to_ascii_uppercase(),
                    c => c,
                })
                .collect();
            format!("{prefix}{name}")
        })
}

fn smt_option(denied: bool) -> impl Strategy<Value = Segment> {
    let form = DENY_LIST
        .iter()
        .map(|e| e.form)
        .find(|f| matches!(f, DeniedForm::SmtOption(_)))
        .unwrap();
    (
        smt_name(denied),
        prop::sample::select(VALUES),
        any::<bool>(),
    )
        .prop_map(move |(name, value, attached)| {
            let arg = format!("{name}={value}");
            let (tokens, text) = if attached {
                let t = format!("--smt-option={arg}");
                (vec![t.clone()], t)
            } else {
                (
                    vec!["--smt-option".to_owned(), arg.clone()],
                    format!("--smt-option {arg}"),
                )
            };
            let expected = if denied {
                vec![(0, form, text)]
            } else {
                vec![]
            };
            seg(tokens, expected)
        })
}

fn allowed() -> impl Strategy<Value = Segment> {
    let near = prop::sample::select(NEAR_MISSES).prop_map(|t| seg(vec![t.into()], vec![]));
    // An allowed option with a value spelled like a denied key.
    let valued = prop::sample::select(VALUES)
        .prop_map(|v| seg(vec!["--verify-function".into(), v.to_owned()], vec![]));
    // Random tokens: operands, and long options that are not on the list.
    let operand = "[a-zA-Z0-9_./=,]{1,12}".prop_map(|t| seg(vec![t], vec![]));
    let option = "--[a-z][a-z-]{0,14}(=[a-z0-9]{0,4})?"
        .prop_filter("not a denied option", |t| {
            let name = t.split('=').next().unwrap();
            name != "--smt-option" && !long_options().contains(&name)
        })
        .prop_map(|t| seg(vec![t], vec![]));
    let mut alternatives = vec![
        near.boxed(),
        valued.boxed(),
        operand.boxed(),
        option.boxed(),
        extended(false).boxed(),
        smt_option(false).boxed(),
    ];
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        alternatives.push(
            Just(Segment {
                tokens: vec![OsString::from_vec(b"--log-dir\xff".to_vec())],
                expected: vec![],
            })
            .boxed(),
        );
    }
    prop::strategy::Union::new(alternatives)
}

fn segment() -> impl Strategy<Value = Segment> {
    prop_oneof![
        3 => allowed(),
        1 => denied_long(),
        1 => extended(true),
        1 => smt_option(true),
    ]
}

/// A command line and its expected findings. After a bare `--` nothing is
/// denied; a `-V` or `--smt-option` right before it (or last) has no value.
fn command_line() -> impl Strategy<Value = (Vec<OsString>, Vec<Expected>)> {
    (
        prop::collection::vec(segment(), 0..6),
        prop::option::of((
            prop::sample::select(vec![None, Some("-V"), Some("--smt-option")]),
            prop::collection::vec(segment(), 0..4),
        )),
        prop::sample::select(vec![None, Some("-V"), Some("--smt-option")]),
    )
        .prop_map(|(head, tail, dangling_last)| {
            let mut tokens = Vec::new();
            let mut expected = Vec::new();
            for s in head {
                let base = tokens.len();
                expected.extend(s.expected.into_iter().map(|(p, f, t)| (base + p, f, t)));
                tokens.extend(s.tokens);
            }
            match tail {
                Some((dangling, rest)) => {
                    tokens.extend(dangling.map(OsString::from));
                    tokens.push("--".into());
                    for s in rest {
                        tokens.extend(s.tokens);
                    }
                }
                None => tokens.extend(dangling_last.map(OsString::from)),
            }
            (tokens, expected)
        })
}

fn found(args: &[OsString]) -> Vec<Expected> {
    find_denied_arguments(args)
        .into_iter()
        .map(|f| (f.position, f.entry.form, f.text))
        .collect()
}

/// A tool environment in which no Verus can be found, so a preflight that
/// passes the argument check fails at detection without running anything.
fn no_tools() -> ToolEnv {
    ToolEnv {
        path: Some(OsString::from("/nonexistent/verus-cov-prop-46")),
        z3_path: None,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn denied_arguments_are_found_exactly((args, expected) in command_line()) {
        prop_assert_eq!(found(&args), expected, "{:?}", args);
    }

    #[test]
    fn the_preflight_rejects_exactly_when_an_argument_is_denied(
        (args, expected) in command_line()
    ) {
        match preflight(&args, &no_tools()) {
            Err(PreflightFailure::UnsupportedArguments(f)) => {
                prop_assert!(!expected.is_empty(), "rejected {:?}", args);
                // Every finding, each with its documented reason.
                prop_assert_eq!(f.len(), expected.len());
                for (got, (_, form, _)) in f.iter().zip(&expected) {
                    let entry: &DeniedArgument = got.entry;
                    prop_assert_eq!(entry.form, *form);
                    prop_assert!(!entry.reason.is_empty());
                    prop_assert!(got.to_string().ends_with(entry.reason));
                }
            }
            other => {
                prop_assert!(expected.is_empty(), "{:?} not rejected: {:?}", args, other.err());
                prop_assert!(
                    matches!(other, Err(PreflightFailure::Detection(_))),
                    "no tools, so detection fails next"
                );
            }
        }
    }
}

#[test]
fn every_entry_and_spelling_is_generated() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;
    let mut runner = TestRunner::deterministic();
    let mut seen = std::collections::BTreeSet::new();
    let mut rejected = 0;
    for _ in 0..2_000 {
        let (args, expected) = command_line().new_tree(&mut runner).unwrap().current();
        for (_, form, text) in &expected {
            seen.insert(format!("{form:?}"));
            let spelling = if text.contains(' ') {
                "separate"
            } else {
                "attached or alone"
            };
            seen.insert(format!("{spelling} {:?}", std::mem::discriminant(form)));
            if text.split(',').count() > 1 {
                seen.insert("comma list".into());
            }
        }
        if !expected.is_empty() {
            rejected += 1;
        }
        if args.iter().any(|a| a == "--") {
            seen.insert("double dash".into());
        }
    }
    for entry in DENY_LIST {
        assert!(
            seen.contains(&format!("{:?}", entry.form)),
            "{:?}",
            entry.form
        );
    }
    assert!(seen.contains("comma list"));
    assert!(seen.contains("double dash"));
    assert!(seen.iter().filter(|s| s.starts_with("separate")).count() >= 3);
    assert!(
        (200..1_800).contains(&rejected),
        "both outcomes: {rejected}"
    );
}
