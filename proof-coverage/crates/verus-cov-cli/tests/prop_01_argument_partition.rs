// Feature: verus-cov, Property 1: CLI argument pass-through is an order-preserving, byte-exact partition
//
// For all argument vectors, `split_arguments` routes each token to exactly
// one of Verus_Cov_Options or Verus_Arguments; the resulting Verus_Arguments
// are a byte-identical, order-preserving subsequence of the input with each
// Verus-routed token appearing exactly once, and no Verus_Cov_Option token
// appears among them; and after the documented separator/escape, any token
// (including a Verus_Cov_Option name) can be forced into the Verus_Arguments.
// Validates: Requirements 1.1, 1.2

use proptest::prelude::*;
use std::ffi::OsString;
use verus_cov_cli::args::{OptionName, VerusCovOptions, partition_arguments, split_arguments};
use verus_cov_model::defaults::{ARGUMENT_SEPARATOR, RESERVED_OPTION_PREFIX};
use verus_cov_testkit::gen_argv;

fn names() -> Vec<&'static str> {
    OptionName::ALL.iter().map(|o| o.name()).collect()
}

/// Where the D-9 rule sends one token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Route {
    Option,
    Verus,
    /// The first `--`, which goes nowhere.
    Consumed,
}

/// The D-9 rule, stated position by position: the first exact `--` is
/// consumed; before it, a token starting with the reserved prefix is an
/// option; every other token goes to Verus.
fn routes(argv: &[OsString]) -> Vec<Route> {
    let separator = argv.iter().position(|t| t == ARGUMENT_SEPARATOR);
    argv.iter()
        .enumerate()
        .map(|(i, t)| match separator {
            Some(s) if i == s => Route::Consumed,
            Some(s) if i > s => Route::Verus,
            _ if t
                .as_encoded_bytes()
                .starts_with(RESERVED_OPTION_PREFIX.as_bytes()) =>
            {
                Route::Option
            }
            _ => Route::Verus,
        })
        .collect()
}

fn routed(argv: &[OsString], to: Route) -> Vec<OsString> {
    argv.iter()
        .zip(routes(argv))
        .filter(|(_, r)| *r == to)
        .map(|(t, _)| t.clone())
        .collect()
}

/// One valid option token per distinct option, so a prefix of them splits
/// without a Usage_Error.
fn valid_options() -> impl Strategy<Value = Vec<OsString>> {
    let examples = [
        "--verus-cov-shrinking=disabled",
        "--verus-cov-cost-multiplier=2.5",
        "--verus-cov-time-budget=90s",
        "--verus-cov-seed=2147483647",
        "--verus-cov-output=out dir/report.json",
    ];
    prop::sample::subsequence(examples.to_vec(), 0..=examples.len())
        .prop_shuffle()
        .prop_map(|v| v.into_iter().map(OsString::from).collect())
}

/// Verus tokens with no `--` and no reserved prefix, which never become
/// options.
fn plain_verus_tokens() -> impl Strategy<Value = Vec<OsString>> {
    prop::collection::vec(
        gen_argv::verus_token().prop_filter("not a separator or option", |t| {
            t != ARGUMENT_SEPARATOR
                && !t
                    .as_encoded_bytes()
                    .starts_with(RESERVED_OPTION_PREFIX.as_bytes())
        }),
        0..5,
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// Every token goes to exactly one side, by the documented rule, with its
    /// bytes and relative order unchanged; only the first `--` is dropped.
    #[test]
    fn partition_follows_the_documented_rule(argv in gen_argv::argv(names())) {
        let p = partition_arguments(&argv);
        prop_assert_eq!(&p.options, &routed(&argv, Route::Option));
        prop_assert_eq!(&p.verus_arguments, &routed(&argv, Route::Verus));
        let consumed = routes(&argv).iter().filter(|r| **r == Route::Consumed).count();
        prop_assert!(consumed <= 1);
        prop_assert_eq!(p.options.len() + p.verus_arguments.len() + consumed, argv.len());
    }

    /// No token that the rule makes a Verus_Cov_Option reaches Verus: the
    /// Verus_Arguments before the separator never carry the reserved prefix.
    #[test]
    fn no_option_reaches_verus(argv in gen_argv::argv(names())) {
        let p = partition_arguments(&argv);
        let before_separator = argv
            .iter()
            .take_while(|t| *t != ARGUMENT_SEPARATOR)
            .filter(|t| !t.as_encoded_bytes().starts_with(RESERVED_OPTION_PREFIX.as_bytes()))
            .count();
        for t in &p.verus_arguments[..before_separator] {
            prop_assert!(!t.as_encoded_bytes().starts_with(RESERVED_OPTION_PREFIX.as_bytes()));
        }
        for t in &p.options {
            prop_assert!(t.as_encoded_bytes().starts_with(RESERVED_OPTION_PREFIX.as_bytes()));
        }
    }

    /// When the options are valid, `split_arguments` returns exactly the
    /// partition's Verus_Arguments; when they are not, it reports at least one
    /// problem and at most one per option token.
    #[test]
    fn split_returns_the_partitions_verus_arguments(argv in gen_argv::argv(names())) {
        let p = partition_arguments(&argv);
        match split_arguments(&argv) {
            Ok((_, verus)) => prop_assert_eq!(verus, p.verus_arguments),
            Err(e) => {
                prop_assert!(!e.problems.is_empty());
                prop_assert!(e.problems.len() <= p.options.len());
            }
        }
    }

    /// Any tokens placed after `--`, including option names, further `--`
    /// tokens and non-UTF-8 bytes, reach Verus unchanged and in order, after
    /// the Verus tokens that come before the separator.
    #[test]
    fn anything_after_the_separator_is_forced_to_verus(
        options in valid_options(),
        head in plain_verus_tokens(),
        tail in gen_argv::argv(names()),
        interleave in any::<prop::sample::Index>(),
    ) {
        // Put the plain Verus tokens at a random point among the options.
        let at = interleave.index(options.len() + 1);
        let mut argv: Vec<OsString> = options[..at].to_vec();
        argv.extend(head.iter().cloned());
        argv.extend(options[at..].iter().cloned());
        argv.push(OsString::from(ARGUMENT_SEPARATOR));
        argv.extend(tail.iter().cloned());

        let (_, verus) = split_arguments(&argv).expect("valid options");
        let mut expected = head;
        expected.extend(tail);
        prop_assert_eq!(verus, expected);
    }

    /// A Verus_Cov_Option name itself can always be passed to Verus.
    #[test]
    fn option_names_can_be_passed_to_verus(
        token in gen_argv::reserved_token(names()),
    ) {
        let argv = vec![OsString::from(ARGUMENT_SEPARATOR), token.clone()];
        let (options, verus) = split_arguments(&argv).expect("no options before --");
        prop_assert_eq!(verus, vec![token]);
        prop_assert_eq!(options, VerusCovOptions::default());
    }
}
