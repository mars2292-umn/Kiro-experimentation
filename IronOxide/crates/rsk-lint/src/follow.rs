//! Code a file brings in from another file by a path the directory walk
//! does not see (the audit of 2026-12-20, H9): `include!("..")`, a
//! `#[path = ".."] mod m;`, and, in a file reached that way, a plain
//! `mod m;`. The file is scanned as tokens, so a use inside a macro's
//! body (`verus! { .. }`) is found as well. `include_str!` and
//! `include_bytes!` bring in data, not code, and are not looked at.

use proc_macro2::{Delimiter, TokenStream, TokenTree};

use crate::cfg;

/// One place where a file names another file as code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Brought {
    /// `include!`, `#[path]` or `mod`.
    pub how: &'static str,
    /// The path as written, relative to the file's directory; for a plain
    /// `mod m;` the module's name. `None`: the argument of `include!` is
    /// not one string literal.
    pub target: Option<String>,
    pub line: usize,
    /// Inside a braced group (an inline module, a function, a macro's
    /// body): the directory a `mod` is resolved from may not be the
    /// file's.
    pub nested: bool,
}

fn string_of(t: &TokenTree) -> Option<String> {
    let TokenTree::Literal(l) = t else { return None };
    match syn::parse_str::<syn::LitStr>(&l.to_string()) {
        Ok(s) => Some(s.value()),
        Err(_) => None,
    }
}

fn is_punct(t: Option<&TokenTree>, c: char) -> bool {
    matches!(t, Some(TokenTree::Punct(p)) if p.as_char() == c)
}

fn scan(tokens: TokenStream, nested: bool, plain_mods: bool, out: &mut Vec<Brought>) {
    let ts: Vec<TokenTree> = tokens.into_iter().collect();
    let mut k = 0;
    while k < ts.len() {
        // `include ! ( .. )`
        if let TokenTree::Ident(id) = &ts[k] {
            if id == "include" && is_punct(ts.get(k + 1), '!') {
                if let Some(TokenTree::Group(g)) = ts.get(k + 2) {
                    let inner: Vec<TokenTree> = g.stream().into_iter().collect();
                    let target = if inner.len() == 1 { string_of(&inner[0]) } else { None };
                    out.push(Brought { how: "include!", target, line: id.span().start().line, nested });
                    k += 3;
                    continue;
                }
            }
        }
        // A run of attributes, then `[pub [(..)]] mod m ;`
        let start = k;
        let mut path: Option<String> = None;
        let mut gated = false;
        while is_punct(ts.get(k), '#') {
            let Some(TokenTree::Group(g)) = ts.get(k + 1) else { break };
            if g.delimiter() != Delimiter::Bracket {
                break;
            }
            let a: Vec<TokenTree> = g.stream().into_iter().collect();
            if let (Some(TokenTree::Ident(n)), true, Some(v)) = (a.first(), is_punct(a.get(1), '='), a.get(2)) {
                if n == "path" && a.len() == 3 {
                    path = string_of(v);
                }
            }
            if let (Some(TokenTree::Ident(n)), Some(TokenTree::Group(c))) = (a.first(), a.get(1)) {
                if n == "cfg" && a.len() == 2 && !cfg::eval(&c.stream()) {
                    gated = true;
                }
            }
            k += 2;
        }
        let mut m = k;
        if matches!(ts.get(m), Some(TokenTree::Ident(id)) if id == "pub") {
            m += 1;
            if matches!(ts.get(m), Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Parenthesis) {
                m += 1;
            }
        }
        if let (Some(TokenTree::Ident(kw)), Some(TokenTree::Ident(name)), true) = (ts.get(m), ts.get(m + 1), is_punct(ts.get(m + 2), ';')) {
            if kw == "mod" {
                if !gated {
                    match path {
                        Some(p) => out.push(Brought { how: "#[path]", target: Some(p), line: kw.span().start().line, nested }),
                        None if plain_mods => out.push(Brought { how: "mod", target: Some(name.to_string()), line: kw.span().start().line, nested }),
                        None => {}
                    }
                }
                k = m + 3;
                continue;
            }
        }
        // Not a module declaration: go on after the attributes, into groups.
        if k == start {
            if let TokenTree::Group(g) = &ts[k] {
                scan(g.stream(), nested || g.delimiter() == Delimiter::Brace, plain_mods, out);
            }
            k += 1;
        } else {
            // The attributes' own groups hold no code; a gated item that
            // follows is skipped whole when it is one braced or `;` item.
            if gated {
                while k < ts.len() {
                    let end = match &ts[k] {
                        TokenTree::Group(g) => g.delimiter() == Delimiter::Brace,
                        TokenTree::Punct(p) => p.as_char() == ';',
                        _ => false,
                    };
                    k += 1;
                    if end {
                        break;
                    }
                }
            }
        }
    }
}

/// What `text` brings in. `plain_mods`: also its `mod m;` declarations
/// without a `#[path]` (for a file the directory walk did not give).
pub fn brought_in(text: &str, plain_mods: bool) -> Vec<Brought> {
    let mut out = Vec::new();
    if let Ok(ts) = text.parse::<TokenStream>() {
        scan(ts, false, plain_mods, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn got(text: &str, plain: bool) -> Vec<(&'static str, Option<String>, bool)> {
        brought_in(text, plain).into_iter().map(|b| (b.how, b.target, b.nested)).collect()
    }

    #[test]
    fn include_and_path_are_found_and_data_is_not() {
        let text = r#"
            include!("a.rs");
            const D: &str = include_str!("d.txt");
            static B: &[u8] = include_bytes!("b.bin");
            #[path = "elsewhere/m.rs"]
            pub(crate) mod m;
            mod plain;
            fn f() { include!(concat!(env!("OUT_DIR"), "/g.rs")); }
            verus! { fn g() { include!("v.rs") } }
            mod inline { #[path = "n.rs"] mod n; }
        "#;
        assert_eq!(
            got(text, false),
            vec![
                ("include!", Some("a.rs".into()), false),
                ("#[path]", Some("elsewhere/m.rs".into()), false),
                ("include!", None, true),
                ("include!", Some("v.rs".into()), true),
                ("#[path]", Some("n.rs".into()), true),
            ]
        );
        assert!(got(text, true).contains(&("mod", Some("plain".into()), false)));
    }

    #[test]
    fn what_the_flight_builds_cfg_excludes_is_not_followed() {
        let text = r#"
            #[cfg(test)]
            #[path = "t.rs"]
            mod t;
            #[cfg(test)]
            mod tests { include!("only_tests.rs"); }
            #[cfg(kani)]
            fn h() { include!("k.rs"); }
            #[cfg(feature = "x")]
            #[path = "x.rs"]
            mod x;
        "#;
        assert_eq!(got(text, true), vec![("#[path]", Some("x.rs".into()), false)]);
    }
}
