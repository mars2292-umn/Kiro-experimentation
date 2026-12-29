//! Tasks 15.1 and 15.2: one test per rejection rule of R28 (and R13.3,
//! R33.5) and the response-time analysis of R29 (Property 16 is proven in
//! `rta.rs`; these tests check the term derivation and the verdicts on the
//! P1 demo's Task_Model and on hand-computed sets).
#![forbid(unsafe_code)]

use rsk_analyzer::inputs::{self, AnalysedTask, Options};
use rsk_analyzer::rta::{self, Outcome, Term};
use rsk_analyzer::{analyze, load, placeholders, report, response_times, EXIT_FAIL, EXIT_PASS, EXIT_REJECTED};
use rsk_model::report::Inputs;
use rsk_model::task_model::TaskModel;
use rsk_model::{KernelTiming, WcetRecord, WcetSet};

const DEMO: &str = include_str!("../../../apps/p1-demo/gen/task_model.json");
const HASH: &str = "sha256:demo";

fn model() -> TaskModel {
    rsk_model::read_task_model(DEMO).unwrap()
}

fn model_with(find: &str, replace: &str) -> TaskModel {
    assert_eq!(DEMO.matches(find).count(), 1, "`{find}` must occur once in the demo model");
    rsk_model::read_task_model(&DEMO.replacen(find, replace, 1)).unwrap_or_else(|e| panic!("{e}"))
}

/// A schema-valid Build_Manifest for the demo model.
fn manifest(model: &TaskModel) -> serde_json::Value {
    serde_json::json!({
        "schema": "rsk-build-manifest/1",
        "source": {"revision": "0000000000000000000000000000000000000000", "dirty": false, "tracked": true},
        "lock_file": {"hash": "sha256:lock"},
        "toolchain": {"rustc": "rustc 1.95.0", "cargo": "cargo 1.95.0"},
        "profile": {"version": model.profile.version, "variant": model.profile.variant},
        "build": {"target": "thumbv7em-none-eabihf", "cargo_profile": "release", "panic": "abort", "icache": "off"},
        "generated_config_checksum": model.config_checksum,
        "binaries": [{"package": "p1-demo", "target": "p1-demo", "file": "p1-demo", "hash": HASH, "loadable_bytes": 1, "config_checksum": model.config_checksum}]
    })
}

fn names() -> Inputs {
    Inputs { task_model: "m".into(), wcet_records: "w".into(), kernel_timing: "k".into(), build_manifest: "b".into() }
}

fn dev() -> Options {
    Options { allow_placeholders: true, prefer_method: None, measured_on: Vec::new() }
}

/// Runs `prepare` on the model with placeholder timing and returns the rejections.
fn rejections_of(model: &TaskModel, wcet: &WcetSet, timing: &KernelTiming, manifest: &serde_json::Value, options: &Options) -> Vec<String> {
    match inputs::prepare(model, wcet, timing, manifest, options) {
        Ok(_) => vec![],
        Err(r) => r.iter().map(ToString::to_string).collect(),
    }
}

fn assert_rejects(rejections: &[String], rule: &str, fragment: &str) {
    assert!(rejections.iter().any(|r| r.starts_with(&format!("[{rule}]")) && r.contains(fragment)), "expected [{rule}] ... {fragment} in {rejections:#?}");
}

// ------------------------------------------------------------- R28.1

#[test]
fn r28_1_schema_violations_are_reported_with_their_json_path() {
    let m = model();
    let (w, t) = placeholders::make(&m, HASH, "off");
    let good = load(DEMO, &rsk_model::print(&w), &rsk_model::print(&t), &manifest(&m).to_string());
    assert!(good.is_ok());
    let bad_model = DEMO.replacen("\"priority\": 7", "\"priority\": 9", 1);
    let err = load(&bad_model, &rsk_model::print(&w), &rsk_model::print(&t), &manifest(&m).to_string()).err().unwrap();
    assert!(err.iter().any(|e| e.starts_with("Task_Model:") && e.contains("/tasks/0/priority")), "{err:?}");
    let bad_manifest = "{\"schema\": \"rsk-build-manifest/0\"}";
    let err = load(DEMO, &rsk_model::print(&w), &rsk_model::print(&t), bad_manifest).err().unwrap();
    assert!(err.iter().any(|e| e.starts_with("Build_Manifest:") && e.contains("not supported")), "{err:?}");
    let bad_wcet = rsk_model::print(&w).replacen("\"wcet_cycles\"", "\"wcet_cycle\"", 1);
    let err = load(DEMO, &bad_wcet, &rsk_model::print(&t), &manifest(&m).to_string()).err().unwrap();
    assert!(err.iter().any(|e| e.starts_with("WCET_Records:") && e.contains("/records/0")), "{err:?}");
}

// ------------------------------------------------------------- R28.2, R13.3

#[test]
fn r28_2_a_task_entry_or_critical_section_without_a_record_fails_naming_it() {
    let m = model();
    let (mut w, t) = placeholders::make(&m, HASH, "off");
    w.records.retain(|r| r.item != "part0.control");
    assert_rejects(&rejections_of(&m, &w, &t, &manifest(&m), &dev()), "R28.2", "part0.control");
    let (mut w, _) = placeholders::make(&m, HASH, "off");
    w.records.retain(|r| r.item != "part0.sensor#cs:state");
    assert_rejects(&rejections_of(&m, &w, &t, &manifest(&m), &dev()), "R28.2", "part0.sensor#cs:state");
}

#[test]
fn r13_3_a_missing_kernel_timing_parameter_is_rejected_naming_it() {
    let m = model();
    let (w, mut t) = placeholders::make(&m, HASH, "off");
    t.parameters.retain(|p| p.symbol != "delta_timer");
    assert_rejects(&rejections_of(&m, &w, &t, &manifest(&m), &dev()), "R13.3", "delta_timer");
}

// ------------------------------------------------------------- R28.3

#[test]
fn r28_3_records_of_another_binary_clock_or_cache_setting_are_rejected() {
    let m = model();
    let (mut w, t) = placeholders::make(&m, HASH, "off");
    w.records[0].binary_hash = "sha256:other".into();
    assert_rejects(&rejections_of(&m, &w, &t, &manifest(&m), &dev()), "R28.3", "binary hash sha256:other");
    let (mut w, _) = placeholders::make(&m, HASH, "off");
    w.records[0].clock_hz = 64_000_000;
    assert_rejects(&rejections_of(&m, &w, &t, &manifest(&m), &dev()), "R28.3", "clock 64000000 Hz");
    let (mut w, _) = placeholders::make(&m, HASH, "off");
    w.records[0].icache = "on".into();
    assert_rejects(&rejections_of(&m, &w, &t, &manifest(&m), &dev()), "R28.3", "icache `on`");
    let (w, mut t2) = placeholders::make(&m, HASH, "off");
    t2.binary_hash = "sha256:other".into();
    assert_rejects(&rejections_of(&m, &w, &t2, &manifest(&m), &dev()), "R28.3", "Kernel_Timing_Parameters' binary hash");
    // Placeholders are rejected unless the development option is given (R33.1).
    let r = rejections_of(&m, &w, &t, &manifest(&m), &Options::default());
    assert_rejects(&r, "R28.3", "placeholder");
    assert_rejects(&r, "R13.2", "placeholder");
}

// ------------------------------------------------------------- R28.4

#[test]
fn r28_4_a_wcet_above_the_budget_fails_naming_the_task() {
    let m = model();
    let (mut w, t) = placeholders::make(&m, HASH, "off");
    let control = w.records.iter_mut().find(|r| r.item == "part0.control").unwrap();
    control.wcet_cycles = 25_001; // the Budget is 25,000 cycles (1 ms at 25 MHz)
    assert_rejects(&rejections_of(&m, &w, &t, &manifest(&m), &dev()), "R28.4", "part0.control");
}

// ------------------------------------------------------------- R28.5

#[test]
fn r28_5_a_task_on_another_core_is_rejected_citing_ng_01() {
    let m = model_with("\"id\": \"part0.control\",\n      \"core\": 0", "\"id\": \"part0.control\",\n      \"core\": 1");
    let (w, t) = placeholders::make(&m, HASH, "off");
    assert_rejects(&rejections_of(&m, &w, &t, &manifest(&m), &dev()), "NG-01", "part0.control");
}

/// R27.2: a Resource marked global, and an Endpoint whose core pair names
/// a core other than 0, are rejected citing NG-01 and naming the item
/// (the Endpoint rule was missing until 2026-11-21).
#[test]
fn r27_2_a_global_resource_and_an_endpoint_on_another_core_are_rejected_citing_ng_01() {
    let mut m: TaskModel = rsk_model::read_task_model(DEMO).unwrap();
    let resource = m.resources[0].id.clone();
    m.resources[0].core = rsk_model::task_model::ResourceCore::Text("global".into());
    let (w, t) = placeholders::make(&m, HASH, "off");
    assert_rejects(&rejections_of(&m, &w, &t, &manifest(&m), &dev()), "NG-01", &resource);

    let mut m: TaskModel = rsk_model::read_task_model(DEMO).unwrap();
    let endpoint = m.endpoints[0].id.clone();
    m.endpoints[0].cores = vec![0, 1];
    let (w, t) = placeholders::make(&m, HASH, "off");
    assert_rejects(&rejections_of(&m, &w, &t, &manifest(&m), &dev()), "NG-01", &endpoint);
}

// ------------------------------------------------------------- R28.6

#[test]
fn r28_6_unsupported_variant_version_or_construct_is_rejected_naming_it() {
    let m = model_with("\"variant\": \"Ravenscar\"", "\"variant\": \"Jorvik\"");
    let (w, t) = placeholders::make(&m, HASH, "off");
    assert_rejects(&rejections_of(&m, &w, &t, &manifest(&m), &dev()), "R28.6", "Jorvik");
    let m = model_with(&format!("\"version\": \"{}\"", rsk_analyzer::profile_version::PROFILE_VERSION), "\"version\": \"0.1\"");
    let (w, t) = placeholders::make(&m, HASH, "off");
    assert_rejects(&rejections_of(&m, &w, &t, &manifest(&m), &dev()), "R28.6", "Profile 0.1");
    // Endpoints are accepted since task 21.2 (the demo declares one): their
    // operations are inside the Jobs' bounds and L_kernel, and the explicit
    // terms of R40.2 are reported as omitted until task 21.5.
    let m = model();
    assert!(!m.endpoints.is_empty(), "the demo declares the `telemetry` Endpoint");
    let (w, t) = placeholders::make(&m, HASH, "off");
    let prepared = inputs::prepare(&m, &w, &t, &manifest(&m), &dev()).unwrap_or_else(|r| panic!("{r:?}"));
    assert!(prepared.omitted_terms.iter().any(|o| o.contains("R40.2") && o.contains("telemetry")), "{:?}", prepared.omitted_terms);
}

// ------------------------------------------------------------- R28.7

#[test]
fn r28_7_the_larger_record_is_used_unless_a_method_is_designated_and_the_record_is_reported() {
    let m = model();
    let (mut w, t) = placeholders::make(&m, HASH, "off");
    let base = w.records.iter().find(|r| r.item == "part0.control").unwrap().clone();
    w.records.retain(|r| r.item != "part0.control");
    w.records.push(WcetRecord { method: "measured".into(), wcet_cycles: 20_000, tool: "rsk-wcet".into(), ..base.clone() });
    w.records.push(WcetRecord { method: "static".into(), wcet_cycles: 22_000, tool: "static-tool".into(), ..base.clone() });
    let p = inputs::prepare(&m, &w, &t, &manifest(&m), &dev()).unwrap();
    let control = p.tasks.iter().find(|x| x.id == "part0.control").unwrap();
    assert_eq!(control.wcet, 22_000);
    assert!(control.wcet_provenance[0].contains("static"), "{:?}", control.wcet_provenance);
    let p = inputs::prepare(&m, &w, &t, &manifest(&m), &Options { allow_placeholders: true, prefer_method: Some("measured".into()), measured_on: Vec::new() }).unwrap();
    let control = p.tasks.iter().find(|x| x.id == "part0.control").unwrap();
    assert_eq!(control.wcet, 20_000);
    assert!(control.wcet_provenance[0].contains("measured"));
}

// ------------------------------------------------------------- R28.8

#[test]
fn r28_8_a_checksum_mismatch_or_absence_is_rejected() {
    let m = model();
    let (w, t) = placeholders::make(&m, HASH, "off");
    let mut bad = manifest(&m);
    bad["generated_config_checksum"] = serde_json::json!("0x00000001");
    assert_rejects(&rejections_of(&m, &w, &t, &bad, &dev()), "R28.8", "differs");
    let mut absent = manifest(&m);
    absent.as_object_mut().unwrap().remove("generated_config_checksum");
    assert_rejects(&rejections_of(&m, &w, &t, &absent, &dev()), "R28.8", "records no Generated_Config checksum");
}

// ------------------------------------------------------------- R33.5

#[test]
fn r33_5_an_observed_maximum_above_a_static_bound_is_rejected() {
    let m = model();
    let (mut w, t) = placeholders::make(&m, HASH, "off");
    let base = w.records.iter().find(|r| r.item == "part0.control").unwrap().clone();
    w.records.retain(|r| r.item != "part0.control");
    w.records.push(WcetRecord {
        method: "measured".into(),
        wcet_cycles: 20_000,
        measured: Some(rsk_model::wcet::Measured { runs: 100, max_observed: 19_000, margin_percent: 5, coverage_branch_percent: 100, scenarios: vec![] }),
        ..base.clone()
    });
    w.records.push(WcetRecord { method: "static".into(), wcet_cycles: 18_000, ..base.clone() });
    assert_rejects(&rejections_of(&m, &w, &t, &manifest(&m), &dev()), "R33.5", "part0.control");
}

// ------------------------------------------------------------- R29.1, R29.5: the recurrence

fn task(id: &str, priority: u8, c: u64, period: u64, deadline: u64) -> AnalysedTask {
    AnalysedTask {
        id: id.into(),
        partition: "p".into(),
        level: "A".into(),
        priority,
        period_cycles: period,
        deadline_cycles: deadline,
        c,
        b: 0,
        b_source: String::new(),
        o: 0,
        j: 0,
        e: c,
        intake: 0, events: 0, hk_period: 1, hk_cost: 0,
        stops_overruns: false,
        sporadic: false,
        longest_cs: 0,
        endpoint_cost: 0,
        source_interrupt: false,
        source_endpoint: None,
        defer: false,
        wcet_provenance: vec![],
        wcet: c,
    }
}

/// The textbook set C = (1, 2, 3), T = (4, 6, 12): R = (1, 3, 10).
#[test]
fn r29_1_the_least_fixed_point_matches_the_hand_computation() {
    let tasks = vec![task("a", 3, 1, 4, 4), task("b", 2, 2, 6, 6), task("c", 1, 3, 12, 12)];
    let r: Vec<(u64, bool)> = response_times(&tasks).iter().map(|w| (w.r, w.schedulable)).collect();
    assert_eq!(r, vec![(1, true), (3, true), (10, true)]);
    // Blocking, overhead, and jitter add to the base and shift R (R29.1).
    let mut with_terms = tasks.clone();
    with_terms[2].b = 1;
    with_terms[2].o = 1;
    with_terms[2].j = 1;
    let w = &response_times(&with_terms)[2];
    // base 5: 5 -> 5+2+2=9 -> 5+3+4=12 -> 5+3+4=12; R = 12 + J = 13 > D = 12.
    assert_eq!((w.r, w.schedulable), (13, false));
}

/// Property 16 cross-check: the exec fixed point equals the least fixed
/// point found by a brute-force search on small sets.
#[test]
fn r32_1_fixpoint_agrees_with_brute_force_on_small_sets() {
    let mut seed = 12345u64;
    let mut next = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as u64
    };
    for _ in 0..200 {
        let n = (next() % 3) as usize + 1;
        let terms: Vec<Term> = (0..n).map(|_| Term { jitter: next() % 4, period: next() % 9 + 1, bound: next() % 4 }).collect();
        let base = next() % 5 + 1;
        let deadline = 400;
        let brute = (0..=deadline).find(|&w| {
            let s: u64 = base + terms.iter().map(|t| (w + t.jitter).div_ceil(t.period) * t.bound).sum::<u64>();
            s == w
        });
        match (rta::fixpoint(base, &terms, 0, deadline), brute) {
            (Outcome::Fixpoint(w), Some(b)) => assert_eq!(w, b, "{terms:?} base {base}"),
            (Outcome::NotSchedulable(w), None) => assert!(w > deadline, "{terms:?}"),
            (Outcome::NotSchedulable(w), Some(b)) => assert!(w <= b && w > deadline, "{terms:?} w {w} brute {b}"),
            (r, b) => panic!("{terms:?} base {base}: {r:?} vs brute {b:?}"),
        }
    }
}

// ------------------------------------------------------------- R29.6, R29.7

#[test]
fn r29_6_overflow_is_an_error_not_a_result() {
    let terms = vec![Term { jitter: 0, period: 1, bound: u64::MAX / 2 }, Term { jitter: 0, period: 1, bound: u64::MAX / 2 }];
    assert_eq!(rta::fixpoint(10, &terms, 0, u64::MAX), Outcome::Overflow);
    let tasks = vec![task("a", 2, u64::MAX, 10, u64::MAX), task("b", 1, 1, 10, u64::MAX)];
    let w = &response_times(&tasks)[1];
    assert!(w.overflow && !w.schedulable);
    let m = model();
    let (wc, t) = placeholders::make(&m, HASH, "off");
    let mut tasks = inputs::prepare(&m, &wc, &t, &manifest(&m), &dev()).unwrap().tasks;
    tasks[0].e = u64::MAX;
    let a = response_times(&tasks);
    assert!(a.iter().skip(1).all(|w| w.overflow), "{a:?}");
}

#[test]
fn r29_7_iteration_stops_at_the_deadline_with_a_lower_bound() {
    let terms = vec![Term { jitter: 0, period: 4, bound: 2 }];
    // w = 3 + 2*ceil(w/4): 3 -> 5 -> 7 -> 7; with D = 6 the iteration stops at 7 > 6.
    assert_eq!(rta::fixpoint(3, &terms, 0, 100), Outcome::Fixpoint(7));
    assert_eq!(rta::fixpoint(3, &terms, 0, 6), Outcome::NotSchedulable(7));
    // The Task's own jitter counts against the deadline (R = J + w).
    assert_eq!(rta::fixpoint(3, &terms, 1, 7), Outcome::NotSchedulable(7));
    assert_eq!(rta::fixpoint(3, &terms, 1, 8), Outcome::Fixpoint(7));
}

// ------------------------------------------------------------- R29.2, R29.3, R29.4: the terms on the demo

/// R29.2, and the Analyzer's half of R14.10: the work of stopping or
/// restarting a Partition is in the blocking term of every Task it can
/// delay.
#[test]
fn r29_2_blocking_is_the_longest_lower_priority_critical_section_with_a_ceiling_at_least_the_priority() {
    let m = model();
    let (w, t) = placeholders::make(&m, HASH, "off");
    let p = inputs::prepare(&m, &w, &t, &manifest(&m), &dev()).unwrap();
    let by = |id: &str| p.tasks.iter().find(|x| x.id == id).unwrap();
    // control (P7) and echo (P6): sensor (P5) holds `state` (Ceiling 7) for
    // its placeholder WCET, the Budget of 8.5 ms = 212,500 cycles (8.75 ms
    // before task 21.6 added `control`'s `report` role, 8.7 ms until the
    // Kernel-level terms of 2026-11-14).
    // Since 2026-12-20 (R29.2 as amended; the audit of that day, H7) a
    // Resource site blocks for its WCET and the lock's two Kernel entries,
    // each a whole entry of 300 placeholder cycles: 213,100 (212,500 until
    // then).
    assert_eq!((by("part0.control").b, by("part0.control").b_source.as_str()), (213_100, "part0.sensor#cs:state"));
    assert_eq!(by("part0.echo").b, 213_100);
    // sensor itself and the Tasks below the Ceiling's reach with no lower
    // locker: the Kernel-level terms (L_kernel 2,000 or the stop/restart
    // work 5,000 of R14.10, whichever is larger).
    assert_eq!((by("part0.sensor").b, by("part0.sensor").b_source.as_str()), (5_000, "Partition stop/restart work (R14.10)"));
    // The cross-Partition clause of R29.2: a site of a lower Task of another
    // Partition whose Partition stops overrunning Jobs (part2: `overrun =
    // END_JOB`) blocks for Budget_l + Δ_detect + Δ_enforce. sampler (part2,
    // P1) holds `stats` (Ceiling 3), which reaches log (part1, P2): 12,500 +
    // 300 + 300.
    assert_eq!((by("part1.log").b, by("part1.log").b_source.as_str()), (13_100, "part2.sampler#cs:stats"));
    // Within part2 the same site blocks filter (P3) for its placeholder
    // WCET, the Budget of 500 us = 12,500 cycles; since 2026-12-20 (audit
    // H7, R29.2 amended) the site also carries its lock and unlock entries,
    // charged whole: 13,100.
    assert_eq!((by("part2.filter").b, by("part2.filter").b_source.as_str()), (13_100, "part2.sampler#cs:stats"));
    // pulse (part1, P4) is above every Ceiling that a lower Task of another
    // Partition can raise (part2's is 3); sampler is the lowest Task.
    assert_eq!(by("part1.pulse").b, 5_000);
    assert_eq!(by("part2.sampler").b, 5_000);
    // Every accessor of a Resource is a Task of the declaring Partition (PR-03).
    assert!(m.resources.iter().all(|r| r.accessors.iter().all(|a| a.starts_with(&format!("{}.", r.partition)))));
}

#[test]
fn r29_3_the_kernel_overhead_of_a_job_sums_the_table_13_1_terms() {
    let m = model();
    let (w, t) = placeholders::make(&m, HASH, "off");
    let p = inputs::prepare(&m, &w, &t, &manifest(&m), &dev()).unwrap();
    let by = |id: &str| p.tasks.iter().find(|x| x.id == id).unwrap();
    // Placeholders: every Δ is 300 cycles. control: release + dispatch +
    // complete + wake (1,200), four timed events (release, deadline, Budget,
    // and the Budget event of a Job that blocks it: 1,200; three until
    // 2026-11-14), two Critical_Section
    // sites' lock in + out (1,200), Δ_hm (300), FP save + restore because the
    // set has an FPU-using Task (600), Δ_entry (300, R13.6): 4,800; plus,
    // since task 21.5 (R40.2), its Endpoint roles' operations per Job at
    // max(Δ_send, Δ_recv): one each on `telemetry` and `pingpong`, and
    // since task 21.6 two on `report` (a receive and a reply), and since
    // task 21.7 one on the three-role `triangle` (1,500): 6,300; and since
    // 2026-12-02 Δ_dispatch for each of the six Tasks of a lower Priority,
    // whose dispatch vector can be deferred once per Release (1,800): 8,100;
    // and since 2026-12-04 Δ_dispatch once more for the Job's own dispatch
    // vector taken a second time with nothing to dispatch (300): 8,400;
    // and since 2026-12-10 Δ_dispatch with the Health_Monitor response (the
    // stub entry a Job-ending response owes, 300): 8,700.
    // Since 2026-12-20 (R29.3 as amended; the audit of that day, H4) every
    // Kernel entry is charged its parameter and the entry's overhead, and
    // the placeholders keep a whole entry at 300 cycles (the parameter 180,
    // Δ_entry 60, Δ_fp_save and Δ_fp_restore 30 each): the sum above stands
    // but for its single Δ_entry and FP pair, 120 where they were 900:
    // 7,920.
    assert_eq!(by("part0.control").o, 7_920);
    // echo (sporadic, deferral policy, no Critical_Section, no Endpoint):
    // five timed events (deadline, Budget, unmask, deferral, a blocking
    // Job's Budget event: 1,500), no lock and Endpoint terms, plus Δ_irq
    // and Δ_stamp: 4,500; five Tasks of a lower Priority (1,500): 6,000;
    // its own vector's second entry (300): 6,300; the stub entry a
    // Job-ending response owes (300): 6,600.
    // 5,820 since 2026-12-20, as above.
    assert_eq!(by("part0.echo").o, 5_820);
    // log (periodic, no Critical_Section): 3,600, plus its roles' declared
    // operations (`telemetry` sink `ops = 4`, `pingpong` sink `ops = 2`, a
    // receive and a reply per Job, since task 21.6 `relay` ctl, one
    // operation per Job, and since task 21.7 `triangle` mid, `ops = 2`:
    // 2,700): 6,300; one Task of a lower Priority (300): 6,600; its own
    // vector's second entry (300): 6,900; the stub entry a Job-ending
    // response owes (300): 7,200.
    // 6,420 since 2026-12-20 (audit H4, R29.3 amended): every entry is
    // charged its parameter and the entry's overhead, and the placeholders
    // were rebalanced with it, as above.
    assert_eq!(by("part1.log").o, 6_420);
    // J is J_rel for every Task (Table 13-1).
    assert!(p.tasks.iter().all(|x| x.j == 500));
}

#[test]
fn r29_4_interference_bounds_depend_on_the_partition_overrun_response() {
    let m = model();
    let (w, t) = placeholders::make(&m, HASH, "off");
    let p = inputs::prepare(&m, &w, &t, &manifest(&m), &dev()).unwrap();
    let by = |id: &str| p.tasks.iter().find(|x| x.id == id).unwrap();
    // part0 RECORD_AND_CONTINUE: E = Budget + O, with O as a Job costs the
    // Tasks below (since 2026-12-02): of the six deferred dispatch vectors
    // in `control`'s own O_i (one per lower-Priority Task, 300 placeholder
    // cycles each) E holds one, its own.
    let control = by("part0.control");
    assert!(!control.stops_overruns);
    assert_eq!(control.e, control.c + control.o - 5 * 300);
    // part1 END_JOB: E = Budget + Δ_detect + Δ_enforce + L_j + O (L_j = 300:
    // no Resource Critical_Section, but since task 21.5 its Endpoint
    // operations are Critical_Sections of Δ_send and Δ_recv, R40.2).
    let log = by("part1.log");
    assert!(log.stops_overruns);
    assert_eq!(log.longest_cs, 300);
    // (`log` has one Task below it, so its O_i and the O of its E agree.)
    assert_eq!(log.e, log.c + 300 + 300 + 300 + log.o);
}

#[test]
fn r29_6_a_term_that_exceeds_u64_is_rejected_not_saturated() {
    // Δ_release at u64::MAX: O_i of every Task exceeds u64, so `prepare`
    // reports the overflow (R29.6) instead of a saturated term.
    let m = model();
    let (w, mut t) = placeholders::make(&m, HASH, "off");
    t.parameters.iter_mut().find(|p| p.symbol == "delta_release").unwrap().cycles = u64::MAX;
    assert_rejects(&rejections_of(&m, &w, &t, &manifest(&m), &dev()), "R29.6", "overflow");
    // A lower Task's Budget + Δ_detect + Δ_enforce beyond u64 overflows B_i
    // of the Tasks it blocks across Partitions (sampler's `stats` reaches
    // log, R29.2), and nothing else.
    let (w, mut t) = placeholders::make(&m, HASH, "off");
    t.parameters.iter_mut().find(|p| p.symbol == "delta_detect").unwrap().cycles = u64::MAX - 100;
    assert_rejects(&rejections_of(&m, &w, &t, &manifest(&m), &dev()), "R29.6", "overflow");
}

#[test]
fn r29_2_a_dispatch_longer_than_l_kernel_is_refused() {
    // B_i is a maximum that includes L_kernel; Property 18 over the run
    // with a late dispatch supposes it covers one dispatch (5.8a).
    let m = model();
    let (w, mut t) = placeholders::make(&m, HASH, "off");
    let l_kernel = t.parameters.iter().find(|p| p.symbol == "l_kernel").unwrap().cycles;
    t.parameters.iter_mut().find(|p| p.symbol == "delta_dispatch").unwrap().cycles = l_kernel;
    assert!(inputs::prepare(&m, &w, &t, &manifest(&m), &dev()).is_ok());
    t.parameters.iter_mut().find(|p| p.symbol == "delta_dispatch").unwrap().cycles = l_kernel + 1;
    assert_rejects(&rejections_of(&m, &w, &t, &manifest(&m), &dev()), "R29.2", "longer than L_kernel");
}

#[test]
fn r28_1_a_critical_section_site_whose_resource_is_unknown_is_rejected_naming_it() {
    // The Resource `part0.state` renamed in its declaration only: the sites
    // `part0.control#cs:state` and `part0.sensor#cs:state` then name no
    // Resource of part0; the first Task's site is reported.
    let m = model_with("\"id\": \"part0.state\"", "\"id\": \"part0.stat3\"");
    let (w, t) = placeholders::make(&m, HASH, "off");
    assert_rejects(&rejections_of(&m, &w, &t, &manifest(&m), &dev()), "R28.1", "part0.control#cs:state");
}

/// Audit of 2026-11-29: a Task's `endpoint_roles` and `cs_sites` and its
/// Endpoint source are read by the resolution, and nothing compared them
/// with the Endpoints' roles and the Task's Resources. A role text that
/// named no role was charged one operation, and a Task left out of its own
/// role, or with a Resource and no site, lost the term: an optimistic
/// verdict. Each such disagreement is now a rejection (`front_v::ties`).
#[test]
fn r28_1_task_model_fields_that_disagree_with_one_another_are_rejected() {
    let edited = |edit: &dyn Fn(&mut serde_json::Value)| -> Vec<String> {
        let mut v = serde_json::to_value(model()).unwrap();
        edit(&mut v);
        let m: TaskModel = serde_json::from_value(v).unwrap();
        let (w, t) = placeholders::make(&m, HASH, "off");
        rejections_of(&m, &w, &t, &manifest(&m), &dev())
    };
    let task = |v: &serde_json::Value, id: &str| v["tasks"].as_array().unwrap().iter().position(|t| t["id"] == id).unwrap();
    assert!(edited(&|_| {}).is_empty(), "the demo model as generated is consistent");
    // A role text that names no role of the Endpoint.
    let r = edited(&|v| {
        let i = task(v, "part0.control");
        v["tasks"][i]["endpoint_roles"][0] = "telemetry.nobody".into();
    });
    assert_rejects(&r, "R28.1", "`part0.control` lists the Endpoint role `telemetry.nobody`");
    // A role text that names another Task's role.
    let r = edited(&|v| {
        let i = task(v, "part0.control");
        v["tasks"][i]["endpoint_roles"][0] = "telemetry.sink".into();
    });
    assert_rejects(&r, "R28.1", "`part0.control` lists the Endpoint role `telemetry.sink`");
    // A role its Task does not list: the Task's operations on the Endpoint
    // would not be charged.
    let r = edited(&|v| {
        let i = task(v, "part1.log");
        v["tasks"][i]["endpoint_roles"].as_array_mut().unwrap().retain(|x| x != "telemetry.sink");
    });
    assert_rejects(&r, "R28.1", "role `sink` of Endpoint `telemetry` is played by Task `part1.log`");
    // A Resource without a site: its Critical_Section would block no one.
    let r = edited(&|v| {
        let i = task(v, "part0.sensor");
        v["tasks"][i]["cs_sites"].as_array_mut().unwrap().remove(0);
    });
    assert_rejects(&r, "R28.1", "`part0.sensor` accesses Resource `part0.state` and has no Critical_Section site");
    // An Endpoint source of which the Task plays no role.
    let r = edited(&|v| {
        let i = task(v, "part0.echo");
        v["tasks"][i]["source"] = serde_json::json!({"endpoint": "telemetry", "role": "sink"});
    });
    assert_rejects(&r, "R28.1", "`part0.echo` is released by an Endpoint");
}

#[test]
fn r19_2_the_kernel_level_work_of_a_lower_task_interferes_with_every_task() {
    let m = model();
    let (w, t) = placeholders::make(&m, HASH, "off");
    let p = inputs::prepare(&m, &w, &t, &manifest(&m), &dev()).unwrap();
    let by = |id: &str| p.tasks.iter().position(|x| x.id == id).unwrap();
    let timer = p.tasks[0].hk_cost;
    assert!(timer > 0);
    // echo (sporadic, P6) is below control (P7): control's recurrence
    // carries echo's intake, ⌈w / MIT⌉ · Δ_irq (300 placeholder cycles per
    // 500,000-cycle MIT), and its other timed events (deadline, Budget,
    // unmask) for one Job more, and nothing else of echo.
    let control = inputs::terms_for(&p.tasks, by("part0.control"));
    let echo_terms: Vec<_> = control.iter().filter(|x| x.task == by("part0.echo")).collect();
    assert_eq!(echo_terms.len(), 2);
    assert_eq!(echo_terms[0].kind, rsk_analyzer::terms::TERM_INTAKE);
    // Each lower term and the housekeeping term carry J_rel (2026-11-14:
    // an entry comes up to J_rel after its event's instant).
    let j_rel = p.tasks[0].j;
    assert_eq!((echo_terms[0].term.jitter, echo_terms[0].term.period, echo_terms[0].term.bound), (j_rel, 500_000, 300));
    assert_eq!(echo_terms[1].kind, rsk_analyzer::terms::TERM_EVENTS);
    assert_eq!((echo_terms[1].term.jitter, echo_terms[1].term.period), (j_rel, 500_000));
    // Its unmask event, its deferral under `defer`, and its deadline event
    // unless the analysis shows it schedulable.
    let echo = &p.tasks[by("part0.echo")];
    assert!((1..=3).contains(&(echo_terms[1].term.bound / timer)) && echo_terms[1].term.bound % timer == 0);
    assert_eq!(echo_terms[1].term.bound, echo.events);
    // sensor (periodic, P5) is below control: its release event once per
    // period (2026-11-14; a lower Periodic_Task had no term before), and
    // its deadline event only if the analysis does not show it schedulable.
    let sensor_terms: Vec<_> = control.iter().filter(|x| x.task == by("part0.sensor")).collect();
    assert_eq!((sensor_terms[0].kind, sensor_terms[0].term.jitter, sensor_terms[0].term.bound), (rsk_analyzer::terms::TERM_INTAKE, j_rel, timer));
    let sensor_events = p.tasks[by("part0.sensor")].events;
    assert!(sensor_events == 0 || sensor_events == timer);
    assert_eq!(sensor_terms.len(), if sensor_events == 0 { 1 } else { 2 });
    // The housekeeping event is the last term of every Task.
    let hk = control.last().unwrap();
    assert_eq!((hk.kind, hk.task, hk.term.jitter, hk.term.period, hk.term.bound), (rsk_analyzer::terms::TERM_HOUSEKEEPING, p.tasks.len(), j_rel, 2_000_000, timer));
    // The period is the Kernel's 2,000,000 ticks at this model's clock
    // ratio (the QEMU board: one cycle per tick), not at the nRF52840's 4.
    assert_eq!((m.clock.cpu_hz, m.clock.tick_hz), (25_000_000, 25_000_000));
    // sensor (P5) is below echo: echo is in hep(sensor) and interferes by
    // its Jobs (E = Budget + O, the intake in O), not by a separate term.
    let sensor = inputs::terms_for(&p.tasks, by("part0.sensor"));
    let echo_terms: Vec<_> = sensor.iter().filter(|x| x.task == by("part0.echo")).collect();
    assert_eq!(echo_terms.len(), 1);
    assert_eq!(echo_terms[0].kind, rsk_analyzer::terms::TERM_JOBS);
    assert_eq!(echo_terms[0].term.bound, p.tasks[by("part0.echo")].e);
    let r = response_times(&p.tasks);
    let control_r = r.iter().find(|x| x.id == "part0.control").unwrap();
    assert!(control_r.interference.iter().any(|i| i.task == "part0.echo (intake, R19.2)" && i.e_cycles == 300 && i.jobs == 1));
    assert!(control_r.interference.iter().any(|i| i.task == "part0.sensor (intake, R19.2)" && i.e_cycles == timer && i.jobs == 1));
    assert!(control_r.interference.iter().any(|i| i.task == "Kernel housekeeping (R19.2)" && i.jobs == 1));
}

#[test]
fn the_housekeeping_period_is_the_kernels() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../rsk-logic/src/logic/kernel.rs")).unwrap();
    assert!(src.contains("pub const HOUSEKEEPING_PERIOD: u64 = 16_000_000 / 8;"));
    assert_eq!(inputs::HOUSEKEEPING_PERIOD_TICKS, 16_000_000 / 8);
    // In cycles by the model's clock ratio: 4 per tick on the nRF52840.
    let m = TaskModel { clock: rsk_model::task_model::Clock { cpu_hz: 64_000_000, tick_hz: 16_000_000 }, ..model() };
    let (w, t) = placeholders::make(&m, HASH, "off");
    let p = inputs::prepare(&m, &w, &t, &manifest(&m), &dev()).unwrap();
    assert_eq!(p.tasks[0].hk_period, 8_000_000);
}

// ------------------------------------------------------------- R29.8

#[test]
fn r29_8_ticks_convert_with_periods_rounded_down_and_execution_times_up() {
    // 1,001 ticks at 32,768 Hz on a 64 MHz core = 1,955,078.125 cycles.
    let m = model_with("\"tick_hz\": 25000000", "\"tick_hz\": 32768");
    let m = TaskModel { clock: rsk_model::task_model::Clock { cpu_hz: 64_000_000, tick_hz: 32768 }, ..m };
    let mut m = m;
    m.tasks[0].period_ticks = Some(1001);
    m.tasks[0].deadline_ticks = 1001;
    let (mut w, mut t) = placeholders::make(&m, HASH, "off");
    for r in &mut w.records {
        r.clock_hz = 64_000_000;
    }
    t.clock_hz = 64_000_000;
    let p = inputs::prepare(&m, &w, &t, &manifest(&m), &dev()).unwrap();
    assert_eq!(p.tasks[0].period_cycles, 1_955_078);
    assert_eq!(p.tasks[0].deadline_cycles, 1_955_078);
}

// ------------------------------------------------------------- R29.9

#[test]
fn r29_9_over_utilization_fails_without_iteration() {
    let tasks = vec![task("a", 2, 6, 10, 10), task("b", 1, 6, 10, 10)];
    assert!(inputs::utilization_exceeds_one(&tasks));
    assert_eq!(inputs::utilization_percent(&tasks), 120);
    let m = model();
    let (mut w, t) = placeholders::make(&m, HASH, "off");
    // Budgets are the placeholders' WCETs; a huge Budget cannot be declared
    // here, so the set is driven over 100 % through the records: no. The
    // Budget is the model's: raise control's to its whole period.
    let m = model_with("\"budget_cycles\": 25000,\n      \"fpu\": false,\n      \"resources\": [\n        \"part0.state\",\n        \"part0.in_cs\"\n      ],\n      \"raises\"", "\"budget_cycles\": 250000,\n      \"fpu\": false,\n      \"resources\": [\n        \"part0.state\",\n        \"part0.in_cs\"\n      ],\n      \"raises\"");
    w.records.iter_mut().filter(|r| r.item.starts_with("part0.control")).for_each(|r| r.wcet_cycles = 250_000);
    let a = analyze(&m, &w, &t, &manifest(&m), names(), &dev());
    assert_eq!(a.exit, EXIT_FAIL);
    assert!(a.report.rejections.iter().any(|r| r.contains("R29.9")), "{:?}", a.report.rejections);
    assert!(a.report.tasks.iter().all(|x| x.r_cycles == 0 && !x.schedulable));
    // Audit of 2026-12-20 (low): the rows do not call the 0 a lower bound.
    let text = report::render_text(&a.report);
    assert!(text.contains("R=0 NOT schedulable (R29.9: not iterated, R is not computed)"), "{text}");
    assert!(!text.contains("(lower bound)"), "{text}");
}

// ------------------------------------------------------------- R29.5: the verdict

#[test]
fn r29_5_pass_only_when_every_task_meets_its_deadline_and_nothing_was_rejected() {
    let m = model();
    let (w, t) = placeholders::make(&m, HASH, "off");
    let a = analyze(&m, &w, &t, &manifest(&m), names(), &dev());
    assert_eq!(a.exit, EXIT_PASS);
    assert!(a.report.tasks.iter().all(|x| x.schedulable && x.r_cycles <= x.deadline_cycles));
    // A deadline below the response time fails the set and names the Task.
    let short = model_with("\"deadline_ticks\": 2500000,\n      \"budget_cycles\": 12500,\n      \"fpu\": false", "\"deadline_ticks\": 25000,\n      \"budget_cycles\": 12500,\n      \"fpu\": false");
    let (w, t) = placeholders::make(&short, HASH, "off");
    let a = analyze(&short, &w, &t, &manifest(&short), names(), &dev());
    assert_eq!(a.exit, EXIT_FAIL);
    let sampler = a.report.tasks.iter().find(|x| x.id == "part2.sampler").unwrap();
    assert!(!sampler.schedulable && sampler.r_cycles > sampler.deadline_cycles);
    // A set that lacks a record never passes: FAIL (R28.2; until
    // 2026-12-06 this ended as a rejected input, status 2, and the line
    // below asserted that: the audit of 2026-12-05, finding 66).
    let (mut w, t) = placeholders::make(&m, HASH, "off");
    w.records.pop();
    let a = analyze(&m, &w, &t, &manifest(&m), names(), &dev());
    assert_eq!((a.exit, a.report.result.as_str()), (EXIT_FAIL, "FAIL"));
    assert!(a.report.tasks.is_empty());
    // A rejected input never passes.
    let (w, mut t) = placeholders::make(&m, HASH, "off");
    t.parameters.pop();
    let a = analyze(&m, &w, &t, &manifest(&m), names(), &dev());
    assert_eq!((a.exit, a.report.result.as_str()), (EXIT_REJECTED, "REJECTED"));
}

/// The audit of 2026-12-05, finding 66 (R28.2, R28.4, R33.5, R30.4): the
/// three refusals the requirements word as FAIL end as FAIL with status
/// 1, every missing item and every Task above its Budget is listed, and a
/// rejected input beside them keeps the rejection.
#[test]
fn r28_2_r28_4_r33_5_fail_with_every_item_listed() {
    let m = model();
    let (mut w, t) = placeholders::make(&m, HASH, "off");
    w.records.retain(|r| r.item != "part0.control" && r.item != "part0.sensor#cs:state" && r.item != "part2.sampler");
    w.records.iter_mut().find(|r| r.item == "part0.echo").unwrap().wcet_cycles = u64::MAX;
    let a = analyze(&m, &w, &t, &manifest(&m), names(), &dev());
    assert_eq!((a.exit, a.report.result.as_str()), (EXIT_FAIL, "FAIL"), "{:?}", a.report.rejections);
    let has = |rule: &str, item: &str| a.report.rejections.iter().any(|r| r.starts_with(&format!("[{rule}]")) && r.contains(&format!("`{item}`")));
    assert!(has("R28.2", "part0.control") && has("R28.2", "part0.sensor#cs:state") && has("R28.2", "part2.sampler") && has("R28.4", "part0.echo"), "{:#?}", a.report.rejections);
    assert_eq!(a.report.rejections.len(), 4, "{:#?}", a.report.rejections);
    assert!(a.report.tasks.is_empty());
    assert!(report::render_text(&a.report).contains("[R28.2]"));
    // R33.5 alone: FAIL.
    let (mut w, _) = placeholders::make(&m, HASH, "off");
    let base = w.records.iter().find(|r| r.item == "part0.control").unwrap().clone();
    w.records.retain(|r| r.item != "part0.control");
    w.records.push(WcetRecord {
        method: "measured".into(),
        wcet_cycles: 20_000,
        measured: Some(rsk_model::wcet::Measured { runs: 100, max_observed: 19_000, margin_percent: 5, coverage_branch_percent: 100, scenarios: vec![] }),
        ..base.clone()
    });
    w.records.push(WcetRecord { method: "static".into(), wcet_cycles: 18_000, ..base.clone() });
    let a = analyze(&m, &w, &t, &manifest(&m), names(), &dev());
    assert_eq!((a.exit, a.report.result.as_str()), (EXIT_FAIL, "FAIL"), "{:?}", a.report.rejections);
    // A rejected input beside a missing record: REJECTED.
    let (mut w, mut t2) = placeholders::make(&m, HASH, "off");
    w.records.retain(|r| r.item != "part0.control");
    t2.parameters.iter_mut().find(|p| p.symbol == "delta_timer").unwrap().measured = Some(rsk_model::wcet::Measured { runs: 1, max_observed: u64::MAX, margin_percent: 0, coverage_branch_percent: 0, scenarios: vec![] });
    let a = analyze(&m, &w, &t2, &manifest(&m), names(), &dev());
    assert_eq!((a.exit, a.report.result.as_str()), (EXIT_REJECTED, "REJECTED"), "{:?}", a.report.rejections);
}

/// The audit of 2026-12-05, finding 64 (R28.4, R34.6): a record whose
/// observed maximum exceeds its own bound is refused. Until 2026-12-06
/// the finding's scenario passed the gate and R28.4 compared 100 cycles
/// with the Budget.
#[test]
fn r34_6_a_record_with_an_observed_maximum_above_its_own_bound_is_rejected() {
    let m = model();
    let (mut w, t) = placeholders::make(&m, HASH, "off");
    let base = w.records.iter().find(|r| r.item == "part0.control").unwrap().clone();
    w.records.retain(|r| r.item != "part0.control");
    let record = |wcet: u64, max: u64| WcetRecord {
        method: "measured".into(),
        wcet_cycles: wcet,
        measured: Some(rsk_model::wcet::Measured { runs: 100, max_observed: max, margin_percent: 0, coverage_branch_percent: 100, scenarios: vec![] }),
        ..base.clone()
    };
    w.records.push(record(100, 30_000));
    assert_rejects(&rejections_of(&m, &w, &t, &manifest(&m), &dev()), "R34.6", "part0.control");
    let a = analyze(&m, &w, &t, &manifest(&m), names(), &dev());
    assert_eq!((a.exit, a.report.result.as_str()), (EXIT_REJECTED, "REJECTED"));
    // The bound equal to the maximum is a record.
    w.records.pop();
    w.records.push(record(20_000, 20_000));
    assert!(rejections_of(&m, &w, &t, &manifest(&m), &dev()).is_empty());
}

/// The audit of 2026-12-05, finding 67 (R29.6): an overflow inside a
/// Task's recurrence is an error in place of a result. Until 2026-12-06
/// the report said FAIL, status 1, with that Task at R = u64::MAX "(lower
/// bound)".
#[test]
fn r29_6_an_overflow_in_the_recurrence_gives_no_result() {
    let m = model();
    let (mut w, t) = placeholders::make(&m, HASH, "off");
    // The finding's scenario: a site record near 2^64 on a Resource whose
    // Ceiling reaches a higher Task; every term fits, the sum C + B does not.
    w.records.iter_mut().find(|r| r.item == "part0.sensor#cs:state").unwrap().wcet_cycles = u64::MAX - 1_000;
    let a = analyze(&m, &w, &t, &manifest(&m), names(), &dev());
    assert_eq!((a.exit, a.report.result.as_str()), (EXIT_REJECTED, "REJECTED"), "{:?}", a.report.rejections);
    assert!(a.report.rejections.iter().all(|r| r.starts_with("[R29.6]")) && !a.report.rejections.is_empty(), "{:?}", a.report.rejections);
    assert!(a.report.tasks.is_empty());
    assert!(!report::render_text(&a.report).contains("lower bound"));
}

// ------------------------------------------------------------- task 19.3: measured Kernel_Timing_Parameters

/// A measured `j_rel` record as the rig writes it, bound to `hash`.
fn measured_j_rel(hash: &str, max: u64, cycles: u64) -> KernelTiming {
    KernelTiming {
        schema: rsk_model::wcet::KERNEL_TIMING_SCHEMA.into(),
        binary_hash: hash.into(),
        target: "nrf52840/r0p1".into(),
        clock_hz: 64_000_000,
        icache: "off".into(),
        parameters: vec![rsk_model::wcet::KernelTimingParameter {
            symbol: "j_rel".into(),
            cycles,
            method: "measured".into(),
            tool: "rsk-hil release-timing record".into(),
            conditions: vec!["HIL build".into()],
            measured: Some(rsk_model::wcet::Measured { runs: 40_000, max_observed: max, margin_percent: 25, coverage_branch_percent: 0, scenarios: vec!["nrf52840_stress_short (180 s)".into()] }),
        }],
    }
}

/// R13.2, R33.4: a measured record bound to a HIL build the manifest lists
/// (`hil_binaries`) is accepted over the placeholders, the report names
/// the measurement binary and the provenance, and the measured symbol is
/// no longer a placeholder; the same record bound to a binary the manifest
/// does not list is rejected under R28.3. The demo's control Task has 300
/// cycles of slack under placeholder WCETs (its blocking term is sensor's
/// whole Budget), so a jitter of 800 cycles still passes and one of 6,250
/// fails the analysis with the measured provenance stated either way.
#[test]
fn task_19_3_measured_parameters_of_a_listed_hil_build_replace_placeholders() {
    let m = model();
    let mut manifest = manifest(&m);
    manifest["hil_binaries"] = serde_json::json!([{"package": "p1-demo", "target": "p1-demo (nrf52840, stress-short)", "file": "p1-demo", "hash": "sha256:hil", "loadable_bytes": 1, "config_checksum": m.config_checksum.clone()}]);
    for (max, cycles, exit) in [(320u64, 400u64, EXIT_PASS), (5000, 6250, EXIT_FAIL)] {
        let (w, mut t) = placeholders::make(&m, HASH, "off");
        let taken = t.overlay(&measured_j_rel("sha256:hil", max, cycles));
        assert_eq!(taken, vec!["j_rel".to_string()]);
        t.binary_hash = "sha256:hil".into();
        let a = analyze(&m, &w, &t, &manifest, names(), &dev());
        assert_eq!(a.exit, exit, "{:?}", a.report.rejections);
        assert!(a.report.statements.iter().any(|s| s.contains("MEASURED Kernel_Timing_Parameters") && s.contains(&format!("j_rel: {cycles} cycles")) && s.contains(&format!("max {max} +25%"))), "{:?}", a.report.statements);
        assert!(a.report.statements.iter().any(|s| s.contains("HIL build `p1-demo (nrf52840, stress-short)`")), "{:?}", a.report.statements);
        let placeholder_line = a.report.statements.iter().find(|s| s.starts_with("PLACEHOLDER")).unwrap();
        assert!(!placeholder_line.contains("j_rel"), "{placeholder_line}");
        assert!(a.report.tasks.iter().all(|task| task.j_cycles == cycles));
        assert_eq!(a.report.tasks[0].schedulable, exit == EXIT_PASS);
        // The same record of an unlisted binary is stale (R33.4): rejected.
        let unlisted = manifest.as_object().map(|o| { let mut o = o.clone(); o.remove("hil_binaries"); serde_json::Value::Object(o) }).unwrap();
        let r = rejections_of(&m, &w, &t, &unlisted, &dev());
        assert_rejects(&r, "R28.3", "sha256:hil");
    }
}

/// R28.3 (audit of 2026-12-20, M9): measured Kernel_Timing_Parameters of
/// a HIL build of another configuration are refused unless that
/// configuration is named, and those of a HIL build with no checksum in
/// the manifest are refused. Until 2026-12-21 the test above had the
/// build's checksum as "0x1", not the model's, and passed.
#[test]
fn r28_3_measured_parameters_are_of_the_analysed_configuration_or_a_named_one() {
    let m = model();
    let (w, mut t) = placeholders::make(&m, HASH, "off");
    t.overlay(&measured_j_rel("sha256:hil", 320, 400));
    t.binary_hash = "sha256:hil".into();
    let with = |checksum: serde_json::Value| {
        let mut v = manifest(&m);
        v["hil_binaries"] = serde_json::json!([{"package": "p1-demo", "target": "p1-demo (nrf52840, cycles)", "file": "p1-demo", "hash": "sha256:hil", "loadable_bytes": 1, "config_checksum": checksum}]);
        v
    };
    assert!(rejections_of(&m, &w, &t, &with(serde_json::json!(m.config_checksum)), &dev()).is_empty());
    let other = with(serde_json::json!("0x1"));
    let r = rejections_of(&m, &w, &t, &other, &dev());
    assert_rejects(&r, "R28.3", "--measured-on 0x1");
    let named = Options { measured_on: vec!["0x1".into()], ..dev() };
    assert!(rejections_of(&m, &w, &t, &other, &named).is_empty());
    let r = rejections_of(&m, &w, &t, &with(serde_json::Value::Null), &dev());
    assert_rejects(&r, "R28.3", "no Generated_Config checksum");
    assert_rejects(&rejections_of(&m, &w, &t, &with(serde_json::Value::Null), &named), "R28.3", "no Generated_Config checksum");
}

/// R34.6 (audit of 2026-12-20, M9): a record's bound is at least its
/// observed maximum with the margin it states, rounded up; the maximum
/// alone is not enough.
#[test]
fn r34_6_a_bound_below_the_maximum_with_its_stated_margin_is_rejected() {
    let m = model();
    // 320 observed with 25 %: 400 is the least bound.
    for (cycles, ok) in [(400u64, true), (399, false), (320, false), (401, true)] {
        let (w, mut t) = placeholders::make(&m, HASH, "off");
        t.overlay(&measured_j_rel(HASH, 320, cycles));
        let r = rejections_of(&m, &w, &t, &manifest(&m), &dev());
        assert_eq!(r.is_empty(), ok, "{cycles}: {r:?}");
        if !ok {
            assert_rejects(&r, "R13.4", "stated margin of 25 %");
        }
    }
    // Rounded up: 321 with 25 % is 401.25, so 402.
    for (cycles, ok) in [(402u64, true), (401, false)] {
        let (w, mut t) = placeholders::make(&m, HASH, "off");
        t.overlay(&measured_j_rel(HASH, 321, cycles));
        assert_eq!(rejections_of(&m, &w, &t, &manifest(&m), &dev()).is_empty(), ok, "{cycles}");
    }
}

/// R13.4: a measured parameter whose maximum observed value exceeds its
/// bound is rejected naming the symbol.
#[test]
fn r13_4_an_observed_value_above_the_bound_is_rejected() {
    let m = model();
    let (w, mut t) = placeholders::make(&m, HASH, "off");
    t.overlay(&measured_j_rel(HASH, 11_000, 10_584));
    let r = rejections_of(&m, &w, &t, &manifest(&m), &dev());
    assert_rejects(&r, "R13.4", "j_rel");
}

/// The overlay keeps a larger existing bound (a measurement never lowers
/// a measured or static bound) but replaces a placeholder whatever its
/// size.
#[test]
fn task_19_3_overlay_never_lowers_a_bound_but_replaces_placeholders() {
    let m = model();
    let (_, mut t) = placeholders::make(&m, HASH, "off");
    assert_eq!(t.get("j_rel"), Some(500));
    assert_eq!(t.overlay(&measured_j_rel(HASH, 100, 125)), vec!["j_rel".to_string()]);
    assert_eq!(t.get("j_rel"), Some(125));
    assert!(t.overlay(&measured_j_rel(HASH, 80, 100)).is_empty());
    assert_eq!(t.get("j_rel"), Some(125));
    assert_eq!(t.overlay(&measured_j_rel(HASH, 8467, 10584)), vec!["j_rel".to_string()]);
    assert_eq!(t.get("j_rel"), Some(10584));
}

/// Task 19.1: a measured WCET_Record of a HIL build the manifest lists
/// replaces the placeholder of its item (sensor's Critical_Section site,
/// whose placeholder is sensor's whole Budget) and the blocking term of
/// control falls to it; one of an unlisted binary is rejected.
#[test]
fn task_19_1_a_measured_critical_section_record_replaces_the_placeholder_blocking_term() {
    let m = model();
    let mut manifest = manifest(&m);
    manifest["hil_binaries"] = serde_json::json!([{"package": "p1-demo", "target": "p1-demo (nrf52840, stress-short)", "file": "p1-demo", "hash": "sha256:hil", "loadable_bytes": 1, "config_checksum": m.config_checksum}]);
    // (The build is of the analysed configuration: since 2026-12-03 a measured record of another configuration's build is refused, R28.3.)
    let (mut w, t) = placeholders::make(&m, HASH, "off");
    let site = "part0.sensor#cs:state";
    let cs = WcetRecord {
        item: site.into(),
        wcet_cycles: 20_000,
        method: "measured".into(),
        tool: "rsk-hil Budget-accounting record".into(),
        binary_hash: "sha256:hil".into(),
        target: "nrf52840/r0p1".into(),
        clock_hz: m.clock.cpu_hz,
        icache: "off".into(),
        conditions: vec!["HIL build".into()],
        measured: Some(rsk_model::wcet::Measured { runs: 9000, max_observed: 16_000, margin_percent: 25, coverage_branch_percent: 0, scenarios: vec!["nrf52840_stress_short (180 s)".into()] }),
    };
    // sensor's other site, `in_cs`, keeps its placeholder (the whole Budget)
    // unless measured too: both sites are overlaid.
    let mut in_cs = cs.clone();
    in_cs.item = "part0.sensor#cs:in_cs".into();
    in_cs.wcet_cycles = 8_000;
    // (Its observed maximum with it: until 2026-12-06 the clone kept the
    // other site's 16,000, above this record's own bound, which the gate
    // now refuses, R34.6.)
    in_cs.measured.as_mut().unwrap().max_observed = 6_400;
    let measured = WcetSet { schema: rsk_model::wcet::WCET_SCHEMA.into(), records: vec![cs.clone(), in_cs] };
    assert_eq!(placeholders::overlay_wcet(&mut w, &measured), 2);
    assert!(!w.records.iter().any(|r| r.item == site && r.method == "placeholder"));
    let a = analyze(&m, &w, &t, &manifest, names(), &dev());
    assert_eq!(a.exit, EXIT_PASS, "{:?}", a.report.rejections);
    let control = &a.report.tasks[0];
    // The record's 20,000 cycles and the lock's two entries (R29.2 as
    // amended on 2026-12-20: 300 placeholder cycles each).
    assert_eq!(control.b_cycles, 20_600, "{}", control.b_source);
    assert!(a.report.statements.iter().any(|s| s.contains("measured WCET_Records of the HIL build `p1-demo (nrf52840, stress-short)`")), "{:?}", a.report.statements);
    let sensor = a.report.tasks.iter().find(|t| t.id == "part0.sensor").unwrap();
    assert!(sensor.wcet_provenance.iter().any(|p| p.starts_with(site) && p.contains("measured")), "{:?}", sensor.wcet_provenance);
    // Unlisted: rejected under R28.3.
    let mut w2 = w.clone();
    w2.records.iter_mut().filter(|r| r.item == site).for_each(|r| r.binary_hash = "sha256:elsewhere".into());
    let r = rejections_of(&m, &w2, &t, &manifest, &dev());
    assert_rejects(&r, "R28.3", "sha256:elsewhere");
    // Audit of 2026-12-20 (M3): a HIL build the manifest lists without a
    // Generated_Config checksum (null, or the field absent) is of no known
    // configuration; until 2026-12-21 its records passed unexamined.
    for build in [
        serde_json::json!({"package": "p1-demo", "target": "p1-demo (nrf52840, stress-short)", "file": "p1-demo", "hash": "sha256:hil", "loadable_bytes": 1, "config_checksum": null}),
        serde_json::json!({"package": "p1-demo", "target": "p1-demo (nrf52840, stress-short)", "file": "p1-demo", "hash": "sha256:hil", "loadable_bytes": 1}),
    ] {
        let mut unknown = manifest.clone();
        unknown["hil_binaries"] = serde_json::json!([build]);
        let r = rejections_of(&m, &w, &t, &unknown, &dev());
        assert_rejects(&r, "R28.3", "gives no Generated_Config checksum");
        // Naming a checksum does not admit it: there is none to name.
        let named = Options { measured_on: vec![m.config_checksum.clone()], ..dev() };
        assert_rejects(&rejections_of(&m, &w, &t, &unknown, &named), "R28.3", "gives no Generated_Config checksum");
    }
}

// ------------------------------------------------------------- R40.2, R41.4 (task 21.5)

/// R40.2: an Endpoint operation is a Critical_Section at the Kernel level
/// in the blocking term of every higher Task, costing its WCET whatever the
/// holder's Partition does with Overruns (the operation runs to its end
/// inside the SVC, R40.6), while a Resource site of a stopping Partition
/// costs Budget + Δ_detect + Δ_enforce; the declared operations per Job are
/// charged in O_i and cost no lock entry and exit.
#[test]
fn r40_2_endpoint_operations_are_kernel_level_critical_sections() {
    use rsk_analyzer::terms::{blocking, overhead, site_stats, Params, Site, TaskIn};
    let p = Params { release: 1, dispatch: 1, complete: 1, wake: 1, timer: 1, fp_save: 0, fp_restore: 0, lock_in: 10, lock_out: 10, detect: 100, enforce: 100, hm: 1, irq: 1, stamp: 1, entry: 1, l_kernel: 1_000, j_rel: 0, restart: 0, stop: 0, send: 3_000, recv: 2_500, hk_period: 1_000_000_000 };
    let lo = TaskIn { priority: 2, partition: 1, budget: 50_000, stops_overruns: true, periodic: true, defer: false, endpoint_cost: 4 * 3_000 };
    let hi = TaskIn { priority: 7, partition: 0, budget: 1_000, stops_overruns: false, periodic: true, defer: false, endpoint_cost: 0 };
    let tasks = vec![lo, hi];
    // The send of `lo`'s role blocks `hi` by Δ_send, above the Kernel floor.
    let sites = vec![Site { task: 0, ceiling: u8::MAX, wcet: p.send, endpoint: true }, Site { task: 0, ceiling: u8::MAX, wcet: p.recv, endpoint: true }];
    let b = blocking(&tasks, &sites, 1, p).unwrap();
    assert_eq!((b.b, b.site), (3_000, Some(0)));
    // A Resource site of the same Task, in another Partition that stops
    // overrunning Jobs, costs the Budget rule instead.
    let sites = vec![Site { task: 0, ceiling: 7, wcet: 3_000, endpoint: false }];
    let b = blocking(&tasks, &sites, 1, p).unwrap();
    assert_eq!((b.b, b.site), (50_200, Some(0)));
    // Sites: the Endpoint ones count for L_i, not for the lock cost of O_i;
    // the operations per Job are in O_i.
    let sites = vec![Site { task: 0, ceiling: u8::MAX, wcet: 3_000, endpoint: true }, Site { task: 0, ceiling: 7, wcet: 2_000, endpoint: false }];
    let st = site_stats(&sites, 0);
    assert_eq!((st.count, st.longest), (1, 3_000));
    let with = overhead(lo, p, st.count, false).unwrap();
    let without = overhead(TaskIn { endpoint_cost: 0, ..lo }, p, st.count, false).unwrap();
    assert_eq!(with - without, 4 * 3_000);
    assert_eq!(without - overhead(TaskIn { endpoint_cost: 0, ..lo }, p, 0, false).unwrap(), 20, "one lock entry and exit per Resource site");
}

/// R40.2 on the demo: `log` (role `sink` of `telemetry`, `ops = 4`, of
/// `pingpong`, `ops = 2`, `ctl` of `relay`, one operation, and `mid` of the
/// three-role `triangle`, `ops = 2`) carries 4 + 2 + 1 + 2 operations ×
/// max(Δ_send, Δ_recv) in O_i, `control` (one each on `telemetry`,
/// `pingpong`, and `triangle`, two as the `sink` of `report`) 5, and the
/// sites appear in the blocking provenance when they determine B_i.
#[test]
fn r40_2_the_demo_charges_the_declared_operations_per_job() {
    let m = model();
    let (w, mut t) = placeholders::make(&m, HASH, "off");
    // An operation's entry is charged whole since 2026-12-20 (R29.3 as
    // amended): the parameter, Δ_entry and, the demo having an FPU-using
    // Task, the floating-point pair.
    let raw = |t: &KernelTiming, s: &str| t.parameters.iter().find(|p| p.symbol == s).unwrap().cycles;
    let op = |t: &KernelTiming, s: &str| raw(t, s) + raw(t, "delta_entry") + raw(t, "delta_fp_save") + raw(t, "delta_fp_restore");
    let base = inputs::prepare(&m, &w, &t, &manifest(&m), &dev()).unwrap().tasks;
    let log = base.iter().find(|x| x.id == "part1.log").unwrap();
    assert_eq!(log.endpoint_cost, 9 * op(&t, "delta_send").max(op(&t, "delta_recv")));
    let control = base.iter().find(|x| x.id == "part0.control").unwrap();
    assert_eq!(control.endpoint_cost, 5 * op(&t, "delta_send").max(op(&t, "delta_recv")));
    assert!(base.iter().filter(|x| x.id == "part0.echo" || x.id == "part1.pulse").all(|x| x.endpoint_cost == 0));
    // A Δ_send above the Kernel floor becomes the blocking term of every
    // Task above `log`, named as the site.
    for p in &mut t.parameters {
        if p.symbol == "delta_send" {
            p.cycles = 1_000_000;
        }
    }
    let heavy = inputs::prepare(&m, &w, &t, &manifest(&m), &dev()).unwrap().tasks;
    let sensor = heavy.iter().find(|x| x.id == "part0.sensor").unwrap();
    // Since 2026-12-20 (audit H4) the operation is charged whole: the
    // parameter and the entry's overhead.
    assert_eq!(sensor.b, op(&t, "delta_send"));
    assert!(sensor.b_source.contains("part1.log:endpoint:") && sensor.b_source.contains(":send"), "{}", sensor.b_source);
}

/// R41.4: the end-to-end bound of the demo's chain is R_control + T_log +
/// R_log (a Periodic_Task samples the Endpoint once per period), PASS
/// within its deadline; a chain into a Sporadic_Task released by the hop's
/// Endpoint adds its MIT under `defer` and has no bound under `discard` or
/// under another Release_Source; a chain that starts at an interrupt event
/// adds Δ_stamp; a hand-edited chain the model's Endpoints do not connect
/// is rejected naming R41.4.
#[test]
fn r41_4_chain_bounds_follow_the_hops() {
    let m = model();
    let (w, t) = placeholders::make(&m, HASH, "off");
    let a = analyze(&m, &w, &t, &manifest(&m), names(), &dev());
    assert_eq!(a.exit, EXIT_PASS);
    let c = a.report.chains.iter().find(|c| c.id == "telemetry_path").expect("the demo declares the chain");
    let r = |id: &str| a.report.tasks.iter().find(|x| x.id == id).unwrap();
    let t_log = r("part1.log").period_cycles;
    assert_eq!(c.bound_cycles, r("part0.control").r_cycles + t_log + r("part1.log").r_cycles);
    assert_eq!((c.result.as_str(), c.tasks.as_slice()), ("PASS", &["part0.control".to_string(), "part1.log".to_string()][..]));
    assert!(c.bound_cycles <= c.deadline_cycles);
    assert!(report::render_text(&a.report).contains("End-to-end chains (R41.4)"));

    // A hand-edited model: `log` becomes a Sporadic_Task released by its
    // `telemetry` role (MIT 40 ms, `defer`): the bound is R_control + MIT +
    // R_log; under `discard` no bound.
    let sporadic_log = |policy: &str, source: serde_json::Value| -> TaskModel {
        let mut v = serde_json::to_value(&m).unwrap();
        let task = v["tasks"].as_array_mut().unwrap().iter_mut().find(|x| x["id"] == "part1.log").unwrap();
        let obj = task.as_object_mut().unwrap();
        obj.insert("kind".into(), "sporadic".into());
        obj.remove("offset_ticks");
        let period = obj.remove("period_ticks").unwrap();
        obj.insert("mit_ticks".into(), period);
        obj.insert("mit_policy".into(), policy.into());
        obj.insert("source".into(), source);
        serde_json::from_value(v).unwrap()
    };
    let m2 = sporadic_log("defer", serde_json::json!({"endpoint": "telemetry", "role": "sink"}));
    let a2 = analyze(&m2, &w, &t, &manifest(&m2), names(), &dev());
    let c2 = a2.report.chains.iter().find(|c| c.id == "telemetry_path").unwrap();
    let r2 = |id: &str| a2.report.tasks.iter().find(|x| x.id == id).unwrap();
    assert_eq!(c2.bound_cycles, r2("part0.control").r_cycles + t_log + r2("part1.log").r_cycles);
    assert!(c2.terms.iter().any(|x| x.contains("MIT of `part1.log`")), "{:?}", c2.terms);
    let m3 = sporadic_log("discard", serde_json::json!({"endpoint": "telemetry", "role": "sink"}));
    let a3 = analyze(&m3, &w, &t, &manifest(&m3), names(), &dev());
    let c3 = a3.report.chains.iter().find(|c| c.id == "telemetry_path").unwrap();
    assert_eq!((c3.result.as_str(), c3.bound_cycles, a3.exit), ("UNBOUNDED", u64::MAX, EXIT_FAIL));
    let m4 = sporadic_log("defer", serde_json::json!({"signal": "tick"}));
    let a4 = analyze(&m4, &w, &t, &manifest(&m4), names(), &dev());
    let c4 = a4.report.chains.iter().find(|c| c.id == "telemetry_path").unwrap();
    assert_eq!(c4.result, "UNBOUNDED");
    assert!(c4.terms.iter().any(|x| x.contains("not released by its role")), "{:?}", c4.terms);

    // R41.4 as amended 2026-12-21 (audit of 2026-12-20, M9): the period is
    // taken ceil(k / r) times, k the messages the hop's channel can hold
    // (the capacity of the plain form) and r the receiving role's
    // operations per Job. The demo declares capacity 4 and 4 operations
    // (one period, above); with fewer operations a message can wait
    // behind the others.
    let sink_ops = |ops: u32| -> TaskModel {
        let mut v = serde_json::to_value(&m).unwrap();
        let ep = v["endpoints"].as_array_mut().unwrap().iter_mut().find(|e| e["id"] == "telemetry").unwrap();
        assert_eq!(ep["capacity"], 4);
        let role = ep["roles"].as_array_mut().unwrap().iter_mut().find(|r| r["task"] == "part1.log").unwrap();
        assert_eq!(role["ops"], 4);
        role["ops"] = ops.into();
        serde_json::from_value(v).unwrap()
    };
    for (ops, times) in [(1u32, 4u64), (2, 2), (3, 2), (5, 1)] {
        let mo = sink_ops(ops);
        let ao = analyze(&mo, &w, &t, &manifest(&mo), names(), &dev());
        let co = ao.report.chains.iter().find(|c| c.id == "telemetry_path").unwrap();
        let ro = |id: &str| ao.report.tasks.iter().find(|x| x.id == id).unwrap();
        assert_eq!(co.bound_cycles, ro("part0.control").r_cycles + times * t_log + ro("part1.log").r_cycles, "ops {ops}");
        assert_eq!(co.terms.iter().any(|x| x.contains(&format!("{times} × T of `part1.log`"))), times > 1, "ops {ops}: {:?}", co.terms);
    }
    // Under `defer` (amended 2026-12-29, audit of 2026-12-22, H9; until
    // then this test asked for the MIT that many times): only a send
    // releases a Sporadic_Task, so a message left over by a Job waits for
    // the next send, which nothing bounds. With fewer operations per Job
    // than messages that can wait the chain has no bound; with as many or
    // more, the MIT once.
    let defer_ops = |ops: u32| -> TaskModel {
        let mut v = serde_json::to_value(sporadic_log("defer", serde_json::json!({"endpoint": "telemetry", "role": "sink"}))).unwrap();
        v["endpoints"].as_array_mut().unwrap().iter_mut().find(|e| e["id"] == "telemetry").unwrap()["roles"].as_array_mut().unwrap().iter_mut().find(|r| r["task"] == "part1.log").unwrap()["ops"] = ops.into();
        serde_json::from_value(v).unwrap()
    };
    for ops in [1u32, 2, 3] {
        let m6 = defer_ops(ops);
        let a6 = analyze(&m6, &w, &t, &manifest(&m6), names(), &dev());
        let c6 = a6.report.chains.iter().find(|c| c.id == "telemetry_path").unwrap();
        assert_eq!((c6.result.as_str(), c6.bound_cycles, a6.exit), ("UNBOUNDED", u64::MAX, EXIT_FAIL), "ops {ops}");
        assert!(c6.terms.iter().any(|x| x.contains("`part1.log` takes fewer messages per Job than can wait in Endpoint `telemetry`")), "ops {ops}: {:?}", c6.terms);
        assert!(!c6.terms.iter().any(|x| x.contains("MIT of `part1.log`")), "ops {ops}: {:?}", c6.terms);
    }
    for ops in [4u32, 5] {
        let m6 = defer_ops(ops);
        let a6 = analyze(&m6, &w, &t, &manifest(&m6), names(), &dev());
        let c6 = a6.report.chains.iter().find(|c| c.id == "telemetry_path").unwrap();
        let r6 = |id: &str| a6.report.tasks.iter().find(|x| x.id == id).unwrap();
        assert_ne!(c6.result, "UNBOUNDED", "ops {ops}");
        assert_eq!(c6.bound_cycles, r6("part0.control").r_cycles + t_log + r6("part1.log").r_cycles, "ops {ops}");
        assert!(c6.terms.iter().any(|x| x.starts_with("MIT of `part1.log`")), "ops {ops}: {:?}", c6.terms);
    }

    // A chain that starts at an interrupt event: `pulse` (released by the
    // dual timer) in `control`'s place on the `telemetry` Endpoint.
    let mut v = serde_json::to_value(&m).unwrap();
    v["endpoints"][0]["roles"][0]["task"] = "part1.pulse".into();
    v["chains"][0]["hops"][0]["from"] = "part1.pulse".into();
    // The role goes with it in the Tasks' own lists: a role whose Task does
    // not list it is a disagreement inside the model (`front_v::ties`,
    // 2026-11-29), and the Analyzer refuses it.
    let moved = format!("{}.{}", m.endpoints[0].id, m.endpoints[0].roles[0].role);
    for task in v["tasks"].as_array_mut().unwrap() {
        let to_pulse = task["id"] == "part1.pulse";
        let roles = task["endpoint_roles"].as_array_mut().unwrap();
        roles.retain(|r| r.as_str() != Some(moved.as_str()));
        if to_pulse {
            roles.push(moved.clone().into());
        }
    }
    let m5: TaskModel = serde_json::from_value(v).unwrap();
    let a5 = analyze(&m5, &w, &t, &manifest(&m5), names(), &dev());
    let c5 = a5.report.chains.iter().find(|c| c.id == "telemetry_path").unwrap();
    let stamp = t.parameters.iter().find(|p| p.symbol == "delta_stamp").unwrap().cycles;
    let r5 = |id: &str| a5.report.tasks.iter().find(|x| x.id == id).unwrap();
    assert_eq!(c5.bound_cycles, stamp + r5("part1.pulse").r_cycles + t_log + r5("part1.log").r_cycles);
    assert!(c5.terms[0].starts_with("Δ_stamp"), "{:?}", c5.terms);

    // A hop no Endpoint connects is rejected.
    let mut v = serde_json::to_value(&m).unwrap();
    v["chains"][0]["hops"][0]["endpoint"] = "pingpong".into();
    v["chains"][0]["hops"][0]["from"] = "part0.sensor".into();
    let m6: TaskModel = serde_json::from_value(v).unwrap();
    let a6 = analyze(&m6, &w, &t, &manifest(&m6), names(), &dev());
    assert_eq!(a6.exit, EXIT_REJECTED);
    assert!(a6.report.rejections.iter().any(|r| r.contains("R41.4") && r.contains("does not connect")), "{:?}", a6.report.rejections);

    // 2026-12-05: a hop runs with the flow of its Endpoint. `triangle`
    // carries messages from `ctl` (control) to `mid` (log) and none from
    // `mid` to `ctl`: the hop with the flow resolves, the hop against it
    // is rejected.
    let mut v = serde_json::to_value(&m).unwrap();
    v["chains"][0]["hops"][0]["endpoint"] = "triangle".into();
    let m7: TaskModel = serde_json::from_value(v.clone()).unwrap();
    let a7 = analyze(&m7, &w, &t, &manifest(&m7), names(), &dev());
    assert!(!a7.report.rejections.iter().any(|r| r.contains("R41.4")), "{:?}", a7.report.rejections);
    v["chains"][0]["hops"][0]["from"] = "part1.log".into();
    v["chains"][0]["hops"][0]["to"] = "part0.control".into();
    let m8: TaskModel = serde_json::from_value(v).unwrap();
    let a8 = analyze(&m8, &w, &t, &manifest(&m8), names(), &dev());
    assert_eq!(a8.exit, EXIT_REJECTED);
    assert!(a8.report.rejections.iter().any(|r| r.contains("R41.4") && r.contains("carries no message from `part1.log` to `part0.control`")), "{:?}", a8.report.rejections);
}

// ---------------------------------------------- audit of 2026-12-03

fn hil_manifest(m: &TaskModel, checksum: &str) -> serde_json::Value {
    let mut manifest = manifest(m);
    manifest["hil_binaries"] = serde_json::json!([{"package": "p1-demo", "target": "p1-demo (nrf52840, timing)", "file": "p1-demo", "hash": "sha256:hil", "loadable_bytes": 1, "config_checksum": checksum}]);
    manifest
}

fn measured_entry(m: &TaskModel, item: &str, cycles: u64, observed: u64) -> WcetRecord {
    WcetRecord {
        item: item.into(),
        wcet_cycles: cycles,
        method: "measured".into(),
        tool: "rsk-hil Budget-accounting record".into(),
        binary_hash: "sha256:hil".into(),
        target: "nrf52840/r0p1".into(),
        clock_hz: m.clock.cpu_hz,
        icache: "off".into(),
        conditions: vec!["HIL build".into()],
        measured: Some(rsk_model::wcet::Measured { runs: 100, max_observed: observed, margin_percent: 25, coverage_branch_percent: 0, scenarios: vec!["s".into()] }),
    }
}

/// R28.3, R33.4: a measured WCET_Record of a HIL build of another
/// configuration (the same item names, another Generated_Config) is
/// refused unless that configuration is named.
#[test]
fn r28_3_a_measured_record_of_another_configurations_build_is_refused_unless_named() {
    let m = model();
    let (mut w, t) = placeholders::make(&m, HASH, "off");
    let item = w.records[0].item.clone();
    let set = WcetSet { schema: rsk_model::wcet::WCET_SCHEMA.into(), records: vec![measured_entry(&m, &item, 2_000, 1_600)] };
    assert_eq!(placeholders::overlay_wcet(&mut w, &set), 1);
    // The analysed configuration's own HIL build: accepted.
    assert!(rejections_of(&m, &w, &t, &hil_manifest(&m, &m.config_checksum), &dev()).is_empty());
    // Another configuration's: refused, naming the build and both checksums.
    let other = hil_manifest(&m, "0x00000001");
    let r = rejections_of(&m, &w, &t, &other, &dev());
    assert_rejects(&r, "R28.3", "p1-demo (nrf52840, timing)");
    assert_rejects(&r, "R28.3", "0x00000001");
    // Named: accepted.
    let named = Options { measured_on: vec!["0x00000001".into()], ..dev() };
    assert!(rejections_of(&m, &w, &t, &other, &named).is_empty());
}

/// R28.7, R33.5: two records of one item by one method are refused (the
/// gate would take the first of a designated method and compare a static
/// bound with the first measured record only), and so is a
/// Kernel_Timing_Parameter given twice.
#[test]
fn r28_7_two_records_of_one_item_and_method_are_refused() {
    let m = model();
    let (mut w, mut t) = placeholders::make(&m, HASH, "off");
    let item = w.records[0].item.clone();
    let manifest = hil_manifest(&m, &m.config_checksum);
    w.records.retain(|r| r.item != item);
    w.records.push(measured_entry(&m, &item, 2_000, 1_600));
    assert!(rejections_of(&m, &w, &t, &manifest, &dev()).is_empty());
    w.records.push(measured_entry(&m, &item, 2_600, 2_080));
    let r = rejections_of(&m, &w, &t, &manifest, &dev());
    assert_rejects(&r, "R28.7", &item);
    w.records.pop();
    let twice = t.parameters[0].clone();
    t.parameters.push(twice.clone());
    let r = rejections_of(&m, &w, &t, &manifest, &dev());
    assert_rejects(&r, "R13.3", &twice.symbol);
}

/// The audit of 2026-12-05, finding 69: the merge the Analyzer runs is
/// the verified one (`copy_v::overlay_records`, `overlay_parameters`). It
/// is held here against the rule as it was written before (the records)
/// and against `KernelTiming::overlay` of the model crate (the
/// parameters), over sets with repeated items, placeholders in the
/// measured set, larger and smaller bounds, and new symbols.
#[test]
fn task_19_3_the_verified_merge_is_the_models() {
    let m = model();
    let (w0, t0) = placeholders::make(&m, HASH, "off");
    let rec = |item: &str, method: &str, cycles: u64| WcetRecord { item: item.into(), method: method.into(), wcet_cycles: cycles, ..w0.records[0].clone() };
    let sets = [
        vec![],
        vec![rec("part0.control", "measured", 7)],
        vec![rec("part0.control", "measured", 7), rec("part0.control", "static", 9), rec("part0.echo", "placeholder", 1), rec("nowhere", "measured", 3)],
        vec![rec("part0.sensor#cs:state", "static", 5), rec("part0.sensor#cs:state", "static", 6), rec("part2.sampler", "measured", 1)],
    ];
    for records in &sets {
        let measured = WcetSet { schema: rsk_model::wcet::WCET_SCHEMA.into(), records: records.clone() };
        // The rule as `overlay_wcet` was written until 2026-12-06.
        let mut before = w0.clone();
        let mut count = 0;
        for r in &measured.records {
            if r.method == "placeholder" {
                continue;
            }
            before.records.retain(|q| !(q.item == r.item && q.method == "placeholder"));
            before.records.push(r.clone());
            count += 1;
        }
        let mut now = w0.clone();
        assert_eq!(placeholders::overlay_wcet(&mut now, &measured), count);
        assert_eq!(now, before);
        // A second file over the first's result.
        let again = WcetSet { schema: rsk_model::wcet::WCET_SCHEMA.into(), records: sets[2].clone() };
        let mut expect = now.clone();
        for r in &again.records {
            if r.method != "placeholder" {
                expect.records.retain(|q| !(q.item == r.item && q.method == "placeholder"));
                expect.records.push(r.clone());
            }
        }
        placeholders::overlay_wcet(&mut now, &again);
        assert_eq!(now, expect);
    }
    let par = |symbol: &str, method: &str, cycles: u64| rsk_model::wcet::KernelTimingParameter { symbol: symbol.into(), method: method.into(), cycles, ..t0.parameters[0].clone() };
    let others = [
        vec![],
        vec![par("j_rel", "measured", 1), par("delta_timer", "measured", u64::MAX)],
        vec![par("j_rel", "measured", 50), par("j_rel", "measured", 40), par("j_rel", "measured", 60), par("new_symbol", "measured", 2), par("new_symbol", "placeholder", 1)],
        vec![par("delta_irq", "placeholder", 0), par("delta_irq", "measured", 0), par("l_kernel", "static", 3)],
    ];
    for first in &others {
        for second in &others {
            let (mut a, mut b) = (t0.clone(), t0.clone());
            for parameters in [first, second] {
                let other = KernelTiming { parameters: parameters.clone(), ..t0.clone() };
                assert_eq!(placeholders::overlay_timing(&mut a, &other), b.overlay(&other));
                assert_eq!(a, b);
            }
        }
    }
}

/// R28.3, R33.4 (the audit of 2026-12-05, finding 69; 2026-12-06): the
/// merged Kernel_Timing_Parameters carry the last contributing file's
/// header only when every contributing file's binary is listed and all
/// were measured at one clock and cache setting; the first file that
/// fails is named, an unlisted binary before a disagreement.
#[test]
fn r28_3_the_merged_timing_label_is_the_last_files_only_when_every_file_passes() {
    use rsk_analyzer::copy_v::{merged_label, Given, Label};
    let g = |listed: bool, clock_hz: u64, icache: &str| Given { binary_hash: "sha256:x".into(), listed, clock_hz, icache: icache.into() };
    assert!(matches!(merged_label(&vec![]), Label::Placeholders));
    assert!(matches!(merged_label(&vec![g(true, 64, "on")]), Label::Of(0)));
    assert!(matches!(merged_label(&vec![g(true, 64, "on"), g(true, 64, "on"), g(true, 64, "on")]), Label::Of(2)));
    assert!(matches!(merged_label(&vec![g(false, 64, "on")]), Label::Unlisted(0)));
    assert!(matches!(merged_label(&vec![g(true, 64, "on"), g(false, 16, "off")]), Label::Unlisted(1)));
    assert!(matches!(merged_label(&vec![g(true, 64, "on"), g(true, 16, "on"), g(false, 64, "on")]), Label::Disagrees(1)));
    assert!(matches!(merged_label(&vec![g(true, 64, "on"), g(true, 64, "on"), g(true, 64, "off")]), Label::Disagrees(2)));
}
