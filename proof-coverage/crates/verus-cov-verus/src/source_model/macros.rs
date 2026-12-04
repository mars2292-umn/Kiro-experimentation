//! `macro_rules!` definitions and the expansions the walk can do without
//! rustc: an invocation that matches, token for token, a rule whose matcher
//! and transcriber hold no `$`.

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use std::collections::BTreeMap;

/// One rule of a `macro_rules!` definition.
#[derive(Debug, Clone)]
struct Rule {
    matcher: TokenStream,
    transcriber: TokenStream,
}

/// A `macro_rules!` definition the walk has seen.
#[derive(Debug, Clone)]
struct MacroDef {
    /// The file the definition's tokens come from, which is where the spans
    /// of an expansion point.
    file: String,
    /// `None` when the body is not a list of `(matcher) => {transcriber}`.
    rules: Option<Vec<Rule>>,
}

/// What an invocation of a crate-defined `macro_rules!` macro expands to.
#[derive(Debug, Clone)]
pub enum Expansion {
    /// The transcriber's tokens, whose spans lie in `file`.
    Tokens { tokens: TokenStream, file: String },
    /// The macro is defined in the crate, but the walk cannot expand this
    /// invocation.
    NotExpandable,
}

/// The `macro_rules!` macros defined so far, by name. A later definition
/// of a name shadows the earlier one, as textual scoping does.
#[derive(Debug, Clone, Default)]
pub struct MacroTable {
    defs: BTreeMap<String, MacroDef>,
}

impl MacroTable {
    /// Records `macro_rules! name { body }`, read from `file`.
    pub fn define(&mut self, name: &str, file: &str, body: &TokenStream) {
        self.defs.insert(
            name.to_owned(),
            MacroDef {
                file: file.to_owned(),
                rules: parse_rules(body),
            },
        );
    }

    /// The expansion of `name!(input)`, or `None` when `name` is not a
    /// crate-defined `macro_rules!` macro.
    pub fn expand(&self, name: &str, input: &TokenStream) -> Option<Expansion> {
        let def = self.defs.get(name)?;
        let Some(rules) = &def.rules else {
            return Some(Expansion::NotExpandable);
        };
        for rule in rules {
            // A rule with a metavariable might match; the walk cannot tell
            // which rule rustc picks, so it stops at the first such rule.
            if has_dollar(&rule.matcher) {
                return Some(Expansion::NotExpandable);
            }
            if tokens_eq(&rule.matcher, input) {
                return Some(if has_dollar(&rule.transcriber) {
                    Expansion::NotExpandable
                } else {
                    Expansion::Tokens {
                        tokens: rule.transcriber.clone(),
                        file: def.file.clone(),
                    }
                });
            }
        }
        Some(Expansion::NotExpandable)
    }
}

/// `(matcher) => {transcriber}` rules separated by `;`.
fn parse_rules(body: &TokenStream) -> Option<Vec<Rule>> {
    let toks: Vec<TokenTree> = body.clone().into_iter().collect();
    let mut rules = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        let (TokenTree::Group(m), TokenTree::Punct(eq), TokenTree::Punct(gt), TokenTree::Group(t)) = (
            &toks[i],
            toks.get(i + 1)?,
            toks.get(i + 2)?,
            toks.get(i + 3)?,
        ) else {
            return None;
        };
        if eq.as_char() != '=' || gt.as_char() != '>' {
            return None;
        }
        rules.push(Rule {
            matcher: m.stream(),
            transcriber: t.stream(),
        });
        i += 4;
        if let Some(TokenTree::Punct(p)) = toks.get(i)
            && p.as_char() == ';'
        {
            i += 1;
        }
    }
    Some(rules)
}

fn has_dollar(ts: &TokenStream) -> bool {
    ts.clone().into_iter().any(|t| match t {
        TokenTree::Punct(p) => p.as_char() == '$',
        TokenTree::Group(g) => has_dollar(&g.stream()),
        _ => false,
    })
}

/// Token-for-token equality, ignoring spans.
fn tokens_eq(a: &TokenStream, b: &TokenStream) -> bool {
    let (a, b): (Vec<TokenTree>, Vec<TokenTree>) = (
        a.clone().into_iter().collect(),
        b.clone().into_iter().collect(),
    );
    a.len() == b.len()
        && a.iter().zip(&b).all(|(x, y)| match (x, y) {
            (TokenTree::Group(x), TokenTree::Group(y)) => {
                same_delimiter(x.delimiter(), y.delimiter()) && tokens_eq(&x.stream(), &y.stream())
            }
            (TokenTree::Ident(x), TokenTree::Ident(y)) => x == y,
            (TokenTree::Punct(x), TokenTree::Punct(y)) => {
                x.as_char() == y.as_char() && x.spacing() == y.spacing()
            }
            (TokenTree::Literal(x), TokenTree::Literal(y)) => x.to_string() == y.to_string(),
            _ => false,
        })
}

fn same_delimiter(a: Delimiter, b: Delimiter) -> bool {
    a == b
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(s: &str) -> TokenStream {
        s.parse().unwrap()
    }

    #[test]
    fn dollar_free_rules_expand_and_others_do_not() {
        let mut t = MacroTable::default();
        t.define(
            "m",
            "/c/src/lib.rs",
            &ts("() => { a(); b(); }; (x) => { c(); }"),
        );
        let Some(Expansion::Tokens { tokens, file }) = t.expand("m", &ts("")) else {
            panic!("expected an expansion");
        };
        assert_eq!(tokens.to_string(), ts("a(); b();").to_string());
        assert_eq!(file, "/c/src/lib.rs");
        assert!(matches!(
            t.expand("m", &ts("x")),
            Some(Expansion::Tokens { .. })
        ));
        assert!(matches!(
            t.expand("m", &ts("y")),
            Some(Expansion::NotExpandable)
        ));
        assert!(t.expand("other", &ts("")).is_none());

        t.define(
            "v",
            "/c/src/lib.rs",
            &ts("($e:expr) => { $e }; () => { 1 }"),
        );
        assert!(matches!(
            t.expand("v", &ts("")),
            Some(Expansion::NotExpandable)
        ));
        t.define("d", "/c/src/lib.rs", &ts("() => { $crate::f() }"));
        assert!(matches!(
            t.expand("d", &ts("")),
            Some(Expansion::NotExpandable)
        ));
        t.define("bad", "/c/src/lib.rs", &ts("garbage"));
        assert!(matches!(
            t.expand("bad", &ts("")),
            Some(Expansion::NotExpandable)
        ));
    }
}
