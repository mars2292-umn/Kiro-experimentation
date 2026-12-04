//! Query records from Verus's `--log smt` files (Spike 4, sections 1.1 to
//! 2.2; Spike 5, Decisions 2 and 4).
//!
//! A log file holds the bucket's context followed by its queries. A query is
//! a `(push)` ... `(pop)` block at the start of a line, headed by two
//! comment lines:
//!
//! ```text
//! ;; Function-Def lib::g_mixed
//! ;; lib.rs:183:1: 183:51 (#0)
//! (push)
//!  ...
//!  ;; precondition not satisfied
//!  (declare-const %%location_label%%0 Bool)
//!  ...
//!  (assert (not (and (=> %%location_label%%0 (req%vstd!std_specs.vec.vec_index. ...)) ...)))
//!  (set-option :rlimit 30000000)
//!  (check-sat)
//!  ...
//! (pop)
//! ```
//!
//! Each `%%location_label%%N` declared before the block's first `check-sat`
//! is a goal, with the comment line above its declaration as its note. The
//! callee of a precondition goal is the first `req%<callee>.` head inside the
//! goal expression `(=> %%location_label%%N <goal>)`. The resource limit is
//! the last `(set-option :rlimit N)` before the first `check-sat`, `None`
//! when absent or 0. What follows the first `check-sat` (re-check rounds of a
//! failing query) is ignored. `%%global_location_label%%` constants are not
//! goals.
//!
//! A query Verus spins off into a file of its own (a bit-vector query, Spike
//! 4) may instead sit at the top level of that file, with no `(push)` and
//! `(pop)`: its header comment lines come first, then its context, then the
//! query from the first `(get-info :all-statistics)` line to the end of the
//! file. [`top_level_query`] finds it.
//!
//! The log carries no Goal_Element spans: every goal's span candidates are
//! empty, so the fallback driver's Goal_Elements are unmapped (Spike 4,
//! section 5).

use super::{GoalRecord, QueryKey, QueryLocation, QueryRecord};
use std::fmt;
use std::path::Path;
use verus_cov_model::source::SpanCandidates;

const GOAL_LABEL_PREFIX: &str = "%%location_label%%";

/// A log that does not have the structure above.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogError {
    pub source: String,
    /// 1-based; 0 when the error is not about one line.
    pub line: usize,
    pub message: String,
}

impl fmt::Display for LogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.source, self.line, self.message)
    }
}

impl std::error::Error for LogError {}

/// The query records of every `*.smt2` file of a log directory, files in
/// name order.
pub fn parse_log_dir(dir: &Path) -> Result<Vec<QueryRecord>, LogError> {
    let err = |message: String| LogError {
        source: dir.display().to_string(),
        line: 0,
        message,
    };
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map_err(|e| err(e.to_string()))?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".smt2"))
        .collect();
    names.sort();
    let mut out = Vec::new();
    for name in names {
        let text = std::fs::read_to_string(dir.join(&name)).map_err(|e| err(e.to_string()))?;
        out.extend(parse_smt_log(&name, &text)?);
    }
    Ok(out)
}

/// The query records of one log file. `source` names the file in the
/// records' keys.
pub fn parse_smt_log(source: &str, text: &str) -> Result<Vec<QueryRecord>, LogError> {
    let lines: Vec<&str> = text.lines().collect();
    let err = |line: usize, message: String| LogError {
        source: source.to_owned(),
        line,
        message,
    };
    let mut out = Vec::new();
    if let Some(TopLevelQuery { header_line, start }) = top_level_query(&lines) {
        let header = header(&lines[..header_line + 2]).expect("checked by top_level_query");
        let record =
            query(source, 0, header, &lines[start..], start + 1).map_err(|(l, m)| err(l, m))?;
        return Ok(vec![record]);
    }
    let mut i = 0;
    while i < lines.len() {
        if lines[i] != "(push)" {
            i += 1;
            continue;
        }
        let push = i;
        let pop = (push + 1..lines.len())
            .find(|&j| lines[j] == "(pop)")
            .ok_or_else(|| err(push + 1, "a (push) without its (pop)".into()))?;
        let header = header(&lines[..push]).ok_or_else(|| {
            err(
                push + 1,
                "a query without its ';; <description> <function>' comment".into(),
            )
        })?;
        let ordinal = u32::try_from(out.len()).expect("fewer than 2^32 queries");
        let body = &lines[push + 1..pop];
        let record = query(source, ordinal, header, body, push + 2).map_err(|(l, m)| err(l, m))?;
        out.push(record);
        i = pop + 1;
    }
    Ok(out)
}

/// A query at the top level of a log file (module documentation): 0-based
/// line indexes of its `;; <description> <function>` header line, which a
/// location line follows, and of its first line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TopLevelQuery {
    pub header_line: usize,
    pub start: usize,
}

/// The query at the top level of a file with no `(push)` line and a
/// `(check-sat)` line at the start of a line: it starts at the first
/// `(get-info :all-statistics)` line after the last header (a
/// `;; <description> <function>` line followed by a location line) before
/// that `check-sat`. `None` for any other file.
pub(crate) fn top_level_query(lines: &[&str]) -> Option<TopLevelQuery> {
    if lines.contains(&"(push)") {
        return None;
    }
    let check = lines.iter().position(|l| *l == "(check-sat)")?;
    let header_line = (0..check.saturating_sub(1))
        .rev()
        .find(|&h| header(&lines[..h + 2]).is_some_and(|hd| hd.location.is_some()))?;
    let start = (header_line + 2..check).find(|&j| lines[j] == "(get-info :all-statistics)")?;
    Some(TopLevelQuery { header_line, start })
}

struct Header {
    description: String,
    function_path: String,
    location: Option<QueryLocation>,
}

/// The comment lines just above a `(push)`: the description and function,
/// then optionally the location.
fn header(before: &[&str]) -> Option<Header> {
    let comments: Vec<&str> = before
        .iter()
        .rev()
        .take_while(|l| l.starts_with(";; "))
        .map(|l| &l[3..])
        .collect();
    // `comments` is in reverse order: the location (if any) first.
    let (named, location) = match comments.as_slice() {
        [loc, named, ..] if parse_location(loc).is_some() => (*named, parse_location(loc)),
        [named, ..] => (*named, None),
        [] => return None,
    };
    let (description, function_path) = named.split_once(' ')?;
    if description.is_empty() || function_path.is_empty() || function_path.contains(' ') {
        return None;
    }
    Some(Header {
        description: description.to_owned(),
        function_path: function_path.to_owned(),
        location,
    })
}

/// `lib.rs:183:1: 183:51 (#0)`.
fn parse_location(s: &str) -> Option<QueryLocation> {
    let s = s.split(" (#").next()?;
    let (start, end) = s.split_once(": ")?;
    let mut parts = start.rsplitn(3, ':');
    let start_col = parts.next()?.parse().ok()?;
    let start_line = parts.next()?.parse().ok()?;
    let file = parts.next()?.to_owned();
    let (end_line, end_col) = end.split_once(':')?;
    Some(QueryLocation {
        file,
        start_line,
        start_col,
        end_line: end_line.parse().ok()?,
        end_col: end_col.parse().ok()?,
    })
}

/// One query block. `first_line` is the 1-based line of `body[0]`.
fn query(
    source: &str,
    ordinal: u32,
    header: Header,
    body: &[&str],
    first_line: usize,
) -> Result<QueryRecord, (usize, String)> {
    let first_check = body
        .iter()
        .position(|l| l.trim_start().starts_with("(check-sat"))
        .unwrap_or(body.len());
    let checked = &body[..first_check];

    let mut notes: Vec<(u32, String)> = Vec::new();
    let mut rlimit = None;
    for (k, line) in checked.iter().enumerate() {
        let t = line.trim();
        if let Some(n) = t
            .strip_prefix("(declare-const ")
            .and_then(|r| r.strip_suffix(" Bool)"))
            .and_then(|sym| sym.strip_prefix(GOAL_LABEL_PREFIX))
        {
            let label: u32 = n
                .parse()
                .map_err(|_| (first_line + k, format!("a goal label with index {n:?}")))?;
            let note = k
                .checked_sub(1)
                .and_then(|p| checked[p].trim().strip_prefix(";; "))
                .ok_or_else(|| (first_line + k, format!("goal label {label} has no note")))?;
            if notes.iter().any(|(l, _)| *l == label) {
                return Err((first_line + k, format!("goal label {label} declared twice")));
            }
            notes.push((label, note.to_owned()));
        } else if let Some(v) = t
            .strip_prefix("(set-option :rlimit ")
            .and_then(|r| r.strip_suffix(')'))
        {
            let v: u64 = v
                .parse()
                .map_err(|_| (first_line + k, format!("an rlimit of {v:?}")))?;
            rlimit = (v != 0).then_some(v);
        }
    }

    let goal_exprs = goal_expressions(checked).map_err(|m| (first_line, m))?;
    let goals = notes
        .into_iter()
        .map(|(label, note)| {
            let callee = (note == crate::pinned::PRECONDITION_NOTE)
                .then(|| goal_exprs.iter().find(|(l, _)| *l == label))
                .flatten()
                .and_then(|(_, e)| first_req_head(e));
            let pointer_width = crate::pinned::pointer_width_of_note(&note);
            GoalRecord {
                label,
                note,
                callee,
                span: SpanCandidates::default(),
                pointer_width,
            }
        })
        .collect();
    Ok(QueryRecord {
        key: QueryKey {
            source: source.to_owned(),
            ordinal,
        },
        description: header.description,
        function_path: header.function_path,
        location: header.location,
        rlimit,
        goals,
    })
}

// ---------------------------------------------------------------------------
// S-expressions
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
enum Sexp {
    Atom(String),
    List(Vec<Sexp>),
}

/// Every `(=> %%location_label%%N <goal>)` of the block, as (N, goal).
fn goal_expressions(lines: &[&str]) -> Result<Vec<(u32, Sexp)>, String> {
    let mut text = String::new();
    for l in lines {
        text.push_str(l);
        text.push('\n');
    }
    let mut out = Vec::new();
    for s in parse_sexps(&text)? {
        collect_goals(&s, &mut out);
    }
    Ok(out)
}

fn collect_goals(s: &Sexp, out: &mut Vec<(u32, Sexp)>) {
    let Sexp::List(items) = s else { return };
    if let [Sexp::Atom(op), Sexp::Atom(label), goal] = items.as_slice()
        && op == "=>"
        && let Some(n) = label
            .strip_prefix(GOAL_LABEL_PREFIX)
            .and_then(|n| n.parse().ok())
    {
        out.push((n, goal.clone()));
    }
    for item in items {
        collect_goals(item, out);
    }
}

/// The first `req%...` head in pre-order, the callee of a precondition goal.
fn first_req_head(s: &Sexp) -> Option<String> {
    match s {
        Sexp::Atom(a) if a.starts_with("req%") => Some(a.clone()),
        Sexp::Atom(_) => None,
        Sexp::List(items) => items.iter().find_map(first_req_head),
    }
}

/// The S-expressions of `text`: atoms, `|quoted|` symbols and `"strings"`
/// as atoms, `;` comments skipped.
fn parse_sexps(text: &str) -> Result<Vec<Sexp>, String> {
    let mut stack: Vec<Vec<Sexp>> = vec![Vec::new()];
    let mut chars = text.char_indices().peekable();
    while let Some((start, c)) = chars.next() {
        match c {
            '(' => stack.push(Vec::new()),
            ')' => {
                let list = stack
                    .pop()
                    .filter(|_| !stack.is_empty())
                    .ok_or("an unmatched ')'")?;
                stack.last_mut().expect("not empty").push(Sexp::List(list));
            }
            ';' => {
                for (_, c) in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            c if c.is_whitespace() => {}
            '|' | '"' => {
                let mut end = None;
                for (j, d) in chars.by_ref() {
                    if d == c {
                        end = Some(j);
                        break;
                    }
                }
                let end = end.ok_or("an unterminated quoted symbol or string")?;
                stack
                    .last_mut()
                    .expect("not empty")
                    .push(Sexp::Atom(text[start..=end].to_owned()));
            }
            _ => {
                let mut end = start + c.len_utf8();
                while let Some(&(j, d)) = chars.peek() {
                    if d.is_whitespace() || matches!(d, '(' | ')' | ';' | '|' | '"') {
                        break;
                    }
                    end = j + d.len_utf8();
                    chars.next();
                }
                stack
                    .last_mut()
                    .expect("not empty")
                    .push(Sexp::Atom(text[start..end].to_owned()));
            }
        }
    }
    if stack.len() != 1 {
        return Err("an unclosed '('".into());
    }
    Ok(stack.pop().expect("one level"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "\
(set-option :auto_config false)
;; Function-Specs lib::callee
(declare-fun req%lib!callee. (Int) Bool)
(assert (=> %%global_location_label%%0 true))

;; Function-Def lib::g
;; lib.rs:10:1: 10:20 (#0)
(push)
 (declare-const x! Int)
 ;; precondition not satisfied
 (declare-const %%location_label%%0 Bool)
 ;; assertion failed
 (declare-const %%location_label%%1 Bool)
 ;; precondition not satisfied
 (declare-const %%location_label%%2 Bool)
 (assert
  (not (and
    (=>
     %%location_label%%0
     (req%vstd!std_specs.vec.vec_index. x!))
    (=> %%location_label%%1 (> x! |odd sym)|))
    (=> %%location_label%%2 (=> (not (= x! 0)) (req%core!ops.index.Index.index. x!))))))
 (set-option :rlimit 30000000)
 (check-sat)
 (set-option :rlimit 0)
 (assert (not %%location_label%%0))
 (declare-const %%location_label%%9 Bool)
 (check-sat)
(pop)
;; Spec-Termination lib::s
(push)
 ;; could not prove termination
 (declare-const %%location_label%%0 Bool)
 (assert (not (=> %%location_label%%0 true)))
 (check-sat)
(pop)
";

    #[test]
    fn queries_goals_notes_callees_and_limits() {
        let qs = parse_smt_log("root.smt2", LOG).unwrap();
        assert_eq!(qs.len(), 2);
        let g = &qs[0];
        assert_eq!((g.key.source.as_str(), g.key.ordinal), ("root.smt2", 0));
        assert_eq!(
            (g.description.as_str(), g.function_path.as_str()),
            ("Function-Def", "lib::g")
        );
        assert_eq!(
            g.location,
            Some(QueryLocation {
                file: "lib.rs".into(),
                start_line: 10,
                start_col: 1,
                end_line: 10,
                end_col: 20
            })
        );
        assert_eq!(g.rlimit, Some(30_000_000));
        let goals: Vec<(u32, &str, Option<&str>)> = g
            .goals
            .iter()
            .map(|x| (x.label, x.note.as_str(), x.callee.as_deref()))
            .collect();
        assert_eq!(
            goals,
            [
                (
                    0,
                    "precondition not satisfied",
                    Some("req%vstd!std_specs.vec.vec_index.")
                ),
                (1, "assertion failed", None),
                (
                    2,
                    "precondition not satisfied",
                    Some("req%core!ops.index.Index.index.")
                ),
            ],
            "label 9, declared after the first check-sat, is a re-check addition"
        );
        let s = &qs[1];
        assert_eq!(s.description, "Spec-Termination");
        assert_eq!(s.location, None);
        assert_eq!(s.rlimit, None);
        assert_eq!(s.goals.len(), 1);
    }

    const TOP_LEVEL: &str = "\
;; MODULE 'root module'
;; src/lib.rs:83:5: 83:11 (#0)

;; query spun off because: bitvector

;; Function-Def lib::low_bits
;; src/lib.rs:83:5: 83:11 (#0)

;; AIR prelude
(declare-sort %%Function%% 0)

(get-info :all-statistics)
(declare-const x! (_ BitVec 32))
;; bitvector assertion not satisfied
(declare-const %%location_label%%0 Bool)
(assert
 (not (=>
   %%location_label%%0
   (bvule x! x!)
)))
(set-option :rlimit 30000000)
(check-sat)
(set-option :rlimit 0)
(get-info :all-statistics)
    ";

    #[test]
    fn a_query_at_the_top_level_of_its_file() {
        let lines: Vec<&str> = TOP_LEVEL.lines().collect();
        let q = top_level_query(&lines).unwrap();
        assert_eq!((q.header_line, q.start), (5, 11));
        let r = parse_smt_log("rootlib!low_bits._01.smt2", TOP_LEVEL).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].key.ordinal, 0);
        assert_eq!(r[0].description, "Function-Def");
        assert_eq!(r[0].function_path, "lib::low_bits");
        assert_eq!(r[0].location.as_ref().map(|l| l.start_line), Some(83));
        assert_eq!(r[0].rlimit, Some(30_000_000));
        assert_eq!(r[0].goals.len(), 1);
        assert_eq!(r[0].goals[0].note, "bitvector assertion not satisfied");
        // A file with blocks, a header without a location (`;; AIR prelude`
        // alone), or no check-sat has no top-level query.
        assert_eq!(top_level_query(&["(push)", "(check-sat)", "(pop)"]), None);
        assert_eq!(
            top_level_query(&[
                ";; AIR prelude",
                "(get-info :all-statistics)",
                "(check-sat)"
            ]),
            None
        );
        assert_eq!(
            top_level_query(&lines[..lines.len() - 4]),
            None,
            "no check-sat"
        );
    }

    #[test]
    fn malformed_logs_are_errors() {
        let e = parse_smt_log("x", "(push)\n").unwrap_err();
        assert!(e.message.contains("without its (pop)"), "{e}");
        let e = parse_smt_log("x", "(push)\n(pop)\n").unwrap_err();
        assert!(e.message.contains("description"), "{e}");
        let twice = ";; Function-Def lib::f\n(push)\n ;; a\n (declare-const %%location_label%%0 Bool)\n ;; b\n (declare-const %%location_label%%0 Bool)\n(pop)\n";
        let e = parse_smt_log("x", twice).unwrap_err();
        assert!(e.message.contains("declared twice"), "{e}");
        assert_eq!(e.line, 6);
        let unbalanced = ";; Function-Def lib::f\n(push)\n (assert (not\n(pop)\n";
        assert!(parse_smt_log("x", unbalanced).is_err());
    }

    #[test]
    fn sexp_atoms_quotes_and_comments() {
        let s = parse_sexps("(a |b c)| \"d)\" ; (ignored\n (e))").unwrap();
        assert_eq!(
            s,
            [Sexp::List(vec![
                Sexp::Atom("a".into()),
                Sexp::Atom("|b c)|".into()),
                Sexp::Atom("\"d)\"".into()),
                Sexp::List(vec![Sexp::Atom("e".into())]),
            ])]
        );
        assert!(parse_sexps(")").is_err());
        assert!(parse_sexps("(").is_err());
    }
}
