#!/usr/bin/env bash
# Spike 1: regenerate the evidence for FINDINGS.md.
#
#   VERUS_PATCHED=/path/to/verus-spike1/source/target-verus/release/verus ./run.sh
#
# VERUS_PATCHED is the patched Verus that build.sh produces.  Bulky output goes to
# logs/ (not committed); the small files FINDINGS.md quotes go to evidence/.
set -euo pipefail
. "$(dirname "$0")/../env.sh"

HERE="$(cd "$(dirname "$0")" && pwd)"
: "${VERUS_PATCHED:?set VERUS_PATCHED to the patched verus executable (see build.sh)}"
LOGS="$HERE/logs"
EV="$HERE/evidence"
rm -rf "$LOGS"
mkdir -p "$LOGS" "$EV"
cd "$HERE"   # the crate is passed by relative path, so spans read crate/src/lib.rs:...

# verus_run <out-dir> <verus> <source> [cov]: --log smt/air into <out-dir>, JSON result in
# <out-dir>.json; with "cov" the sidecar goes to <out-dir>/cov (VERUS_COV_DIR)
verus_run() {
    local out="$1" verus="$2" src="$3" cov="${4:-}"
    mkdir -p "$out"
    local rc=0
    if [ "$cov" = cov ]; then
        mkdir -p "$out/cov"
        VERUS_COV_DIR="$out/cov" "$verus" "$src" --crate-type=lib --log smt --log air \
            --log-dir "$out" --output-json >"$out.json" 2>"$out.err" || rc=$?
    else
        env -u VERUS_COV_DIR "$verus" "$src" --crate-type=lib --log smt --log air \
            --log-dir "$out" --output-json >"$out.json" 2>"$out.err" || rc=$?
    fi
    echo "$rc" >"$out.rc"
}

# verdict <out-dir>: exit code and the verification-results of the JSON output
verdict() {
    python3 - "$1" <<'EOF'
import json, sys
d = sys.argv[1]
rc = open(d + ".rc").read().strip()
try:
    r = json.load(open(d + ".json"))["verification-results"]
    print("rc=%s success=%s verified=%s errors=%s" % (rc, r.get("success"), r.get("verified"), r.get("errors")))
except Exception as e:
    print("rc=%s no-json (%s)" % (rc, type(e).__name__))
EOF
}

echo "== versions"
"$VERUS" --version 2>&1 | head -2
"$VERUS_PATCHED" --version 2>&1 | head -2
"$VERUS_Z3" --version

echo "== 1. reproducer crate: unmodified release, patched without VERUS_COV_DIR, patched with it"
verus_run "$LOGS/unmodified" "$VERUS" crate/src/lib.rs
verus_run "$LOGS/patched-off" "$VERUS_PATCHED" crate/src/lib.rs
verus_run "$LOGS/patched-cov" "$VERUS_PATCHED" crate/src/lib.rs cov
for v in unmodified patched-off patched-cov; do
    printf '%-12s %s\n' "$v" "$(verdict "$LOGS/$v")"
done
if cmp -s "$LOGS/unmodified/root.smt2" "$LOGS/patched-off/root.smt2"; then
    echo "patched-off SMT log identical to the unmodified release's: yes"
else
    echo "patched-off SMT log identical to the unmodified release's: NO"
fi

echo "== 2. failing variant of the crate (requires weakened): verdicts must match"
sed -e 's/n < 1000 \&\& n > 0,/n > 0,/' crate/src/lib.rs >logs/lib_fail.rs
verus_run "$LOGS/fail-unmodified" "$VERUS" logs/lib_fail.rs
verus_run "$LOGS/fail-patched-cov" "$VERUS_PATCHED" logs/lib_fail.rs cov
for v in fail-unmodified fail-patched-cov; do
    printf '%-17s %s\n' "$v" "$(verdict "$LOGS/$v")"
done
grep -h '^error' "$LOGS/fail-unmodified.err" | sort | uniq -c | sed 's/^/  unmodified: /'
grep -h '^error' "$LOGS/fail-patched-cov.err" | sort | uniq -c | sed 's/^/  patched:    /'

echo "== 3. replay of the labeled queries with Z3 (check-sat-assuming, cores, shrinking)"
python3 "$HERE/replay.py" "$LOGS/patched-cov/root.smt2" "$LOGS/unmodified/root.smt2" \
    "$LOGS/patched-cov/cov" "$LOGS/replay" "$VERUS_Z3" | tee "$LOGS/replay.txt"

echo "== 4. attribution statistics"
python3 "$HERE/stats.py" "$LOGS/patched-cov" | tee "$LOGS/stats.txt"

echo "== 5. Verus examples: verdicts and labeled-minus-labels == unlabeled"
EXAMPLES="adts assertions basic_failure bitvector_basic broadcast_proof calc datatypes \
doubly_linked generics integers mergesort overflow power_of_2 quantifiers recursion \
set_from_vec statements syntax traits vectors"
: >"$LOGS/examples.txt"
for ex in $EXAMPLES; do
    src="$VERUS_SRC/examples/$ex.rs"
    verus_run "$LOGS/ex-$ex-u" "$VERUS" "$src"
    verus_run "$LOGS/ex-$ex-p" "$VERUS_PATCHED" "$src" cov
    # structural check per module log; Verus itself orders some declarations
    # nondeterministically (see FINDINGS), so on a mismatch rerun the unmodified Verus
    eq=""
    for f in "$LOGS/ex-$ex-p"/*.smt2; do
        m=$(basename "$f")
        r=$(python3 "$HERE/replay.py" --structural-only "$f" "$LOGS/ex-$ex-u/$m" 2>&1 | head -1)
        tries=0
        while ! echo "$r" | grep -q ': yes' && [ $tries -lt 4 ]; do
            tries=$((tries + 1))
            verus_run "$LOGS/ex-$ex-u$tries" "$VERUS" "$src"
            r=$(python3 "$HERE/replay.py" --structural-only "$f" "$LOGS/ex-$ex-u$tries/$m" 2>&1 | head -1)
        done
        [ $tries -gt 0 ] && r="$r (after $tries reruns of the unmodified Verus)"
        eq="$eq [$m: ${r#labeled-minus-labels == unlabeled: }]"
    done
    printf '%-16s unmodified: %-40s patched+cov: %-40s structural:%s\n' "$ex" \
        "$(verdict "$LOGS/ex-$ex-u")" "$(verdict "$LOGS/ex-$ex-p")" "$eq" | tee -a "$LOGS/examples.txt"
done
python3 "$HERE/stats.py" --examples "$LOGS" $EXAMPLES | tee "$LOGS/examples-stats.txt"

echo "== 6. fallback check: what the unmodified SMT log says about hypotheses"
python3 "$HERE/stats.py" --fallback "$LOGS/unmodified/root.smt2" | tee "$LOGS/fallback.txt"

echo "== 7. evidence/"
cp "$LOGS/patched-cov/cov/elements.jsonl" "$EV/elements.jsonl"
cp "$LOGS/patched-cov/cov/hyps.jsonl" "$EV/hyps.jsonl"
cp "$LOGS/replay/replay.json" "$EV/replay.json"
cp "$LOGS/replay.txt" "$LOGS/stats.txt" "$LOGS/examples.txt" "$LOGS/examples-stats.txt" \
    "$LOGS/fallback.txt" "$EV/"
# the labeled AIR of one function and its labeled SMT query (excerpts)
awk '/^;; Function-Def lib::early/,/^$/' "$LOGS/patched-cov/root.air" >"$EV/early.labeled.air"
awk '/^;; Function-Def lib::early/,/^\(pop\)/' "$LOGS/patched-cov/root.smt2" >"$EV/early.labeled.smt2"
awk '/^;; Function-Def lib::early/,/^\(pop\)/' "$LOGS/unmodified/root.smt2" >"$EV/early.unlabeled.smt2"
{
    for v in unmodified patched-off patched-cov fail-unmodified fail-patched-cov; do
        printf '%-17s %s\n' "$v" "$(verdict "$LOGS/$v")"
    done
} >"$EV/verdicts.txt"
du -sh "$EV"
echo "done"
