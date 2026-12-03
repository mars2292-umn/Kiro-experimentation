#!/usr/bin/env bash
# Spike 4 reproducer: goal identification, kind classification, result reporting.
# Regenerates logs/ (bulky, git-ignored) and evidence/ (small, quoted by FINDINGS.md).
# Failing variants are expected to fail; their exit codes are recorded, not fatal.
set -euo pipefail
. "$(dirname "$0")/../env.sh"

HERE="$(cd "$(dirname "$0")" && pwd)"
cd "$HERE"
LOGS="$HERE/logs"
EV="$HERE/evidence"
rm -rf "$LOGS" "$EV"
mkdir -p "$LOGS" "$EV"

# run with a 10-minute alarm (no `timeout` on macOS)
limit() { perl -e 'alarm shift; exec @ARGV' 600 "$@"; }

# verus_run NAME SOURCE [extra args...]: stdout -> logs/NAME.json, stderr -> logs/NAME.err,
# exit code -> logs/NAME.exit. Never aborts the script.
verus_run() {
    local name="$1" src="$2"
    shift 2
    set +e
    limit "$VERUS" "$src" --crate-type=lib "$@" >"$LOGS/$name.json" 2>"$LOGS/$name.err"
    echo $? >"$LOGS/$name.exit"
    set -e
}

# results NAME: exit code, the verification-results object, and the diagnostics
results() {
    local name="$1"
    echo "== $name: exit=$(cat "$LOGS/$name.exit")"
    python3 - "$LOGS/$name.json" <<'EOF'
import json, sys
try:
    d = json.load(open(sys.argv[1]))
    print("verification-results:", json.dumps(d.get("verification-results")))
    fd = d.get("func-details", {})
    notes = {k: v for k, v in fd.items() if v.get("obligation_proof_notes") or v.get("failed_proof_notes")}
    print(f"func-details: {len(fd)} entries, {len(notes)} with proof notes; keys of one entry:",
          sorted(next(iter(fd.values())).keys()) if fd else [])
except Exception as e:
    print("stdout is not --output-json output:", type(e).__name__, str(e)[:80])
EOF
    python3 "$HERE/diags.py" "$LOGS/$name.err"
    echo
}

COMMON=(--output-json --error-format=json --num-threads 1)
LOGFLAGS=(--log smt --log air --log vir-sst)

echo "Verus: $("$VERUS" --version 2>&1 | sed -n 2p | sed 's/^ *//')" >"$EV/versions.txt"
echo "Z3: $("$VERUS_Z3" --version)" >>"$EV/versions.txt"

# --- 1. crate that verifies: one goal of each kind -------------------------------
verus_run pass pass/lib.rs "${COMMON[@]}" "${LOGFLAGS[@]}" --log-dir "$LOGS/pass"
results pass >"$EV/pass-result.txt"
# every goal label of every query of the crate (vstd queries filtered out)
python3 per_goal.py "$LOGS/pass/root.smt2" --all \
    | awk '/^query/{show=($0 ~ / lib::/)} show' >"$EV/pass-goals.txt"
for f in "$LOGS"/pass/rootlib*.smt2; do
    [ -e "$f" ] || continue
    echo "## $(basename "$f"): $(grep -m1 'spun off because' "$f" || true)" >>"$EV/pass-goals.txt"
    python3 per_goal.py "$f" --all | awk '/^query/{show=($0 ~ / lib::/)} show' >>"$EV/pass-goals.txt"
done
# per-goal replay of a query with five goals of different kinds
python3 per_goal.py "$LOGS/pass/root.smt2" lib::g_mixed --z3 "$VERUS_Z3" >"$EV/pass-g_mixed-per-goal.txt"
# the g_mixed query as logged: SMT, AIR (initial), SST
awk '/^;; Function-Def lib::g_mixed/,/^\(pop\)/' "$LOGS/pass/root.smt2" \
    | grep -v "get-info :all-statistics" >"$EV/g_mixed.smt2.txt"
awk '/^;; Function-Def lib::g_mixed/{p=1} p&&/^$/{exit} p' "$LOGS/pass/root.air" >"$EV/g_mixed.air.txt"
grep -n "Stm Assert\|Stm Call\|Stm Return\|:assert_id" "$LOGS/pass/root-sst.vir" \
    | grep -A12 "pass/lib.rs:19[0-4]" | cut -c1-260 | head -20 >"$EV/g_mixed.sst-asserts.txt" || true
# AIR form of a callee-requires goal (the filter names the callee)
grep -n -B1 -A3 '("precondition not satisfied")' "$LOGS/pass/root.air" | head -24 >"$EV/air-callee-requires.txt"
# definition of a callee requires function, with its global label
awk '/^;; Function-Specs vstd::std_specs::vec::vec_index$/{p=1} p&&/^$/{exit} p' "$LOGS/pass/root.smt2" \
    >"$EV/vec_index-requires.smt2.txt"

# --- 2. crate that fails: one failing goal per kind, plus multi-goal functions -----
verus_run fail fail/lib.rs "${COMMON[@]}" "${LOGFLAGS[@]}" --log-dir "$LOGS/fail"
results fail >"$EV/fail-result.txt"
python3 per_goal.py "$LOGS/fail/root.smt2" --all \
    | awk '/^query/{show=($0 ~ / lib::/)} show' >"$EV/fail-goals.txt"
for f in "$LOGS"/fail/rootlib*.smt2; do
    [ -e "$f" ] || continue
    { echo "## $(basename "$f"): $(grep -m1 'spun off because' "$f" || true)"
      python3 per_goal.py "$f" --all | awk '/^query/{show=($0 ~ / lib::/)} show'; } >>"$EV/fail-goals.txt"
done
for fn in lib::f_partial lib::f_multi; do
    python3 per_goal.py "$LOGS/fail/root.smt2" "$fn" --z3 "$VERUS_Z3"
done >"$EV/fail-per-goal.txt"
# the rlimit-exceeding query, replayed at its own limit (300 = 0.0001 * 3,000,000)
python3 per_goal.py "$LOGS/fail/root.smt2" lib::f_rlimit --z3 "$VERUS_Z3" --rlimit 300 >>"$EV/fail-per-goal.txt"
# how Verus looks for further errors in one query: (assert (not label)) between check-sats
awk '/^;; Function-Def lib::f_multi/,/^\(pop\)/' "$LOGS/fail/root.smt2" \
    | grep -n "location_label%%[0-9]* Bool\|^ *;; \|check-sat\|get-model\|reason-unknown\|(not %%location" \
    >"$EV/f_multi-recheck.smt2.txt"
# the same failing crate, human-readable stderr (no --error-format=json)
verus_run fail_human fail/lib.rs --output-json --num-threads 1
{ echo "exit=$(cat "$LOGS/fail_human.exit")"; head -60 "$LOGS/fail_human.err"; echo "..."; tail -12 "$LOGS/fail_human.err"; } \
    >"$EV/fail-stderr-human.txt"

# --- 3. one query with five failing goals under different error settings ---------
{
    for me in 0 2 10; do
        verus_run "multi_me$me" fail/lib.rs "${COMMON[@]}" --verify-root --verify-function f_multi \
            --multiple-errors "$me"
        results "multi_me$me" | sed "s/^== multi_me$me/== --multiple-errors $me/"
    done
    verus_run multi_expand fail/lib.rs "${COMMON[@]}" --verify-root --verify-function f_multi --expand-errors
    results multi_expand | sed "s/^== multi_expand/== --expand-errors (default --multiple-errors)/"
} >"$EV/multiple-errors.txt"

# --- 4. runs that are not verification failures --------------------------------
{
    verus_run bad_flag pass/lib.rs "${COMMON[@]}" --no-such-flag
    results bad_flag | sed 's/^== bad_flag/== unrecognized flag (--no-such-flag)/'
    verus_run bad_extended pass/lib.rs "${COMMON[@]}" -V no-such-option
    results bad_extended | sed 's/^== bad_extended/== unrecognized extended option (-V no-such-option)/'
    verus_run bad_rustc_arg pass/lib.rs "${COMMON[@]}" --cfg 'bad syntax('
    results bad_rustc_arg | sed 's/^== bad_rustc_arg/== malformed rustc argument (--cfg)/'
    verus_run no_file usage/does_not_exist.rs "${COMMON[@]}"
    results no_file | sed 's/^== no_file/== missing input file/'
    verus_run type_error usage/type_error.rs "${COMMON[@]}"
    results type_error | sed 's/^== type_error/== rustc type error/'
    verus_run borrow_error usage/borrow_error.rs "${COMMON[@]}"
    results borrow_error | sed 's/^== borrow_error/== borrow-check error next to a failing assert/'
    verus_run mode_error usage/mode_error.rs "${COMMON[@]}"
    results mode_error | sed 's/^== mode_error/== Verus mode error/'
    verus_run vir_error usage/vir_error.rs "${COMMON[@]}"
    results vir_error | sed 's/^== vir_error/== Verus trigger error next to a failing assert/'
} >"$EV/usage-variants.txt"

echo "exit codes:"
for f in "$LOGS"/*.exit; do printf '  %-14s %s\n' "$(basename "$f" .exit)" "$(cat "$f")"; done
du -sh "$EV" "$LOGS" | sed 's/^/  /'
