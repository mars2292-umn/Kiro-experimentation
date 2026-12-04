//! Task 25.5: Source_Spans of elements produced by macro expansion, on
//! `tests/fixtures/macro_spans` (Requirements 17.4, 17.5, 17.6, 17.7).
//!
//! - An element written directly inside `verus!` keeps its own span, marked
//!   direct (17.4, second sentence).
//! - An element from a `macro_rules!` expansion is reported at the outermost
//!   `macro_rules!` invocation written outside every macro definition,
//!   marked macro_invocation_site, with its span inside the definition kept as
//!   the definition span (17.4); through nested invocations that is the
//!   invocation in the function body, not the one inside the outer macro.
//! - Every element or goal reported unmapped has a null span, its enclosing
//!   function, and one Diagnostic naming it, and unmapped Source_Elements are
//!   counted in their function's and the crate's Rollups (17.6, 17.7).
//!
//! - Goal_Elements follow the same rules: a goal from a macro_rules
//!   expansion is reported at the outermost invocation with its definition
//!   span, and the vstd macro's goals, whose spans lie in vstd, at the
//!   invocation written in the crate (17.4, 17.5).
//!
//! The Source_Model gives every Source_Element a span in a Source_File, and
//! every goal of this fixture has a span or an invocation site in one, so the
//! unmapped test checks the rules for whatever the run reports unmapped and
//! does not require that anything is.

use crate::harness::{Fixture, tools};
use serde_json::{Value, json};
use std::sync::OnceLock;
use verus_cov_cli::exit::ExitStatus;

const FIXTURE: &str = "macro_spans";

/// The fixture's root file and its `// MARK:` lines.
struct Src {
    lines: Vec<String>,
    /// The file as the report names it, relative to the Target_Crate root.
    file: String,
}

impl Src {
    fn read(f: &Fixture, report: &Value) -> Src {
        let text = std::fs::read_to_string(f.join("src/lib.rs")).expect("src/lib.rs");
        // The report counts Unicode scalar values; for ASCII text that is the
        // byte offset plus one.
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
/// tests of this module: Success and a schema-valid report the
/// Report_Parser reads. `None` without the tools.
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

fn elements_of<'a>(report: &'a Value, function: &str) -> Vec<&'a Value> {
    report["source_elements"]
        .as_array()
        .expect("source_elements")
        .iter()
        .filter(|e| e["owning_function"] == function)
        .collect()
}

fn goals_of<'a>(report: &'a Value, function: &str, kind: &str) -> Vec<&'a Value> {
    report["obligations"]
        .as_array()
        .expect("obligations")
        .iter()
        .filter(|o| o["owning_function"] == function && o["kind"] == kind)
        .collect()
}

/// The element of `function` that comes from a macro_rules expansion: the
/// one with a definition span.
fn expanded_element<'a>(report: &'a Value, function: &str) -> &'a Value {
    let expanded: Vec<&Value> = elements_of(report, function)
        .into_iter()
        .filter(|e| !e["definition_span"].is_null())
        .collect();
    assert_eq!(
        expanded.len(),
        1,
        "one element of {function} from a macro_rules expansion: {expanded:#?}"
    );
    expanded[0]
}

/// The span's position without its end column.
fn start_of(span: &Value) -> Value {
    json!([
        span["file"],
        span["start_line"],
        span["start_col"],
        span["end_line"]
    ])
}

/// The elements and goals written directly inside `verus!` keep their own
/// spans, marked direct, with no definition span (17.4).
#[test]
fn elements_written_inside_verus_map_direct() {
    let Some((report, src)) = run() else { return };

    let direct = elements_of(report, "crate::direct");
    assert!(!direct.is_empty(), "no element of crate::direct");
    for e in &direct {
        assert_eq!(e["span_mark"], "direct", "{e}");
        assert!(e["definition_span"].is_null(), "{e}");
    }
    let requires = src.span("direct requires", "x < 100");
    let assert_stmt = src.span("direct assert", "assert(x + 1 > x)");
    for want in [&requires, &assert_stmt] {
        assert_eq!(
            direct.iter().filter(|e| &e["span"] == want).count(),
            1,
            "one element of crate::direct at {want}: {direct:#?}"
        );
    }
    let goals = goals_of(report, "crate::direct", "assertion");
    assert_eq!(goals.len(), 1, "{goals:#?}");
    assert_eq!(goals[0]["goal_span_mark"], "direct");
    assert_eq!(
        goals[0]["goal_span"],
        src.span("direct assert", "x + 1 > x")
    );

    // An element with a direct span never has a definition span.
    for e in report["source_elements"].as_array().expect("elements") {
        if e["span_mark"] == "direct" {
            assert!(e["definition_span"].is_null(), "{e}");
        }
    }
}

/// An element from one macro_rules invocation, and one from nested
/// invocations, is reported at the invocation in the function body, marked
/// macro_invocation_site, with its span in `arith_fact`'s definition kept
/// (17.4). For the nested case that is `two_facts!()`, not the
/// `arith_fact!()` inside `two_facts`'s definition. The end column is
/// checked by `a_macro_rules_invocation_site_ends_at_its_closing_delimiter`.
#[test]
fn a_macro_rules_element_maps_to_the_outermost_invocation_site() {
    let Some((report, src)) = run() else { return };
    let definition = src.span("arith_fact definition", "assert(2 + 2 == 4)");

    for (function, mark, invocation) in [
        ("crate::one_level", "one_level invocation", "arith_fact!()"),
        ("crate::nested", "nested invocation", "two_facts!()"),
    ] {
        let e = expanded_element(report, function);
        assert_eq!(e["kind"], "proof_statement", "{e}");
        assert_eq!(e["span_mark"], "macro_invocation_site", "{e}");
        assert_eq!(
            start_of(&e["span"]),
            start_of(&src.span(mark, invocation)),
            "{function}: the span starts at the outermost invocation: {e}"
        );
        assert_eq!(e["definition_span"], definition, "{function}: {e}");
        // Every other element of the function is written directly.
        for other in elements_of(report, function) {
            if other != e {
                assert_eq!(other["span_mark"], "direct", "{other}");
            }
        }
    }
    // The inner invocation inside `two_facts`'s definition is never a
    // reported span.
    let inner = src.line("two_facts inner invocation");
    for e in report["source_elements"].as_array().expect("elements") {
        assert_ne!(e["span"]["start_line"], inner, "{e}");
    }
}

/// 17.4: the invocation site covers the invocation "from the first character
/// of the macro path through its closing delimiter", so it ends after the
/// `)` of `arith_fact!()`, before the `;`.
#[test]
fn a_macro_rules_invocation_site_ends_at_its_closing_delimiter() {
    let Some((report, src)) = run() else { return };
    for (function, mark, invocation) in [
        ("crate::one_level", "one_level invocation", "arith_fact!()"),
        ("crate::nested", "nested invocation", "two_facts!()"),
    ] {
        let e = expanded_element(report, function);
        assert_eq!(e["span"], src.span(mark, invocation), "{function}");
    }
}

/// 17.4 applies to Goal_Elements too: the assertion goal produced by
/// `arith_fact!()` is reported at the outermost macro_rules invocation in the
/// function body, marked macro_invocation_site, with the asserted expression
/// in `arith_fact`'s definition as its definition span. Goals written
/// directly have no definition span.
#[test]
fn a_macro_rules_goal_maps_to_the_outermost_invocation_site() {
    let Some((report, src)) = run() else { return };
    let definition = src.span("arith_fact definition", "2 + 2 == 4");
    for (function, mark, invocation) in [
        ("crate::one_level", "one_level invocation", "arith_fact!()"),
        ("crate::nested", "nested invocation", "two_facts!()"),
    ] {
        let goals = goals_of(report, function, "assertion");
        assert_eq!(goals.len(), 1, "{function}: {goals:#?}");
        assert_eq!(goals[0]["goal_span_mark"], "macro_invocation_site");
        assert_eq!(goals[0]["goal_span"], src.span(mark, invocation));
        assert_eq!(
            goals[0]["goal_definition_span"], definition,
            "{function}: {}",
            goals[0]
        );
    }
    // The inner invocation inside `two_facts`'s definition is never a
    // reported goal span.
    let inner = src.line("two_facts inner invocation");
    for o in report["obligations"].as_array().expect("obligations") {
        assert_ne!(o["goal_span"]["start_line"], inner, "{o}");
        if o["goal_span_mark"] != "macro_invocation_site" {
            assert!(o["goal_definition_span"].is_null(), "{o}");
        }
    }
}

/// `assert_seqs_equal!` is a macro of vstd: its goals have no span in a
/// Source_File, and the only invocation written in the crate is
/// `assert_seqs_equal!(...)` in `seqs` (the macros it invokes in turn are
/// invoked inside vstd), so they are reported there, marked
/// macro_invocation_site, with no definition span (17.4, 17.5).
#[test]
fn a_vstd_macro_goal_maps_to_its_invocation_site() {
    let Some((report, src)) = run() else { return };
    let line = src.line("vstd macro");
    let invocation = "assert_seqs_equal!(s, s.subrange(0, s.len() as int))";
    let want = src.span("vstd macro", invocation);
    assert_eq!(want["start_line"], line);
    let goals = goals_of(report, "crate::seqs", "assertion");
    assert!(!goals.is_empty(), "no assertion goal of crate::seqs");
    for g in goals {
        assert_eq!(g["goal_span_mark"], "macro_invocation_site", "{g}");
        assert_eq!(g["goal_span"], want, "{g}");
        assert!(g["goal_definition_span"].is_null(), "{g}");
    }
}

/// Every element or goal the report marks unmapped has a null span, a known
/// enclosing function here, and exactly one unmapped_element Diagnostic
/// that contains its identifier; every such Diagnostic names one of them;
/// and each function's and the crate's Rollup counts its unmapped
/// Source_Elements (17.6, 17.7). Mapped ones have a span.
#[test]
fn every_unmapped_element_has_a_null_span_and_one_diagnostic() {
    let Some((report, _src)) = run() else { return };
    let diagnostics: Vec<&str> = report["diagnostics"]
        .as_array()
        .expect("diagnostics")
        .iter()
        .filter(|d| d["kind"] == "unmapped_element")
        .map(|d| d["message"].as_str().expect("a message"))
        .collect();
    let naming = |id: &str| diagnostics.iter().filter(|m| m.contains(id)).count();

    let mut unmapped_ids = Vec::new();
    let mut per_function: std::collections::BTreeMap<String, usize> = Default::default();
    for e in report["source_elements"].as_array().expect("elements") {
        if e["span_mark"] == "unmapped" {
            assert!(e["span"].is_null(), "{e}");
            assert!(e["definition_span"].is_null(), "{e}");
            let id = e["id"].as_str().expect("an id");
            assert_eq!(naming(id), 1, "one Diagnostic names {id}");
            unmapped_ids.push(id.to_owned());
            if let Some(f) = e["owning_function"].as_str() {
                *per_function.entry(f.to_owned()).or_default() += 1;
            }
        } else {
            assert!(!e["span"].is_null(), "a mapped element has a span: {e}");
        }
    }
    for o in report["obligations"].as_array().expect("obligations") {
        if o["goal_span_mark"] == "unmapped" {
            assert!(o["goal_span"].is_null(), "{o}");
            assert!(!o["owning_function"].is_null(), "{o}");
            let id = o["id"].as_str().expect("an id");
            assert_eq!(naming(id), 1, "one Diagnostic names the goal of {id}");
            unmapped_ids.push(id.to_owned());
        } else {
            assert!(!o["goal_span"].is_null(), "a mapped goal has a span: {o}");
        }
    }
    for m in &diagnostics {
        assert_eq!(
            unmapped_ids
                .iter()
                .filter(|id| m.contains(id.as_str()))
                .count(),
            1,
            "an unmapped_element Diagnostic names exactly one unmapped element: {m}"
        );
    }

    let rollups = &report["rollups"];
    for f in rollups["functions"].as_array().expect("function rollups") {
        let id = f["function"].as_str().expect("a function");
        assert_eq!(
            f["counts"]["unmapped_element_count"],
            per_function.get(id).copied().unwrap_or(0),
            "{id}"
        );
    }
    let unmapped_elements = per_function.values().sum::<usize>();
    assert_eq!(
        rollups["target_crate"]["counts"]["unmapped_element_count"],
        unmapped_elements
    );
    eprintln!(
        "unmapped: {unmapped_elements} Source_Elements, {} goals",
        unmapped_ids.len() - unmapped_elements
    );
}
