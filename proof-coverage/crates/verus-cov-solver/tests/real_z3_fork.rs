//! The tests of `real_z3.rs` on the `z3fork` helper in fork mode
//! (`fork-helper/` in this crate): the helper named by `VERUS_COV_Z3_FORK`.
//! Every test prints a reason and returns when the variable is unset.

/// The solver under test is the `z3fork` helper.
const FORK_MODE: bool = true;

include!("real_z3/body.rs");

/// The helper gives the Z3 executable's results exactly: verdict, core and
/// resources consumed, also for a query that sets Verus's options, which
/// the helper must set before it creates its Z3 context. Needs both
/// `VERUS_COV_Z3_FORK` and `VERUS_Z3_PATH`.
#[test]
fn the_helper_repeats_the_executable_exactly() {
    let Some(helper) = z3() else { return };
    let Some(exe) = std::env::var_os("VERUS_Z3_PATH").map(PathBuf::from) else {
        eprintln!("skipped: VERUS_Z3_PATH is not set");
        return;
    };
    let with_options = |q: SmtQuery| SmtQuery {
        script: format!(
            "(set-option :auto_config false)\n\
             (set-option :smt.mbqi false)\n\
             (set-option :smt.case_split 3)\n\
             (set-option :smt.qi.eager_threshold 100.0)\n\
             (set-option :smt.delay_units true)\n\
             (set-option :smt.arith.solver 2)\n\
             (set-option :smt.arith.nl false)\n\
             (set-option :pi.enabled false)\n\
             (set-option :rewriter.sort_disjunctions false)\n{}",
            q.script
        ),
        labels: q.labels,
    };
    for query in [
        chain_query(),
        with_options(chain_query()),
        with_options(labeled_query()),
    ] {
        let mut on_exe = Z3Session::start(&exe, query.clone()).unwrap();
        let mut on_helper = Z3Session::start_forking(&helper, query.clone()).unwrap();
        let initial = on_exe.initial_check(None, 7);
        assert_eq!(
            repeatable(&on_helper.initial_check(None, 7)),
            repeatable(&initial)
        );
        for label in &query.labels {
            let mut enabled = query.labels.clone();
            enabled.remove(label);
            for limit in [None, Some(2_000), Some(5_000_000)] {
                assert_eq!(
                    repeatable(&on_helper.check_with_labels(&enabled, limit, 7)),
                    repeatable(&on_exe.check_with_labels(&enabled, limit, 7)),
                    "without {label:?}, limit {limit:?}"
                );
            }
        }
    }
}
