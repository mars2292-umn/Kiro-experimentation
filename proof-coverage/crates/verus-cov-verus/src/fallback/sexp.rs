//! SMT-LIB text as the fallback driver reads it: top-level commands and
//! comments, terms with byte ranges, and a normal form for comparing terms.
//!
//! Quoted symbols (`|...|`) and strings (`"..."`, with `""` as an escaped
//! quote) are single atoms; a `;` outside them starts a comment that runs to
//! the end of the line.

use std::ops::Range;

/// One top-level item of a stretch of SMT-LIB text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TopLevel {
    /// A comment line, without its leading `;` characters and surrounding
    /// blanks.
    Comment(Range<usize>),
    /// A parenthesized command.
    Command(Range<usize>),
}

/// The end (exclusive) of the quoted symbol or string that starts at
/// `start`.
fn quoted_end(bytes: &[u8], start: usize) -> Result<usize, String> {
    let q = bytes[start];
    let mut i = start + 1;
    while i < bytes.len() {
        if bytes[i] == q {
            // `""` inside a string is an escaped quote.
            if q == b'"' && bytes.get(i + 1) == Some(&b'"') {
                i += 2;
                continue;
            }
            return Ok(i + 1);
        }
        i += 1;
    }
    Err(format!(
        "an unterminated {} at byte {start}",
        if q == b'|' { "quoted symbol" } else { "string" }
    ))
}

/// The end of the line that contains `i` (the index of its `\n`, or the end
/// of the text).
fn line_end(bytes: &[u8], i: usize) -> usize {
    bytes[i..]
        .iter()
        .position(|&b| b == b'\n')
        .map_or(bytes.len(), |p| i + p)
}

fn is_atom_byte(b: u8) -> bool {
    !(b.is_ascii_whitespace() || matches!(b, b'(' | b')' | b';' | b'|' | b'"'))
}

/// The top-level comments and commands of `range` in `text`, in order.
pub(crate) fn top_level(text: &str, range: Range<usize>) -> Result<Vec<TopLevel>, String> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = range.start;
    while i < range.end {
        match bytes[i] {
            b if b.is_ascii_whitespace() => i += 1,
            b';' => {
                let end = line_end(bytes, i).min(range.end);
                let mut s = i;
                while s < end && bytes[s] == b';' {
                    s += 1;
                }
                let t = text[s..end].trim();
                let start = s + text[s..end].find(t).unwrap_or(0);
                out.push(TopLevel::Comment(start..start + t.len()));
                i = end;
            }
            b'(' => {
                let end = list_end(bytes, i, range.end)?;
                out.push(TopLevel::Command(i..end));
                i = end;
            }
            _ => {
                return Err(format!(
                    "text outside a command at byte {i}: {:?}",
                    &text[i..line_end(bytes, i).min(range.end)]
                ));
            }
        }
    }
    Ok(out)
}

/// The end (exclusive) of the list that opens at `start`.
fn list_end(bytes: &[u8], start: usize, limit: usize) -> Result<usize, String> {
    let mut depth = 0usize;
    let mut i = start;
    while i < limit {
        match bytes[i] {
            b'(' => {
                depth += 1;
                i += 1;
            }
            b')' => {
                depth -= 1;
                i += 1;
                if depth == 0 {
                    return Ok(i);
                }
            }
            b'|' | b'"' => i = quoted_end(bytes, i)?,
            b';' => i = line_end(bytes, i),
            _ => i += 1,
        }
    }
    Err(format!("an unclosed '(' at byte {start}"))
}

/// A term: an atom or a list, with its byte range in the text it was parsed
/// from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Node {
    pub range: Range<usize>,
    /// `None` for an atom.
    pub kids: Option<Vec<Node>>,
}

impl Node {
    /// The atom's text.
    pub fn atom<'t>(&self, text: &'t str) -> Option<&'t str> {
        self.kids.is_none().then(|| &text[self.range.clone()])
    }

    /// The list's elements.
    pub fn list(&self) -> Option<&[Node]> {
        self.kids.as_deref()
    }

    /// The first element of a list, when it is an atom.
    pub fn head<'t>(&self, text: &'t str) -> Option<&'t str> {
        self.list()?.first()?.atom(text)
    }

    pub fn text<'t>(&self, text: &'t str) -> &'t str {
        &text[self.range.clone()]
    }
}

/// The single term that occupies `range` of `text` (comments and blanks
/// around it allowed).
pub(crate) fn parse(text: &str, range: Range<usize>) -> Result<Node, String> {
    let bytes = text.as_bytes();
    let mut i = range.start;
    let node = term(bytes, &mut i, range.end)?.ok_or("no term")?;
    skip_blank(bytes, &mut i, range.end);
    if i < range.end {
        return Err(format!("text after the term at byte {i}"));
    }
    Ok(node)
}

fn skip_blank(bytes: &[u8], i: &mut usize, limit: usize) {
    while *i < limit {
        match bytes[*i] {
            b if b.is_ascii_whitespace() => *i += 1,
            b';' => *i = line_end(bytes, *i).min(limit),
            _ => break,
        }
    }
}

/// The next term from `*i`, or `None` at a `)` or the limit.
fn term(bytes: &[u8], i: &mut usize, limit: usize) -> Result<Option<Node>, String> {
    skip_blank(bytes, i, limit);
    if *i >= limit || bytes[*i] == b')' {
        return Ok(None);
    }
    let start = *i;
    match bytes[start] {
        b'(' => {
            *i += 1;
            let mut kids = Vec::new();
            while let Some(k) = term(bytes, i, limit)? {
                kids.push(k);
            }
            if *i >= limit {
                return Err(format!("an unclosed '(' at byte {start}"));
            }
            *i += 1;
            Ok(Some(Node {
                range: start..*i,
                kids: Some(kids),
            }))
        }
        b'|' | b'"' => {
            *i = quoted_end(bytes, start)?;
            Ok(Some(Node {
                range: start..*i,
                kids: None,
            }))
        }
        _ => {
            while *i < limit && is_atom_byte(bytes[*i]) {
                *i += 1;
            }
            Ok(Some(Node {
                range: start..*i,
                kids: None,
            }))
        }
    }
}

/// A whitespace-insensitive form of a term, for comparing terms Verus wrote
/// in two places: tokens joined by single spaces, without `:qid` and
/// `:skolemid` attributes (numbered per function), and with the SSA suffix
/// of a mutable parameter (`v!@0` in a body, `v!` in a definition) removed
/// (Spike 6, `classify.py`).
pub(crate) fn normal_form(text: &str, node: &Node) -> String {
    let mut out = Vec::new();
    push_tokens(text, node, &mut out);
    out.join(" ")
}

fn push_tokens<'t>(text: &'t str, node: &Node, out: &mut Vec<&'t str>) {
    match node.list() {
        None => {
            let a = node.text(text);
            out.push(strip_ssa(a));
        }
        Some(kids) => {
            out.push("(");
            let mut skip = false;
            for k in kids {
                if skip {
                    skip = false;
                    continue;
                }
                if matches!(k.atom(text), Some(":qid" | ":skolemid")) {
                    skip = true;
                    continue;
                }
                push_tokens(text, k, out);
            }
            out.push(")");
        }
    }
}

/// `name!@3` to `name!`.
fn strip_ssa(atom: &str) -> &str {
    if let Some((base, n)) = atom.rsplit_once("!@")
        && !n.is_empty()
        && n.bytes().all(|b| b.is_ascii_digit())
    {
        return &atom[..base.len() + 1];
    }
    atom
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_level_commands_and_comments() {
        let t = ";; Prelude\n(a (b \"c)\" |d;)|) ; tail\n e)\n;;; x y \n(f)";
        let items = top_level(t, 0..t.len()).unwrap();
        let shown: Vec<String> = items
            .iter()
            .map(|i| match i {
                TopLevel::Comment(r) => format!("C:{}", &t[r.clone()]),
                TopLevel::Command(r) => format!("X:{}", &t[r.clone()]),
            })
            .collect();
        assert_eq!(
            shown,
            [
                "C:Prelude",
                "X:(a (b \"c)\" |d;)|) ; tail\n e)",
                "C:x y",
                "X:(f)"
            ]
        );
        assert!(top_level("(a", 0..2).is_err());
        assert!(top_level("a", 0..1).is_err());
        assert!(top_level("(|a)", 0..4).is_err());
    }

    #[test]
    fn terms_keep_byte_ranges() {
        let t = "(assert ; c\n (=> L (f \"x\"\"y\" |q r|)))";
        let n = parse(t, 0..t.len()).unwrap();
        assert_eq!(n.head(t), Some("assert"));
        let body = &n.list().unwrap()[1];
        assert_eq!(body.text(t), "(=> L (f \"x\"\"y\" |q r|))");
        let f = &body.list().unwrap()[2];
        let kids: Vec<&str> = f.list().unwrap().iter().map(|k| k.text(t)).collect();
        assert_eq!(kids, ["f", "\"x\"\"y\"", "|q r|"]);
        assert!(parse(t, 0..t.len() - 1).is_err());
        assert!(parse("(a) b", 0..5).is_err());
    }

    #[test]
    fn normal_form_ignores_layout_qids_and_ssa_suffixes() {
        let a = "(forall ((x Int)) (! (> (f v!@0) x) :pattern ((f x)) :qid q1 :skolemid s1))";
        let b = "(forall ((x Int))\n  (! (> (f v!) x)\n :pattern ((f x)) :qid other :skolemid s9))";
        let na = normal_form(a, &parse(a, 0..a.len()).unwrap());
        let nb = normal_form(b, &parse(b, 0..b.len()).unwrap());
        assert_eq!(na, nb);
        assert_eq!(
            na,
            "( forall ( ( x Int ) ) ( ! ( > ( f v! ) x ) :pattern ( ( f x ) ) ) )"
        );
        assert_eq!(strip_ssa("a!@"), "a!@");
        assert_eq!(strip_ssa("a@1"), "a@1");
    }
}
