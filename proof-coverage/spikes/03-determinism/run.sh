#!/usr/bin/env bash
# Spike 3 reproducer: determinism of rlimit-count, unsat cores and
# check-sat-assuming (OQ-8, OQ-13, OQ-18). Regenerates logs/ (bulky, git-ignored)
# and evidence/*.txt (small, quoted by FINDINGS.md). Takes about 3-5 minutes.
. "$(dirname "$0")/../env.sh"
set -euo pipefail
cd "$(dirname "$0")"
HERE=$(pwd)
mkdir -p logs evidence
rm -rf logs/* evidence/*

machine() {
  echo "date: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
  echo "host: $(uname -srm)"
  if command -v sw_vers >/dev/null; then echo "os: $(sw_vers -productName) $(sw_vers -productVersion)"; fi
  echo "cpu: $(sysctl -n machdep.cpu.brand_string 2>/dev/null || grep -m1 'model name' /proc/cpuinfo || true)"
  echo "cores: $(getconf _NPROCESSORS_ONLN)"
  echo "load: $(uptime | sed 's/.*load average[s]*: //')"
  echo "verus: $("$VERUS" --version 2>&1 | grep Version | sed 's/ *Version: //')"
  echo "z3: $("$VERUS_Z3" --version)"
  echo "z3 sha256: $(shasum -a 256 "$VERUS_Z3" | cut -d' ' -f1)"
}
machine > evidence/machine.txt

echo "== 1. capture queries with Verus (--log smt) =="
for c in quant slow unknown; do
  ( cd "crates/$c" && rm -rf logs && \
    "$VERUS" lib.rs --crate-type=lib --log smt --log-dir logs --output-json --time \
      > "$HERE/logs/$c.json" 2> "$HERE/logs/$c.stderr" ) || echo "   ($c: Verus reported errors; expected for 'unknown' only)"
done
# the transcript (bytes sent and responses received) of quant's Verus session
( cd crates/quant && rm -rf "$HERE/logs/transcript" && \
  "$VERUS" lib.rs --crate-type=lib --log smt --log smt-transcript --log-dir "$HERE/logs/transcript" \
    --output-json --time > "$HERE/logs/quant_transcript.json" 2>/dev/null )

echo "== 2. replay Verus's log in a standalone Z3 and compare with its session =="
python3 replay_log.py "$VERUS_Z3" logs/transcript/root.smt2 > logs/replay_quant.json
{
  echo "# replay of crates/quant root.smt2 (Verus --log smt) in one standalone Z3 process,"
  echo "# compared read by read with the responses in Verus's own --log smt-transcript"
  python3 replay_log.py --compare logs/replay_quant.json logs/transcript/root.smt_transcript
  echo
  echo "# per function: Verus JSON rlimit (run phase) vs replayed run-phase deltas"
  python3 - <<'PY'
import json, collections
v = json.load(open("logs/quant_transcript.json")); r = json.load(open("logs/replay_quant.json"))
agg = collections.defaultdict(int)
for b in r["blocks"]:
    agg[b["function"]] += b["rlimit_run"]
fs = sorted((f for m in v["times-ms"]["smt"]["smt-run-module-times"] for f in m["function-breakdown"]),
            key=lambda f: f["function"])  # Verus's JSON order varies between runs
if True:
    for f in fs:
        fn = f["function"]; rep = agg.get(fn)
        note = "" if f["rlimit"] == rep else "  (differs: spun-off queries in other files, or blocks without a Function-Def comment)"
        print("%-28s verus=%-8s replay=%-8s%s" % (fn, f["rlimit"], rep, note))
PY
} > evidence/replay.txt

echo "== 3. Verus runs: --num-threads, spinoff-all, --smt-option seeds (OQ-13) =="
python3 crates/multi/gen.py
( cd crates/multi
  "$VERUS" lib.rs --crate-type=lib --output-json --time --num-threads 14 2>/dev/null > "$HERE/logs/multi_t14.json"
  "$VERUS" lib.rs --crate-type=lib --output-json --time --num-threads 14 2>/dev/null > "$HERE/logs/multi_t14b.json"
  "$VERUS" lib.rs --crate-type=lib --output-json --time --num-threads 3 2>/dev/null > "$HERE/logs/multi_t3.json"
  "$VERUS" lib.rs --crate-type=lib --output-json --time --num-threads 1 2>/dev/null > "$HERE/logs/multi_t1.json"
  "$VERUS" lib.rs --crate-type=lib --output-json --time -V spinoff-all 2>/dev/null > "$HERE/logs/multi_spinoff.json"
  rm -rf "$HERE/logs/seedlog"
  "$VERUS" lib.rs --crate-type=lib --output-json --time --smt-option smt.random_seed=4294967296 \
    --smt-option sat.random_seed=7 --log smt --log-dir "$HERE/logs/seedlog" 2>/dev/null > "$HERE/logs/multi_seedopt.json"
  "$VERUS" lib.rs --crate-type=lib --output-json --time --smt-option smt.random_seed=7 2>/dev/null > "$HERE/logs/multi_seed7.json"
)
{
  echo "# crates/multi (3 modules = 3 buckets): per-function rlimit from Verus --output-json --time"
  python3 compare_verus_json.py t14=logs/multi_t14.json t14_again=logs/multi_t14b.json t3=logs/multi_t3.json \
    t1=logs/multi_t1.json spinoff_all=logs/multi_spinoff.json seed2p32=logs/multi_seedopt.json seed7=logs/multi_seed7.json
  echo
  echo "# how Verus forwards --smt-option smt.random_seed=4294967296 --smt-option sat.random_seed=7 (log lines, count)"
  grep -h 'random_seed' logs/seedlog/*.smt2 | sort | uniq -c
} > evidence/verus_runs.txt

echo "== 4. Z3 seed parameters (OQ-18) =="
./seed_params.sh "$VERUS_Z3" > evidence/seed_params.txt

echo "== 5. labeled queries (text rewriting) =="
Q=logs/queries; mkdir -p $Q
{
  python3 label_query.py crates/quant/logs/root.smt2 lib::lemma_sorted_count 1 lib:: $Q/sorted_count.smt2 $Q/sorted_count.labels.json
  python3 label_query.py crates/quant/logs/root.smt2 lib::binary_search 2 lib:: $Q/binary_search.smt2 $Q/binary_search.labels.json
  python3 label_query.py crates/quant/logs/root.smt2 lib::insert_sorted 1 lib:: $Q/insert_sorted.smt2 $Q/insert_sorted.labels.json
  python3 label_query.py crates/quant/logs/root.smt2 lib::sum_vec 2 lib:: $Q/sum_vec.smt2 $Q/sum_vec.labels.json
  python3 label_query.py crates/quant/logs/root.smt2 lib::redundant 1 lib:: $Q/redundant.smt2 $Q/redundant.labels.json
  python3 label_query.py crates/slow/logs/root.smt2 lib::chain 1 lib:: $Q/chain.smt2 $Q/chain.labels.json
  python3 label_query.py crates/slow/logs/root.smt2 lib::php11 1 lib:: $Q/php11.smt2 $Q/php11.labels.json
} | tee evidence/labels.txt

echo "== 6. check-sequence experiments =="
python3 experiments.py "$VERUS_Z3" $Q seq repeat hazard seeds seedbits seedparam threads limit unknown scope > logs/experiments.out
echo "load after: $(uptime | sed 's/.*load average[s]*: //')" >> evidence/machine.txt
echo "done; evidence in $HERE/evidence"
