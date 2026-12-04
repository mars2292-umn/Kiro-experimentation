//! G-argv: random command lines for the CLI's argument handling (design,
//! Testing Strategy; tasks 23.2, 23.3).
//!
//! Tokens include spaces, quotes, shell metacharacters, Verus-style flags,
//! tokens with the reserved Verus_Cov_Option prefix (valid and invalid names,
//! with and without values), the `--` separator, the empty string and, on
//! Unix, bytes that are not UTF-8. No token contains a NUL byte, which no
//! process argument can hold.
//!
//! The generators take the option names as a parameter, so this crate does
//! not depend on the CLI.

use proptest::prelude::*;
use std::ffi::OsString;
use verus_cov_model::defaults::{
    ARGUMENT_SEPARATOR, OPTION_VALUE_SEPARATOR, RESERVED_OPTION_PREFIX,
};

/// Characters a shell would treat specially, plus whitespace.
pub const SHELL_METACHARACTERS: &str = " \t\n'\"\\$`;|&<>()*?[]{}!#~=%^";

/// Verus-style arguments and near misses of the reserved prefix and the
/// separator.
pub const VERUS_LIKE_TOKENS: &[&str] = &[
    "src/lib.rs",
    "--crate-type=lib",
    "--rlimit",
    "50",
    "-V",
    "spinoff-all",
    "--verify-module",
    "my module",
    "--log-dir",
    "--",
    "---",
    "-- ",
    " --",
    "-",
    "",
    "--verus-cov",
    "--verus-co-seed=1",
    "-verus-cov-seed=1",
    "--VERUS-COV-seed=1",
    " --verus-cov-seed=1",
    "--verus-cov-",
    "--verus-cov-=",
    "--verus-cov-seed",
];

/// Free text made of letters, digits, shell metacharacters and a few
/// non-ASCII characters, without NUL.
pub fn text() -> impl Strategy<Value = String> {
    let alphabet: Vec<char> = "abcXYZ019.-_/é漢🦀"
        .chars()
        .chain(SHELL_METACHARACTERS.chars())
        .collect();
    prop::collection::vec(prop::sample::select(alphabet), 0..12)
        .prop_map(|cs| cs.into_iter().collect())
}

/// A token that is not UTF-8 (Unix only), without NUL.
#[cfg(unix)]
pub fn non_utf8() -> impl Strategy<Value = OsString> {
    use std::os::unix::ffi::OsStringExt;
    (
        prop::collection::vec(1u8..=0x7f, 0..6),
        prop::sample::select(vec![0x80u8, 0xbf, 0xc0, 0xfe, 0xff]),
        prop::collection::vec(1u8..=0xff, 0..6),
    )
        .prop_map(|(head, bad, tail)| {
            let mut bytes = head;
            bytes.push(bad);
            bytes.extend(tail);
            OsString::from_vec(bytes)
        })
}

/// A token that is not UTF-8 where the platform allows it; plain text
/// elsewhere.
pub fn odd_bytes() -> BoxedStrategy<OsString> {
    #[cfg(unix)]
    {
        non_utf8().boxed()
    }
    #[cfg(not(unix))]
    {
        text().prop_map(OsString::from).boxed()
    }
}

/// A token meant for Verus: realistic flags, free text, or odd bytes.
pub fn verus_token() -> BoxedStrategy<OsString> {
    prop_oneof![
        3 => prop::sample::select(VERUS_LIKE_TOKENS).prop_map(OsString::from),
        3 => text().prop_map(OsString::from),
        1 => odd_bytes(),
    ]
    .boxed()
}

/// A token with the reserved prefix: a known or unknown name, then nothing,
/// `=` and a value, or a value that is not UTF-8.
pub fn reserved_token(option_names: Vec<&'static str>) -> BoxedStrategy<OsString> {
    let name = prop_oneof![
        3 => prop::sample::select(option_names).prop_map(str::to_owned),
        1 => "[a-z-]{0,10}",
        1 => text(),
    ];
    let value = prop_oneof![
        Just(None),
        text().prop_map(|t| Some(OsString::from(t))),
        prop::sample::select(vec![
            "enabled", "disabled", "3", "2.5", "10s", "0", "out.json"
        ])
        .prop_map(|v| Some(OsString::from(v))),
        odd_bytes().prop_map(Some),
    ];
    (name, value)
        .prop_map(|(name, value)| {
            let mut token = OsString::from(format!("{RESERVED_OPTION_PREFIX}{name}"));
            if let Some(v) = value {
                token.push(OPTION_VALUE_SEPARATOR.to_string());
                token.push(v);
            }
            token
        })
        .boxed()
}

/// One token of any kind, the separator included.
pub fn token(option_names: Vec<&'static str>) -> BoxedStrategy<OsString> {
    prop_oneof![
        4 => verus_token(),
        3 => reserved_token(option_names),
        1 => Just(OsString::from(ARGUMENT_SEPARATOR)),
    ]
    .boxed()
}

/// A command line without the program name: up to 16 tokens of any kind.
pub fn argv(option_names: Vec<&'static str>) -> impl Strategy<Value = Vec<OsString>> {
    prop::collection::vec(token(option_names), 0..16)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;

    #[test]
    fn generated_tokens_have_no_nul_and_cover_the_kinds() {
        let mut runner = TestRunner::deterministic();
        let strategy = argv(vec!["seed", "output"]);
        let (mut separators, mut reserved, mut spaces) = (0, 0, 0);
        for _ in 0..300 {
            let argv = strategy.new_tree(&mut runner).unwrap().current();
            for t in &argv {
                let bytes = t.as_encoded_bytes();
                assert!(!bytes.contains(&0), "{t:?}");
                separators += usize::from(t == ARGUMENT_SEPARATOR);
                reserved += usize::from(bytes.starts_with(RESERVED_OPTION_PREFIX.as_bytes()));
                spaces += usize::from(bytes.contains(&b' '));
            }
        }
        assert!(separators > 0 && reserved > 0 && spaces > 0);
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_tokens_are_not_utf8() {
        let mut runner = TestRunner::deterministic();
        for _ in 0..100 {
            let t = non_utf8().new_tree(&mut runner).unwrap().current();
            assert!(t.to_str().is_none());
        }
    }
}
