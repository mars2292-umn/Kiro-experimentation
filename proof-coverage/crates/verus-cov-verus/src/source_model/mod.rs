//! SourceModel extraction (task 22.4; Requirements 3.1, 5.1, 5.9, 17.4,
//! 17.5, 19.5), by the method of Spike 7 (`spikes/DECISIONS.md`).
//!
//! - **Parser.** Each Source_File is parsed with `verus_syn`, the syn fork at
//!   the pinned Verus commit (the workspace pins the crates.io release whose
//!   source equals `dependencies/syn` at that commit). The body of each
//!   `verus! { .. }` item macro, each `proof! { .. }` block and each
//!   `#[verus_spec(..)]` attribute is read with `verus_syn::rejoin_tokens`
//!   and `verus_syn::parse2`, as the Verus macros and Verus's own
//!   `line_count` tool do. A file that `verus_syn` rejects as a whole (plain
//!   Rust that uses `ghost`, `tracked`, `exec` or `assume` as identifiers) is
//!   read with upstream `syn`, and each item is re-parsed with `verus_syn`.
//! - **Source_Files.** The files rustc read, from `--emit=dep-info`
//!   ([`parse_dep_info`]), when the caller has them; otherwise the files the
//!   walk read, following `mod`, `#[path]`, `include!` and `#[cfg]`.
//! - **Expansion.** The walk does not run rustc's macro expansion. A
//!   `macro_rules!` invocation is expanded only when it matches, token for
//!   token, a rule whose matcher and transcriber have no `$`; its elements
//!   then carry the definition span and the invocation site
//!   (Requirement 17.4). Any other macro whose expansion could hold an
//!   assume or admit is recorded as an [`UninspectedConstruct`]
//!   (Requirement 3.14); the Verus front end's assume and admit sites close
//!   the gap later (Requirement 3.2).
//!
//! What the walk produces:
//!
//! - every function, including External and External_Body functions,
//!   trait method declarations, nested function items and
//!   `assume_specification` declarations, with its attributes (own, from
//!   enclosing modules, impls and traits, and from body statements),
//!   declaration form, mode, body span, trait linkage and parent function;
//! - every Source_Element: each requires, ensures (including `returns` and
//!   `default_ensures`) and decreases clause of the signature, and in the
//!   body each exec and proof statement (tail expressions included; an if,
//!   match or loop is one statement and the statements inside it are their
//!   own; blocks, proof blocks and macro invocations that only wrap
//!   statements are not elements), each loop invariant clause (`invariant`,
//!   `invariant_except_break`, `invariant_ensures` and a loop's `ensures`)
//!   and each loop decreases clause, marked [`SourceModelElement::of_loop`];
//! - every assume and admit site with the statement element that holds it;
//! - the Trusted_Items (external_body constants and datatypes, type
//!   specifications).
//!
//! Identifiers are derived from the source alone: a function's id is its
//! Rust path (with `#2`, `#3`, .. for later functions of the same path, in
//! walk order), an element's id is `<function id>@<index>.<kind>` with the
//! index in source order. Columns are Unicode scalar values from 1
//! ([`COLUMN_UNIT`]), with an exclusive end; file paths are absolute and
//! lexically normalized.
//!
//! [`UninspectedConstruct`]: verus_cov_model::source::UninspectedConstruct
//! [`SourceModelElement::of_loop`]: verus_cov_model::source::SourceModelElement::of_loop

mod attrs;
mod body;
mod items;
mod macros;
mod paths;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use verus_cov_model::diagnostic::DiagnosticKind;
use verus_cov_model::source::SourceModel;
use verus_cov_model::span::{ColumnUnit, SourceSpan};

pub use paths::normalize_path;

/// The unit of the columns of every span the extraction writes: proc-macro2
/// counts characters, which agrees with rustc and Verus (Spike 7, 1.1). The
/// span selection converts to the report's unit.
pub const COLUMN_UNIT: ColumnUnit = ColumnUnit::UnicodeScalarValues;

/// Reads Source_Files. [`FsReader`] reads the file system; tests use a map.
pub trait SourceReader {
    /// The text of the file at the absolute path `path`, or `None` when it
    /// cannot be read as UTF-8.
    fn read(&self, path: &Path) -> Option<String>;
}

impl<F: Fn(&Path) -> Option<String>> SourceReader for F {
    fn read(&self, path: &Path) -> Option<String> {
        self(path)
    }
}

/// Reads files from the file system.
#[derive(Debug, Clone, Copy, Default)]
pub struct FsReader;

impl SourceReader for FsReader {
    fn read(&self, path: &Path) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }
}

/// What the extraction needs to know about the Target_Crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractConfig {
    /// The crate root file, such as `<crate>/src/lib.rs`. A relative path is
    /// read against the current directory.
    pub crate_root_file: PathBuf,
    /// The `--cfg` settings in effect, each `name` or `name="value"`.
    /// `verus_keep_ghost` is always set, as Verus sets it.
    pub cfgs: BTreeSet<String>,
    /// The Source_Files from `--emit=dep-info` ([`parse_dep_info`]), when
    /// available. They become the Source_File set.
    pub dep_info_files: Option<Vec<PathBuf>>,
}

impl ExtractConfig {
    /// A configuration with no extra cfg settings and no dep-info.
    pub fn new(crate_root_file: impl Into<PathBuf>) -> Self {
        Self {
            crate_root_file: crate_root_file.into(),
            cfgs: BTreeSet::new(),
            dep_info_files: None,
        }
    }
}

/// Why something in the source was not modeled, or not modeled fully.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ExtractNoteKind {
    /// A file the walk needed could not be read.
    UnreadableFile,
    /// `verus_syn` rejected the file as a whole; it was read item by item
    /// with upstream `syn`.
    ParseFallback,
    /// Neither parser accepted the construct; it is not in the model.
    ParseError,
    /// A function only upstream `syn` could read: it is in the model, but
    /// its body elements and clauses are not.
    BodyNotExtracted,
    /// An item-level macro invocation that was not expanded; the items it
    /// defines are not in the model.
    UnexpandedItemMacro,
    /// A Rust file in the dep-info that the walk did not reach; the
    /// functions it holds are not in the model.
    UnparsedSourceFile,
    /// A file the walk read that the dep-info does not list; it is not a
    /// Source_File, so its spans cannot be used.
    NotInDepInfo,
}

/// A note about the extraction, which the caller turns into a Diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractNote {
    pub kind: ExtractNoteKind,
    pub message: String,
    /// In the extraction's form: absolute path, [`COLUMN_UNIT`] columns.
    pub span: Option<SourceSpan>,
}

impl ExtractNote {
    /// The Diagnostic kind: every note is a construct Verus_Cov cannot
    /// classify or analyze (Requirement 20.3).
    pub fn diagnostic_kind(&self) -> DiagnosticKind {
        DiagnosticKind::UnsupportedFeature
    }
}

/// The extraction's result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extraction {
    /// Normalized ([`SourceModel::normalize`]).
    pub model: SourceModel,
    /// In walk order.
    pub notes: Vec<ExtractNote>,
}

/// Builds the SourceModel of the crate whose root file `config` names.
pub fn extract(config: &ExtractConfig, reader: &dyn SourceReader) -> Extraction {
    items::Walker::run(config, reader)
}

/// The files listed by a rustc dep-info (`.d`) file: the dependencies of
/// its first rule, absolute and lexically normalized against `base_dir`.
/// Escaped spaces (`\ `) are read as spaces.
pub fn parse_dep_info(text: &str, base_dir: &Path) -> Vec<PathBuf> {
    // Rule lines can continue with a trailing backslash.
    let mut rule = String::new();
    for line in text.lines() {
        if let Some(head) = line.strip_suffix('\\')
            && !head.ends_with('\\')
        {
            rule.push_str(head);
            rule.push(' ');
            continue;
        }
        rule.push_str(line);
        if !rule.trim().is_empty() {
            break;
        }
    }
    let Some((_, deps)) = split_rule(&rule) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut current = String::new();
    let mut chars = deps.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&' ') => {
                current.push(' ');
                chars.next();
            }
            c if c.is_whitespace() => {
                if !current.is_empty() {
                    out.push(normalize_path(Path::new(&current), base_dir));
                    current.clear();
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        out.push(normalize_path(Path::new(&current), base_dir));
    }
    out
}

/// The target and dependency parts of a make rule: the first `:` that is
/// followed by whitespace or the end (a Windows drive letter's `:` is not).
fn split_rule(rule: &str) -> Option<(&str, &str)> {
    let bytes = rule.as_bytes();
    (0..bytes.len())
        .find(|&i| bytes[i] == b':' && bytes.get(i + 1).is_none_or(|b| b.is_ascii_whitespace()))
        .map(|i| (&rule[..i], &rule[i + 1..]))
}

#[cfg(test)]
mod tests;
