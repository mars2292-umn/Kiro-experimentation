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
//!
//! Audit of 2026-12-20, a low item of the Lean tree: two definitions of a
//! configuration's directory are written by hand and were compared with
//! nothing. `tablesQ` (`WitnessChecked.lean`), the tables the
//! Config_Checker expects, is compared here with the tables that tool
//! builds from the generated Task_Model (`recompute::expected_tables`);
//! and the constants `stiT` (`WitnessTabT.lean`) writes out are compared
//! with those of the generated crate's `SystemTables` implementation. The
//! Analyzer's inputs (`WitnessAnalysis.lean`) are compared by a test of
//! that crate (`crates/rsk-analyzer/tests/lean_copy.rs`).

use std::path::Path;

use crate::diag::{Report, Rule};

pub const TAB: &str = "proofs/aeneas/lean/Tab";

pub fn check(root: &Path, report: &mut Report) {
    let Ok(entries) = std::fs::read_dir(root.join(TAB)) else { return };
    let mut dirs: Vec<_> = entries.flatten().map(|e| e.path()).filter(|p| p.join("Tables.lean").is_file()).collect();
    dirs.sort();
    let mut compared = 0;
    let mut by_hand = 0;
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
        // The definitions written by hand, where the directory has them.
        if let Ok(checked) = std::fs::read_to_string(dir.join("WitnessChecked.lean")) {
            let file = format!("{TAB}/{name}/WitnessChecked.lean");
            let model_path = manifest_path.replace("system_manifest.rs", "task_model.json");
            match expected_tables_text(&root.join(&model_path)) {
                Ok(text) if squeeze(&checked).contains(&squeeze(&text)) => by_hand += 1,
                Ok(text) => report.error(Rule::LeanTables, Some(file), format!("`tablesQ` is not the tables the Config_Checker builds from {model_path}; it should read:\n{text}")),
                Err(d) => report.error(Rule::LeanTables, Some(file), format!("{model_path}: {d}")),
            }
        }
        if let Ok(tabt) = std::fs::read_to_string(dir.join("WitnessTabT.lean")) {
            let file = format!("{TAB}/{name}/WitnessTabT.lean");
            match compare_constants(&tabt, &manifest) {
                Ok(()) => by_hand += 1,
                Err(d) => report.error(Rule::LeanTables, Some(file), format!("{d} ({manifest_path})")),
            }
        }
    }
    report.note(format!("Lean tables: {by_hand} definitions written by hand (`tablesQ`, the constants of `stiT`) are the Config_Checker's tables and the generated crate's constants"));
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

fn squeeze(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

/// `def tablesQ` as `WitnessChecked.lean` writes it, from the tables the
/// Config_Checker builds from a generated Task_Model.
fn expected_tables_text(model: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(model).map_err(|e| e.to_string())?;
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let m = rsk_confcheck::model::Model::parse(&json)?;
    Ok(tables_text(&rsk_confcheck::recompute::expected_tables(&m)?))
}

fn tables_text(t: &rsk_confcheck::image_v::Tables) -> String {
    let mkv = |items: Vec<String>| format!("mkv [{}] (by decide)", items.join(", "));
    let bytes = |v: &[u8]| mkv(v.iter().map(|b| format!("{b}#u8")).collect());
    let tasks = t.tasks.iter().map(|x| format!("⟨{}#u8, {}#u8, {}#u8, {}#u64, {}#u64, {}#u64, {}#u32, {}#u8, {}⟩", x.priority, x.partition, x.kind, x.offset, x.period, x.deadline, x.budget, x.mit_policy, x.fpu)).collect();
    let resources = t.resources.iter().map(|x| format!("⟨{}#u8, {}#u8⟩", x.ceiling, x.partition)).collect();
    let access = t.access.iter().map(|row| mkv(row.iter().map(|b| b.to_string()).collect())).collect();
    let partitions = t.partitions.iter().map(|x| format!("⟨{}#u8, {}#u8, {}#u8, {}#u8, {}#u32⟩", x.level, x.fault_response, x.overrun_response, x.deadline_response, x.mit_threshold)).collect();
    format!(
        "def tablesQ : rsk_confcheck.image_v.Tables :=\n  {{ tasks := {},\n    resources := {},\n    access := {},\n    partitions := {},\n    operating_duration := {}#u64,\n    slot_release := {},\n    slot_deadline := {},\n    slot_budget := {},\n    slot_count := {}#u8 }}",
        mkv(tasks),
        mkv(resources),
        mkv(access),
        mkv(partitions),
        t.operating_duration,
        bytes(&t.slot_release),
        bytes(&t.slot_deadline),
        bytes(&t.slot_budget),
        t.slot_count
    )
}

/// The constants `stiT` writes out, each with its Lean suffix.
const CONSTANTS: [(&str, &str); 8] =
    [("CONFIG_CHECKSUM", "#u32"), ("LAYOUT_CHECKSUM", "#u32"), ("PRIORITY_BITS", "#u8"), ("CPUID", "#u32"), ("HFCLK_XTAL", ""), ("FPU_NEEDED", ""), ("FP_FLUSH_TO_ZERO", ""), ("TICK_HZ", "#u64")];

/// A constant's value in a generated manifest: the item of the file
/// (`pub const NAME: T = v;`) or, where the `SystemTables` implementation
/// alone has it, the associated constant.
fn manifest_constant(manifest: &str, name: &str) -> Option<String> {
    let value = |line: &str| Some(line[line.find('=')? + 1..].trim().trim_end_matches(';').trim().to_string());
    let top = format!("pub const {name}:");
    let inner = format!("const {name}:");
    let found = manifest.lines().find(|l| l.starts_with(&top)).or_else(|| manifest.lines().find(|l| l.trim_start().starts_with(&inner) && !l.contains(&format!("= {name};"))))?;
    value(found)
}

/// A constant's value in `stiT` (`NAME := ok v#ty,`).
fn lean_constant(lean: &str, name: &str, suffix: &str) -> Option<String> {
    let at = lean.find("def stiT ")?;
    let key = format!("{name} := ok ");
    let from = at + lean[at..].find(&key)? + key.len();
    let end = from + lean[from..].find(|c: char| c == ',' || c == '\n')?;
    Some(lean[from..end].trim().strip_suffix(suffix)?.to_string())
}

fn number(s: &str) -> Option<u64> {
    match s.strip_prefix("0x") {
        Some(h) => u64::from_str_radix(h, 16).ok(),
        None => s.parse().ok(),
    }
}

fn compare_constants(lean: &str, manifest: &str) -> Result<(), String> {
    for (name, suffix) in CONSTANTS {
        let l = lean_constant(lean, name, suffix).ok_or(format!("`stiT` has no `{name}` of the form `{name} := ok <value>{suffix}`"))?;
        let m = manifest_constant(manifest, name).ok_or(format!("the generated crate has no constant `{name}`"))?;
        let same = match (number(&l), number(&m)) {
            (Some(a), Some(b)) => a == b,
            _ => l == m,
        };
        if !same {
            return Err(format!("`stiT` has `{name}` = {l} and the generated crate {m}"));
        }
    }
    Ok(())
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

    /// Audit of 2026-12-20: the constants `stiT` writes out by hand.
    #[test]
    fn the_constants_written_by_hand_are_compared_with_the_generated_crates() {
        let lean = "def stiT : X :=\n  { IRQ_COUNT := ok Sys.IRQ_COUNT,\n    CONFIG_CHECKSUM := ok 0x5d04f26b#u32,\n    LAYOUT_CHECKSUM := ok 0xc63f4c0d#u32,\n    PRIORITY_BITS := ok 8#u8,\n    CPUID := ok 0x410fc240#u32,\n    HFCLK_XTAL := ok false,\n    FPU_NEEDED := ok true,\n    FP_FLUSH_TO_ZERO := ok false,\n    TICK_HZ := ok 25000000#u64,\n    DMA_COUNT := ok ND }\n";
        let manifest = "pub const TICK_HZ: u64 = 25000000;\npub const CONFIG_CHECKSUM: u32 = 0x5d04f26b;\npub const LAYOUT_CHECKSUM: u32 = 0xc63f4c0d;\nimpl SystemTables for Sys {\n    const PRIORITY_BITS: u8 = 8;\n    const CPUID: u32 = 0x410fc240;\n    const HFCLK_XTAL: bool = false;\n    const FPU_NEEDED: bool = true;\n    const FP_FLUSH_TO_ZERO: bool = false;\n    const TICK_HZ: u64 = 25000000;\n    const CONFIG_CHECKSUM: u32 = CONFIG_CHECKSUM;\n    const LAYOUT_CHECKSUM: u32 = LAYOUT_CHECKSUM;\n}\n";
        assert_eq!(compare_constants(lean, manifest), Ok(()));
        // The declaration changed and the checksum here did not.
        let d = compare_constants(lean, &manifest.replace("0x5d04f26b", "0x5d04f26c")).unwrap_err();
        assert!(d.contains("`CONFIG_CHECKSUM` = 0x5d04f26b and the generated crate 0x5d04f26c"), "{d}");
        assert!(compare_constants(lean, &manifest.replace("FPU_NEEDED: bool = true", "FPU_NEEDED: bool = false")).unwrap_err().contains("FPU_NEEDED"));
        assert!(compare_constants(&lean.replace("PRIORITY_BITS := ok 8#u8", "PRIORITY_BITS := ok 4#u8"), manifest).unwrap_err().contains("PRIORITY_BITS"));
        assert!(compare_constants(&lean.replace("    CPUID := ok 0x410fc240#u32,\n", ""), manifest).unwrap_err().contains("no `CPUID`"));
    }

    /// And `tablesQ`: the text is the Config_Checker's tables, field by field.
    #[test]
    fn the_expected_tables_are_rendered_as_the_lean_file_writes_them() {
        use rsk_confcheck::image_v::{PartitionCfg, ResourceCfg, Tables, TaskCfg};
        let t = Tables {
            tasks: vec![TaskCfg { priority: 7, partition: 0, kind: 1, offset: 2, period: 250000, deadline: 250000, budget: 25000, mit_policy: 0, fpu: true }],
            resources: vec![ResourceCfg { ceiling: 7, partition: 0 }],
            access: vec![vec![true]],
            partitions: vec![PartitionCfg { level: 0, fault_response: 1, overrun_response: 5, deadline_response: 4, mit_threshold: 10 }],
            operating_duration: 5000000,
            slot_release: vec![0],
            slot_deadline: vec![1],
            slot_budget: vec![2],
            slot_count: 5,
        };
        let text = squeeze(&tables_text(&t));
        assert!(text.contains(&squeeze("tasks := mkv [⟨7#u8, 0#u8, 1#u8, 2#u64, 250000#u64, 250000#u64, 25000#u32, 0#u8, true⟩] (by decide),")), "{text}");
        assert!(text.contains(&squeeze("access := mkv [mkv [true] (by decide)] (by decide), partitions := mkv [⟨0#u8, 1#u8, 5#u8, 4#u8, 10#u32⟩] (by decide), operating_duration := 5000000#u64, slot_release := mkv [0#u8] (by decide)")), "{text}");
        assert!(text.ends_with(&squeeze("slot_count := 5#u8 }")), "{text}");
    }
}
