#!/usr/bin/env bash
# Spike 2 reproducer: per-check resource accounting and limits (OQ-7, D-13, D-25).
# Regenerates everything FINDINGS.md cites. Bulky output goes to logs/
# (git-ignored); the small files FINDINGS.md quotes go to evidence/.
set -euo pipefail
. "$(dirname "$0")/../env.sh"

HERE="$(cd "$(dirname "$0")" && pwd)"
LOGS="$HERE/logs"
EVID="$HERE/evidence"
S="$HERE/scripts"
mkdir -p "$LOGS" "$EVID"
rm -rf "$LOGS/verus" "$LOGS/tight" "$LOGS/measure"
mkdir -p "$LOGS/verus"

# Verus examples (read only, from the pinned source checkout) used as extra
# medium-sized inputs next to the spike's own crates.
EXAMPLES="mergesort doubly_linked bitmap imo_1988_6 multiset power_of_2 vectors set_from_vec recursion"

log_crate() {   # <crate-name> <source.rs>
    "$VERUS" "$2" --crate-type=lib --crate-name "$1" --log smt --log smt-transcript \
        --log-dir "$LOGS/verus/$1" --output-json --time > "$LOGS/verus/$1.json" 2> "$LOGS/verus/$1.err"
    python3 -c "import json,sys; r=json.load(open(sys.argv[1]))['verification-results']; \
assert r['success'], r; print('%-14s verified=%d' % (sys.argv[2], r['verified']))" "$LOGS/verus/$1.json" "$1"
}

echo "== 1. Verus runs with --log smt --log smt-transcript"
for c in basic seqs maps; do log_crate "$c" "$HERE/crates/$c/lib.rs"; done
for e in $EXAMPLES; do log_crate "$e" "$VERUS_SRC/examples/$e.rs"; done

echo "== 2. How Verus sets :rlimit in the log (default, --rlimit, #[verifier::rlimit])"
limits_run() {  # <name> [extra verus args...]
    local name="$1"; shift
    echo "$*" > "$LOGS/verus/$name.args"
    "$VERUS" "$HERE/crates/limits/lib.rs" --crate-type=lib --crate-name limits "$@" \
        --log smt --log smt-transcript --log-dir "$LOGS/verus/$name" --output-json \
        > "$LOGS/verus/$name.json" 2> "$LOGS/verus/$name.err" || true
    python3 -c "import json,sys; r=json.load(open(sys.argv[1]))['verification-results']; \
print('%-14s success=%s verified=%d errors=%d' % (sys.argv[2], r['success'], r['verified'], r['errors']))" \
        "$LOGS/verus/$name.json" "$name"
}
limits_run limits
limits_run limits_r5 --rlimit 5
limits_run limits_inf --rlimit infinity
python3 "$S/limits_in_log.py" "$LOGS/verus" > "$EVID/limits_in_log.txt"
cat "$EVID/limits_in_log.txt"

echo "== 3. Z3 rlimit semantics"
python3 "$S/semantics.py" "$VERUS_Z3" "$LOGS/verus/seqs/root.smt2" seqs | tee "$EVID/semantics.txt"

echo "== 4. Labeled vs unlabeled cost, and the per-obligation pipeline at ceil(3 x baseline)"
ARGS=""
for c in basic seqs maps $EXAMPLES; do ARGS="$ARGS $c=$LOGS/verus/$c"; done
python3 "$S/measure.py" "$VERUS_Z3" "$LOGS/measure" $ARGS

echo "== 5. Tight per-function limits via #[verifier::rlimit(...)]"
TARGS="basic=$HERE/crates/basic/lib.rs seqs=$HERE/crates/seqs/lib.rs maps=$HERE/crates/maps/lib.rs"
for e in $EXAMPLES; do TARGS="$TARGS $e=$VERUS_SRC/examples/$e.rs"; done
python3 "$S/tight.py" "$VERUS" "$VERUS_Z3" "$LOGS/measure/queries.csv" "$LOGS/tight" $TARGS \
    > "$EVID/tight.txt"
cat "$EVID/tight.txt"

echo "== 6. Summary"
python3 "$S/summarize.py" "$LOGS/measure" "$EVID" | tee "$EVID/summary.txt"
python3 "$S/sample_query.py" "$LOGS/verus/basic/root.smt2" basic basic::add2 > "$EVID/sample_query_add2.smt2"
echo "done"
