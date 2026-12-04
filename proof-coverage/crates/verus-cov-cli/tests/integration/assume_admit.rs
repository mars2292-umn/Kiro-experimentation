//! Task 25.6: assume and admit statements, on `tests/fixtures/assume_admit`
//! (Requirements 3.5, 3.7, 3.8, 13.1, 13.2, 13.4, 13.6, 13.7).
//!
//! - A function whose body holds an assume or admit statement, in a proof
//!   block or a loop body included, is Contains_Assume; one without is
//!   Verified (3.5, 3.6).
//! - Each assume and admit statement is a Source_Element with Trust_Class
//!   Trusted, recorded with its enclosing function and span (3.7, 3.8,
//!   13.6).
//! - The Trusted_Base lists each Contains_Assume function once with its
//!   reason, and its counts per module and for the crate are exact and sum
//!   up (13.1, 13.2, 13.7).
//! - Each Trusted element lists every obligation for which it is Necessary
//!   or Assumed_Necessary, as the report's Obligation_Statuses give them
//!   (13.4).

use crate::harness::{Fixture, tools};
use serde_json::{Value, json};
use std::sync::OnceLock;
use verus_cov_cli::exit::ExitStatus;

const FIXTURE: &str = "assume_admit";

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

/// The assume and admit statements: function, mark, statement text.
const SITES: [(&str, &str, &str); 4] = [
    (
        "crate::with_assume",
        "assume in with_assume",
        "assume(x < 1000)",
    ),
    ("crate::with_admit", "admit in with_admit", "admit()"),
    (
        "crate::assume_in_loop",
        "assume in loop",
        "assume(i < 1000)",
    ),
    (
        "crate::inner::assume_in_module",
        "assume in inner",
        "assume(x > 0)",
    ),
];

/// The report's entry for `function` in `functions`.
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

/// The Source_Element of `function` at `span`.
fn element_at<'a>(report: &'a Value, function: &str, span: &Value) -> &'a Value {
    let found: Vec<&Value> = report["source_elements"]
        .as_array()
        .expect("source_elements")
        .iter()
        .filter(|e| e["owning_function"] == function && &e["span"] == span)
        .collect();
    assert_eq!(found.len(), 1, "one element of {function} at {span}");
    found[0]
}

/// Functions with an assume or admit statement anywhere in their bodies
/// are Contains_Assume; `plain` is Verified (3.5, 3.6).
#[test]
fn functions_with_assume_or_admit_are_contains_assume() {
    let Some((report, _src)) = run() else { return };
    for (f, ..) in SITES {
        assert_eq!(function(report, f)["class"], "contains_assume", "{f}");
    }
    assert_eq!(function(report, "crate::plain")["class"], "verified");
    assert_eq!(report["functions"].as_array().expect("functions").len(), 5);
}

/// Each assume and admit statement is one Source_Element at its span, in its
/// function, with Trust_Class Trusted and Trusted Element_Statuses in every
/// category; every other element is Checked (3.7, 3.8, 3.10).
#[test]
fn assume_and_admit_statements_are_trusted() {
    let Some((report, src)) = run() else { return };
    let mut trusted = Vec::new();
    for (f, mark, text) in SITES {
        let e = element_at(report, f, &src.span(mark, text));
        assert_eq!(e["trust"], "trusted", "{e}");
        assert_eq!(e["kind"], "proof_statement", "{e}");
        assert_eq!(e["span_mark"], "direct", "{e}");
        trusted.push(e["id"].clone());
    }
    for e in report["source_elements"].as_array().expect("elements") {
        if !trusted.contains(&e["id"]) {
            assert_eq!(e["trust"], "checked", "{e}");
        }
    }
    let statuses = report["element_statuses"].as_array().expect("statuses");
    for id in &trusted {
        let mine: Vec<&Value> = statuses.iter().filter(|s| &s["element"] == id).collect();
        assert_eq!(mine.len(), 3, "three Element_Statuses of {id}");
        for s in mine {
            assert_eq!(s["status"], "trusted", "{s}");
            assert!(s["reason"].is_null(), "{s}");
        }
    }
}

/// The Trusted_Base lists each Contains_Assume function once, with its class,
/// span and the one reason contains_assume, and lists each Trusted element
/// with its kind, span and owning function (13.1, 13.6).
#[test]
fn the_trusted_base_lists_each_function_and_element_once() {
    let Some((report, src)) = run() else { return };
    let tb = &report["trusted_base"];

    let functions = tb["functions"].as_array().expect("trusted functions");
    let mut listed: Vec<&str> = functions
        .iter()
        .map(|f| f["function"].as_str().expect("a function"))
        .collect();
    listed.sort_unstable();
    let mut want: Vec<&str> = SITES.iter().map(|s| s.0).collect();
    want.sort_unstable();
    assert_eq!(listed, want);
    for f in functions {
        let id = f["function"].as_str().expect("a function");
        assert_eq!(f["class"], "contains_assume", "{f}");
        assert_eq!(f["reasons"], json!([{"kind": "contains_assume"}]), "{f}");
        assert_eq!(f["span"], function(report, id)["span"], "{f}");
        assert_eq!(f["assuming_attributes"], json!([]), "{f}");
    }

    let elements = tb["elements"].as_array().expect("trusted elements");
    assert_eq!(elements.len(), SITES.len());
    for (f, mark, text) in SITES {
        let span = src.span(mark, text);
        let e = element_at(report, f, &span);
        let entry: Vec<&Value> = elements
            .iter()
            .filter(|t| t["element"] == e["id"])
            .collect();
        assert_eq!(entry.len(), 1, "{} is listed once", e["id"]);
        assert_eq!(entry[0]["kind"], "proof_statement");
        assert_eq!(entry[0]["span"], span);
        assert_eq!(entry[0]["owning_function"], f);
    }
    assert_eq!(tb["items"], json!([]));
}

/// The Trusted_Base counts of the crate and of each module, including the
/// assume and admit statement counts, and the crate counts are the sums of
/// the module counts (13.2, 13.7).
#[test]
fn trusted_base_counts_per_module_and_crate() {
    let Some((report, _src)) = run() else { return };
    let tb = &report["trusted_base"];
    let counts = |ca: usize, assumes: usize, admits: usize| {
        json!({
            "external_body_functions": 0,
            "external_functions": 0,
            "contains_assume_functions": ca,
            "unsupported_feature_functions": 0,
            "trusted_base_functions": ca,
            "assume_statements": assumes,
            "admit_statements": admits,
            "trusted_elements": assumes + admits,
            "trusted_items": 0,
        })
    };
    let no_lines = json!({"external_body_lines": 0, "external_lines": 0, "bodies_without_span": 0});
    assert_eq!(tb["crate_counts"], counts(4, 3, 1));
    assert_eq!(tb["crate_line_counts"], no_lines);

    let modules = tb["modules"].as_array().expect("modules");
    let module = |path: &str| -> &Value {
        let m: Vec<&Value> = modules
            .iter()
            .filter(|m| m["module_path"] == path)
            .collect();
        assert_eq!(m.len(), 1, "one module {path}");
        m[0]
    };
    assert_eq!(module("crate")["counts"], counts(3, 2, 1));
    assert_eq!(module("crate::inner")["counts"], counts(1, 1, 0));
    assert_eq!(module("crate::inner")["line_counts"], no_lines);
    assert_eq!(modules.len(), 2, "{modules:#?}");

    for section in ["counts", "line_counts"] {
        let crate_key = if section == "counts" {
            "crate_counts"
        } else {
            "crate_line_counts"
        };
        for (key, total) in tb[crate_key].as_object().expect("counts") {
            let sum: u64 = modules
                .iter()
                .map(|m| m[section][key].as_u64().expect("a count"))
                .sum();
            assert_eq!(total.as_u64(), Some(sum), "{crate_key}.{key}");
        }
    }
}

/// Each Trusted element lists exactly the obligations for which its
/// Obligation_Status is Necessary or Assumed_Necessary, with the status and,
/// for Assumed_Necessary, the reason, sorted by obligation (13.4). The
/// assume in `with_assume` and the admit in `with_admit` cover an obligation
/// of their own function.
#[test]
fn each_trusted_element_lists_its_covering_obligations() {
    let Some((report, src)) = run() else { return };
    let statuses = report["obligation_statuses"]
        .as_array()
        .expect("obligation_statuses");
    for t in report["trusted_base"]["elements"]
        .as_array()
        .expect("trusted elements")
    {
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

    for (f, mark, text) in &SITES[..2] {
        let e = element_at(report, f, &src.span(mark, text));
        let t: Vec<&Value> = report["trusted_base"]["elements"]
            .as_array()
            .expect("trusted elements")
            .iter()
            .filter(|t| t["element"] == e["id"])
            .collect();
        let covered = t[0]["covered_obligations"].as_array().expect("a list");
        assert!(
            !covered.is_empty(),
            "{f}: the statement covers an obligation"
        );
        let prefix = format!("lib::{}/", f.trim_start_matches("crate::"));
        for c in covered {
            assert!(
                c["obligation"]
                    .as_str()
                    .is_some_and(|o| o.starts_with(&prefix)),
                "{f}: {c}"
            );
        }
    }
}
