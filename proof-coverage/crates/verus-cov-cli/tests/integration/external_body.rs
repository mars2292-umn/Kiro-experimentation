//! Task 25.7: external_body functions, on `tests/fixtures/external_body`
//! (Requirements 3.4, 3.9, 3.13, 11.5, 11.6, 13.1, 13.2, 13.5, 13.7).
//!
//! - `#[verifier::external_body]` functions are External_Body and are in
//!   the Trusted_Base with that reason (3.4, 13.1).
//! - The requires and ensures clauses of their declarations are Trusted
//!   (3.13); their body elements and their decreases clause are
//!   Not_Verified, with no Status_Reason since no argument excludes them
//!   (3.9, 11.6; DECISIONS.md records the decreases clause).
//! - The Trusted_Base line counts give each body's lines, from the line of
//!   its opening brace to the line of its closing brace inclusive, blank and
//!   comment lines included, per module and for the crate (13.5, 13.7).

use crate::harness::{Fixture, tools};
use serde_json::{Value, json};
use std::sync::OnceLock;
use verus_cov_cli::exit::ExitStatus;

const FIXTURE: &str = "external_body";

/// The fixture's root file and its `// MARK:` lines.
struct Src {
    lines: Vec<String>,
    /// The file as the report names it, relative to the Target_Crate root.
    file: String,
}

impl Src {
    fn read(f: &Fixture, report: &Value) -> Src {
        let text = std::fs::read_to_string(f.join("src/lib.rs")).expect("src/lib.rs");
        assert!(text.is_ascii(), "the fixture is ASCII");
        assert_eq!(report["column_unit"], "unicode_scalar_values");
        let root = report["target_crate_root"].as_str().expect("a root");
        let file = if root.ends_with("/src") {
            "lib.rs"
        } else {
            "src/lib.rs"
        };
        Src {
            lines: text.lines().map(str::to_owned).collect(),
            file: file.to_owned(),
        }
    }

    /// The 1-based line that ends with `// MARK: {mark}`.
    fn line(&self, mark: &str) -> usize {
        let found: Vec<usize> = (0..self.lines.len())
            .filter(|&i| {
                self.lines[i]
                    .split_once("// MARK: ")
                    .is_some_and(|(_, m)| m.trim_end() == mark)
            })
            .map(|i| i + 1)
            .collect();
        assert_eq!(found.len(), 1, "one line marked {mark:?}");
        found[0]
    }

    /// The span of the first `text` on the line marked `mark`.
    fn span(&self, mark: &str, text: &str) -> Value {
        let line = self.line(mark);
        let at = self.lines[line - 1]
            .find(text)
            .unwrap_or_else(|| panic!("{text:?} on the line marked {mark:?}"));
        json!({
            "file": self.file,
            "start_line": line,
            "start_col": at + 1,
            "end_line": line,
            "end_col": at + 1 + text.len(),
        })
    }

    /// The lines of a body marked `{name} body open` and `{name} body close`.
    fn body_lines(&self, name: &str) -> usize {
        self.line(&format!("{name} body close")) - self.line(&format!("{name} body open")) + 1
    }
}

/// The run of the binary on a copy of the fixture, made once for all the
/// tests of this module. `None` without the tools.
fn run() -> Option<&'static (Value, Src)> {
    static RUN: OnceLock<Option<(Value, Src)>> = OnceLock::new();
    let run = RUN.get_or_init(|| {
        let tools = match tools() {
            Ok(t) => t,
            Err(why) => {
                eprintln!("skipped: {why}");
                return None;
            }
        };
        let fixture = Fixture::copy(FIXTURE);
        let out = fixture.run(&tools).output();
        out.assert_exit(ExitStatus::Success);
        out.report();
        let report = out.report_json();
        let src = Src::read(&fixture, &report);
        Some((report, src))
    });
    if run.is_none() {
        eprintln!("skipped: see the first test of this module");
    }
    run.as_ref()
}

/// The External_Body functions, by id, and the name their marks use.
const EXTERNAL_BODY: [(&str, &str); 3] = [
    ("crate::ext_add", "ext_add"),
    ("crate::ext_lemma", "ext_lemma"),
    ("crate::inner::ext_in_module", "ext_in_module"),
];

/// The declaration clauses: function, mark, clause text, kind.
const CLAUSES: [(&str, &str, &str, &str); 5] = [
    (
        "crate::ext_add",
        "ext_add requires a",
        "a < 100",
        "requires_clause",
    ),
    (
        "crate::ext_add",
        "ext_add requires b",
        "b < 100",
        "requires_clause",
    ),
    (
        "crate::ext_add",
        "ext_add ensures",
        "r == a + b",
        "ensures_clause",
    ),
    (
        "crate::ext_lemma",
        "ext_lemma ensures",
        "n + 0 == n",
        "ensures_clause",
    ),
    (
        "crate::inner::ext_in_module",
        "ext_in_module ensures",
        "r == x",
        "ensures_clause",
    ),
];

/// The body elements and the decreases clause: function, mark, text, kind.
const NOT_VERIFIED: [(&str, &str, &str, &str); 5] = [
    (
        "crate::ext_add",
        "ext_add body let",
        "let s = a + b;",
        "exec_statement",
    ),
    ("crate::ext_add", "ext_add body tail", "s", "exec_statement"),
    (
        "crate::ext_lemma",
        "ext_lemma body assert",
        "assert(n >= 0)",
        "proof_statement",
    ),
    (
        "crate::ext_lemma",
        "ext_lemma decreases",
        "n",
        "decreases_clause",
    ),
    (
        "crate::inner::ext_in_module",
        "ext_in_module body tail",
        "x",
        "exec_statement",
    ),
];

fn function<'a>(report: &'a Value, id: &str) -> &'a Value {
    let found: Vec<&Value> = report["functions"]
        .as_array()
        .expect("functions")
        .iter()
        .filter(|f| f["id"] == id)
        .collect();
    assert_eq!(found.len(), 1, "one function {id}");
    found[0]
}

fn elements_of<'a>(report: &'a Value, function: &str) -> Vec<&'a Value> {
    report["source_elements"]
        .as_array()
        .expect("source_elements")
        .iter()
        .filter(|e| e["owning_function"] == function)
        .collect()
}

/// The Source_Element of `function` at `span`.
fn element_at<'a>(report: &'a Value, function: &str, span: &Value) -> &'a Value {
    let found: Vec<&Value> = elements_of(report, function)
        .into_iter()
        .filter(|e| &e["span"] == span)
        .collect();
    assert_eq!(found.len(), 1, "one element of {function} at {span}");
    found[0]
}

/// The three Element_Statuses of `element`.
fn statuses_of<'a>(report: &'a Value, element: &Value) -> Vec<&'a Value> {
    let found: Vec<&Value> = report["element_statuses"]
        .as_array()
        .expect("element_statuses")
        .iter()
        .filter(|s| &s["element"] == element)
        .collect();
    assert_eq!(found.len(), 3, "three Element_Statuses of {element}");
    found
}

/// The marked functions are External_Body, the caller Verified, and the
/// Trusted_Base lists each External_Body function once with its span and the
/// reason external_body (3.4, 13.1).
#[test]
fn external_body_functions_are_classified_and_listed() {
    let Some((report, _src)) = run() else { return };
    for (f, _) in EXTERNAL_BODY {
        assert_eq!(function(report, f)["class"], "external_body", "{f}");
    }
    assert_eq!(function(report, "crate::caller")["class"], "verified");

    let listed = report["trusted_base"]["functions"]
        .as_array()
        .expect("trusted functions");
    assert_eq!(listed.len(), EXTERNAL_BODY.len(), "{listed:#?}");
    for (f, _) in EXTERNAL_BODY {
        let entry: Vec<&Value> = listed.iter().filter(|t| t["function"] == f).collect();
        assert_eq!(entry.len(), 1, "{f} is listed once");
        assert_eq!(entry[0]["class"], "external_body");
        assert_eq!(entry[0]["reasons"], json!([{"kind": "external_body"}]));
        assert_eq!(entry[0]["span"], function(report, f)["span"]);
    }
}

/// The requires and ensures clauses of each External_Body declaration are
/// Trusted, with Trusted Element_Statuses in all three categories, and the
/// Trusted_Base lists them with their spans (3.13, 11.5, 13.6); the
/// caller's own elements are Checked.
#[test]
fn declaration_requires_and_ensures_are_trusted() {
    let Some((report, src)) = run() else { return };
    let listed = report["trusted_base"]["elements"]
        .as_array()
        .expect("trusted elements");
    for (f, mark, text, kind) in CLAUSES {
        let span = src.span(mark, text);
        let e = element_at(report, f, &span);
        assert_eq!(e["kind"], kind, "{e}");
        assert_eq!(e["trust"], "trusted", "{e}");
        for s in statuses_of(report, &e["id"]) {
            assert_eq!(s["status"], "trusted", "{s}");
            assert!(s["reason"].is_null(), "{s}");
        }
        let entry: Vec<&Value> = listed.iter().filter(|t| t["element"] == e["id"]).collect();
        assert_eq!(entry.len(), 1, "{} is listed once", e["id"]);
        assert_eq!(entry[0]["span"], span);
        assert_eq!(entry[0]["owning_function"], f);
        assert_eq!(entry[0]["kind"], kind);
    }
    assert_eq!(listed.len(), CLAUSES.len(), "{listed:#?}");
    for e in elements_of(report, "crate::caller") {
        assert_eq!(e["trust"], "checked", "{e}");
    }

    // Each listed clause names the obligations it is Covered for (13.4).
    let statuses = report["obligation_statuses"]
        .as_array()
        .expect("obligation_statuses");
    for t in listed {
        let mut want: Vec<Value> = statuses
            .iter()
            .filter(|s| {
                s["element"] == t["element"]
                    && (s["status"] == "necessary" || s["status"] == "assumed_necessary")
            })
            .map(|s| json!({"obligation": s["obligation"], "status": s["status"], "reason": s["reason"]}))
            .collect();
        want.sort_by(|a, b| a["obligation"].as_str().cmp(&b["obligation"].as_str()));
        assert_eq!(t["covered_obligations"], Value::Array(want), "{t}");
    }
}

/// The body elements of each External_Body function and its decreases
/// clause are Not_Verified, with no Status_Reason, in all three categories;
/// every element of those functions is Trusted or Not_Verified (3.9, 11.6).
#[test]
fn bodies_and_decreases_clauses_are_not_verified() {
    let Some((report, src)) = run() else { return };
    let mut not_verified = Vec::new();
    for (f, mark, text, kind) in NOT_VERIFIED {
        let e = element_at(report, f, &src.span(mark, text));
        assert_eq!(e["kind"], kind, "{e}");
        assert_eq!(e["trust"], "not_verified", "{e}");
        for s in statuses_of(report, &e["id"]) {
            assert_eq!(s["status"], "not_verified", "{s}");
            assert!(s["reason"].is_null(), "not excluded by arguments: {s}");
        }
        not_verified.push(e["id"].clone());
    }
    for (f, _) in EXTERNAL_BODY {
        for e in elements_of(report, f) {
            let want = if not_verified.contains(&e["id"]) {
                "not_verified"
            } else {
                "trusted"
            };
            assert_eq!(e["trust"], want, "{e}");
        }
    }
}

/// The body line counts: each body from its opening-brace line to its
/// closing-brace line, blank and comment lines included, summed per module
/// and for the crate; no body without a span, no External function, and
/// the crate values are the sums of the module values (13.2, 13.5, 13.7).
#[test]
fn body_line_counts_per_module_and_crate() {
    let Some((report, src)) = run() else { return };
    let tb = &report["trusted_base"];
    let crate_root = src.body_lines("ext_add") + src.body_lines("ext_lemma");
    let inner = src.body_lines("ext_in_module");
    // The blank and comment lines of `ext_add`'s body are counted.
    assert_eq!(src.body_lines("ext_add"), 6);
    let lines =
        |n: usize| json!({"external_body_lines": n, "external_lines": 0, "bodies_without_span": 0});
    assert_eq!(tb["crate_line_counts"], lines(crate_root + inner));

    let modules = tb["modules"].as_array().expect("modules");
    let module = |path: &str| -> &Value {
        let m: Vec<&Value> = modules
            .iter()
            .filter(|m| m["module_path"] == path)
            .collect();
        assert_eq!(m.len(), 1, "one module {path}");
        m[0]
    };
    assert_eq!(module("crate")["line_counts"], lines(crate_root));
    assert_eq!(module("crate::inner")["line_counts"], lines(inner));

    let counts = |eb: usize, trusted: usize| {
        json!({
            "external_body_functions": eb,
            "external_functions": 0,
            "contains_assume_functions": 0,
            "unsupported_feature_functions": 0,
            "trusted_base_functions": eb,
            "assume_statements": 0,
            "admit_statements": 0,
            "trusted_elements": trusted,
            "trusted_items": 0,
        })
    };
    assert_eq!(tb["crate_counts"], counts(3, 5));
    assert_eq!(module("crate")["counts"], counts(2, 4));
    assert_eq!(module("crate::inner")["counts"], counts(1, 1));

    for (section, crate_key) in [
        ("counts", "crate_counts"),
        ("line_counts", "crate_line_counts"),
    ] {
        for (key, total) in tb[crate_key].as_object().expect("counts") {
            let sum: u64 = modules
                .iter()
                .map(|m| m[section][key].as_u64().expect("a count"))
                .sum();
            assert_eq!(total.as_u64(), Some(sum), "{crate_key}.{key}");
        }
    }
}
