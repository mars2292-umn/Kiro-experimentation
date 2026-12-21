//! The Lean translations of the generated tables are of the generated
//! crates (audit of 2026-12-20, M4).
//!
//! `proofs/aeneas/lean/Tab/<Configuration>/Tables.lean` is the Aeneas
//! translation of one configuration's system crate, made by hand
//! (`proofs/aeneas/README.md`), and the theorems of that directory are
//! about its constants. Three of the fourteen stayed as they were when
//! their declarations' Budgets changed, and nothing reported it. This
//! check reads, in each translation, the declaration file it names and
//! the bytes of `RSK_CONFIG_IMAGE`, and requires them to be the bytes of
//! `RSK_CONFIG_IMAGE` in that declaration's generated
//! `system_manifest.rs` (`gen/` for `lib.rs`, `gen-<variant>/` for
//! `<variant>.rs`). The image is the encoding of `CONFIG` (R26.4, checked
//! where the manifest is compiled): Tasks, Resources, Partitions, the
//! operating duration and the slot tables. What it does not hold, and
//! this check therefore does not compare: the Endpoint, DMA, signal and
//! binding tables and the stack bounds.

use std::path::Path;

use crate::diag::{Report, Rule};

pub const TAB: &str = "proofs/aeneas/lean/Tab";

pub fn check(root: &Path, report: &mut Report) {
    let Ok(entries) = std::fs::read_dir(root.join(TAB)) else { return };
    let mut dirs: Vec<_> = entries.flatten().map(|e| e.path()).filter(|p| p.join("Tables.lean").is_file()).collect();
    dirs.sort();
    let mut compared = 0;
    for dir in &dirs {
        let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let file = format!("{TAB}/{name}/Tables.lean");
        let Ok(lean) = std::fs::read_to_string(dir.join("Tables.lean")) else { continue };
        let Some(manifest_path) = manifest_of(&lean) else {
            report.error(Rule::LeanTables, Some(file), "the translation names no declaration (`apps/<application>/decl/src/<file>.rs`)");
            continue;
        };
        let Ok(manifest) = std::fs::read_to_string(root.join(&manifest_path)) else {
            report.error(Rule::LeanTables, Some(file), format!("the generated crate of the translation's declaration is missing ({manifest_path})"));
            continue;
        };
        match compare(&lean, &manifest) {
            Ok(()) => compared += 1,
            Err(d) => report.error(Rule::LeanTables, Some(file), format!("{d} ({manifest_path}); regenerate the translation (proofs/aeneas/README.md)")),
        }
    }
    report.note(format!("Lean tables: `RSK_CONFIG_IMAGE` of {compared} of {} translations under {TAB} is the generated crate's", dirs.len()));
}

/// The generated `system_manifest.rs` of the declaration the translation names.
fn manifest_of(lean: &str) -> Option<String> {
    let at = lean.find("/decl/src/")?;
    let start = lean[..at].rfind("'apps/")? + 1;
    let app = &lean[start..at];
    let rest = &lean[at + "/decl/src/".len()..];
    let stem = rest[..rest.find(".rs'")?].to_string();
    let gen = if stem == "lib" { "gen".to_string() } else { format!("gen-{stem}") };
    Some(format!("{app}/{gen}/system_manifest.rs"))
}

/// The bytes of `def RSK_CONFIG_IMAGE` in a translation.
fn lean_image(lean: &str) -> Option<Vec<u8>> {
    let at = lean.find("def RSK_CONFIG_IMAGE ")?;
    let body = &lean[at..];
    let open = body.find('[')?;
    let close = open + body[open..].find(']')?;
    body[open + 1..close].split(',').map(|b| b.trim().strip_suffix("#u8")?.parse().ok()).collect()
}

/// The bytes of `pub static RSK_CONFIG_IMAGE` in a generated manifest.
fn manifest_image(manifest: &str) -> Option<Vec<u8>> {
    let line = manifest.lines().find(|l| l.starts_with("pub static RSK_CONFIG_IMAGE:"))?;
    let open = line.find("= [")? + 2;
    let close = line.rfind(']')?;
    line[open + 1..close].split(',').map(|b| u8::from_str_radix(b.trim().strip_prefix("0x")?, 16).ok()).collect()
}

fn compare(lean: &str, manifest: &str) -> Result<(), String> {
    let l = lean_image(lean).ok_or("the translation has no `RSK_CONFIG_IMAGE`")?;
    let m = manifest_image(manifest).ok_or("the generated crate has no `RSK_CONFIG_IMAGE`")?;
    if l.len() != m.len() {
        return Err(format!("`RSK_CONFIG_IMAGE` has {} bytes in the translation and {} in the generated crate", l.len(), m.len()));
    }
    match l.iter().zip(&m).position(|(a, b)| a != b) {
        Some(i) => Err(format!("`RSK_CONFIG_IMAGE` differs from the generated crate's at byte {i} ({} against {}): the translation is of an earlier declaration", l[i], m[i])),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEAN: &str = "/-- [rsk_system::RSK_CONFIG_IMAGE]\n    Source: 'apps/p1-demo/decl/src/nrf52840_stress.rs', lines 17:0-116:1\n    Visibility: public -/\n@[global_simps, irreducible]\ndef RSK_CONFIG_IMAGE : Array Std.U8 4#usize :=\n  Array.make 4#usize [\n    7#u8, 0#u8,\n    255#u8, 16#u8\n    ]\n";

    #[test]
    fn a_translation_is_compared_with_its_declarations_generated_crate() {
        assert_eq!(manifest_of(LEAN).as_deref(), Some("apps/p1-demo/gen-nrf52840_stress/system_manifest.rs"));
        assert_eq!(manifest_of(&LEAN.replace("nrf52840_stress.rs", "lib.rs")).as_deref(), Some("apps/p1-demo/gen/system_manifest.rs"));
        assert_eq!(lean_image(LEAN), Some(vec![7, 0, 255, 16]));
        let manifest = "pub static RSK_CONFIG_IMAGE: [u8; 4] = [0x07, 0x00, 0xff, 0x10];\n";
        assert_eq!(compare(LEAN, manifest), Ok(()));
        // A Budget changed in the declaration and not in the translation.
        let d = compare(LEAN, "pub static RSK_CONFIG_IMAGE: [u8; 4] = [0x07, 0x00, 0xfe, 0x10];\n").unwrap_err();
        assert!(d.contains("at byte 2 (255 against 254)"), "{d}");
        assert!(compare(LEAN, "pub static RSK_CONFIG_IMAGE: [u8; 3] = [0x07, 0x00, 0xff];\n").unwrap_err().contains("4 bytes in the translation and 3"));
        assert!(compare("", manifest).is_err());
        assert!(compare(LEAN, "").is_err());
    }
}
