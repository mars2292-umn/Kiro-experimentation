//! The pinned Verus and Z3 configuration (task 2.8).
//!
//! Everything here is tied to one Verus commit and was measured by the
//! integration spikes (`spikes/*/FINDINGS.md`, summarized in
//! `spikes/DECISIONS.md`). The user adopted every spike recommendation on
//! 2026-12-03. Adding a Verus version means re-running the spike reproducers,
//! regenerating `spikes/07-source-model/known_attributes.txt`, and checking
//! the note strings of [`GOAL_NOTE_RULES`] against that version's source.

use verus_cov_model::obligation::ObligationKind;

// ---------------------------------------------------------------------------
// Supported versions (Requirements 20.1, 20.5, 20.6; Spike 7, D-22)
// ---------------------------------------------------------------------------

/// How Verus_Cov obtains labeled queries from one Verus version (Spike 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntegrationApproach {
    /// A patched build of that Verus commit writes the sidecar (primary).
    PatchedVerus,
    /// SMT-text capture with `--log smt` (fallback, `fallback::FallbackDriver`):
    /// requires and ensures axioms are attributed from the log text, but no
    /// Hypothesis inside a body is, so most obligations stay
    /// Assumed_Necessary; documented but not selected at 426d8b0.
    SmtTextCapture,
}

/// One supported Verus version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SupportedVerus {
    /// The `verus.version` field of `verus --version --output-json`.
    pub version: &'static str,
    /// The `verus.commit` field of the same output.
    pub commit: &'static str,
    pub approach: IntegrationApproach,
    /// SHA-256 of the patch of this version in `primary-patch/`, for an
    /// entry with [`IntegrationApproach::PatchedVerus`]; else empty.
    pub patch_sha256: &'static str,
}

/// The supported Verus versions (Spike 7, D-22): the pinned one, on which
/// the tool was developed and measured, and since 2026-12-05 one newer
/// commit that the patch was ported to (`primary-patch/PORTING.md`). There
/// is no override option.
pub const SUPPORTED_VERUS: &[SupportedVerus] = &[
    SupportedVerus {
        version: "0.2026.10.04.426d8b0",
        commit: "426d8b01e7ffb910a36c15e1f870ff985bb61eef",
        approach: IntegrationApproach::PatchedVerus,
        patch_sha256: VERUS_PATCH_SHA256,
    },
    SupportedVerus {
        version: "0.2026.12.05.6b7d896",
        commit: "6b7d8968a571dbbd0bf17b812a20c444e8b849eb",
        approach: IntegrationApproach::PatchedVerus,
        patch_sha256: VERUS_PATCH_SHA256_6B7D896,
    },
];

/// Which build of a supported Verus version is installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerusBuild {
    /// The release build: `verus --version` reports the version exactly.
    Release,
    /// The build of `primary-patch/build.sh`: the pinned commit with
    /// `primary-patch/verus.patch` applied. vargo appends
    /// [`PATCHED_VERSION_SUFFIX`] to the version of a build from a modified
    /// tree; the commit stays the pinned one.
    Patched,
}

/// The suffix vargo appends to the version of a build from a modified tree.
pub const PATCHED_VERSION_SUFFIX: &str = ".dirty";

/// The file `primary-patch/build.sh` writes beside the patched Verus: the
/// SHA-256 (lower-case hex) of the patch the build applied.
pub const PATCH_SHA256_FILE: &str = "PATCH_SHA256";

/// SHA-256 of `primary-patch/verus.patch`, the patch whose sidecar the
/// primary driver reads. A Verus reporting [`PATCHED_VERSION_SUFFIX`] is
/// accepted only when its [`PATCH_SHA256_FILE`] holds this hash, so a Verus
/// modified in any other way, or built from another revision of the patch,
/// is refused. A test checks the constant against the committed patch:
/// changing the patch means updating it (and rebuilding).
pub const VERUS_PATCH_SHA256: &str =
    "5b18b5b869b4044704ec17db776cb18e755be1e709fe8b0cda58354cfb5c5ffb";

/// SHA-256 of `primary-patch/verus-0.2026.12.05.6b7d896.patch`, the patch
/// ported to the second supported commit.
pub const VERUS_PATCH_SHA256_6B7D896: &str =
    "39c5a4e90849ed1ecba0a4fd05cbdcc837fc8e7b179af3c070c418d46fd0d9d0";

/// Why a detected Verus is not usable, when its version and commit name a
/// supported entry or its patched build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildRefusal {
    /// The version and commit match no supported entry.
    UnsupportedVersion,
    /// The release build of an entry whose approach needs the patched build.
    ReleaseNeedsPatch(&'static SupportedVerus),
    /// A modified build of a supported commit whose [`PATCH_SHA256_FILE`] is
    /// missing or holds another hash (`found`).
    PatchMismatch {
        entry: &'static SupportedVerus,
        found: Option<String>,
    },
}

/// The supported entry and build for what `verus --version --output-json`
/// reports, given the content of [`PATCH_SHA256_FILE`] beside the executable
/// (`None` when absent or unreadable).
///
/// - The exact version and commit of an entry: its release build, usable
///   only for [`IntegrationApproach::SmtTextCapture`].
/// - The version with [`PATCHED_VERSION_SUFFIX`] and the same commit, for an
///   entry with [`IntegrationApproach::PatchedVerus`]: the patched build,
///   usable only when the patch hash is the entry's `patch_sha256`.
/// - Anything else is unsupported.
pub fn supported_build(
    version: &str,
    commit: &str,
    patch_sha256: Option<&str>,
) -> Result<(&'static SupportedVerus, VerusBuild), BuildRefusal> {
    if let Some(entry) = supported_verus(version, commit) {
        return match entry.approach {
            IntegrationApproach::SmtTextCapture => Ok((entry, VerusBuild::Release)),
            IntegrationApproach::PatchedVerus => Err(BuildRefusal::ReleaseNeedsPatch(entry)),
        };
    }
    let entry = version
        .strip_suffix(PATCHED_VERSION_SUFFIX)
        .and_then(|v| supported_verus(v, commit))
        .filter(|e| e.approach == IntegrationApproach::PatchedVerus)
        .ok_or(BuildRefusal::UnsupportedVersion)?;
    let found = patch_sha256.map(str::trim);
    if found == Some(entry.patch_sha256) {
        Ok((entry, VerusBuild::Patched))
    } else {
        Err(BuildRefusal::PatchMismatch {
            entry,
            found: found.map(str::to_owned),
        })
    }
}

/// The supported Z3 versions: the one this Verus accepts (`Z3_VERSION` in
/// `cargo-verus-toolchains/src/external_deps.rs`).
pub const SUPPORTED_Z3_VERSIONS: &[&str] = &["4.16.0"];

/// The supported Verus entry whose version and commit both match what the
/// installed Verus reports, if any.
pub fn supported_verus(version: &str, commit: &str) -> Option<&'static SupportedVerus> {
    SUPPORTED_VERUS
        .iter()
        .find(|v| v.version == version && v.commit == commit)
}

/// Whether a Z3 version string, as Z3 answers `(get-info :version)`, is
/// supported.
pub fn z3_version_supported(version: &str) -> bool {
    SUPPORTED_Z3_VERSIONS.contains(&version)
}

/// The arguments that make Verus print its version as JSON:
/// `{"verus": {"version": .., "commit": .., ..}}` (Spike 7, 5.2).
pub const VERUS_VERSION_ARGS: [&str; 2] = ["--version", "--output-json"];

/// The command whose reply, `(:version "4.16.0")`, gives the Z3 version.
/// Verus sends the same command; `z3 --version` prints a different format.
pub const Z3_VERSION_COMMAND: &str = "(get-info :version)";

// ---------------------------------------------------------------------------
// Locating Z3 (Spike 7, 5.1)
// ---------------------------------------------------------------------------

/// The environment variable through which Verus is told which Z3 to run.
/// Verus_Cov resolves Z3 itself, checks its version and hash, sets this
/// variable for Verus to the same executable, and runs its own Checks with
/// it (Requirements 19.3, 19.5, 20.5).
pub const Z3_PATH_ENV: &str = "VERUS_Z3_PATH";

/// The Z3 executable name.
pub const Z3_EXECUTABLE: &str = "z3";

/// Where Z3 is looked for, in the order Verus uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Z3Location {
    /// [`Z3_PATH_ENV`], when set.
    EnvironmentVariable,
    /// `z3` in the directory of the `verus` executable.
    BesideVerus,
    /// `z3` on the search path.
    SearchPath,
}

/// The Z3 lookup order.
pub const Z3_LOOKUP_ORDER: [Z3Location; 3] = [
    Z3Location::EnvironmentVariable,
    Z3Location::BesideVerus,
    Z3Location::SearchPath,
];

/// The arguments Verus starts Z3 with (`air/src/smt_process.rs`).
pub const Z3_ARGS: [&str; 2] = ["-smt2", "-in"];

// ---------------------------------------------------------------------------
// Arguments Verus_Cov adds (D-9, Spikes 4, 5, 7)
// ---------------------------------------------------------------------------
//
// Verus_Cov adds no thread, spinoff, pruning or multiple-errors flag: they
// change no query text (threads), or change Verus's verdict and cost
// (spinoff), or have no switch (pruning), or matter only in a failing run
// (multiple errors) (Spike 5). It adds only capture arguments, each recorded
// in the Coverage_Report apart from the Verus_Arguments.

/// Machine-readable verification results. Added only when the Verus_Arguments
/// do not already contain it: Verus rejects a duplicate (Spike 5).
pub const OUTPUT_JSON_ARG: &str = "--output-json";

/// One JSON diagnostic per stderr line: the per-failure data that
/// `--output-json` does not carry (Spike 4, 3.2).
pub const ERROR_FORMAT_ARG: &str = "--error-format=json";

/// Followed by a private temporary path: rustc dep-info, the Source_File set
/// (Spike 7, 1.4).
pub const EMIT_DEP_INFO_ARG_PREFIX: &str = "--emit=dep-info=";

/// Fallback driver only: log the SMT queries.
pub const LOG_SMT_ARGS: [&str; 2] = ["--log", "smt"];

/// Fallback driver only, followed by a private temporary directory. Always
/// explicit, because Verus deletes its log directory when it starts, and the
/// default `.verus-log` is in the user's working directory (Spike 5).
pub const LOG_DIR_ARG: &str = "--log-dir";

// ---------------------------------------------------------------------------
// Solver settings for each Check (Spikes 2 and 3)
// ---------------------------------------------------------------------------

/// The Z3 option that carries the Solver_Seed. Only this seed changes
/// results; `sat.random_seed` and `nlsat.seed` alone changed nothing
/// (Spike 3). The seed is sent as a plain decimal integer.
pub const SEED_OPTION: &str = "smt.random_seed";

/// The Z3 option that carries the Resource_Limit. It is set immediately
/// before each `check-sat-assuming` and reset to 0 (unlimited) immediately
/// after Z3's answer, before any other command (Spike 2).
pub const RLIMIT_OPTION: &str = "rlimit";

/// Each Check runs in a fresh solver context: `(reset)` and the whole query
/// re-sent, never inside a `push` (Spike 3). No `smt.threads` and no Z3
/// `timeout` are set; the Time_Budget is enforced by stopping the process.
pub const RESET_COMMAND: &str = "(reset)";

/// Z3's `:reason-unknown` values that mean the Resource_Limit was hit
/// (Verus's own set, Spike 2).
pub const RLIMIT_REASONS_UNKNOWN: [&str; 3] =
    ["canceled", "max. resource limit exceeded", "unknown"];

/// The prefix of the `:reason-unknown` value that means Z3 gave up, which
/// is the result unknown (Spike 2).
pub const INCOMPLETE_REASON_PREFIX: &str = "(incomplete";

/// The `:reason-unknown` value after an interrupt that Verus_Cov sent, which
/// is the result stopped (Spike 2, Requirement 9.2).
pub const INTERRUPTED_REASON: &str = "interrupted from keyboard";

// ---------------------------------------------------------------------------
// Queries that yield Proof_Obligations (Spikes 4 and 5)
// ---------------------------------------------------------------------------

/// The suffix Verus appends to the description of a query re-run for
/// profiling.
pub const PROFILE_RERUN_SUFFIX: &str = "-Profile-Rerun";

/// Query descriptions (the `;; <description> <fn>` comment, or Verus's
/// `Op::to_air_comment`) whose goals are not Proof_Obligations: recommends
/// checks cannot fail the run, and expand-errors queries are re-checks
/// (Requirement 6.1).
pub const NON_OBLIGATION_QUERIES: [&str; 2] = ["Function-Recommends", "Function-Expand-Errors"];

/// Whether the goals of a query with this description kind (`Function-Def`,
/// `Spec-Termination`, `Function-Recommends`, ...) are Proof_Obligations.
pub fn query_yields_obligations(description_kind: &str) -> bool {
    !description_kind.ends_with(PROFILE_RERUN_SUFFIX)
        && !NON_OBLIGATION_QUERIES.contains(&description_kind)
}

// ---------------------------------------------------------------------------
// Goal classifier (Spike 4, Decision 1; Requirement 6.10)
// ---------------------------------------------------------------------------

/// How a rule matches a goal's note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteMatch {
    Exact(&'static str),
    /// For notes Verus formats with a variable part.
    Prefix(&'static str),
}

impl NoteMatch {
    pub fn matches(self, note: &str) -> bool {
        match self {
            NoteMatch::Exact(s) => note == s,
            NoteMatch::Prefix(p) => note.starts_with(p),
        }
    }
}

/// One row of the classifier table: a note and the kind it gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GoalNoteRule {
    pub note: NoteMatch,
    pub kind: ObligationKind,
}

/// The note of every callee precondition goal (`vir/src/def.rs`
/// `PRECONDITION_FAILURE`). Its kind depends on the callee.
pub const PRECONDITION_NOTE: &str = "precondition not satisfied";

/// A callee whose precondition is an index bound (D-6: index preconditions
/// are bounds), in the two forms a driver sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndexCallee {
    /// The Verus path (`StmX::Call.fun` in the patched Verus).
    pub path: &'static str,
    /// The head of the goal expression in the SMT text, `req%<callee>.`.
    pub smt_req_head: &'static str,
}

/// The indexing callees. `Vec` indexing calls `vec_index` / `vec_index_mut`
/// (rule B1); other `Index`-trait indexing calls `Index::index` /
/// `IndexMut::index_mut` (rule B2).
pub const INDEX_CALLEES: [IndexCallee; 4] = [
    IndexCallee {
        path: "vstd::std_specs::vec::vec_index",
        smt_req_head: "req%vstd!std_specs.vec.vec_index.",
    },
    IndexCallee {
        path: "vstd::std_specs::vec::vec_index_mut",
        smt_req_head: "req%vstd!std_specs.vec.vec_index_mut.",
    },
    IndexCallee {
        path: "core::ops::index::Index::index",
        smt_req_head: "req%core!ops.index.Index.index.",
    },
    IndexCallee {
        path: "core::ops::index::IndexMut::index_mut",
        smt_req_head: "req%core!ops.index.IndexMut.index_mut.",
    },
];

/// Whether a callee, in either form, is an indexing callee.
pub fn is_index_callee(callee: &str) -> bool {
    INDEX_CALLEES
        .iter()
        .any(|c| c.path == callee || c.smt_req_head == callee)
}

/// The rows of the table after the precondition rules, in order (Spike 4,
/// Decision 1, rules 4 to 10). The rows are disjoint.
pub const GOAL_NOTE_RULES: &[GoalNoteRule] = &[
    // 4: built-in slice and array bounds check.
    rule(
        NoteMatch::Exact("precondition not met: index in bounds for this access"),
        ObligationKind::Bounds,
    ),
    // 5: overflow and underflow are one goal; signed division and remainder
    // overflow; shifts.
    rule(
        NoteMatch::Exact("possible arithmetic underflow/overflow"),
        ObligationKind::ArithmeticOverflow,
    ),
    rule(
        NoteMatch::Prefix("possible overflow case for signed "),
        ObligationKind::ArithmeticOverflow,
    ),
    rule(
        NoteMatch::Exact("possible bit shift underflow/overflow"),
        ObligationKind::ArithmeticOverflow,
    ),
    // 6: a kind of its own (adopted 2026-12-03).
    rule(
        NoteMatch::Exact("possible division by zero"),
        ObligationKind::DivisionByZero,
    ),
    // 7.
    rule(
        NoteMatch::Exact("postcondition not satisfied"),
        ObligationKind::Postcondition,
    ),
    rule(
        NoteMatch::Exact("unable to prove post-condition of closure"),
        ObligationKind::Postcondition,
    ),
    // 8: `bitvector assertion not satisfied` carries
    // ` (with arch-size set to N bits)` in a per-width query. In a function
    // checked in bit-vector mode it is a postcondition instead
    // ([`classify_goal`], Requirement 6.10).
    rule(
        NoteMatch::Exact("assertion failed"),
        ObligationKind::Assertion,
    ),
    rule(
        NoteMatch::Exact("requires not satisfied"),
        ObligationKind::Assertion,
    ),
    rule(
        NoteMatch::Prefix(BIT_VECTOR_NOTE),
        ObligationKind::Assertion,
    ),
    rule(
        NoteMatch::Prefix(BIT_VECTOR_NOTE_6B7D896),
        ObligationKind::Assertion,
    ),
    // 9: "before loop" and "end of body" are two Proof_Obligations.
    rule(
        NoteMatch::Exact("invariant not satisfied before loop"),
        ObligationKind::LoopInvariant,
    ),
    rule(
        NoteMatch::Exact("invariant not satisfied at end of loop body"),
        ObligationKind::LoopInvariant,
    ),
    rule(
        NoteMatch::Exact("loop invariant not satisfied"),
        ObligationKind::LoopInvariant,
    ),
    // 10.
    rule(
        NoteMatch::Exact("could not prove termination"),
        ObligationKind::Termination,
    ),
    rule(
        NoteMatch::Exact("decreases not satisfied at end of loop"),
        ObligationKind::Termination,
    ),
    rule(
        NoteMatch::Exact("decreases not satisfied at continue"),
        ObligationKind::Termination,
    ),
    rule(
        NoteMatch::Exact("unable to show termination via `decreases_by` lemma"),
        ObligationKind::Termination,
    ),
];

const fn rule(note: NoteMatch, kind: ObligationKind) -> GoalNoteRule {
    GoalNoteRule { note, kind }
}

/// The note of a bit-vector query's goal, with or without the per-width
/// suffix.
pub const BIT_VECTOR_NOTE: &str = "bitvector assertion not satisfied";
/// The same note as Verus 0.2026.12.05.6b7d896 words it.
pub const BIT_VECTOR_NOTE_6B7D896: &str = "`bit_vector` assertion not satisfied";

/// The Obligation_Kind of a goal, from its note and, for a callee
/// precondition, its callee (Spike 4, Decision 1, first match wins).
///
/// `in_bit_vector_function` is whether the owning function is checked in
/// bit-vector mode (`SourceFunction::bit_vector`). Verus gives the goals of
/// such a function, which are its ensures clauses, the same note as the
/// goal of a `bit_vector` assert-by, so the note alone cannot tell them
/// apart: there the note gives a postcondition, elsewhere an assertion
/// (Requirement 6.10). An owning function that does not resolve counts as
/// not in bit-vector mode.
///
/// A note the table does not list gives `Unclassified`; the caller records
/// the Requirement 6.5 Diagnostic.
pub fn classify_goal(
    note: &str,
    callee: Option<&str>,
    in_bit_vector_function: bool,
) -> ObligationKind {
    if in_bit_vector_function
        && (note.starts_with(BIT_VECTOR_NOTE) || note.starts_with(BIT_VECTOR_NOTE_6B7D896))
    {
        return ObligationKind::Postcondition;
    }
    if note == PRECONDITION_NOTE {
        // Rules 1 to 3.
        return match callee {
            Some(c) if is_index_callee(c) => ObligationKind::Bounds,
            _ => ObligationKind::CalleePrecondition,
        };
    }
    GOAL_NOTE_RULES
        .iter()
        .find(|r| r.note.matches(note))
        .map_or(ObligationKind::Unclassified, |r| r.kind)
}

/// Whether an error message is the one Verus reports when a whole query
/// exceeds its rlimit: `<query description>: Resource limit (rlimit)
/// exceeded` (`rust_verify/src/verifier.rs`), followed at the pinned commit
/// by [`RLIMIT_PROFILE_HINT`], with or without it. Such a failure
/// has the function as its Goal_Element (Requirement 2.3).
pub fn is_rlimit_failure_message(message: &str) -> bool {
    let message = message.strip_suffix(RLIMIT_PROFILE_HINT).unwrap_or(message);
    message
        .strip_suffix(RLIMIT_FAILURE_SUFFIX)
        .is_some_and(|desc| !desc.is_empty())
}

const RLIMIT_FAILURE_SUFFIX: &str = ": Resource limit (rlimit) exceeded";

/// The hint the pinned Verus appends to a whole-query rlimit failure, as a
/// real run printed it: `function body check: Resource limit (rlimit)
/// exceeded; consider rerunning with --profile for more details`.
pub const RLIMIT_PROFILE_HINT: &str = "; consider rerunning with --profile for more details";

/// Notes of goals that Verus checks but the classifier gives no kind
/// (Spike 4 findings, the "unclassified" rows: type invariants, union
/// variants, `open_invariant` blocks, `no_unwind`, atomic updates and
/// invariant masks), from `vir/src` at the pinned commit.
///
/// Decided at checkpoint 3 (2026-12-03): in a failing run, an error with one
/// of these notes is a Failed_Obligation, like an error with a classified
/// note. The list is not proven complete: an error whose note is in neither
/// list still makes the run a Verus error.
pub const UNCLASSIFIED_GOAL_NOTES: &[NoteMatch] = &[
    // ast_to_sst.rs: type invariants.
    NoteMatch::Exact("constructed value may fail to meet its declared type invariant"),
    NoteMatch::Prefix("value may fail to meet its declared type invariant after mutation"),
    NoteMatch::Exact("value may fail to meet its declared type invariant after assignment"),
    // place_preconditions.rs: union fields.
    NoteMatch::Exact(
        "requirement not met: to access this field, the union must be in the correct variant",
    ),
    // ast_to_sst.rs: open_invariant blocks.
    NoteMatch::Exact("Cannot show invariant holds at end of block"),
    // sst_to_air.rs: no_unwind.
    NoteMatch::Exact("cannot show this call will not unwind, in function marked 'no_unwind'"),
    NoteMatch::Exact("cannot show this call will not unwind"),
    // sst_to_air.rs and ast_to_sst.rs: atomic updates.
    NoteMatch::Exact("cannot show the atomic update was committed"),
    NoteMatch::Exact("cannot show the atomic update was aborted"),
    NoteMatch::Exact("cannot show atomic update was committed"),
    NoteMatch::Exact("cannot show atomic update resolves at end of function"),
    NoteMatch::Exact("cannot show atomic postcondition hold at end of block"),
    // inv_masks.rs: invariant masks.
    NoteMatch::Exact("possible invariant collision"),
    NoteMatch::Exact("possible invariant collision with atomic update inner mask"),
    NoteMatch::Exact("cannot show invariant namespace is in the mask given by the scope"),
    NoteMatch::Exact("cannot show this invariant namespace is allowed to be opened"),
    NoteMatch::Exact(
        "inner mask of atomic update is not contained in the outer mask; this may make it \
         impossible to construct the atomic update",
    ),
    NoteMatch::Exact("callee may open invariants disallowed at call-site"),
    // Found by the audit of 2026-12-05: every message of an assertion in
    // the files that lower goals, at the pinned commit, was compared with
    // this list (spikes/DECISIONS.md).
    NoteMatch::Exact("callee may open invariants that caller cannot"),
    NoteMatch::Exact("atomic update may open invariants disallowed at call-site"),
    NoteMatch::Exact("atomic update may open invariants that caller cannot"),
    NoteMatch::Exact("cannot show atomic precondition holds before update function"),
];

/// Whether an error note is the note of a goal Verus checks: the callee
/// precondition note, a row of [`GOAL_NOTE_RULES`], or a row of
/// [`UNCLASSIFIED_GOAL_NOTES`]. In a run that exits with status 1, every
/// error must be such a note or an rlimit failure
/// ([`is_rlimit_failure_message`]) for the run to be a verification failure
/// rather than a Verus error (Spike 4, Decision 3, as extended at
/// checkpoint 3).
pub fn is_goal_note(note: &str) -> bool {
    note == PRECONDITION_NOTE
        || GOAL_NOTE_RULES.iter().any(|r| r.note.matches(note))
        || UNCLASSIFIED_GOAL_NOTES.iter().any(|m| m.matches(note))
}

/// The pointer width of a goal that Verus checks once per width, read from
/// the note of an arch-dependent `bit_vector` query
/// (`... (with arch-size set to N bits)`), for Requirement 6.1.
pub fn pointer_width_of_note(note: &str) -> Option<u8> {
    let rest = note.strip_suffix(" bits)")?;
    let (_, width) = rest.rsplit_once(" (with arch-size set to ")?;
    match width {
        "32" => Some(32),
        "64" => Some(64),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Unsupported Verus arguments (Requirement 20.2, D-22; Spikes 5 and 7)
// ---------------------------------------------------------------------------

/// The spelling of a denied argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeniedForm {
    /// A long option, alone or with its value (`--log-dir d`,
    /// `--log-dir=d`).
    LongOption(&'static str),
    /// A value of Verus's extended option `-V` (`-V debug`, `-Vdebug`).
    Extended(&'static str),
    /// A Z3 option set through `--smt-option NAME=VALUE` (or
    /// `--smt-option=NAME=VALUE`) whose NAME, with `-` read as `_` and in
    /// lower case, ends with this suffix.
    SmtOption(&'static str),
}

impl DeniedForm {
    /// Whether an `--smt-option` NAME is denied by this form.
    pub fn denies_smt_option(self, name: &str) -> bool {
        match self {
            DeniedForm::SmtOption(suffix) => name
                .replace('-', "_")
                .to_ascii_lowercase()
                .ends_with(suffix),
            _ => false,
        }
    }
}

/// One entry of the deny-list, with the documented reason that Requirement
/// 20.2 prints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeniedArgument {
    pub form: DeniedForm,
    pub reason: &'static str,
}

/// The Verus arguments Verus_Cov does not support at the pinned Verus. Every
/// other argument is allowed (a deny-list, D-22). Matching the spellings
/// against the Verus_Arguments is the preflight's job (task 22.2).
pub const DENY_LIST: &[DeniedArgument] = &[
    denied(
        DeniedForm::LongOption("--log-dir"),
        "Verus_Cov sets its own private log directory; Verus rejects the option given twice (Spike 5)",
    ),
    denied(
        DeniedForm::LongOption("--error-format"),
        "Verus_Cov adds --error-format=json to read each Failed_Obligation; a second value would conflict (Spike 4)",
    ),
    denied(
        DeniedForm::LongOption("--profile"),
        "profile reruns overwrite spun-off query logs and made Verus panic (Spike 5)",
    ),
    denied(
        DeniedForm::LongOption("--profile-all"),
        "profile settings add trace options to every query and reruns overwrite query logs (Spike 5)",
    ),
    denied(
        DeniedForm::Extended("capture-profiles"),
        "profile settings add trace options to every query (Spike 5)",
    ),
    denied(
        DeniedForm::Extended("debug"),
        "Verus does not lower assert-by queries in debugger mode (Spike 5)",
    ),
    denied(
        DeniedForm::Extended("axiom-usage-info"),
        "adds unsat-core production to Verus's own queries; untested with labeling (Spike 5)",
    ),
    denied(
        DeniedForm::Extended("cvc5"),
        "Verus_Cov drives Z3 only (Spike 5)",
    ),
    denied(
        DeniedForm::Extended("no-solver-version-check"),
        "lets Verus run with a Z3 version outside the supported list (Spike 7)",
    ),
    denied(
        DeniedForm::Extended("allow-inline-air"),
        "inline AIR statements are potentially unsound and cannot be attributed to Source_Elements (Spike 7)",
    ),
    denied(
        DeniedForm::Extended("ignore-unexpected-smt"),
        "hides solver output that Verus_Cov must see (Spike 7)",
    ),
    denied(
        DeniedForm::LongOption("--no-lifetime"),
        "disables lifetime checking of proofs, which the Trust_Mapper cannot report (Spike 7)",
    ),
    denied(
        DeniedForm::LongOption("--no-erasure-check"),
        "disables the erasure check, which the Trust_Mapper cannot report (Spike 7)",
    ),
    denied(
        DeniedForm::LongOption("--no-external-by-default"),
        "changes which functions are External, against Requirement 3.3 (Spike 7)",
    ),
    denied(
        DeniedForm::SmtOption("random_seed"),
        "Verus_Cov passes one Solver_Seed to every Check (Requirement 19.1); a different Verus seed can make Checks disagree with the Verus run. Use --verus-cov-seed (checkpoint 3)",
    ),
];

const fn denied(form: DeniedForm, reason: &'static str) -> DeniedArgument {
    DeniedArgument { form, reason }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ObligationKind as K;

    #[test]
    fn versions() {
        let v = &SUPPORTED_VERUS[0];
        assert!(v.commit.starts_with("426d8b0"));
        assert!(v.version.ends_with(&v.commit[..7]));
        assert_eq!(supported_verus(v.version, v.commit), Some(v));
        assert_eq!(supported_verus(v.version, "0000"), None);
        assert!(z3_version_supported("4.16.0"));
        assert!(!z3_version_supported("4.15.9"));
        assert!(!z3_version_supported("4.16.0 - 64 bit"));
    }

    #[test]
    fn the_patch_hash_is_the_committed_patch() {
        use sha2::{Digest, Sha256};
        let patch = include_bytes!("../primary-patch/verus.patch");
        let hex: String = Sha256::digest(patch)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            hex, VERUS_PATCH_SHA256,
            "primary-patch/verus.patch changed: update VERUS_PATCH_SHA256 and rebuild the \
             patched Verus"
        );
        let ported = include_bytes!("../primary-patch/verus-0.2026.12.05.6b7d896.patch");
        let hex: String = Sha256::digest(ported)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(hex, VERUS_PATCH_SHA256_6B7D896);
        assert_eq!(SUPPORTED_VERUS[0].patch_sha256, VERUS_PATCH_SHA256);
        assert_eq!(SUPPORTED_VERUS[1].patch_sha256, VERUS_PATCH_SHA256_6B7D896);
    }

    #[test]
    fn builds() {
        let v = &SUPPORTED_VERUS[0];
        assert_eq!(v.approach, IntegrationApproach::PatchedVerus);
        let dirty = format!("{}{PATCHED_VERSION_SUFFIX}", v.version);
        // The patched build with the committed patch.
        assert_eq!(
            supported_build(&dirty, v.commit, Some(VERUS_PATCH_SHA256)),
            Ok((v, VerusBuild::Patched))
        );
        // build.sh writes the hash with a line feed.
        let with_newline = format!("{VERUS_PATCH_SHA256}\n");
        assert_eq!(
            supported_build(&dirty, v.commit, Some(&with_newline)),
            Ok((v, VerusBuild::Patched))
        );
        // A modified build without the file, or built from another patch.
        assert_eq!(
            supported_build(&dirty, v.commit, None),
            Err(BuildRefusal::PatchMismatch {
                entry: v,
                found: None
            })
        );
        assert_eq!(
            supported_build(&dirty, v.commit, Some("00ff")),
            Err(BuildRefusal::PatchMismatch {
                entry: v,
                found: Some("00ff".into())
            })
        );
        // The release build of an entry that needs the patch.
        assert_eq!(
            supported_build(v.version, v.commit, Some(VERUS_PATCH_SHA256)),
            Err(BuildRefusal::ReleaseNeedsPatch(v))
        );
        // A modified build of another commit, another suffix, or another
        // version: unsupported, whatever the hash.
        for (version, commit) in [
            (dirty.as_str(), "0123"),
            (&*format!("{}.patched", v.version), v.commit),
            ("0.2026.10.05.426d8b0.dirty", v.commit),
            ("0.2026.10.04.426d8b0.dirty.dirty", v.commit),
        ] {
            assert_eq!(
                supported_build(version, commit, Some(VERUS_PATCH_SHA256)),
                Err(BuildRefusal::UnsupportedVersion),
                "{version} {commit}"
            );
        }
    }

    /// The goals of Spike 4's reproducer, with the kind its Decision gives.
    #[test]
    fn classifier_matches_spike_4() {
        let cases: &[(&str, Option<&str>, K)] = &[
            ("postcondition not satisfied", None, K::Postcondition),
            (
                "unable to prove post-condition of closure",
                None,
                K::Postcondition,
            ),
            ("assertion failed", None, K::Assertion),
            ("requires not satisfied", None, K::Assertion),
            ("bitvector assertion not satisfied", None, K::Assertion),
            (
                "bitvector assertion not satisfied (with arch-size set to 32 bits)",
                None,
                K::Assertion,
            ),
            (
                "invariant not satisfied before loop",
                None,
                K::LoopInvariant,
            ),
            (
                "invariant not satisfied at end of loop body",
                None,
                K::LoopInvariant,
            ),
            ("loop invariant not satisfied", None, K::LoopInvariant),
            (
                "precondition not satisfied",
                Some("req%lib!local_callee."),
                K::CalleePrecondition,
            ),
            (
                "precondition not satisfied",
                Some("req%alloc!vec.impl&%1.remove."),
                K::CalleePrecondition,
            ),
            ("precondition not satisfied", None, K::CalleePrecondition),
            (
                "precondition not satisfied",
                Some("req%vstd!std_specs.vec.vec_index."),
                K::Bounds,
            ),
            (
                "precondition not satisfied",
                Some("vstd::std_specs::vec::vec_index_mut"),
                K::Bounds,
            ),
            (
                "precondition not satisfied",
                Some("core::ops::index::Index::index"),
                K::Bounds,
            ),
            (
                "precondition not met: index in bounds for this access",
                None,
                K::Bounds,
            ),
            (
                "possible arithmetic underflow/overflow",
                None,
                K::ArithmeticOverflow,
            ),
            (
                "possible overflow case for signed division: cannot prove that (lhs, rhs) != (i32::MIN, -1)",
                None,
                K::ArithmeticOverflow,
            ),
            (
                "possible bit shift underflow/overflow",
                None,
                K::ArithmeticOverflow,
            ),
            ("possible division by zero", None, K::DivisionByZero),
            ("could not prove termination", None, K::Termination),
            (
                "decreases not satisfied at end of loop",
                None,
                K::Termination,
            ),
            ("decreases not satisfied at continue", None, K::Termination),
            (
                "unable to show termination via `decreases_by` lemma",
                None,
                K::Termination,
            ),
            (
                "Cannot show invariant holds at end of block",
                None,
                K::Unclassified,
            ),
            (
                "constructed value may fail to meet its declared type invariant",
                None,
                K::Unclassified,
            ),
            ("", None, K::Unclassified),
        ];
        for (note, callee, kind) in cases {
            assert_eq!(
                classify_goal(note, *callee, false),
                *kind,
                "{note} / {callee:?}"
            );
        }
    }

    #[test]
    fn note_rules_are_disjoint() {
        let samples = [
            "precondition not met: index in bounds for this access",
            "possible arithmetic underflow/overflow",
            "possible overflow case for signed remainder: x",
            "possible bit shift underflow/overflow",
            "possible division by zero",
            "postcondition not satisfied",
            "unable to prove post-condition of closure",
            "assertion failed",
            "requires not satisfied",
            "bitvector assertion not satisfied (with arch-size set to 64 bits)",
            "invariant not satisfied before loop",
            "invariant not satisfied at end of loop body",
            "loop invariant not satisfied",
            "could not prove termination",
            "decreases not satisfied at end of loop",
            "decreases not satisfied at continue",
            "unable to show termination via `decreases_by` lemma",
        ];
        for s in samples {
            let n = GOAL_NOTE_RULES.iter().filter(|r| r.note.matches(s)).count();
            assert_eq!(n, 1, "{s}");
            assert!(!s.starts_with(PRECONDITION_NOTE));
        }
    }

    #[test]
    fn every_kind_but_unclassified_is_reachable() {
        let mut kinds: Vec<K> = GOAL_NOTE_RULES.iter().map(|r| r.kind).collect();
        kinds.push(K::CalleePrecondition);
        for k in K::ALL {
            assert_eq!(kinds.contains(&k), k != K::Unclassified, "{k:?}");
        }
    }

    #[test]
    fn rlimit_messages() {
        assert!(is_rlimit_failure_message(
            "Function-Def crate::f: Resource limit (rlimit) exceeded"
        ));
        assert!(!is_rlimit_failure_message(
            ": Resource limit (rlimit) exceeded"
        ));
        assert!(!is_rlimit_failure_message("assertion failed"));
        // As the pinned Verus prints it.
        assert!(is_rlimit_failure_message(
            "function body check: Resource limit (rlimit) exceeded; \
             consider rerunning with --profile for more details"
        ));
        assert!(!is_rlimit_failure_message(
            ": Resource limit (rlimit) exceeded; consider rerunning with --profile for more details"
        ));
    }

    #[test]
    fn pointer_widths() {
        assert_eq!(
            pointer_width_of_note(
                "bitvector assertion not satisfied (with arch-size set to 32 bits)"
            ),
            Some(32)
        );
        assert_eq!(
            pointer_width_of_note(
                "bitvector assertion not satisfied (with arch-size set to 64 bits)"
            ),
            Some(64)
        );
        assert_eq!(
            pointer_width_of_note("bitvector assertion not satisfied"),
            None
        );
        assert_eq!(
            pointer_width_of_note("x (with arch-size set to 16 bits)"),
            None
        );
    }

    #[test]
    fn query_kinds() {
        assert!(query_yields_obligations("Function-Def"));
        assert!(query_yields_obligations("Spec-Termination"));
        assert!(query_yields_obligations("Check-Api-Safety"));
        assert!(!query_yields_obligations("Function-Recommends"));
        assert!(!query_yields_obligations("Function-Expand-Errors"));
        assert!(!query_yields_obligations("Function-Def-Profile-Rerun"));
    }

    #[test]
    fn deny_list_is_well_formed() {
        let mut seen = std::collections::HashSet::new();
        for d in DENY_LIST {
            assert!(seen.insert(d.form), "{:?} listed twice", d.form);
            assert!(!d.reason.is_empty());
            match d.form {
                DeniedForm::LongOption(s) => {
                    assert!(s.starts_with("--") && !s.contains('='), "{s}")
                }
                DeniedForm::Extended(s) => assert!(!s.starts_with('-') && !s.is_empty(), "{s}"),
                DeniedForm::SmtOption(s) => {
                    assert!(!s.is_empty() && *s == s.to_ascii_lowercase() && !s.contains('-'))
                }
            }
        }
        // Verus_Cov adds --output-json only when absent, so it is allowed.
        assert!(!seen.contains(&DeniedForm::LongOption(OUTPUT_JSON_ARG)));
    }

    #[test]
    fn seed_smt_options_are_denied() {
        let seed = DeniedForm::SmtOption("random_seed");
        assert!(DENY_LIST.iter().any(|d| d.form == seed));
        for name in [
            "smt.random_seed",
            "random_seed",
            "sat.random_seed",
            "SMT.Random-Seed",
        ] {
            assert!(seed.denies_smt_option(name), "{name}");
        }
        for name in ["smt.arith.nl", "random_seeds", "seed"] {
            assert!(!seed.denies_smt_option(name), "{name}");
        }
        assert!(!DeniedForm::Extended("debug").denies_smt_option("smt.random_seed"));
    }

    #[test]
    fn unclassified_goal_notes_are_goals_without_a_kind() {
        for m in UNCLASSIFIED_GOAL_NOTES {
            let sample = match m {
                NoteMatch::Exact(s) => s.to_string(),
                NoteMatch::Prefix(p) => {
                    format!("{p} (type invariant is checked at end of call to `f`)")
                }
            };
            assert_eq!(
                classify_goal(&sample, None, false),
                K::Unclassified,
                "{sample}"
            );
            assert!(is_goal_note(&sample), "{sample}");
            assert!(
                !sample.contains("  "),
                "line continuation left a double space: {sample}"
            );
        }
        assert!(is_goal_note(PRECONDITION_NOTE));
        assert!(is_goal_note("postcondition not satisfied"));
        assert!(!is_goal_note("expected `bool`, found `u8`"));
        assert!(!is_goal_note(
            "Function-Def crate::f: Resource limit (rlimit) exceeded"
        ));
        assert!(!is_goal_note(""));
    }

    /// Only a bit-vector note changes with the owning function's bit-vector
    /// mode (Requirement 6.10): there it is a postcondition, with or without
    /// the per-width suffix; every other note is classified as before.
    #[test]
    fn bit_vector_mode_makes_bit_vector_goals_postconditions() {
        for note in [
            BIT_VECTOR_NOTE.to_owned(),
            format!("{BIT_VECTOR_NOTE} (with arch-size set to 32 bits)"),
        ] {
            assert_eq!(classify_goal(&note, None, true), K::Postcondition);
            assert_eq!(classify_goal(&note, None, false), K::Assertion);
        }
        for (note, callee, kind) in [
            ("assertion failed", None, K::Assertion),
            (
                "possible arithmetic underflow/overflow",
                None,
                K::ArithmeticOverflow,
            ),
            (PRECONDITION_NOTE, Some("lib::g"), K::CalleePrecondition),
            ("an unlisted note", None, K::Unclassified),
        ] {
            assert_eq!(classify_goal(note, callee, true), kind, "{note}");
        }
    }
}
