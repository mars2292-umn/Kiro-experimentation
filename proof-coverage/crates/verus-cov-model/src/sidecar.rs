//! The sidecar: what the patched Verus of the primary Verus_Driver writes
//! (task 22.6; design, Verus_Driver and Implementation language and stack;
//! Spikes 1, 4, 5 and 6).
//!
//! The patched Verus (`crates/verus-cov-verus/primary-patch/`) depends on
//! this module by path and is built with the pinned Verus revision's own
//! toolchain, so it uses only `serde` and `serde_json`. It writes the
//! sidecar into the directory named by [`SIDECAR_DIR_ENV`] when that
//! variable is set; with it unset the patched Verus behaves as the release.
//!
//! # Files
//!
//! - [`ELEMENTS_FILE`]: one [`ElementsFile`], the Source_Elements Verus found
//!   in VIR for each function of the crate, keyed by their VIR span ids,
//!   with spans and macro expansion chains (Spike 1, OQ-4 and OQ-5).
//! - One [`QueryFile`] per AIR context (a module bucket, or a spun-off
//!   query), named [`QUERY_FILE_PREFIX`]`<n>.json`: the SMT-LIB text sent to
//!   Z3, cut into the context shared by the queries and one labeled body per
//!   query, with the goal-label map and the attribution of every assertion.
//!
//! # Queries
//!
//! A query is the `CheckValid` query as Verus sent it to its first
//! `check-sat` (Spike 5, Decision 4): the text of its [`ChunkPrefix`]es
//! followed by its `body`. Only declarations, assertions and option
//! settings are kept: `check-sat`, `get-info`, `get-model`, `push` and `pop`
//! commands and the `rlimit` settings are left out, so the text can be
//! replayed in a fresh solver context (Spike 3). The query's `rlimit` is
//! recorded apart. The negated goal is the last assertion of the body and
//! starts at `goal_offset`; the body before it holds the query's local
//! axioms (fuel, type-parameter bounds, parameter type constraints and the
//! requires clauses), which is the Precondition_Check query of a function's
//! main body query (Spike 6; Requirement 14.1).
//!
//! # Labels
//!
//! The patched Verus names the Label of the VIR element with span id `n`
//! [`vir_label`]`(n)`. Every hypothesis owned by elements is guarded by the
//! conjunction of their Labels in [`guard_set`] order, `(=> L h)` or
//! `(=> (and L1 .. Ln) h)`. The Verus_Driver maps VIR elements to the
//! SourceModel's elements and renames the Labels to the core Labeler's
//! names (`verus-cov-core` `labeler::label_for`).
//!
//! # Attribution
//!
//! Each assertion that can constrain a Check is listed as a [`Hypothesis`]
//! with its [`HypothesisClass`]: the Prelude by the rule of Requirement 5.10
//! (Spike 6), Verus's control-flow `assume false`, a Hypothesis with the
//! Labels guarding it, or an assertion whose Prelude membership could not be
//! decided (Requirement 5.8). The negated goal is not listed.

use serde::{Deserialize, Serialize};
use std::fmt;

/// The version of the format below. A reader rejects any other version.
/// Version 2 added the goals' `source_callsite` and `expansion_chain`;
/// version 3 the functions' `outside_trait_requires`; version 4 the element
/// kinds `body_requires` and `body_ensures`; version 5 the query files'
/// `spinoff`.
pub const SIDECAR_VERSION: u32 = 7;

/// The environment variable naming the sidecar directory.
pub const SIDECAR_DIR_ENV: &str = "VERUS_COV_DIR";

/// The environment variable naming the Tracked_Crates (Requirement 27):
/// crate names as Verus writes them, separated by commas. The patched Verus
/// guards each ensures clause of their functions, where the crate it
/// verifies imports them, with a Label of its own, and lists those clauses
/// in [`ElementsFile::external`].
pub const TRACK_ENV: &str = "VERUS_COV_TRACK";

/// The VIR span id part of the Label of a Tracked_Crate's element: span ids
/// are unique within one crate only, so the number of the crate (its
/// position in [`TRACK_ENV`], from 0) goes above them.
pub fn external_label_id(crate_index: usize, span_id: u64) -> u64 {
    ((crate_index as u64 + 1) << 40) | span_id
}

/// The same for the body of a Tracked_Crate's spec function, from the
/// function's span id: span ids stay below 2^38.
pub fn external_body_label_id(crate_index: usize, span_id: u64) -> u64 {
    external_label_id(crate_index, span_id) | (1 << 38)
}

/// The same for a Tracked_Crate's broadcast lemma, from the function's span
/// id.
pub fn external_broadcast_label_id(crate_index: usize, span_id: u64) -> u64 {
    external_label_id(crate_index, span_id) | (1 << 39)
}

/// [`ExternalElement::kind`] of an ensures clause.
pub const EXTERNAL_ENSURES: &str = "ensures";
/// [`ExternalElement::kind`] of the body of a spec function: every axiom
/// Verus derives from the body, under one Label.
pub const EXTERNAL_SPEC_BODY: &str = "spec_body";
/// [`ExternalElement::kind`] of a broadcast lemma: the fact Verus adds
/// where the lemma is in use, under one Label.
pub const EXTERNAL_BROADCAST: &str = "broadcast";

/// The elements file in the sidecar directory.
pub const ELEMENTS_FILE: &str = "elements.json";

/// The prefix of each query file name: `queries-<n>.json`.
pub const QUERY_FILE_PREFIX: &str = "queries-";

/// The prefix of the Labels the patched Verus declares.
pub const VIR_LABEL_PREFIX: &str = "cov%v";

/// The Label of the VIR element with span id `id`.
pub fn vir_label(id: u64) -> String {
    format!("{VIR_LABEL_PREFIX}{id}")
}

/// The VIR span id of a Label made by [`vir_label`].
pub fn vir_label_id(label: &str) -> Option<u64> {
    let digits = label.strip_prefix(VIR_LABEL_PREFIX)?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// The Labels guarding one hypothesis, in the order the guard lists them:
/// sorted by byte value, each once.
///
/// This is the guard rule of the core Labeler (`verus-cov-core`,
/// `labeler.rs`, `label_query`: the Labels of a Hypothesis's labeled owners,
/// as a set in Label order), restated here because the patched Verus cannot
/// depend on `verus-cov-core`. The workspace test
/// `crates/verus-cov-verus/tests/primary_guard_rule.rs` compares the two on
/// shared fixtures.
pub fn guard_set<I, S>(labels: I) -> Vec<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut v: Vec<String> = labels.into_iter().map(|s| s.as_ref().to_owned()).collect();
    v.sort();
    v.dedup();
    v
}

// ---------------------------------------------------------------------------
// Spans as Verus writes them
// ---------------------------------------------------------------------------

/// A span in Verus's text form, `file:l:c: l:c (#ctxt)`: lines and columns
/// from 1, end exclusive, the file as rustc names it (relative to the
/// directory Verus ran in, for a relative crate root).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VerusSpan {
    pub file: String,
    pub start_line: u32,
    pub start_col: u32,
    pub end_line: u32,
    pub end_col: u32,
}

impl VerusSpan {
    /// Parses `file:l:c: l:c` with an optional ` (#n)` suffix. `None` for
    /// any other text, such as `no location`.
    pub fn parse(s: &str) -> Option<Self> {
        let s = match s.rfind(" (#") {
            Some(i) if s.ends_with(')') => &s[..i],
            _ => s,
        };
        let (start, end) = s.rsplit_once(": ")?;
        let mut parts = start.rsplitn(3, ':');
        let start_col = parts.next()?.parse().ok()?;
        let start_line = parts.next()?.parse().ok()?;
        let file = parts.next()?.to_owned();
        let (end_line, end_col) = end.split_once(':')?;
        let span = VerusSpan {
            file,
            start_line,
            start_col,
            end_line: end_line.parse().ok()?,
            end_col: end_col.parse().ok()?,
        };
        let ok = !span.file.is_empty()
            && span.start_line > 0
            && span.start_col > 0
            && (span.start_line, span.start_col) <= (span.end_line, span.end_col);
        ok.then_some(span)
    }

    /// Whether `other` lies inside this span (same file, start not before,
    /// end not after).
    pub fn contains(&self, other: &VerusSpan) -> bool {
        self.file == other.file
            && (self.start_line, self.start_col) <= (other.start_line, other.start_col)
            && (other.end_line, other.end_col) <= (self.end_line, self.end_col)
    }
}

impl fmt::Display for VerusSpan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}:{}: {}:{}",
            self.file, self.start_line, self.start_col, self.end_line, self.end_col
        )
    }
}

// ---------------------------------------------------------------------------
// The elements file
// ---------------------------------------------------------------------------

/// The Source_Elements of the crate as VIR has them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElementsFile {
    pub version: u32,
    /// The name Verus gives the crate: the first segment of its paths.
    pub crate_name: String,
    /// The directory Verus ran in, against which relative span files are
    /// read.
    pub working_dir: String,
    /// In VIR order.
    pub functions: Vec<FunctionElements>,
    /// The Tracked_Crates ([`TRACK_ENV`]), in the order given.
    #[serde(default)]
    pub tracked_crates: Vec<String>,
    /// The ensures clauses of the Tracked_Crates' functions that this crate
    /// imports, in VIR order; empty when no crate is tracked.
    #[serde(default)]
    pub external: Vec<ExternalElement>,
}

/// One ensures clause of a function of a Tracked_Crate (Requirement 27).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalElement {
    /// [`EXTERNAL_ENSURES`], [`EXTERNAL_SPEC_BODY`] or
    /// [`EXTERNAL_BROADCAST`]. For the last two `index` is 0 and `span` is
    /// the function's.
    pub kind: String,
    /// The Label that guards the clause in this run's queries:
    /// `vir_label(external_label_id(..))`.
    pub label: String,
    /// The Tracked_Crate, as Verus names it.
    pub crate_name: String,
    /// Verus's name of the function (`lemmas::m::f`).
    pub function: String,
    /// Whether the clause is a `default_ensures` clause of a trait method.
    pub default_ensures: bool,
    /// The clause's position among the function's ensures clauses (the
    /// `default_ensures` clauses after the others), from 0.
    pub index: u32,
    /// The clause's span as the Tracked_Crate's own compilation wrote it
    /// (Verus text form): the file is relative to the directory that
    /// compilation ran in, when rustc was given a relative path.
    pub span: String,
}

/// One function of the crate with a body or a specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionElements {
    /// Verus's name of the function, as in the query comments
    /// (`lib::m::f`, `lib::impl&%0::g`).
    pub function: String,
    /// The function's span (Verus text form).
    pub span: Option<String>,
    /// Outer elements before the elements inside them.
    pub elements: Vec<VirElement>,
    /// For a trait method implementation whose trait method is declared in
    /// another crate, the number of requires clauses of that declaration,
    /// which the function inherits and which are not Source_Elements
    /// (Requirements 14.1, 15.7); `None` for any other function, or when the
    /// declaration is not in Verus's crate.
    pub outside_trait_requires: Option<u32>,
}

/// The kind of a VIR element (Spike 1, Decision 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VirElementKind {
    Requires,
    Ensures,
    /// A `default_ensures` clause of a trait method.
    EnsuresDefault,
    /// A decreases clause of the function.
    Decreases,
    /// A `let` statement.
    StmtDecl,
    /// An expression statement.
    StmtExpr,
    /// An `assume` statement.
    StmtExprAssume,
    /// A block's tail expression.
    Tail,
    /// A loop invariant clause.
    Invariant,
    /// A loop decreases clause.
    LoopDecreases,
    /// A requires clause of a closure, or of an assert-by proof that Verus
    /// checks in a query of its own (`nonlinear_arith`, `bit_vector`).
    BodyRequires,
    /// An ensures clause of a closure.
    BodyEnsures,
}

/// One Source_Element of a function, as a VIR node with a span id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VirElement {
    /// The VIR span id: unique within the run, not stable across runs.
    pub vir_id: u64,
    /// `vir_label(vir_id)`.
    pub label: String,
    pub kind: VirElementKind,
    /// The number of other elements of the function that contain it.
    pub depth: u32,
    /// The node's span as rustc gives it (Verus text form); for code from a
    /// macro_rules expansion this is inside the macro definition.
    pub span: Option<String>,
    /// rustc's `source_callsite` of the span: the outermost invocation site
    /// for expanded code, the span itself otherwise.
    pub source_callsite: Option<String>,
    pub from_expansion: bool,
    /// The expansions that produced the span, innermost first.
    pub expansion_chain: Vec<Expansion>,
}

/// One macro expansion step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Expansion {
    /// rustc's expansion kind, such as `Macro(Bang, "check_gt")`.
    pub kind: String,
    /// The macro's name, when the expansion is a macro.
    pub macro_name: Option<String>,
    /// Whether the macro is a `macro_rules!` macro.
    pub is_macro_rules: bool,
    pub call_site: Option<String>,
    pub def_site: Option<String>,
}

// ---------------------------------------------------------------------------
// Query files
// ---------------------------------------------------------------------------

/// The queries of one AIR context.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryFile {
    pub version: u32,
    /// The file's own name without `.json`: the source of its queries'
    /// keys.
    pub source: String,
    /// Verus's name of the bucket (the module), with the spun-off query's
    /// suffix for a spun-off file.
    pub bucket: String,
    /// Whether the file holds one spun-off query: an assert-by or a function
    /// that Verus checks in an AIR context of its own (`nonlinear_arith`,
    /// `bit_vector`, `spinoff_prover`). Such a query carries its function's
    /// `Function-Def` comment, but it is not the function's main body
    /// query.
    pub spinoff: bool,
    /// The text sent outside every query, one chunk per solver scope level
    /// that was open; a query's context is a prefix of some chunks.
    pub chunks: Vec<ContextChunk>,
    /// In the order Verus checked them.
    pub queries: Vec<SidecarQuery>,
}

/// Text sent to the solver at one scope level, with its assertions'
/// attribution, in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextChunk {
    pub text: String,
    pub hypotheses: Vec<Hypothesis>,
}

/// The first `text_len` bytes of a chunk, which hold its first
/// `hypotheses` assertions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChunkPrefix {
    pub chunk: usize,
    pub text_len: usize,
    pub hypotheses: usize,
}

/// One query as Verus first checked it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidecarQuery {
    /// The position of the query in its file, from 0.
    pub ordinal: u32,
    /// Verus's kind of query: `Function-Def`, `Spec-Termination`,
    /// `Function-Recommends`, ...
    pub description: String,
    /// Verus's name of the function verified.
    pub function: String,
    /// The function's span (Verus text form).
    pub location: Option<String>,
    /// The `rlimit` Verus set for the first check; `None` when unlimited.
    pub rlimit: Option<u64>,
    /// The context, in order.
    pub context: Vec<ChunkPrefix>,
    /// The query's own text, through the negated goal.
    pub body: String,
    /// Where the negated goal's assertion starts in `body`.
    pub goal_offset: usize,
    /// The body's assertions other than the negated goal, in order.
    pub hypotheses: Vec<Hypothesis>,
    /// In label order.
    pub goals: Vec<SidecarGoal>,
    /// Labels of elements with a hypothesis the patch could not guard, with
    /// the construct kind (Requirement 5.6).
    pub unlabelable: Vec<Unlabelable>,
}

/// How an assertion is attributed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HypothesisClass {
    /// Prelude by the rule of Requirement 5.10.
    Prelude,
    /// Verus's `assume false` that encodes control flow (after a return,
    /// break or continue): not a Hypothesis (Spike 1, OQ-2).
    ControlFlow,
    /// A Hypothesis guarded by `labels`.
    Hypothesis,
    /// Prelude membership not determined: an Unattributed_Hypothesis
    /// (Requirements 5.7, 5.8).
    Uncertain,
}

/// One assertion of a query other than the negated goal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hypothesis {
    pub class: HypothesisClass,
    /// The guard's Labels, in [`guard_set`] order; empty unless `class` is
    /// `Hypothesis`.
    pub labels: Vec<String>,
    /// Where the assertion comes from, for diagnostics: `requires`,
    /// `assume`, `assign`, `local-axiom`, `ensures`, or the context section.
    pub origin: String,
}

/// One goal: `%%location_label%%<label>` of its query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidecarGoal {
    pub label: u32,
    /// The goal's error note, unchanged.
    pub note: String,
    /// For a precondition goal, the SMT head `req%<callee>` of the callee
    /// whose precondition it is.
    pub callee: Option<String>,
    /// The goal's span (Verus text form, with its ` (#n)` syntax context).
    pub span: Option<String>,
    /// rustc's `source_callsite` of the span: the outermost invocation site
    /// for a span from a macro expansion, the span itself for one written
    /// directly; `None` when the span is unknown or its expansion could not
    /// be read (a span Verus made that no VIR node of the crate carries).
    pub source_callsite: Option<String>,
    /// The expansions that produced the span, innermost first, as for a
    /// [`VirElement`]: the patched Verus reads them on the rustc thread for
    /// every VIR span of the crate's functions and looks the goal's span up.
    pub expansion_chain: Vec<Expansion>,
    /// 32 or 64 for a goal checked once per pointer width.
    pub pointer_width: Option<u8>,
}

/// An element with a hypothesis the patch could not guard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unlabelable {
    pub label: String,
    pub construct: String,
}

/// A sidecar that does not hold together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SidecarError {
    /// A file of another format version.
    Version { found: u32 },
    /// A chunk prefix outside its chunk, or a goal offset outside the body.
    OutOfRange { query: u32, what: String },
}

impl fmt::Display for SidecarError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SidecarError::Version { found } => write!(
                f,
                "sidecar format version {found}, expected {SIDECAR_VERSION}"
            ),
            SidecarError::OutOfRange { query, what } => {
                write!(f, "query {query} of the sidecar: {what} out of range")
            }
        }
    }
}

impl std::error::Error for SidecarError {}

impl QueryFile {
    /// Checks the version and that every query's prefixes and goal offset
    /// lie inside their texts.
    pub fn validate(&self) -> Result<(), SidecarError> {
        if self.version != SIDECAR_VERSION {
            return Err(SidecarError::Version {
                found: self.version,
            });
        }
        for q in &self.queries {
            let bad = |what: String| SidecarError::OutOfRange {
                query: q.ordinal,
                what,
            };
            for p in &q.context {
                let c = self
                    .chunks
                    .get(p.chunk)
                    .ok_or_else(|| bad(format!("chunk {}", p.chunk)))?;
                if p.text_len > c.text.len() || !c.text.is_char_boundary(p.text_len) {
                    return Err(bad(format!(
                        "text length {} of chunk {}",
                        p.text_len, p.chunk
                    )));
                }
                if p.hypotheses > c.hypotheses.len() {
                    return Err(bad(format!("hypotheses of chunk {}", p.chunk)));
                }
            }
            if q.goal_offset > q.body.len() || !q.body.is_char_boundary(q.goal_offset) {
                return Err(bad("goal offset".into()));
            }
        }
        Ok(())
    }

    /// The context text of a query. The file must be valid.
    pub fn context_text(&self, q: &SidecarQuery) -> String {
        let mut s = String::new();
        for p in &q.context {
            s.push_str(&self.chunks[p.chunk].text[..p.text_len]);
        }
        s
    }

    /// The assertions of a query's context and body, in order. The file
    /// must be valid.
    pub fn hypotheses<'a>(&'a self, q: &'a SidecarQuery) -> impl Iterator<Item = &'a Hypothesis> {
        q.context
            .iter()
            .flat_map(|p| self.chunks[p.chunk].hypotheses[..p.hypotheses].iter())
            .chain(q.hypotheses.iter())
    }
}

impl ElementsFile {
    /// Checks the version.
    pub fn validate(&self) -> Result<(), SidecarError> {
        if self.version == SIDECAR_VERSION {
            Ok(())
        } else {
            Err(SidecarError::Version {
                found: self.version,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vir_labels_round_trip() {
        assert_eq!(vir_label(42), "cov%v42");
        assert_eq!(vir_label_id("cov%v42"), Some(42));
        assert_eq!(vir_label_id("cov%v"), None);
        assert_eq!(vir_label_id("cov%v4x"), None);
        assert_eq!(vir_label_id("cov%crate"), None);
    }

    #[test]
    fn guard_set_sorts_and_dedups() {
        assert_eq!(
            guard_set(["cov%v9", "cov%v10", "cov%v9"]),
            vec!["cov%v10", "cov%v9"]
        );
        assert!(guard_set(Vec::<String>::new()).is_empty());
    }

    #[test]
    fn verus_spans_parse() {
        let s = VerusSpan::parse("src/lib.rs:12:5: 14:6 (#0)").unwrap();
        assert_eq!(
            (s.file.as_str(), s.start_line, s.start_col),
            ("src/lib.rs", 12, 5)
        );
        assert_eq!((s.end_line, s.end_col), (14, 6));
        assert_eq!(s.to_string(), "src/lib.rs:12:5: 14:6");
        assert_eq!(
            VerusSpan::parse("lib.rs:1:1: 1:2"),
            Some(VerusSpan {
                file: "lib.rs".into(),
                start_line: 1,
                start_col: 1,
                end_line: 1,
                end_col: 2,
            })
        );
        // A Windows-style path keeps its colon.
        assert_eq!(
            VerusSpan::parse("C:\\a\\lib.rs:3:1: 3:9").unwrap().file,
            "C:\\a\\lib.rs"
        );
        assert_eq!(VerusSpan::parse("no location"), None);
        assert_eq!(VerusSpan::parse("lib.rs:2:1: 1:1"), None);
        let outer = VerusSpan::parse("a.rs:1:1: 9:1").unwrap();
        assert!(outer.contains(&VerusSpan::parse("a.rs:2:1: 3:1").unwrap()));
        assert!(!outer.contains(&VerusSpan::parse("b.rs:2:1: 3:1").unwrap()));
    }

    fn file() -> QueryFile {
        let h = |class, labels: &[&str]| Hypothesis {
            class,
            labels: labels.iter().map(|s| s.to_string()).collect(),
            origin: "t".into(),
        };
        QueryFile {
            version: SIDECAR_VERSION,
            source: "queries-0".into(),
            bucket: "root".into(),
            spinoff: false,
            chunks: vec![ContextChunk {
                text: "(declare-const a Bool)\n(assert a)\n(assert b)\n".into(),
                hypotheses: vec![
                    h(HypothesisClass::Prelude, &[]),
                    h(HypothesisClass::Uncertain, &[]),
                ],
            }],
            queries: vec![SidecarQuery {
                ordinal: 0,
                description: "Function-Def".into(),
                function: "lib::f".into(),
                location: None,
                rlimit: Some(30_000_000),
                context: vec![ChunkPrefix {
                    chunk: 0,
                    text_len: 34,
                    hypotheses: 1,
                }],
                body: "(assert (=> cov%v1 c))\n(assert (not g))\n".into(),
                goal_offset: 23,
                hypotheses: vec![h(HypothesisClass::Hypothesis, &["cov%v1"])],
                goals: vec![],
                unlabelable: vec![],
            }],
        }
    }

    #[test]
    fn query_text_and_hypotheses_follow_the_prefixes() {
        let f = file();
        f.validate().unwrap();
        let q = &f.queries[0];
        assert_eq!(f.context_text(q), "(declare-const a Bool)\n(assert a)\n");
        let classes: Vec<HypothesisClass> = f.hypotheses(q).map(|h| h.class).collect();
        assert_eq!(
            classes,
            [HypothesisClass::Prelude, HypothesisClass::Hypothesis]
        );
        assert!(q.body[q.goal_offset..].starts_with("(assert (not g))"));
        let json = serde_json::to_string(&f).unwrap();
        assert_eq!(serde_json::from_str::<QueryFile>(&json).unwrap(), f);
    }

    #[test]
    fn validation_rejects_bad_files() {
        let mut f = file();
        f.version = 0;
        assert_eq!(f.validate(), Err(SidecarError::Version { found: 0 }));
        let mut f = file();
        f.queries[0].context[0].text_len = 1000;
        assert!(matches!(f.validate(), Err(SidecarError::OutOfRange { .. })));
        let mut f = file();
        f.queries[0].goal_offset = 1000;
        assert!(matches!(f.validate(), Err(SidecarError::OutOfRange { .. })));
    }
}
