#!/usr/bin/env bash
# Spike 6: Prelude boundary and precondition-only queries (OQ-3, OQ-14).
# Regenerates logs/ (bulky, git-ignored) and evidence/ (small, quoted by FINDINGS.md).
# Takes about two to three minutes; most of it is the MBQI variants (20 s cap each).
set -euo pipefail
. "$(dirname "$0")/../env.sh"
cd "$(dirname "$0")"

rm -rf logs
mkdir -p evidence

# 1. Verus run with SMT and AIR logs.  Verus empties --log-dir, so its JSON goes
#    to a temporary file first.
tmp_json=$(mktemp)
"$VERUS" crate/lib.rs --crate-type=lib --log smt --log air --log-dir logs \
  --output-json --num-threads 1 > "$tmp_json"
mv "$tmp_json" logs/verus.json
python3 - <<'EOF' > evidence/verus_result.json
import json
d = json.load(open("logs/verus.json"))
print(json.dumps(d["verification-results"], indent=1, sort_keys=True))
EOF

# 2. Section structure of the logs (the markers the classifier uses).
for m in root m2 m3; do
  grep -n '^;; ' "logs/$m.smt2" | grep -v '\.rs:[0-9]' \
    | sed -E 's/^([0-9]+):;; (Function-[A-Za-z]+|Broadcast|Spec-Termination) .*/\1:;; \2 <fn>/' \
    | awk -F: '{print $2}' | sort | uniq -c | sort -rn > "evidence/sections_$m.txt"
done

# 3. Excerpts: one SMT query (type constraint printed like a requires), the
#    same function's req% definition, one AIR query, the module-level broadcast use.
{
  echo ';; logs/root.smt2, Function-Specs and Function-Def of lib::contra_nat'
  awk '/^;; Function-Specs lib::contra_nat$/,/^$/' logs/root.smt2
  awk '/^;; Function-Def lib::contra_nat$/,/^\(pop\)/' logs/root.smt2
} > evidence/smt_contra_nat.txt
{
  echo ';; logs/root.air, Function-Def of lib::contra_arith and the main query of lib::sat_fn (head)'
  awk '/^;; Function-Def lib::contra_arith$/,/^$/' logs/root.air
  awk '/^;; Function-Def lib::sat_fn$/{n++} n==2 && c++<40' logs/root.air
} > evidence/air_excerpts.txt
{
  echo ';; logs/m2.smt2: module-level `broadcast use group_sum` (Fuel section)'
  grep -n -B1 -A3 'fuel_bool_default fuel%lib!group_sum' logs/m2.smt2
  echo ';; logs/root.smt2: body-level `broadcast use group_sum` in lib::contra_broadcast (AIR)'
  awk '/^;; Function-Def lib::contra_broadcast$/,/^$/' logs/root.air
} > evidence/broadcast_use.txt

# 4. Classify every assertion of every body query.
python3 scripts/classify.py lib evidence/families.tsv evidence/queries.tsv \
  logs/root.smt2 logs/m2.smt2 logs/m3.smt2

# 5. Precondition_Check variants V1..V6, V4m, V5m and unsat cores.
python3 scripts/precond.py "$VERUS_Z3" logs/precond evidence/precondition_results.tsv \
  evidence/precondition_cores.tsv logs/root.smt2 logs/m2.smt2 logs/m3.smt2

# 6. Hand-built minimal queries.
: > evidence/handbuilt_results.txt
for f in queries/*.smt2; do
  echo "$f: $("$VERUS_Z3" -smt2 "$f" | tr '\n' ' ')" >> evidence/handbuilt_results.txt
done
cat evidence/handbuilt_results.txt
column -t -s$'\t' evidence/precondition_results.tsv
echo "evidence: $(du -sk evidence | cut -f1) KB"
