//! `#[cfg(...)]` evaluation for a Flight_Build: `test`, `kani`, `doc`,
//! `miri`, and `debug_assertions` are false; the Target is `arm`/`none`;
//! a feature may be enabled or not, and so may a predicate this module
//! does not know. `eval` answers whether the predicate can hold in some
//! Flight_Build, so the lint covers every feature-gated path, on either
//! side of the gate, which over-approximates any one build.
//!
//! Until 2026-11-29 a feature was taken as enabled, so `not(feature = ..)`
//! was false and the code under it (the path a build without the feature
//! takes, the flight path for a rig or QEMU feature) was not linted.

use proc_macro2::{Delimiter, TokenStream, TokenTree};

/// Whether a predicate can hold, and whether it can fail.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct May {
    hold: bool,
    fail: bool,
}

const TRUE: May = May { hold: true, fail: false };
const FALSE: May = May { hold: false, fail: true };
const EITHER: May = May { hold: true, fail: true };

fn known(b: bool) -> May {
    if b { TRUE } else { FALSE }
}

pub fn eval(tokens: &TokenStream) -> bool {
    let v: Vec<TokenTree> = tokens.clone().into_iter().collect();
    eval_list(&v).unwrap_or(EITHER).hold
}

fn eval_list(v: &[TokenTree]) -> Option<May> {
    let mut i = 0;
    let mut result = None;
    while i < v.len() {
        let TokenTree::Ident(id) = &v[i] else { i += 1; continue };
        let name = id.to_string();
        let value = match v.get(i + 1) {
            Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Parenthesis => {
                let inner: Vec<TokenTree> = g.stream().into_iter().collect();
                let parts = || split(&inner).iter().map(|p| eval_list(p).unwrap_or(EITHER)).collect::<Vec<May>>();
                match name.as_str() {
                    "not" => {
                        let x = eval_list(&inner).unwrap_or(EITHER);
                        May { hold: x.fail, fail: x.hold }
                    }
                    "all" => May { hold: parts().iter().all(|x| x.hold), fail: parts().iter().any(|x| x.fail) },
                    "any" => May { hold: parts().iter().any(|x| x.hold), fail: parts().iter().all(|x| x.fail) },
                    _ => EITHER,
                }
            }
            Some(TokenTree::Punct(p)) if p.as_char() == '=' => {
                let lit = v.get(i + 2).map(|t| t.to_string().trim_matches('"').to_string()).unwrap_or_default();
                match name.as_str() {
                    "feature" => EITHER,
                    "target_arch" => known(lit == "arm"),
                    "target_os" => known(lit == "none"),
                    "target_env" => known(lit.is_empty()),
                    "target_pointer_width" => known(lit == "32"),
                    "target_endian" => known(lit == "little"),
                    "target_has_atomic" => EITHER,
                    _ => EITHER,
                }
            }
            _ => {
                if matches!(name.as_str(), "test" | "kani" | "doc" | "doctest" | "miri" | "debug_assertions" | "verus_keep_ghost" | "verus_verify_core" | "verus_keep_ghost_body") {
                    FALSE
                } else {
                    EITHER
                }
            }
        };
        result = Some(value);
        break;
    }
    result
}

fn split(v: &[TokenTree]) -> Vec<Vec<TokenTree>> {
    let mut out = vec![Vec::new()];
    for t in v {
        match t {
            TokenTree::Punct(p) if p.as_char() == ',' => out.push(Vec::new()),
            other => out.last_mut().unwrap().push(other.clone()),
        }
    }
    out.retain(|x| !x.is_empty());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn e(s: &str) -> bool {
        eval(&s.parse().unwrap())
    }
    #[test]
    fn predicates() {
        assert!(!e("test"));
        assert!(!e("kani"));
        assert!(e("feature = \"trace\""));
        assert!(e("all(target_arch = \"arm\", target_os = \"none\")"));
        assert!(!e("not(all(target_arch = \"arm\", target_os = \"none\"))"));
        assert!(!e("any(kani, test, not(all(target_arch = \"arm\", target_os = \"none\")))"));
        // Either side of a feature gate is a path of some Flight_Build
        // (2026-11-29; `not(feature = ..)` was false before).
        assert!(e("not(feature = \"board-qemu-mps2\")"));
        assert!(e("all(not(feature = \"trace\"), target_arch = \"arm\")"));
        assert!(e("any(test, not(feature = \"trace\"))"));
        assert!(!e("all(not(feature = \"trace\"), test)"));
        assert!(!e("not(any(feature = \"trace\", target_arch = \"arm\"))"));
        assert!(e("not(all(feature = \"trace\", test))"));
        assert!(!e("not(not(test))"));
        assert!(e("some_unknown_predicate") && e("not(some_unknown_predicate)"));
    }
}
