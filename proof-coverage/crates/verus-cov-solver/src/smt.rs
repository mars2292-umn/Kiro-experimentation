//! The SMT-LIB2 text of the Z3 protocol (task 21.1): the commands the
//! session sends and the parsing of Z3's answers, as pure functions so they
//! are tested on text without a Z3 process.

use verus_cov_core::solver_api::{Label, LabelSet};
use verus_cov_model::check::CheckResult;

/// The string the session echoes after each batch of commands; Z3 prints it
/// once it has answered everything before it.
pub const SENTINEL: &str = "verus-cov-done-3f9c";

/// The options sent after every `(reset)` (Spike 3): unsat cores on, and the
/// Solver_Seed for both random seeds as a plain decimal integer
/// (Requirement 19.1). No `smt.threads` and no `timeout`, which make
/// `rlimit-count` nondeterministic.
pub fn header(seed: u32) -> String {
    format!(
        "(set-option :produce-unsat-cores true)\n\
         (set-option :smt.random_seed {seed})\n\
         (set-option :sat.random_seed {seed})"
    )
}

const CORES_ON: &str = "(set-option :produce-unsat-cores true)";

/// The options of a plain Check (module documentation of `z3_session`): the
/// Solver_Seed, and no unsat cores.
pub fn plain_header(seed: u32) -> String {
    format!(
        "(set-option :smt.random_seed {seed})\n\
         (set-option :sat.random_seed {seed})"
    )
}

/// The query of a plain Check: `script` with each enabled Label defined as
/// `true` where the script declares it, so that Z3 reads its Hypothesis
/// without the guard. A Label left out stays a free constant, as in
/// [`check_command`]. `None` when the declaration of an enabled Label is not
/// a line of its own in the script.
pub fn plain_script(script: &str, enabled: &LabelSet) -> Option<String> {
    let symbols: std::collections::BTreeSet<String> = enabled.iter().filter_map(symbol).collect();
    let mut out = String::with_capacity(script.len() + 8 * symbols.len());
    let mut defined = 0;
    for line in script.split_inclusive('\n') {
        if line.trim_end() == CORES_ON {
            // the patched Verus turns them on in the query itself
            continue;
        }
        let name = line
            .trim_end()
            .strip_prefix("(declare-const ")
            .and_then(|l| l.strip_suffix(" Bool)"));
        match name {
            Some(name) if symbols.contains(name) => {
                out.push_str(&format!("(define-fun {name} () Bool true)\n"));
                defined += 1;
            }
            _ => out.push_str(line),
        }
    }
    (defined == enabled.len()).then_some(out)
}

/// The leading `set-option` lines of a script: in fork mode the helper must
/// read them before it creates its context.
pub fn leading_options(script: &str) -> String {
    script
        .lines()
        .take_while(|l| l.starts_with("(set-option ") || l.trim().is_empty())
        .filter(|l| *l != CORES_ON)
        .collect::<Vec<_>>()
        .join("\n")
}

/// The command that echoes [`SENTINEL`].
pub fn echo_sentinel() -> String {
    format!("(echo \"{SENTINEL}\")")
}

/// Whether `c` may appear in an SMT-LIB simple symbol.
fn simple_symbol_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || "~!@$%^&*_-+=<>.?/".contains(c)
}

/// A Label as an SMT-LIB symbol: the name itself when it is a simple
/// symbol, otherwise quoted with `|`. `None` when the name cannot be written
/// as a symbol (it contains `|` or `\`).
pub fn symbol(label: &Label) -> Option<String> {
    let name = label.as_str();
    let simple =
        name.chars().all(simple_symbol_char) && !name.starts_with(|c: char| c.is_ascii_digit());
    if simple {
        Some(name.to_owned())
    } else if name.contains(['|', '\\']) {
        None
    } else {
        Some(format!("|{name}|"))
    }
}

/// The check command over the enabled Labels, in Label order
/// (Requirement 19.5). A Label left out is free; because each guard is an
/// implication `(=> L H)`, the check is unsat exactly when it is unsat with
/// that Label false, so leaving it out disables it. With no Labels the
/// command is a plain `(check-sat)`.
///
/// # Panics
/// If a Label cannot be written as a symbol; the session checks the query's
/// Labels with [`symbol`] before any Check.
pub fn check_command(enabled: &LabelSet) -> String {
    if enabled.is_empty() {
        return "(check-sat)".to_owned();
    }
    let symbols: Vec<String> = enabled
        .iter()
        .map(|l| symbol(l).expect("Labels are checked when the session starts"))
        .collect();
    format!("(check-sat-assuming ({}))", symbols.join(" "))
}

/// The command that sets the Resource_Limit (Spike 2).
pub fn set_rlimit(limit: u64) -> String {
    format!("(set-option :rlimit {limit})")
}

/// The command that lifts the Resource_Limit after the check (Spike 2).
pub const CLEAR_RLIMIT: &str = "(set-option :rlimit 0)";

pub const RESET: &str = "(reset)";
/// Fork mode (`fork-helper/z3fork.c`): the following commands, up to
/// [`FORK_EXIT`], run in a fork of the process.
pub const FORK: &str = "(verus-cov-fork)";
/// Fork mode: ends the fork.
pub const FORK_EXIT: &str = "(verus-cov-exit)";
pub const STATISTICS: &str = "(get-info :all-statistics)";
pub const GET_CORE: &str = "(get-unsat-core)";
pub const GET_REASON: &str = "(get-info :reason-unknown)";

/// Z3's answer to a check command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Sat,
    Unsat,
    Unknown,
}

/// An answer the protocol does not allow: an `(error …)` line, or output
/// that is not the expected shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolError(pub String);

impl std::fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// The first `(error …)` line of an answer, as an error.
pub fn first_error(lines: &[String]) -> Result<(), ProtocolError> {
    match lines.iter().find(|l| l.trim_start().starts_with("(error")) {
        Some(l) => Err(ProtocolError(l.trim().to_owned())),
        None => Ok(()),
    }
}

/// The answer to a command that prints nothing, such as `(reset)` or an
/// assertion.
pub fn expect_silent(lines: &[String]) -> Result<(), ProtocolError> {
    first_error(lines)?;
    match lines.iter().find(|l| !l.trim().is_empty()) {
        Some(l) => Err(ProtocolError(format!("unexpected output: {l}"))),
        None => Ok(()),
    }
}

/// The answer to a check command: exactly one of `sat`, `unsat`, `unknown`.
pub fn parse_verdict(lines: &[String]) -> Result<Verdict, ProtocolError> {
    first_error(lines)?;
    let words: Vec<&str> = lines
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    match words.as_slice() {
        ["sat"] => Ok(Verdict::Sat),
        ["unsat"] => Ok(Verdict::Unsat),
        ["unknown"] => Ok(Verdict::Unknown),
        _ => Err(ProtocolError(format!(
            "expected sat, unsat or unknown, got {words:?}"
        ))),
    }
}

/// An S-expression token.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Open,
    Close,
    /// A symbol or keyword, with `|` quotes removed.
    Atom(String),
    /// A string literal, with `""` read as `"`.
    Str(String),
}

fn tokenize(text: &str) -> Result<Vec<Token>, ProtocolError> {
    let mut out = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '(' => out.push(Token::Open),
            ')' => out.push(Token::Close),
            c if c.is_whitespace() => {}
            '|' => {
                let mut s = String::new();
                loop {
                    match chars.next() {
                        Some('|') => break,
                        Some(c) => s.push(c),
                        None => return Err(ProtocolError("unterminated |symbol|".into())),
                    }
                }
                out.push(Token::Atom(s));
            }
            '"' => {
                let mut s = String::new();
                loop {
                    match chars.next() {
                        Some('"') if chars.peek() == Some(&'"') => {
                            chars.next();
                            s.push('"');
                        }
                        Some('"') => break,
                        Some(c) => s.push(c),
                        None => return Err(ProtocolError("unterminated string".into())),
                    }
                }
                out.push(Token::Str(s));
            }
            c => {
                let mut s = String::from(c);
                while let Some(&n) = chars.peek() {
                    if n.is_whitespace() || n == '(' || n == ')' || n == '"' || n == '|' {
                        break;
                    }
                    s.push(n);
                    chars.next();
                }
                out.push(Token::Atom(s));
            }
        }
    }
    Ok(out)
}

/// The `:rlimit-count` value of a `(get-info :all-statistics)` answer.
pub fn parse_rlimit_count(lines: &[String]) -> Result<u64, ProtocolError> {
    first_error(lines)?;
    let tokens = tokenize(&lines.join("\n"))?;
    let at = tokens
        .iter()
        .position(|t| *t == Token::Atom(":rlimit-count".into()))
        .ok_or_else(|| ProtocolError("no :rlimit-count in the statistics".into()))?;
    match tokens.get(at + 1) {
        Some(Token::Atom(n)) => n
            .parse()
            .map_err(|_| ProtocolError(format!(":rlimit-count is not a count: {n}"))),
        other => Err(ProtocolError(format!(
            ":rlimit-count has no value: {other:?}"
        ))),
    }
}

/// The Labels of a `(get-unsat-core)` answer: a flat list of symbols.
pub fn parse_core(lines: &[String]) -> Result<LabelSet, ProtocolError> {
    first_error(lines)?;
    let tokens = tokenize(&lines.join("\n"))?;
    let (Some(Token::Open), Some(Token::Close)) = (tokens.first(), tokens.last()) else {
        return Err(ProtocolError(format!("not an unsat core: {lines:?}")));
    };
    tokens[1..tokens.len() - 1]
        .iter()
        .map(|t| match t {
            Token::Atom(s) if !s.is_empty() => Ok(Label::new(s.clone())),
            other => Err(ProtocolError(format!("not a Label in the core: {other:?}"))),
        })
        .collect()
}

/// The reason of a `(get-info :reason-unknown)` answer, such as
/// `canceled` or `(incomplete quantifiers)`.
pub fn parse_reason(lines: &[String]) -> Result<String, ProtocolError> {
    first_error(lines)?;
    let text = lines.join("\n");
    let tokens = tokenize(&text)?;
    match tokens.as_slice() {
        [
            Token::Open,
            Token::Atom(k),
            Token::Str(reason),
            Token::Close,
        ] if k == ":reason-unknown" => Ok(reason.clone()),
        // Z3 may print the reason as a symbol or an S-expression.
        [Token::Open, Token::Atom(k), .., Token::Close] if k == ":reason-unknown" => {
            let start = text.find(":reason-unknown").expect("tokenized") + ":reason-unknown".len();
            let end = text.rfind(')').expect("tokenized");
            Ok(text[start..end].trim().to_owned())
        }
        _ => Err(ProtocolError(format!(
            "not a reason-unknown answer: {lines:?}"
        ))),
    }
}

/// The Check result of an `unknown` verdict from its reason, as Verus reads
/// it (Spike 2): `canceled`, `max. resource limit exceeded` and `unknown`
/// mean the Resource_Limit was hit; `interrupted from keyboard` is a stop;
/// an incomplete reason (`incomplete`, or one holding `(incomplete …)`, such
/// as `(incomplete quantifiers)`) is incomplete: Z3 gave up without refuting the
/// query (DECISIONS.md, 2026-12-04); any other reason is unknown. The Z3
/// session reads a used-up limit as exceeded before it asks for the reason.
pub fn classify_reason(reason: &str) -> CheckResult {
    match reason.trim() {
        "canceled" | "max. resource limit exceeded" | "unknown" => {
            CheckResult::ResourceLimitExceeded
        }
        "interrupted from keyboard" => CheckResult::Stopped,
        r if is_incomplete(r) => CheckResult::Incomplete,
        _ => CheckResult::Unknown,
    }
}

/// `incomplete`, or a reason holding a parenthesized group whose first word
/// is `incomplete`. Z3 4.16 gives both `(incomplete quantifiers)` and
/// `smt tactic failed to show goal to be sat/unsat (incomplete quantifiers)`
/// on Verus queries.
fn is_incomplete(reason: &str) -> bool {
    reason == "incomplete"
        || reason.match_indices("(incomplete").any(|(at, m)| {
            reason[at + m.len()..]
                .chars()
                .next()
                .is_some_and(|c| c.is_whitespace() || c == ')' || c == '(')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(s: &str) -> Vec<String> {
        s.lines().map(str::to_owned).collect()
    }

    fn set(names: &[&str]) -> LabelSet {
        names.iter().map(|n| Label::new(*n)).collect()
    }

    #[test]
    fn header_sets_cores_and_both_seeds() {
        assert_eq!(
            header(42),
            "(set-option :produce-unsat-cores true)\n\
             (set-option :smt.random_seed 42)\n\
             (set-option :sat.random_seed 42)"
        );
        assert!(!header(0).contains("threads") && !header(0).contains("timeout"));
    }

    #[test]
    fn symbols_are_simple_or_quoted() {
        assert_eq!(symbol(&Label::new("cov%e1")).unwrap(), "cov%e1");
        assert_eq!(symbol(&Label::new("cov%a.b/c")).unwrap(), "cov%a.b/c");
        assert_eq!(symbol(&Label::new("1x")).unwrap(), "|1x|");
        assert_eq!(symbol(&Label::new("a b")).unwrap(), "|a b|");
        assert_eq!(symbol(&Label::new("a:b")).unwrap(), "|a:b|");
        assert!(symbol(&Label::new("a|b")).is_none());
        assert!(symbol(&Label::new("a\\b")).is_none());
    }

    #[test]
    fn check_command_lists_labels_in_order() {
        assert_eq!(
            check_command(&set(&["cov%b", "cov%a", "x y"])),
            "(check-sat-assuming (cov%a cov%b |x y|))"
        );
        assert_eq!(check_command(&LabelSet::new()), "(check-sat)");
        assert_eq!(set_rlimit(10_000), "(set-option :rlimit 10000)");
    }

    #[test]
    fn a_plain_script_defines_the_enabled_labels() {
        let script = "(set-option :auto_config false)\n(set-option :smt.mbqi false)\n\
                      (set-option :produce-unsat-cores true)\n\
                      (declare-const cov%a Bool)\n(declare-const cov%b Bool)\n\
                      (declare-const |x y| Bool)\n(declare-const n Int)\n\
                      (assert (=> cov%a (> n 0)))\n";
        assert_eq!(
            plain_script(script, &set(&["cov%a", "x y"])).unwrap(),
            "(set-option :auto_config false)\n(set-option :smt.mbqi false)\n\
             (define-fun cov%a () Bool true)\n(declare-const cov%b Bool)\n\
             (define-fun |x y| () Bool true)\n(declare-const n Int)\n\
             (assert (=> cov%a (> n 0)))\n"
        );
        // no Label enabled: the script without the cores option
        assert_eq!(
            plain_script(script, &LabelSet::new()).unwrap(),
            script.replace("(set-option :produce-unsat-cores true)\n", "")
        );
        // a Label the script does not declare on a line of its own
        assert_eq!(plain_script(script, &set(&["cov%c"])), None);
        assert_eq!(
            leading_options(script),
            "(set-option :auto_config false)\n(set-option :smt.mbqi false)"
        );
        assert!(!plain_header(7).contains("unsat-cores"));
        assert!(plain_header(7).contains(":smt.random_seed 7"));
    }

    #[test]
    fn verdicts() {
        assert_eq!(parse_verdict(&lines("sat")).unwrap(), Verdict::Sat);
        assert_eq!(parse_verdict(&lines("\nunsat\n")).unwrap(), Verdict::Unsat);
        assert_eq!(parse_verdict(&lines("unknown")).unwrap(), Verdict::Unknown);
        assert!(parse_verdict(&lines("")).is_err());
        assert!(parse_verdict(&lines("sat\nsat")).is_err());
        let e = parse_verdict(&lines(
            "(error \"line 1 column 2: unknown constant x\")\nsat",
        ));
        assert_eq!(
            e.unwrap_err().0,
            "(error \"line 1 column 2: unknown constant x\")"
        );
    }

    #[test]
    fn silent_answers() {
        assert!(expect_silent(&lines("")).is_ok());
        assert!(expect_silent(&lines("  \n")).is_ok());
        assert!(expect_silent(&lines("success")).is_err());
        assert!(expect_silent(&lines("(error \"x\")")).is_err());
    }

    #[test]
    fn rlimit_count_from_statistics() {
        let stats = lines(
            "(:added-eqs                     12\n :memory 19.21\n :rlimit-count                  48213\n :time 0.01)",
        );
        assert_eq!(parse_rlimit_count(&stats).unwrap(), 48213);
        assert!(parse_rlimit_count(&lines("(:memory 1.0)")).is_err());
        assert!(parse_rlimit_count(&lines("(:rlimit-count x)")).is_err());
        assert!(parse_rlimit_count(&lines("(:rlimit-count)")).is_err());
    }

    #[test]
    fn cores() {
        assert_eq!(
            parse_core(&lines("(cov%b cov%a)")).unwrap(),
            set(&["cov%a", "cov%b"])
        );
        assert_eq!(parse_core(&lines("()")).unwrap(), LabelSet::new());
        assert_eq!(
            parse_core(&lines("(|x y|\n cov%c)")).unwrap(),
            set(&["x y", "cov%c"])
        );
        assert!(parse_core(&lines("cov%a")).is_err());
        assert!(parse_core(&lines("((a))")).is_err());
        assert!(parse_core(&lines("(error \"no core\")")).is_err());
    }

    #[test]
    fn reasons_and_their_results() {
        let r = |s| parse_reason(&lines(s)).unwrap();
        assert_eq!(r("(:reason-unknown \"canceled\")"), "canceled");
        assert_eq!(
            r("(:reason-unknown \"(incomplete quantifiers)\")"),
            "(incomplete quantifiers)"
        );
        assert_eq!(
            r("(:reason-unknown (incomplete quantifiers))"),
            "(incomplete quantifiers)"
        );
        assert_eq!(r("(:reason-unknown \"say \"\"hi\"\"\")"), "say \"hi\"");
        assert!(parse_reason(&lines("(:version \"4.16.0\")")).is_err());

        use CheckResult as R;
        assert_eq!(classify_reason("canceled"), R::ResourceLimitExceeded);
        assert_eq!(
            classify_reason("max. resource limit exceeded"),
            R::ResourceLimitExceeded
        );
        assert_eq!(classify_reason("unknown"), R::ResourceLimitExceeded);
        assert_eq!(classify_reason("(incomplete quantifiers)"), R::Incomplete);
        assert_eq!(
            classify_reason(" (incomplete (theory arithmetic)) "),
            R::Incomplete
        );
        assert_eq!(classify_reason("incomplete"), R::Incomplete);
        assert_eq!(
            classify_reason(
                "smt tactic failed to show goal to be sat/unsat (incomplete quantifiers)"
            ),
            R::Incomplete
        );
        assert_eq!(classify_reason("(incomplete)"), R::Incomplete);
        assert_eq!(classify_reason("(incompleteness)"), R::Unknown);
        assert_eq!(classify_reason("not incomplete"), R::Unknown);
        assert_eq!(classify_reason("interrupted from keyboard"), R::Stopped);
        assert_eq!(classify_reason("smt tactic failed"), R::Unknown);
    }

    #[test]
    fn tokenizer_rejects_unterminated_input() {
        assert!(parse_core(&lines("(|abc)")).is_err());
        assert!(parse_reason(&lines("(:reason-unknown \"abc)")).is_err());
    }
}
