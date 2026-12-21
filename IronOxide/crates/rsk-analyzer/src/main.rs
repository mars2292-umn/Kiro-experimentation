//! `rsk-analyzer`: the schedulability Analyzer CLI (tasks 15.1 to 16.2).
//!
//! ```text
//! rsk-analyzer --model task_model.json --wcet wcet.json --timing kernel_timing.json \
//!              --manifest build-manifest.json --out <dir> [--binary <elf>] [--allow-placeholders] \
//!              (or --placeholders [--timing measured.json]...: measured Kernel_Timing_Parameters over placeholders) \
//!              [--prefer measured|static] [--uppaal [--uppaal-timeout <s>] [--uppaal-memory <MiB>]]
//! ```
//!
//! Writes `report.json`, `report.txt`, `model.xml` and `model.q` (and the
//! confirmation model `model_confirm.xml`, `model_confirm.q`) into the
//! output directory. Exit status (R30.4): 0 PASS, 1 FAIL, 2 rejected
//! input, 3 internal error.
#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::process::ExitCode;

use rsk_analyzer::{inputs::Options, EXIT_INTERNAL, EXIT_REJECTED};
use rsk_model::report::Inputs;

fn usage() -> ExitCode {
    eprintln!("usage: rsk-analyzer --model <task_model.json> (--wcet <wcet.json> --timing <kernel_timing.json> | --placeholders [--wcet <measured.json>]... [--timing <measured.json>]...) --manifest <build-manifest.json> --out <dir> [--allow-placeholders] [--prefer measured|static] [--uppaal] [--uppaal-timeout <seconds>]");
    ExitCode::from(EXIT_INTERNAL)
}

fn read(path: &PathBuf) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut model = None;
    let mut wcet: Vec<PathBuf> = Vec::new();
    let mut timing: Vec<PathBuf> = Vec::new();
    let mut manifest = None;
    let mut binary: Option<PathBuf> = None;
    let mut out = None;
    let mut options = Options::default();
    let mut run_uppaal = false;
    let mut placeholders = false;
    let mut uppaal_timeout = 300u64;
    let mut uppaal_memory = 4096u64;
    let mut i = 0;
    while i < args.len() {
        let next = |i: &mut usize| -> Option<String> {
            *i += 1;
            args.get(*i).cloned()
        };
        match args[i].as_str() {
            "--model" => model = next(&mut i).map(PathBuf::from),
            "--wcet" => {
                if let Some(w) = next(&mut i).map(PathBuf::from) {
                    wcet.push(w);
                }
            }
            "--timing" => {
                if let Some(t) = next(&mut i).map(PathBuf::from) {
                    timing.push(t);
                }
            }
            "--manifest" => manifest = next(&mut i).map(PathBuf::from),
            // The analysed binary: its configuration image must hold the
            // analysed Tasks' Priorities (R28.8; 2026-12-15).
            "--binary" => match next(&mut i) {
                Some(b) => binary = Some(PathBuf::from(b)),
                None => return usage(),
            },
            "--out" => out = next(&mut i).map(PathBuf::from),
            "--allow-placeholders" => options.allow_placeholders = true,
            // Placeholder WCET_Records and Kernel_Timing_Parameters generated
            // from the model and the manifest (pre-hardware development runs;
            // implies --allow-placeholders; the report says so).
            "--placeholders" => {
                placeholders = true;
                options.allow_placeholders = true;
            }
            "--prefer" => options.prefer_method = next(&mut i),
            // R28.3: measured WCET_Records of a HIL build of this other
            // configuration (its Generated_Config checksum) are accepted.
            "--measured-on" => {
                if let Some(c) = next(&mut i) {
                    options.measured_on.push(c);
                }
            }
            "--uppaal" => run_uppaal = true,
            "--uppaal-timeout" => uppaal_timeout = next(&mut i).and_then(|s| s.parse().ok()).unwrap_or(300),
            "--uppaal-memory" => uppaal_memory = next(&mut i).and_then(|s| s.parse().ok()).unwrap_or(4096),
            _ => return usage(),
        }
        i += 1;
    }
    let (Some(model_p), Some(manifest_p), Some(out)) = (model, manifest, out) else {
        return usage();
    };
    let (model_text, manifest_text) = match (read(&model_p), read(&manifest_p)) {
        (Ok(m), Ok(b)) => (m, b),
        (m, b) => {
            for e in [m.err(), b.err()].into_iter().flatten() {
                eprintln!("rsk-analyzer: {e}");
            }
            return ExitCode::from(EXIT_INTERNAL);
        }
    };
    let (wcet_p, timing_p, wcet_text, timing_text) = if placeholders {
        // The model and the manifest are validated first so that the
        // placeholders carry the analysed binary's hash and build settings.
        let (model, manifest) = match (rsk_model::read_task_model(&model_text), rsk_model::read_build_manifest(&manifest_text)) {
            (Ok(m), Ok(b)) => (m, b),
            (m, b) => {
                for e in [m.err().map(|e| e.to_string()), b.err().map(|e| e.to_string())].into_iter().flatten() {
                    eprintln!("rsk-analyzer: rejected input: {e}");
                }
                return ExitCode::from(EXIT_REJECTED);
            }
        };
        let hash = manifest.get("binaries").and_then(|b| b.as_array()).and_then(|b| b.first()).and_then(|b| b.get("hash")).and_then(|h| h.as_str()).unwrap_or("sha256:unknown").to_string();
        let icache = manifest.pointer("/build/icache").and_then(|v| v.as_str()).unwrap_or("off").to_string();
        let (mut w, mut t) = rsk_analyzer::placeholders::make(&model, &hash, &icache);
        // Task 19.1: measured WCET_Records (`--wcet`, one file or more)
        // replace the placeholder records of their items; each measured
        // record carries its own binary hash (R28.3, R33.4).
        let mut wcet_names = Vec::new();
        for path in &wcet {
            let text = match read(path) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("rsk-analyzer: {e}");
                    return ExitCode::from(EXIT_INTERNAL);
                }
            };
            let measured = match rsk_model::read_wcet_set(&text) {
                Ok(m) => m,
                Err(e) => {
                    eprintln!("rsk-analyzer: rejected input: {}: {e}", path.display());
                    return ExitCode::from(EXIT_REJECTED);
                }
            };
            let taken = rsk_analyzer::placeholders::overlay_wcet(&mut w, &measured);
            wcet_names.push(format!("{} ({} item(s) taken)", path.display(), taken));
        }
        // Task 19.3: measured Kernel_Timing_Parameters (`--timing`, one file
        // or more) replace the placeholders of their symbols; the set keeps
        // the measurement binary's hash so that R28.3/R33.4 apply to it.
        let mut names = Vec::new();
        let mut givens: Vec<rsk_analyzer::copy_v::Given> = Vec::new();
        for path in &timing {
            let text = match read(path) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("rsk-analyzer: {e}");
                    return ExitCode::from(EXIT_INTERNAL);
                }
            };
            let measured = match rsk_model::read_kernel_timing(&text) {
                Ok(m) => m,
                Err(e) => {
                    eprintln!("rsk-analyzer: rejected input: {}: {e}", path.display());
                    return ExitCode::from(EXIT_REJECTED);
                }
            };
            let taken = rsk_analyzer::placeholders::overlay_timing(&mut t, &measured);
            if !taken.is_empty() {
                // R28.3, R33.4 (audit of 2026-12-03): the merged set keeps
                // one hash, clock and cache setting, the last file's, so
                // the gate sees those alone. Each file that gives a value
                // is therefore checked here: its binary is one the
                // Build_Manifest lists, and it agrees with the files
                // before it on the clock and the cache. Since 2026-12-06
                // (the audit of 2026-12-05, finding 69) the decision is
                // `copy_v::merged_label`, verified: the header is the last
                // file's exactly when every file that gave a value passes
                // both checks.
                let listed = ["binaries", "hil_binaries"].iter().any(|k| {
                    manifest.get(*k).and_then(|b| b.as_array()).is_some_and(|b| b.iter().any(|b| b.get("hash").and_then(|h| h.as_str()) == Some(measured.binary_hash.as_str())))
                });
                givens.push(rsk_analyzer::copy_v::Given { binary_hash: measured.binary_hash.clone(), listed, clock_hz: measured.clock_hz, icache: measured.icache.clone() });
                match rsk_analyzer::copy_v::merged_label(&givens) {
                    rsk_analyzer::copy_v::Label::Unlisted(_) => {
                        eprintln!("rsk-analyzer: rejected input: [R28.3] {}: the Kernel_Timing_Parameters' binary hash {} is not in the Build_Manifest", path.display(), measured.binary_hash);
                        return ExitCode::from(EXIT_REJECTED);
                    }
                    rsk_analyzer::copy_v::Label::Disagrees(_) => {
                        let (clock, cache) = (givens[0].clock_hz, &givens[0].icache);
                        eprintln!("rsk-analyzer: rejected input: [R28.3] {}: measured at {} Hz with icache `{}`, the files before it at {clock} Hz with icache `{cache}`", path.display(), measured.clock_hz, measured.icache);
                        return ExitCode::from(EXIT_REJECTED);
                    }
                    rsk_analyzer::copy_v::Label::Of(_) | rsk_analyzer::copy_v::Label::Placeholders => {}
                }
                // 2026-12-21 (audit of 2026-12-20, M9): and it is of the
                // analysed configuration, or of one named with
                // `--measured-on`.
                if let Err(why) = rsk_analyzer::inputs::timing_configuration(&manifest, &measured.binary_hash, &model.config_checksum, &options.measured_on) {
                    eprintln!("rsk-analyzer: rejected input: [R28.3] {}: {why}", path.display());
                    return ExitCode::from(EXIT_REJECTED);
                }
                t.binary_hash = measured.binary_hash.clone();
                t.target = measured.target.clone();
                t.clock_hz = measured.clock_hz;
                t.icache = measured.icache.clone();
            }
            names.push(format!("{} ({})", path.display(), if taken.is_empty() { "nothing taken".to_string() } else { taken.join(", ") }));
        }
        let timing_name = if names.is_empty() { "<placeholders>".to_string() } else { format!("<placeholders> + {}", names.join(" + ")) };
        let wcet_name = if wcet_names.is_empty() { "<placeholders>".to_string() } else { format!("<placeholders> + {}", wcet_names.join(" + ")) };
        (PathBuf::from(wcet_name), PathBuf::from(timing_name), rsk_model::print(&w), rsk_model::print(&t))
    } else {
        // Without `--placeholders` one file of each is the whole input: a
        // second was dropped without a word until 2026-12-21 (audit of
        // 2026-12-20, M9), so an analysis could be read as made on records
        // it never took.
        if wcet.len() > 1 || timing.len() > 1 {
            eprintln!("rsk-analyzer: rejected input: more than one `--wcet` or `--timing` file is taken only with `--placeholders` (each then replaces the placeholders of its items); without it exactly one of each is the input");
            return ExitCode::from(EXIT_REJECTED);
        }
        let (Some(wcet_p), Some(timing_p)) = (wcet.into_iter().next(), timing.into_iter().next()) else {
            return usage();
        };
        match (read(&wcet_p), read(&timing_p)) {
            (Ok(w), Ok(t)) => (wcet_p, timing_p, w, t),
            (w, t) => {
                for e in [w.err(), t.err()].into_iter().flatten() {
                    eprintln!("rsk-analyzer: {e}");
                }
                return ExitCode::from(EXIT_INTERNAL);
            }
        }
    };
    let texts = (model_text, wcet_text, timing_text, manifest_text);
    let loaded = match rsk_analyzer::load(&texts.0, &texts.1, &texts.2, &texts.3) {
        Ok(l) => l,
        Err(rejected) => {
            for r in &rejected {
                eprintln!("rsk-analyzer: rejected input: {r}");
            }
            return ExitCode::from(EXIT_REJECTED);
        }
    };
    let (model, wcet, timing, manifest) = (loaded.model, loaded.wcet, loaded.timing, loaded.manifest);
    let names = Inputs {
        task_model: format!("{} ({})", model_p.display(), sha(&texts.0)),
        wcet_records: format!("{} ({})", wcet_p.display(), sha(&texts.1)),
        kernel_timing: format!("{} ({})", timing_p.display(), sha(&texts.2)),
        build_manifest: format!("{} ({})", manifest_p.display(), sha(&texts.3)),
    };
    let config_image = match &binary {
        None => None,
        Some(path) => match std::fs::read(path).map_err(|e| e.to_string()).and_then(rsk_analyzer::config_image_of) {
            Ok(image) => Some(image),
            Err(e) => {
                eprintln!("rsk-analyzer: rejected input: [R28.8] {}: {e}", path.display());
                return ExitCode::from(EXIT_REJECTED);
            }
        },
    };
    let mut analysis = rsk_analyzer::analyze_binary(&model, &wcet, &timing, &manifest, names, &options, config_image.as_deref());
    if let Err(e) = std::fs::create_dir_all(&out) {
        eprintln!("rsk-analyzer: cannot create {}: {e}", out.display());
        return ExitCode::from(EXIT_INTERNAL);
    }
    let xml_path = out.join("model.xml");
    let q_path = out.join("model.q");
    if !analysis.uppaal_xml.is_empty() {
        let _ = std::fs::write(&xml_path, &analysis.uppaal_xml);
        let _ = std::fs::write(&q_path, &analysis.uppaal_query);
        // The confirmation model (R31.5): written beside the export, run by
        // the cross-check only on a possible miss while the RTA reports PASS.
        let confirm_paths = (out.join("model_confirm.xml"), out.join("model_confirm.q"));
        let confirm = match rsk_analyzer::uppaal::confirmation_of(&analysis.uppaal_xml, &analysis.uppaal_query) {
            Some((cx, cq)) => std::fs::write(&confirm_paths.0, cx).is_ok() && std::fs::write(&confirm_paths.1, cq).is_ok(),
            None => false,
        };
        if run_uppaal {
            let cc = rsk_analyzer::uppaal::cross_check(
                &xml_path,
                &q_path,
                confirm.then_some((confirm_paths.0.as_path(), confirm_paths.1.as_path())),
                analysis.report.result == "PASS",
                uppaal_timeout,
                uppaal_memory,
            );
            analysis.report.cross_check = rsk_model::report::CrossCheck {
                status: cc.status.to_string(),
                detail: cc.detail,
            };
        }
    }
    let json = rsk_analyzer::report::render_json(&analysis.report);
    let text = rsk_analyzer::report::render_text(&analysis.report);
    if std::fs::write(out.join("report.json"), &json).is_err() || std::fs::write(out.join("report.txt"), &text).is_err() {
        eprintln!("rsk-analyzer: cannot write the report into {}", out.display());
        return ExitCode::from(EXIT_INTERNAL);
    }
    print!("{text}");
    ExitCode::from(analysis.exit)
}

/// A short content hash for the report's input provenance (R30.2); the
/// Build_Manifest carries the binary hashes themselves.
fn sha(text: &str) -> String {
    // FNV-1a 64 over the text: a stable fingerprint without a hashing
    // dependency in the Analyzer (the evidence store hashes files itself).
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("fnv1a:{h:016x}")
}
