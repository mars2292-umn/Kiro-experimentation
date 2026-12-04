//! The witnesses of the Lean proofs' hypothesis structures
//! (`docs/proof_witnesses.toml`, 2026-12-03).
//!
//! A theorem that assumes a structure or a class proves nothing if nothing
//! satisfies the hypothesis. Every Prop-valued `structure` and `class` of
//! the handwritten Lean libraries is a hypothesis structure; each has one
//! entry in the register, with a witness (a closed theorem of a named
//! file, built by `lake build` like every other) or with the reason it
//! has none.
//!
//! `check` fails when a hypothesis structure has no entry, when an entry
//! names a structure or a definition that is gone, and when a witness is
//! not a theorem of its file or its statement does not name the
//! structure. With `strict` it fails on every entry without a witness
//! too (`cargo xtask witnesses`).

use std::collections::BTreeMap;
use std::path::Path;

use crate::diag::{Report, Rule};

const REGISTER: &str = "docs/proof_witnesses.toml";
const LEAN: &str = "proofs/aeneas/lean";
const LIBRARIES: [&str; 4] = ["Sched", "Tools", "Hw", "Proto"];

/// The Prop-valued `structure`s and `class`es of a Lean source: the name
/// (its last component) of each declaration whose header, up to `where`
/// and before any `extends`, ends with `: Prop`.
pub fn hypothesis_structures(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let Some(rest) = line.strip_prefix("structure ").or_else(|| line.strip_prefix("class ")) else { continue };
        let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '.' || *c == '\'').collect();
        if name.is_empty() {
            continue;
        }
        let header = lines[i..lines.len().min(i + 10)].join(" ");
        let header = header.split_whitespace().collect::<Vec<_>>().join(" ");
        let Some(end) = header.find(" where") else { continue };
        let head = &header[..end];
        let head = head.find(" extends ").map_or(head, |k| &head[..k]);
        if head.trim_end().ends_with(": Prop") {
            out.push(name.rsplit('.').next().unwrap_or(&name).to_string());
        }
    }
    out
}

/// Whether `text` has a theorem `name` whose statement (up to `:=`)
/// names `structure` as a word.
fn states(text: &str, name: &str, structure: &str) -> bool {
    let key = format!("theorem {name}");
    let mut from = 0;
    while let Some(k) = text[from..].find(&key) {
        let at = from + k;
        let after = &text[at + key.len()..];
        let boundary = after.chars().next().is_none_or(|c| !(c.is_alphanumeric() || c == '_' || c == '\''));
        if boundary {
            let statement = after.split(":=").next().unwrap_or("");
            let word = |c: char| c.is_alphanumeric() || c == '_';
            let mut p = 0;
            while let Some(j) = statement[p..].find(structure) {
                let s = p + j;
                let before = statement[..s].chars().next_back().is_none_or(|c| !word(c));
                let behind = statement[s + structure.len()..].chars().next().is_none_or(|c| !word(c));
                if before && behind {
                    return true;
                }
                p = s + structure.len();
            }
            return false;
        }
        from = at + key.len();
    }
    false
}

pub fn check(root: &Path, strict: bool, report: &mut Report) {
    let lean = root.join(LEAN);
    // The hypothesis structures of the libraries, with their files.
    let mut found: BTreeMap<String, String> = BTreeMap::new();
    for lib in LIBRARIES {
        let Ok(dir) = std::fs::read_dir(lean.join(lib)) else { continue };
        let mut files: Vec<_> = dir.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "lean")).collect();
        files.sort();
        for path in files {
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            let rel = format!("{lib}/{}", path.file_name().and_then(|n| n.to_str()).unwrap_or(""));
            for name in hypothesis_structures(&text) {
                found.insert(name, rel.clone());
            }
        }
    }
    let text = match std::fs::read_to_string(root.join(REGISTER)) {
        Ok(t) => t,
        Err(e) => {
            report.error(Rule::Proof, Some(REGISTER.to_string()), format!("cannot read the witness register: {e}"));
            return;
        }
    };
    let doc: toml::Table = match text.parse() {
        Ok(v) => v,
        Err(e) => {
            report.error(Rule::Proof, Some(REGISTER.to_string()), format!("the witness register is not TOML: {e}"));
            return;
        }
    };
    let (mut witnessed, mut open) = (0usize, Vec::new());
    let mut entered: Vec<String> = Vec::new();
    for (table, is_definition) in [("structure", false), ("definition", true)] {
        for entry in doc.get(table).and_then(|v| v.as_array()).into_iter().flatten() {
            let field = |k: &str| entry.get(k).and_then(|v| v.as_str()).unwrap_or("");
            let (name, file) = (field("name"), field("file"));
            let at = Some(format!("{REGISTER}: {name}"));
            if name.is_empty() || file.is_empty() {
                report.error(Rule::Proof, at, "an entry needs `name` and `file`");
                continue;
            }
            if entered.iter().any(|n| n == name) {
                report.error(Rule::Proof, at.clone(), "entered twice");
            }
            entered.push(name.to_string());
            let source = std::fs::read_to_string(lean.join(file)).unwrap_or_default();
            if is_definition {
                if !source.contains(&format!("def {name} ")) {
                    report.error(Rule::Proof, at.clone(), format!("`{file}` has no definition `{name}`"));
                }
            } else {
                match found.get(name) {
                    None => report.error(Rule::Proof, at.clone(), "names no Prop-valued structure or class of the libraries"),
                    Some(f) if f != file => report.error(Rule::Proof, at.clone(), format!("is declared in `{f}`, not in `{file}`")),
                    _ => {}
                }
            }
            match (field("witness"), field("open")) {
                ("", "") => report.error(Rule::Proof, at, "has neither a `witness` nor an `open` reason"),
                ("", _) => open.push(name.to_string()),
                (witness, _) => {
                    let wfile = field("witness_file");
                    let wtext = std::fs::read_to_string(lean.join(wfile)).unwrap_or_default();
                    if field("on").is_empty() {
                        report.error(Rule::Proof, at.clone(), "a witness needs `on`: the real object it is of");
                    }
                    if states(&wtext, witness, name) {
                        witnessed += 1;
                    } else {
                        report.error(Rule::Proof, at, format!("`{wfile}` has no theorem `{witness}` that states `{name}`"));
                    }
                }
            }
        }
    }
    for (name, file) in &found {
        if !entered.iter().any(|n| n == name) {
            report.error(
                Rule::Proof,
                Some(format!("{LEAN}/{file}")),
                format!("the hypothesis structure `{name}` has no witness: no entry in {REGISTER} (a `witness` theorem, or the reason there is none)"),
            );
        }
    }
    if strict {
        for name in &open {
            report.error(Rule::Proof, Some(format!("{REGISTER}: {name}")), "has no witness (`open`)");
        }
    }
    report.note(format!(
        "hypothesis structures of the Lean proofs: {} entries, {witnessed} with a witness, {} without ({REGISTER})",
        entered.len(),
        open.len()
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prop_structures_and_classes_are_found() {
        let text = "structure A (x : Nat) : Prop where\n  a : x = x\nstructure Data where\n  n : Nat\nclass C (k : Nat)\n    (m : Nat) :\n    Prop where\n  c : True\nclass D (k : Nat) : Prop\n  extends C k k where\nstructure ns.E : Prop where\n";
        assert_eq!(hypothesis_structures(text), ["A", "C", "D", "E"]);
    }

    #[test]
    fn a_witness_states_its_structure() {
        let text = "theorem witness_A : ∃ x, A x := ⟨0, ⟨rfl⟩⟩\ntheorem witness_Ab : AB := ab\ntheorem witness_B : True := trivial\n";
        assert!(states(text, "witness_A", "A"));
        assert!(!states(text, "witness_B", "B"));
        assert!(!states(text, "witness_Ab", "A"));
        assert!(!states(text, "witness_C", "C"));
    }
}
