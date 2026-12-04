//! Finding unsupported Verus arguments (task 22.2; Requirement 20.2).
//!
//! The deny-list itself, with each entry's documented reason, is
//! [`pinned::DENY_LIST`]. This module matches its spellings against the
//! Verus_Arguments the way Verus's option parser (`getopts`) reads them:
//!
//! - [`DeniedForm::LongOption`] `--name`: the token `--name` or `--name=VALUE`.
//! - [`DeniedForm::Extended`] `key`: the value of `-V`, given as the next
//!   token (`-V key`) or attached (`-Vkey`). A value may carry a setting
//!   (`key=value`) and may list several keys separated by commas; each key
//!   is compared.
//! - [`DeniedForm::SmtOption`] suffix: the `NAME` of `--smt-option NAME=VALUE`
//!   or `--smt-option=NAME=VALUE`.
//!
//! The scan stops at a bare `--`: Verus's parser reads no option after it.
//! Every other token is read as a possible option, even one that another
//! option would take as its value; that can only report more, never less.

use crate::pinned::{DENY_LIST, DeniedArgument, DeniedForm};
use std::ffi::OsString;
use std::fmt;

/// The option token that sets an SMT option.
const SMT_OPTION: &str = "--smt-option";

/// The short option that carries Verus's extended options.
const EXTENDED: &str = "-V";

/// One unsupported argument found in the Verus_Arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundDeniedArgument {
    /// The position, from 0, of the (first) token in the Verus_Arguments.
    pub position: usize,
    /// The argument as written: one token, or the option and its value
    /// joined by a space when they are separate tokens. Bytes that are not
    /// valid UTF-8 are shown as U+FFFD.
    pub text: String,
    /// The deny-list entry, with its documented reason.
    pub entry: &'static DeniedArgument,
}

impl fmt::Display for FoundDeniedArgument {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.text, self.entry.reason)
    }
}

/// Every unsupported argument in `verus_args`, in order of position (and of
/// the deny-list for one token that matches several entries).
pub fn find_denied_arguments(verus_args: &[OsString]) -> Vec<FoundDeniedArgument> {
    let tokens: Vec<String> = verus_args
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let mut found = Vec::new();
    for (position, token) in tokens.iter().enumerate() {
        if token == "--" {
            break;
        }
        let next = tokens.get(position + 1).filter(|n| *n != "--");
        for entry in DENY_LIST {
            if let Some(text) = match_form(entry.form, token, next) {
                found.push(FoundDeniedArgument {
                    position,
                    text,
                    entry,
                });
            }
        }
    }
    found
}

/// The argument text when `token` (with `next`, the following token, as a
/// possible separate value) is spelled by `form`.
fn match_form(form: DeniedForm, token: &str, next: Option<&String>) -> Option<String> {
    match form {
        DeniedForm::LongOption(name) => {
            let rest = token.strip_prefix(name)?;
            (rest.is_empty() || rest.starts_with('=')).then(|| token.to_owned())
        }
        DeniedForm::Extended(key) => {
            let (value, text) = option_value(token, next, EXTENDED, false)?;
            value
                .split(',')
                .any(|item| item.split('=').next() == Some(key))
                .then_some(text)
        }
        DeniedForm::SmtOption(_) => {
            let (value, text) = option_value(token, next, SMT_OPTION, true)?;
            let name = value.split('=').next().unwrap_or("");
            form.denies_smt_option(name).then_some(text)
        }
    }
}

/// The value of option `option` given at `token`, and the argument text: the
/// value attached (`-Vkey`, or `--opt=value` when `long`) or the next token.
fn option_value<'a>(
    token: &'a str,
    next: Option<&'a String>,
    option: &str,
    long: bool,
) -> Option<(&'a str, String)> {
    let rest = token.strip_prefix(option)?;
    if rest.is_empty() {
        let value = next?;
        return Some((value, format!("{token} {value}")));
    }
    let attached = if long { rest.strip_prefix('=')? } else { rest };
    Some((attached, token.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<OsString> {
        v.iter().map(OsString::from).collect()
    }

    fn found(v: &[&str]) -> Vec<(usize, String)> {
        find_denied_arguments(&args(v))
            .into_iter()
            .map(|f| (f.position, f.text))
            .collect()
    }

    #[test]
    fn long_options_alone_or_with_a_value() {
        assert_eq!(
            found(&["src/lib.rs", "--log-dir", "d", "--profile-all"]),
            [(1, "--log-dir".into()), (3, "--profile-all".into())]
        );
        assert_eq!(found(&["--log-dir=d"]), [(0, "--log-dir=d".into())]);
        assert_eq!(
            found(&["--error-format=human"]),
            [(0, "--error-format=human".into())]
        );
        // `--profile` must not match `--profile-all` as a prefix, and an
        // option sharing a prefix with a denied one is allowed.
        let f = find_denied_arguments(&args(&["--profile-all"]));
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].entry.form, DeniedForm::LongOption("--profile-all"));
        assert!(found(&["--log-dirs", "--no-lifetimes", "--profiles"]).is_empty());
    }

    #[test]
    fn extended_options_in_every_spelling() {
        assert_eq!(found(&["-V", "debug"]), [(0, "-V debug".into())]);
        assert_eq!(found(&["-Vdebug"]), [(0, "-Vdebug".into())]);
        assert_eq!(
            found(&["-V", "spinoff-all,cvc5"]),
            [(0, "-V spinoff-all,cvc5".into())]
        );
        assert_eq!(
            found(&["-Vno-solver-version-check=true"]),
            [(0, "-Vno-solver-version-check=true".into())]
        );
        assert!(found(&["-V", "spinoff-all", "-Vdebugger", "-V"]).is_empty());
        // `debug` as a value of another option is a separate token that is
        // not an option, so it is not reported.
        assert!(found(&["--verify-function", "debug"]).is_empty());
    }

    #[test]
    fn smt_options_with_a_random_seed_name() {
        assert_eq!(
            found(&["--smt-option", "smt.random_seed=4"]),
            [(0, "--smt-option smt.random_seed=4".into())]
        );
        assert_eq!(
            found(&["--smt-option=sat.Random-Seed=1"]),
            [(0, "--smt-option=sat.Random-Seed=1".into())]
        );
        assert!(found(&["--smt-option", "smt.arith.nl=false"]).is_empty());
        assert!(found(&["--smt-optionx=random_seed=1"]).is_empty());
    }

    #[test]
    fn nothing_after_a_bare_double_dash_is_an_option() {
        assert!(found(&["--", "--profile", "-V", "debug"]).is_empty());
        // The value of `-V` is never read across `--`.
        assert!(found(&["-V", "--", "debug"]).is_empty());
    }

    #[test]
    fn several_findings_keep_positions_and_reasons() {
        let f = find_denied_arguments(&args(&[
            "lib.rs",
            "--no-lifetime",
            "-V",
            "cvc5",
            "--no-external-by-default",
        ]));
        let got: Vec<(usize, &str)> = f.iter().map(|x| (x.position, x.text.as_str())).collect();
        assert_eq!(
            got,
            [
                (1, "--no-lifetime"),
                (2, "-V cvc5"),
                (4, "--no-external-by-default")
            ]
        );
        for x in &f {
            assert!(x.to_string().ends_with(x.entry.reason));
            assert!(x.to_string().starts_with(&x.text));
        }
    }

    #[test]
    fn every_deny_list_entry_is_found_in_its_spellings() {
        for entry in DENY_LIST {
            let spellings: Vec<Vec<String>> = match entry.form {
                DeniedForm::LongOption(n) => vec![vec![n.into()], vec![format!("{n}=x")]],
                DeniedForm::Extended(k) => {
                    vec![vec!["-V".into(), k.into()], vec![format!("-V{k}")]]
                }
                DeniedForm::SmtOption(s) => vec![
                    vec!["--smt-option".into(), format!("smt.{s}=1")],
                    vec![format!("--smt-option=smt.{s}=1")],
                ],
            };
            for sp in spellings {
                let os: Vec<OsString> = sp.iter().map(OsString::from).collect();
                let f = find_denied_arguments(&os);
                assert!(f.iter().any(|x| x.entry == entry), "{sp:?} not found");
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_tokens_are_matched_on_their_ascii_part() {
        use std::os::unix::ffi::OsStringExt;
        let mut v = b"--log-dir=".to_vec();
        v.push(0xff);
        let a = vec![OsString::from_vec(v), OsString::from_vec(vec![0xfe, 0x2d])];
        let f = find_denied_arguments(&a);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].position, 0);
        assert_eq!(f[0].text, "--log-dir=\u{fffd}");
    }
}
