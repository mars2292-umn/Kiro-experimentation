//! Verus attributes and `#[cfg]` evaluation.

use super::paths::{compact, span_in, text_at};
use proc_macro2::{Delimiter, TokenStream, TokenTree};
use std::collections::BTreeSet;
use verus_cov_model::source::{AttributeOrigin, SourceAttribute};
use verus_syn as vs;
use vs::spanned::Spanned;

/// Where an attribute's text and span come from.
pub struct AttrSource<'a> {
    /// The file the attribute's tokens were read from.
    pub file: &'a str,
    /// That file's text, for the attribute as written.
    pub text: &'a str,
}

/// The single-segment attribute names Verus reads.
const SINGLE: &[&str] = &[
    "verus_spec",
    "verus_verify",
    "trigger",
    "via_fn",
    "auto",
    "all_triggers",
];

/// The normalized path of a Verus attribute with this path and arguments,
/// or `None` for an attribute Verus does not read. `#[verifier(x)]` (the
/// old form) normalizes to `verifier::x`, as the verus! macro does.
fn verus_path(segments: &[String], args: &TokenStream) -> Option<String> {
    match segments {
        [v] if v == "verifier" => {
            let name = args.clone().into_iter().find_map(|t| match t {
                TokenTree::Ident(i) => Some(i.to_string()),
                _ => None,
            })?;
            Some(format!("verifier::{name}"))
        }
        [v, ..] if v == "verifier" || v == "verus" => Some(segments.join("::")),
        [one] if SINGLE.contains(&one.as_str()) => Some(one.clone()),
        _ => None,
    }
}

fn segments(path: &vs::Path) -> Vec<String> {
    path.segments.iter().map(|s| s.ident.to_string()).collect()
}

fn meta_args(meta: &vs::Meta) -> TokenStream {
    match meta {
        vs::Meta::List(l) => l.tokens.clone(),
        _ => TokenStream::new(),
    }
}

/// The Verus attributes an attribute amounts to: itself, or for
/// `#[cfg_attr(pred, a, b)]` with a true predicate the Verus attributes
/// among `a, b`. The text is the attribute as written.
pub fn verus_attributes(
    attr: &vs::Attribute,
    origin: AttributeOrigin,
    src: &AttrSource<'_>,
    cfgs: &BTreeSet<String>,
) -> Vec<SourceAttribute> {
    let span = attr.span();
    let text = text_at(src.text, span)
        .unwrap_or_else(|| compact(&quote::ToTokens::to_token_stream(attr).to_string()));
    let make = |path: String| SourceAttribute {
        path,
        text: text.clone(),
        origin,
        span: span_in(src.file, span),
    };
    let segs = segments(attr.path());
    if segs == ["cfg_attr"] {
        let parts = split_commas(meta_args(&attr.meta));
        let Some((pred, rest)) = parts.split_first() else {
            return Vec::new();
        };
        if !eval_cfg(pred, cfgs) {
            return Vec::new();
        }
        return rest
            .iter()
            .filter_map(|m| vs::parse2::<vs::Meta>(m.clone()).ok())
            .filter_map(|m| verus_path(&segments(m.path()), &meta_args(&m)))
            .map(make)
            .collect();
    }
    verus_path(&segs, &meta_args(&attr.meta))
        .map(make)
        .into_iter()
        .collect()
}

/// Whether the item's `#[cfg]` attributes all hold.
pub fn cfg_enabled(attrs: &[vs::Attribute], cfgs: &BTreeSet<String>) -> bool {
    attrs
        .iter()
        .filter(|a| a.path().is_ident("cfg"))
        .all(|a| eval_cfg(&meta_args(&a.meta), cfgs))
}

/// The same for upstream `syn` attributes.
pub fn cfg_enabled_syn(attrs: &[syn::Attribute], cfgs: &BTreeSet<String>) -> bool {
    attrs
        .iter()
        .filter(|a| a.path().is_ident("cfg"))
        .all(|a| match &a.meta {
            syn::Meta::List(l) => eval_cfg(&l.tokens, cfgs),
            _ => false,
        })
}

/// Evaluates a cfg predicate. `verus_keep_ghost` holds, as Verus sets it.
pub fn eval_cfg(ts: &TokenStream, cfgs: &BTreeSet<String>) -> bool {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    match toks.as_slice() {
        [TokenTree::Ident(i), TokenTree::Group(g)] if g.delimiter() == Delimiter::Parenthesis => {
            let parts = split_commas(g.stream());
            match i.to_string().as_str() {
                "not" => parts.len() == 1 && !eval_cfg(&parts[0], cfgs),
                "all" => parts.iter().all(|p| eval_cfg(p, cfgs)),
                "any" => parts.iter().any(|p| eval_cfg(p, cfgs)),
                _ => false,
            }
        }
        [TokenTree::Ident(i)] => {
            let name = i.to_string();
            name == "verus_keep_ghost" || cfgs.contains(&name)
        }
        [
            TokenTree::Ident(i),
            TokenTree::Punct(p),
            TokenTree::Literal(l),
        ] if p.as_char() == '=' => cfgs.contains(&format!("{i}={l}")),
        _ => false,
    }
}

/// Splits a token stream at its top-level commas, dropping empty parts.
pub fn split_commas(ts: TokenStream) -> Vec<TokenStream> {
    let mut out = vec![TokenStream::new()];
    for t in ts {
        match &t {
            TokenTree::Punct(p) if p.as_char() == ',' => out.push(TokenStream::new()),
            _ => out.last_mut().expect("never empty").extend([t]),
        }
    }
    out.into_iter().filter(|t| !t.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attr(src: &str) -> vs::Attribute {
        let item: vs::ItemFn = vs::parse_str(&format!("{src} fn f() {{}}")).unwrap();
        item.attrs.into_iter().next().unwrap()
    }

    fn paths(src: &str, cfgs: &[&str]) -> Vec<String> {
        let cfgs = cfgs.iter().map(|s| s.to_string()).collect();
        let a = attr(src);
        let file = format!("{src} fn f() {{}}");
        verus_attributes(
            &a,
            AttributeOrigin::Function,
            &AttrSource {
                file: "/c/src/lib.rs",
                text: &file,
            },
            &cfgs,
        )
        .into_iter()
        .map(|a| a.path)
        .collect()
    }

    #[test]
    fn verus_attributes_are_normalized() {
        assert_eq!(
            paths("#[verifier::external_body]", &[]),
            ["verifier::external_body"]
        );
        assert_eq!(
            paths("#[verifier(external_body)]", &[]),
            ["verifier::external_body"]
        );
        assert_eq!(paths("#[verus::internal(spec)]", &[]), ["verus::internal"]);
        assert_eq!(paths("#[verus_verify(external)]", &[]), ["verus_verify"]);
        assert!(paths("#[inline]", &[]).is_empty());
        assert!(paths("#[doc = \"x\"]", &[]).is_empty());
    }

    #[test]
    fn cfg_attr_applies_when_its_predicate_holds() {
        assert_eq!(
            paths(
                "#[cfg_attr(verus_keep_ghost, verifier::external_body)]",
                &[]
            ),
            ["verifier::external_body"]
        );
        assert!(paths("#[cfg_attr(feature_x, verifier::external)]", &[]).is_empty());
        assert_eq!(
            paths("#[cfg_attr(feature_x, verifier::external)]", &["feature_x"]),
            ["verifier::external"]
        );
    }

    #[test]
    fn the_text_is_as_written() {
        let src = "#[verifier::rlimit(20)]";
        let a = attr(src);
        let file = format!("{src} fn f() {{}}");
        let got = verus_attributes(
            &a,
            AttributeOrigin::Function,
            &AttrSource {
                file: "/c/src/lib.rs",
                text: &file,
            },
            &BTreeSet::new(),
        );
        assert_eq!(got[0].text, "#[verifier::rlimit(20)]");
        assert_eq!(got[0].span.as_ref().unwrap().start_col(), 1);
    }

    #[test]
    fn cfg_predicates() {
        let cfgs: BTreeSet<String> = ["a".to_owned(), "f=\"x\"".to_owned()].into();
        let e = |s: &str| eval_cfg(&s.parse().unwrap(), &cfgs);
        assert!(e("a"));
        assert!(e("verus_keep_ghost"));
        assert!(!e("b"));
        assert!(e("not(b)"));
        assert!(e("all(a, verus_keep_ghost)"));
        assert!(e("any(b, a)"));
        assert!(e("f = \"x\""));
        assert!(!e("f = \"y\""));
    }
}
