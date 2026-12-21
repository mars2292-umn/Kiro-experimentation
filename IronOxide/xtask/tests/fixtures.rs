//! Fixture tests (testing evidence for task 1.1): the static checks accept
//! the positive fixture and reject each negative fixture with a diagnostic
//! that names the violated rule.
//!
//! Each fixture under `xtask/fixtures/` is a separate Cargo workspace with
//! its own `[workspace]` table, build policy, and `Cargo.lock`. The main
//! workspace excludes them and the source scans skip them. They inherit the
//! repository's `.cargo/config.toml` (vendored sources, offline), as Cargo
//! does.
//!
//! | Fixture | Content | Rule |
//! |---|---|---|
//! | `positive` | a Kernel crate with `unsafe` code and `asm!` inside its Kernel_Unsafe_Module (each construct justified by a Kani harness, a `verus!` lemma, or a review), an entry crate with `#[no_mangle]`, an Application crate, a host tool with an integration test | accepted |
//! | `missing-forbid` | a crate root without `#![forbid(unsafe_code)]` | PR-20/R6.3 |
//! | `feature-attr` | `#![feature]` and `cfg_attr(docsrs, feature(...))` | PR-36/R55.1 |
//! | `unlocked-dependency` | a path dependency absent from the lock file | R58.1 |
//! | `inexact-requirement` | a crates.io requirement `1.0` instead of `=x.y.z` | R58.1 |
//! | `kernel-violations` | `extern crate alloc`; `unsafe` in a macro body and a naked function outside the Kernel_Unsafe_Module; a Kernel module without its own `forbid` | R6.1, PR-20/R6.3 |
//! | `bootstrap-in-config` | `RUSTC_BOOTSTRAP` in `.cargo/config.toml` `[env]` | PR-36/R55.1 |
//! | `third-party-kernel` | vendored crates in the Kernel's Target graph (one declares `extern crate alloc`) and in the Flight_Build graph; built for the Target, then checked | R6.1 (post-build) |
//! | `unsafe-unjustified` | an `unsafe` block without an identifier, an identifier absent from the register, a link to a missing Kani harness, a review without its statement | PR-20/R6.4 |
//! | `kernel-too-large` | a Kernel with four executable lines against `kernel-max-exec-lines = 3` | R6.2/PAR-01 |
//! | `kani-unwind` | a Kani harness whose unwinding assertion fails; its captured output (`expected.log`) is checked by a unit test of `proofs::kani_verdict`, and the fixture is run live when `cargo kani` is installed | R45.5 |
//! | `assumption-unlisted` | a listed `assume`, an unlisted `#[verifier::external_body]` in the Kernel crate, and an unlisted `admit` in a host crate that opts into Verus | R50.2 |
//!
//! The `network-probe` fixture is not tested here: `cargo xtask verify`
//! builds it inside the network sandbox, where its build script and
//! proc-macro fail the build unless their connection attempt is denied
//! (R58.4).
#![forbid(unsafe_code)]

use std::path::PathBuf;

use xtask::{check_workspace, Diagnostic, Report, Rule};

fn fixture_root(fixture: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(fixture)
}

fn diagnostics(fixture: &str) -> Vec<Diagnostic> {
    check_workspace(&fixture_root(fixture)).diagnostics
}

fn render(diagnostics: &[Diagnostic]) -> String {
    diagnostics
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Asserts that every diagnostic belongs to one of `rules` and that, for
/// each expected line, some diagnostic contains every one of its fragments.
fn assert_diagnostics(diagnostics: &[Diagnostic], rules: &[Rule], expected: &[&[&str]]) {
    let text = render(diagnostics);
    assert!(
        diagnostics.iter().all(|d| rules.contains(&d.rule)),
        "unexpected rule in:\n{text}"
    );
    for fragments in expected {
        assert!(
            diagnostics.iter().any(|d| {
                let line = d.to_string();
                fragments.iter().all(|f| line.contains(f))
            }),
            "no diagnostic contains {fragments:?} in:\n{text}"
        );
    }
}

/// PR-20/R6.3, R6.4: the checks accept a workspace whose `unsafe` code and assembly lie in the Kernel_Unsafe_Module with every construct justified (no false rejection).
#[test]
fn positive_fixture_passes_every_workspace_check() {
    let found = diagnostics("positive");
    assert!(found.is_empty(), "{}", render(&found));
}

#[test]
fn crate_without_forbid_is_rejected_naming_pr20_r6_3() {
    let found = diagnostics("missing-forbid");
    assert_eq!(found.len(), 1, "{}", render(&found));
    assert_diagnostics(
        &found,
        &[Rule::UnsafeConfinement],
        &[&[
            "error[PR-20/R6.3] noforbid/src/lib.rs",
            "lacks an unconditional `#![forbid(unsafe_code)]`",
        ]],
    );
}

#[test]
fn feature_attributes_are_rejected_naming_pr36_r55_1() {
    let found = diagnostics("feature-attr");
    assert_eq!(found.len(), 2, "{}", render(&found));
    assert_diagnostics(
        &found,
        &[Rule::NoUnstable],
        &[
            &[
                "error[PR-36/R55.1] unstable/src/lib.rs:4",
                "`#![feature(never_type)]`",
            ],
            &[
                "error[PR-36/R55.1] unstable/src/lib.rs:5",
                "`feature(doc_cfg)` inside `cfg_attr(docsrs)`",
            ],
        ],
    );
}

#[test]
fn dependency_missing_from_the_lock_file_is_rejected_naming_r58_1() {
    let found = diagnostics("unlocked-dependency");
    assert_eq!(found.len(), 1, "{}", render(&found));
    assert_diagnostics(
        &found,
        &[Rule::Locked],
        &[&["error[R58.1] Cargo.lock", "does not list", "--frozen"]],
    );
}

#[test]
fn inexact_requirement_is_rejected_naming_r58_1() {
    let found = diagnostics("inexact-requirement");
    assert_eq!(found.len(), 1, "{}", render(&found));
    assert_diagnostics(
        &found,
        &[Rule::Locked],
        &[&[
            "error[R58.1] tool/Cargo.toml",
            "`proc-macro2`",
            "`^1.0`",
            "exact",
        ]],
    );
}

#[test]
fn kernel_violations_are_rejected_naming_r6_1_and_pr20_r6_3() {
    let found = diagnostics("kernel-violations");
    assert_diagnostics(
        &found,
        &[Rule::KernelNoStd, Rule::UnsafeConfinement],
        &[
            &["error[R6.1] k/src/lib.rs:4", "`extern crate alloc`"],
            &[
                "error[PR-20/R6.3] k/src/hw.rs:",
                "lacks its own `#![forbid(unsafe_code)]`",
            ],
            &[
                "error[PR-20/R6.3] k/src/hw.rs:5",
                "unsafe attribute `naked`",
            ],
            &[
                "error[PR-20/R6.3] k/src/hw.rs:7",
                "assembly macro `naked_asm!`",
            ],
            &["error[PR-20/R6.3] k/src/logic.rs:11", "`unsafe` keyword"],
        ],
    );
    assert!(
        !render(&found).contains("unsafe_module.rs"),
        "the Kernel_Unsafe_Module must not be reported:\n{}",
        render(&found)
    );
}

#[test]
fn rustc_bootstrap_in_cargo_config_is_rejected_naming_pr36_r55_1() {
    let found = diagnostics("bootstrap-in-config");
    assert_eq!(found.len(), 1, "{}", render(&found));
    assert_diagnostics(
        &found,
        &[Rule::NoUnstable],
        &[&["error[PR-36/R55.1] .cargo/config.toml:2", "RUSTC_BOOTSTRAP"]],
    );
}

/// The post-build checks judge third-party crates by the configuration they
/// were compiled with. The Target build of this fixture succeeds although
/// hashbrown links `alloc`, so only the explicit R6.1 check rejects it; the
/// `cfg_attr` feature gates of hashbrown and proc-macro2 evaluate as
/// inactive and are accepted (PR-36/R55.1).
#[test]
fn third_party_kernel_crate_that_links_alloc_is_rejected_after_the_target_build() {
    let root = fixture_root("third-party-kernel");
    let mut report = Report::default();
    let ws = xtask::checks::workspace(&root, &mut report).expect("the fixture workspace loads");
    assert!(
        report.diagnostics.is_empty(),
        "{}",
        render(&report.diagnostics)
    );

    let target_dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("third-party-kernel");
    let outcome = xtask::verify::target_build(&ws, &target_dir, None)
        .expect("the fixture builds for the Target");
    let mut post = Report::default();
    xtask::verify::post_build_checks(&ws, &outcome, &target_dir, &mut post);

    assert_eq!(post.diagnostics.len(), 1, "{}", render(&post.diagnostics));
    assert_diagnostics(
        &post.diagnostics,
        &[Rule::KernelNoStd],
        &[&[
            "error[R6.1]",
            "hashbrown-0.17.1/src/lib.rs:",
            "`hashbrown 0.17.1`",
            "`extern crate alloc`",
        ]],
    );
    for gate in [
        "inactive: hashbrown 0.17.1",
        "inactive: proc-macro2 1.0.107",
    ] {
        assert!(
            post.notes.iter().any(|n| n.contains(gate)),
            "missing note `{gate}` in {:#?}",
            post.notes
        );
    }
}

#[test]
fn unjustified_unsafe_constructs_are_rejected_naming_pr20_r6_4() {
    let found = diagnostics("unsafe-unjustified");
    assert_eq!(found.len(), 4, "{}", render(&found));
    assert_diagnostics(
        &found,
        &[Rule::UnsafeJustification],
        &[
            &[
                "error[PR-20/R6.4] k/src/arch/unsafe_module.rs:7",
                "`unsafe` block lacks a justification identifier",
            ],
            &[
                "error[PR-20/R6.4] k/src/arch/unsafe_module.rs:11",
                "`unsafe fn` `unregistered` cites `UJ-009`",
                "does not define",
            ],
            &[
                "error[PR-20/R6.4] k/src/arch/unsafe_module.rs:16",
                "`UJ-002` (`unsafe impl`) links to the Kani harness `uj_002_cell_is_sync`",
            ],
            &[
                "error[PR-20/R6.4] k/src/arch/unsafe_module.rs:19",
                "`UJ-003` (`unsafe fn` `review_without_why`) is justified by review only",
                "why_no_machine_check",
            ],
        ],
    );
}

#[test]
fn kernel_above_the_line_limit_is_rejected_naming_r6_2() {
    let report = xtask::check_workspace(&fixture_root("kernel-too-large"));
    assert_eq!(report.diagnostics.len(), 1, "{}", render(&report.diagnostics));
    assert_diagnostics(
        &report.diagnostics,
        &[Rule::KernelSize],
        &[&["error[R6.2/PAR-01]", "4 executable lines", "exceeds", "limit of 3"]],
    );
    assert!(
        report.notes.iter().any(|n| n.contains("R6.2/PAR-01: the Kernel has 4 executable lines (limit 3")),
        "{:#?}",
        report.notes
    );
}

/// R45.5: a run with a failed unwinding assertion is a failed run. Runs
/// Kani on the fixture when it is installed; otherwise only the captured
/// log is checked (by the unit test in `proofs`).
#[test]
fn kani_run_with_a_failed_unwinding_assertion_is_rejected() {
    let kani_installed = std::process::Command::new("cargo")
        .args(["kani", "--version"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !kani_installed {
        eprintln!("cargo kani not installed: live fixture run skipped (captured log checked by proofs::tests)");
        return;
    }
    let root = fixture_root("kani-unwind");
    let target = std::env::temp_dir().join(format!("rsk-kani-unwind-{}", std::process::id()));
    let out = std::process::Command::new("cargo")
        .args(["kani", "--target-dir"])
        .arg(&target)
        .current_dir(&root)
        .output()
        .expect("cargo kani runs");
    let _ = std::fs::remove_dir_all(&target);
    let text = format!("{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let verdict = xtask::proofs::kani_verdict(out.status.success(), &text);
    assert!(verdict.unwinding_failed, "no unwinding failure reported:\n{text}");
    assert!(!verdict.ok);
}

/// Task 5.6 (R8.6, R8.7, R8.10; PR-06, PR-07, PR-09): the `rsk` API's rules
/// are compile errors. The `api-misuse` fixture workspace holds a valid
/// App_Declaration, a Partition crate that compiles, and one crate per
/// rule that must not: re-entry of a Resource (E0499), a `&mut T` escaping
/// its Critical_Section (a lifetime error), an undeclared Resource in a
/// Task's Context (E0609), an `async` Task body (E0308 at the Job
/// wrapper's `let () =`), and a `#[rsk::bounds]` annotation with a
/// non-constant bound or a dangling label (PR-16, task 11.1), and, since
/// task 21.3 (R38.4), a Protocol role operation its state does not permit
/// (E0599) and a role value used after its operation consumed it (E0382),
/// and, since task 21.4 (R42.1), a `Plain` derive on a struct with a
/// reference or `bool` field (E0277) and on an enum or a struct without a
/// defined layout (the derive's own error naming R42.1), and, since task
/// 21.6 (R41.3, A-P8), an `after` gating of Protocol roles that is cyclic,
/// names the role's own Endpoint, or names a plain Endpoint (the
/// Generator's rejection, a compile error of the member's own `rsk::app!`),
/// and, since the audit of 2026-12-20 (M1), a gate offered another
/// Endpoint's receive (E0271) or evidence of the Partition's own making
/// (E0451).
/// Each member is checked with `cargo check` from the vendored sources.
#[test]
fn api_misuse_is_rejected_by_the_type_system() {
    let root = fixture_root("api-misuse");
    let target = std::env::temp_dir().join(format!("rsk-api-misuse-{}", std::process::id()));
    let check = |member: &str| -> (bool, String) {
        let out = std::process::Command::new("cargo")
            .args(["check", "--frozen", "--offline", "-p", member, "--target-dir"])
            .arg(&target)
            .current_dir(&root)
            .output()
            .expect("cargo check runs");
        (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned())
    };
    let (ok, text) = check("api_ok");
    assert!(ok, "the rule-abiding Partition crate must compile:\n{text}");
    let (ok, text) = check("api_tables_valid");
    assert!(ok, "well-formed tables must pass the build-time validation:\n{text}");
    let cases: &[(&str, &[&str])] = &[
        // 2026-12-04: a role's slot cannot be entered twice either.
        ("api_reentry", &["error[E0499]", "cannot borrow `cx.state` as mutable more than once", "cannot borrow `cx.ping` as mutable more than once"]),
        ("api_escape", &["lifetime may not live long enough"]),
        ("api_undeclared", &["error[E0609]", "no field `other` on type `Beta`"]),
        // Audit of 2026-12-03: the cells are private to the Job wrappers;
        // the exported handle only reads.
        ("api_cell_direct", &["error[E0603]", "module `rsk_cells` is private", "error[E0599]"]),
        ("api_asyncbody", &["error[E0308]", "mismatched types"]),
        ("api_bounds", &["PR-16 (R35.5): the bound of `'scan` must be an integer constant", "PR-16: `'retry` names no labelled loop of `beta`"]),
        // Task 21.3 (R38.4): the typestate role APIs.
        ("api_protocol_state", &["error[E0599]", "no method named `try_recv` found"]),
        ("api_protocol_reuse", &["error[E0382]", "use of moved value: `a`"]),
        // Task 21.4 (R42.1): the `Plain` derive.
        ("api_plain_fields", &["error[E0277]", "`&'static u32: Plain` is not satisfied", "`bool: Plain` is not satisfied"]),
        // 2026-12-04: nor on a struct with padding bytes or a generic one.
        ("api_plain_enum", &["R42.1: `Plain` cannot be derived for an enum", "R42.1: a `Plain` message type must be `#[repr(C)]` or `#[repr(transparent)]`", "R42.1: a `Plain` message type must have no padding bytes", "R42.1: a `Plain` message type cannot be generic"]),
        // Task 21.6 (R41.3, A-P8): the `after` gating of Protocol roles; each
        // member carries its own `rsk::app!` declaration, which the Generator
        // refuses.
        ("api_gating_cycle", &["[R41.3]", "cyclic", "`ping`", "`pong`"]),
        ("api_gating_self", &["[R41.3]", "cannot gate itself"]),
        ("api_gating_plain", &["[R41.3]", "plain Endpoint"]),
        // Audit of 2026-12-20 (M1; A-P8): a gate opens on a receive on its
        // own Endpoint only, and on no evidence of the Partition's making.
        ("api_gate_wrong", &["error[E0271]", "type mismatch resolving `<RecvS1 as Received>::Endpoint == Arrival`"]),
        ("api_gate_forged", &["error[E0451]", "field `of` of struct `Receipt` is private"]),
        // R17.5 (2026-11-16): a buffer lent to EasyDMA is reached through
        // `DmaBuf::bytes` alone, and a transfer is one value.
        ("api_dma_private", &["error[E0616]", "field `bytes` of struct `DmaBuf` is private", "error[E0425]", "cannot find function `dma_request` in crate `rsk`", "error[E0624]", "method `lend` is private"]),
        ("api_dma_moved", &["error[E0382]", "use of moved value: `t`"]),
        // R14.5 (2026-11-16): a Partition static's initial value is the
        // zeroed memory it starts as.
        ("api_static_nonzero", &["error[E0080]", "R14.5: the initial value of a Partition static must be all zero bytes"]),
        // R12.3 at build time (2026-11-16): tables the Kernel's validation
        // refuses do not compile.
        ("api_tables_invalid", &["error[E0080]", "R12.3: the generated configuration is not well-formed"]),
    ];
    for (member, expected) in cases {
        let (ok, text) = check(member);
        assert!(!ok, "{member} must fail to compile:\n{text}");
        for fragment in *expected {
            assert!(text.contains(fragment), "{member}: expected `{fragment}` in:\n{text}");
        }
    }
    let _ = std::fs::remove_dir_all(&target);
}

/// R50.2: an assumption construct that the register does not list fails the
/// static checks and is named, in a Kernel crate and in any other crate that
/// opts into Verus; a listed construct is accepted.
#[test]
fn unlisted_assumption_constructs_are_rejected_naming_r50_2() {
    let found = diagnostics("assumption-unlisted");
    assert_eq!(found.len(), 2, "{}", render(&found));
    assert_diagnostics(
        &found,
        &[Rule::Proof],
        &[
            &[
                "error[R44.6/R50.2] k/src/lib.rs:14",
                "`#[verifier::external_body]` in `unlisted_register_read`",
                "is not listed in docs/proof_assumptions.toml (R50.2)",
            ],
            &[
                "error[R44.6/R50.2] tool/src/lib.rs:9",
                "`admit(...)` in `helper`",
                "is not listed",
            ],
        ],
    );
    assert!(!render(&found).contains("k/src/lib.rs:10"), "the listed `assume` must be accepted:\n{}", render(&found));
}
