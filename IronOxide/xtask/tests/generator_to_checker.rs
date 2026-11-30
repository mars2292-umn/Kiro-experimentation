//! The Generator's tables as the Config_Checker reads them, for a
//! declaration no application has: a Sporadic_Task whose MIT policy is
//! `discard` (R9.4: no release slot for it). Until 2026-11-29 the two
//! tools' slot rules differed on exactly such a Task and nothing ran both
//! on one; the Config_Checker's own test states the Generator's numbering
//! by hand. The Task is the P1 demo's `echo`, released by a signal (a Task
//! bound to an interrupt may only defer, R19.4).
//!
//! No binary is built: the image the Generator emits as `RSK_CONFIG_IMAGE`
//! (`derive::config_bytes`) and its checksum are handed to the checks the
//! Config_Checker runs on the symbol of a linked binary.
#![forbid(unsafe_code)]

use std::fs;
use std::path::PathBuf;

use rsk_confcheck::{image, model::Model, recompute, Outcome};

const DEFER: &str = "task echo (sporadic, signal = tick, mit = 20.ms(), mit_policy = defer,";
const DISCARD: &str = "task echo (sporadic, signal = tick, mit = 20.ms(), mit_policy = discard,";

/// The Config_Checker's verdict on what the Generator makes of `source`,
/// and the Generator's slot capacity.
fn checked(source: &str) -> (Outcome, u8) {
    let parsed = rsk_gen::syntax::parse_source(source).unwrap_or_else(|e| panic!("{e}"));
    let outputs = rsk_gen::outputs(&parsed.decl, "rsk-system").unwrap_or_else(|e| panic!("{e:?}"));
    let json: serde_json::Value = serde_json::from_str(&outputs.task_model_json).expect("the Task_Model is JSON");
    let model = Model::parse(&json).expect("the Task_Model the Generator wrote");
    let mut out = Outcome::default();
    recompute::check_model(&model, &mut out);
    let bytes = rsk_gen::derive::config_bytes(&outputs.generated);
    let img = image::Image { address: 0, stored_checksum: rsk_gen::derive::checksum(&outputs.generated), bytes };
    let mut ppi_rules = Outcome::default();
    let ppi = recompute::expected_ppi(&model, &mut ppi_rules);
    let tables_len = recompute::check_ppi_binary(&ppi, &img.bytes, None, &mut out).unwrap_or(img.bytes.len());
    let tables = image::decode(&img.bytes[..tables_len]).expect("the Generator's image decodes");
    recompute::check_binary(&model, &img, tables_len, &tables, &mut out);
    (out, tables.slot_count)
}

#[test]
fn r9_4_the_checker_accepts_the_generators_tables_for_a_discarding_task() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let source = fs::read_to_string(root.join("apps/p1-demo/decl/src/lib.rs")).expect("the P1 demo's declaration");
    assert_eq!(source.matches(DEFER).count(), 1, "the P1 demo's `echo` Task is no longer declared as this test expects");

    let (deferring, slots_deferring) = checked(&source);
    assert!(deferring.discrepancies.is_empty(), "the demo as declared: {:?}", deferring.discrepancies);

    let (discarding, slots_discarding) = checked(&source.replace(DEFER, DISCARD));
    assert!(discarding.discrepancies.is_empty(), "with `echo` discarding: {:?}", discarding.discrepancies);
    assert!(discarding.checked > 0);
    // The one release slot fewer is in the tables both tools agreed on.
    assert_eq!(u32::from(slots_discarding) + 1, u32::from(slots_deferring));
}

/// The two tools' own tables of each Target name the same peripherals at
/// the same register blocks, the same Kernel-owned ones and the same number
/// of interrupt lines (2026-11-29). Neither is checked against the
/// hardware here: both are transcriptions of the same data sheets, and
/// that a register block is where they say is the Hardware_Model's
/// assumption, exercised on the rig by the isolation suite.
#[test]
fn the_generators_and_the_checkers_target_tables_agree() {
    for target in [&rsk_gen::target::NRF52840, &rsk_gen::target::NRF52840_COVERAGE, &rsk_gen::target::QEMU_MPS2_AN386] {
        let name = target.model_name;
        let mut ours: Vec<(String, u64)> = target.peripherals.iter().map(|p| (p.name.to_string(), u64::from(p.window_base))).collect();
        let mut theirs: Vec<(String, u64)> = recompute::peripheral_bases(name).iter().map(|(n, b)| (n.to_string(), *b)).collect();
        ours.sort();
        theirs.sort();
        assert_eq!(ours, theirs, "{name}: the peripherals and their register blocks");
        assert!(target.peripherals.iter().all(|p| p.window_size == 0x1000), "{name}: a register block is 4 KiB");
        let mut owned: Vec<&str> = target.peripherals.iter().filter(|p| p.kernel_owned).map(|p| p.name).collect();
        let mut theirs_owned: Vec<&str> = recompute::kernel_owned(name).to_vec();
        owned.sort_unstable();
        theirs_owned.sort_unstable();
        assert_eq!(owned, theirs_owned, "{name}: the Kernel-owned peripherals");
        assert_eq!(usize::from(target.irq_count), recompute::irq_lines(name), "{name}: the interrupt lines");
    }
}
