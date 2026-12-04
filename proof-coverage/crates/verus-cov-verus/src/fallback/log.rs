//! The structure of one `--log smt` file (Spike 6, section 1): the commands
//! Verus sent to one Z3 session, each tagged with the section comment it
//! falls under, and the query blocks.
//!
//! Query blocks are found exactly as `obligations::smt_log` finds them: a
//! line `(push)` and the next line `(pop)`, so the n-th block of a file is the
//! query record with ordinal n. Inside a block only the commands before the
//! first `check-sat` are kept: what follows is Verus's re-check of a failed
//! query (Spike 5, Decision 4).
//!
//! A section is the text of the last top-level `;; ` comment outside every
//! block that is not a source location (`;; lib.rs:183:1: 183:51 (#0)`), such
//! as `Prelude`, `Datatypes` or `Function-Specs lib::f`.

use super::sexp::{TopLevel, top_level};
use std::ops::Range;

/// One parsed log file. The text is kept: commands are byte ranges into it.
#[derive(Debug, Clone)]
pub(crate) struct LogFile {
    /// The file name, as the query records' keys give it.
    pub name: String,
    pub text: String,
    /// Section titles; commands refer to them by index.
    pub sections: Vec<String>,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone)]
pub(crate) enum Item {
    /// A command outside every query block.
    Command(Command),
    Query(QueryBlock),
}

#[derive(Debug, Clone)]
pub(crate) struct Command {
    pub range: Range<usize>,
    /// Index into [`LogFile::sections`]; `None` before the first section.
    pub section: Option<usize>,
}

/// One `(push)` ... `(pop)` block.
#[derive(Debug, Clone)]
pub(crate) struct QueryBlock {
    /// The position of the block in the file, from 0.
    pub ordinal: u32,
    /// The block's commands before its first `check-sat`.
    pub commands: Vec<Range<usize>>,
}

impl LogFile {
    pub fn parse(name: &str, text: String) -> Result<LogFile, String> {
        let mut file = LogFile {
            name: name.to_owned(),
            text: String::new(),
            sections: Vec::new(),
            items: Vec::new(),
        };
        // (start offset, line without its terminator), as `str::lines`.
        let mut lines: Vec<(usize, &str)> = Vec::new();
        let mut at = 0;
        for l in text.split_inclusive('\n') {
            let body = l.strip_suffix('\n').unwrap_or(l);
            let body = body.strip_suffix('\r').unwrap_or(body);
            lines.push((at, body));
            at += l.len();
        }
        let line_start = |i: usize| lines.get(i).map_or(text.len(), |l| l.0);

        let mut section: Option<usize> = None;
        let mut region = 0;
        let mut i = 0;
        let mut ordinal = 0u32;
        while i < lines.len() {
            if lines[i].1 != "(push)" {
                i += 1;
                continue;
            }
            let pop = (i + 1..lines.len())
                .find(|&j| lines[j].1 == "(pop)")
                .ok_or_else(|| format!("{name}:{}: a (push) without its (pop)", i + 1))?;
            file.outside(&text, region..line_start(i), &mut section)
                .map_err(|e| format!("{name}: {e}"))?;
            let commands = block_commands(&text, line_start(i + 1)..line_start(pop))
                .map_err(|e| format!("{name}:{}: {e}", i + 1))?;
            file.items
                .push(Item::Query(QueryBlock { ordinal, commands }));
            ordinal += 1;
            region = line_start(pop + 1);
            i = pop + 1;
        }
        file.outside(&text, region..text.len(), &mut section)
            .map_err(|e| format!("{name}: {e}"))?;
        file.text = text;
        Ok(file)
    }

    /// The commands and section comments of a stretch outside every block.
    fn outside(
        &mut self,
        text: &str,
        range: Range<usize>,
        section: &mut Option<usize>,
    ) -> Result<(), String> {
        for item in top_level(text, range)? {
            match item {
                TopLevel::Comment(r) => {
                    let c = &text[r];
                    if !c.is_empty() && !is_location(c) {
                        self.sections.push(c.to_owned());
                        *section = Some(self.sections.len() - 1);
                    }
                }
                TopLevel::Command(r) => self.items.push(Item::Command(Command {
                    range: r,
                    section: *section,
                })),
            }
        }
        Ok(())
    }

    pub fn section(&self, index: Option<usize>) -> Option<&str> {
        index.map(|i| self.sections[i].as_str())
    }

    /// The item index of the query block with this ordinal.
    pub fn block_index(&self, ordinal: u32) -> Option<usize> {
        self.items
            .iter()
            .position(|it| matches!(it, Item::Query(q) if q.ordinal == ordinal))
    }
}

/// The commands of a block before its first `check-sat`.
fn block_commands(text: &str, range: Range<usize>) -> Result<Vec<Range<usize>>, String> {
    let mut out = Vec::new();
    for item in top_level(text, range)? {
        if let TopLevel::Command(r) = item {
            if matches!(
                command_head(&text[r.clone()]),
                "check-sat" | "check-sat-assuming"
            ) {
                break;
            }
            out.push(r);
        }
    }
    Ok(out)
}

/// The first atom of a command: `assert`, `declare-const`, ...
pub(crate) fn command_head(command: &str) -> &str {
    let rest = command.strip_prefix('(').unwrap_or(command).trim_start();
    let end = rest
        .find(|c: char| c.is_whitespace() || c == '(' || c == ')')
        .unwrap_or(rest.len());
    &rest[..end]
}

/// `lib.rs:183:1: 183:51 (#0)`: a source location, not a section title.
fn is_location(comment: &str) -> bool {
    let Some(word) = comment.split_whitespace().next() else {
        return false;
    };
    let Some(w) = word.strip_suffix(':') else {
        return false;
    };
    let mut parts = w.rsplitn(3, ':');
    let digits =
        |s: Option<&str>| s.is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()));
    digits(parts.next()) && digits(parts.next()) && parts.next().is_some_and(|f| !f.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "\
(set-option :auto_config false)

;; Prelude
(declare-const fuel_defaults Bool)
(assert
 fuel_defaults
)
;; Function-Specs lib::f
(assert (= 1 1))

;; Function-Def lib::f
;; lib.rs:3:1: 3:9 (#0)
(push)
 (get-info :all-statistics)
 (declare-const x! Int)
 ;; assertion failed
 (declare-const %%location_label%%0 Bool)
 (assert
  (not (=> %%location_label%%0 (> x! 0))))
 (check-sat)
 (assert (not %%location_label%%0))
 (check-sat)
(pop)
;; Function-Axioms lib::s
(assert true)
";

    #[test]
    fn sections_blocks_and_commands() {
        let f = LogFile::parse("root.smt2", LOG.to_owned()).unwrap();
        assert_eq!(
            f.sections,
            [
                "Prelude",
                "Function-Specs lib::f",
                "Function-Def lib::f",
                "Function-Axioms lib::s"
            ]
        );
        let shown: Vec<String> = f
            .items
            .iter()
            .map(|it| match it {
                Item::Command(c) => format!(
                    "{:?}:{}",
                    f.section(c.section),
                    command_head(&f.text[c.range.clone()])
                ),
                Item::Query(q) => format!(
                    "Q{}:{}",
                    q.ordinal,
                    q.commands
                        .iter()
                        .map(|r| command_head(&f.text[r.clone()]))
                        .collect::<Vec<_>>()
                        .join(",")
                ),
            })
            .collect();
        assert_eq!(
            shown,
            [
                "None:set-option",
                "Some(\"Prelude\"):declare-const",
                "Some(\"Prelude\"):assert",
                "Some(\"Function-Specs lib::f\"):assert",
                "Q0:get-info,declare-const,declare-const,assert",
                "Some(\"Function-Axioms lib::s\"):assert",
            ]
        );
        assert_eq!(f.block_index(0), Some(4));
        assert_eq!(f.block_index(1), None);
    }

    #[test]
    fn malformed_logs_are_errors() {
        assert!(LogFile::parse("x", "(push)\n(assert true)\n".into()).is_err());
        assert!(LogFile::parse("x", "(assert (a)\n".into()).is_err());
        assert!(LogFile::parse("x", "(push)\n(assert (a)\n(pop)\n".into()).is_err());
    }

    #[test]
    fn locations_are_not_sections() {
        assert!(is_location("lib.rs:183:1: 183:51 (#0)"));
        assert!(is_location("src/a.rs:1:2: 3:4"));
        assert!(!is_location("Function-Def lib::f"));
        assert!(!is_location("MODULE 'root module'"));
        assert!(!is_location("x:1:"));
    }
}
