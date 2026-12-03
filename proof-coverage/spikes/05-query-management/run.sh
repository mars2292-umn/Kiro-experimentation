#!/usr/bin/env bash
# Spike 5 (OQ-12): Verus query management. Regenerates evidence/ from src/qm.rs.
# Bulky output (variants, Verus logs) goes to logs/, which is not committed.
set -euo pipefail
. "$(dirname "$0")/../env.sh"

HERE=$(cd "$(dirname "$0")" && pwd)
LOGS=$HERE/logs
EV=$HERE/evidence
A=(python3 "$HERE/scripts/analyze.py")
rm -rf "$LOGS"
mkdir -p "$LOGS" "$EV"

# variant NAME TAG...: logs/NAME/qm.rs with the lines of the given tags switched on
variant() {
  local name=$1; shift
  mkdir -p "$LOGS/$name"
  python3 "$HERE/scripts/variant.py" "$HERE/src/qm.rs" "$LOGS/$name/qm.rs" "$@"
}
# verus_in NAME ARGS...: run Verus on logs/NAME/qm.rs from inside logs/NAME; prints the exit code
verus_in() {
  local name=$1; shift
  local rc=0
  (cd "$LOGS/$name" && "$VERUS" qm.rs --crate-type=lib "$@" > out.json 2> err.txt) || rc=$?
  echo "$rc"
}
# section headers, without the generic batches every bucket has
decls() { "${A[@]}" sections "$1" | grep -vE '^(Prelude|AIR prelude|Fuel|Trait-|Associated-|Datatypes|Trait-Impl-Axiom)'; }
# the (push)...(pop) block that follows the span comment $2 in log $1
block() { awk -v s=";; $2" 'index($0, s) == 1 {on=1} on {print} on && /^\(pop\)/ {exit}' "$1"; }

echo "Verus: $("$VERUS" --version 2>&1 | grep Version | tr -d ' ')" > "$EV/versions.txt"
echo "Z3: $("$VERUS_Z3" --version)" >> "$EV/versions.txt"

###############################################################################
echo "E1 pruning"
variant direct
variant group group
variant group_quad group quad
variant group_quad_spin group quad spin
{
  echo "# E1: declarations in the logs of the m1 bucket(s), per variant"
  echo "# direct: m1 has 'broadcast use {lemma_triple_gt, lemma_quad_gt};'"
  echo "# group:  m1 has 'broadcast use group_lemmas;' (the same two lemmas in a broadcast group)"
  echo "# +quad:  m1 also has mentions_quad (the only m1 function that mentions quad)"
  echo "# +spin:  m1::plain also has #[verifier::spinoff_prover]"
  for v in direct group group_quad group_quad_spin; do
    rc=$(verus_in $v --log smt --log-dir L --output-json)
    for f in "$LOGS/$v"/L/m1*.smt2; do
      echo; echo "== $v (verus exit $rc): $(basename "$f")"
      decls "$f"
    done
  done
  echo; echo "== group_quad: m2 bucket (calls m1::plain only)"
  decls "$LOGS/group_quad/L/m2.smt2"
  echo; echo "== occurrences of names from module lemmas in each bucket log (group_quad)"
  for f in "$LOGS/group_quad"/L/{lemmas,m1,m2,m3,m4}.smt2; do
    printf '%-12s' "$(basename "$f")"
    for w in lonely lemma_lonely triple lemma_triple_gt quad lemma_quad_gt; do
      printf ' %s=%s' $w "$(grep -c "qm!lemmas\.$w\." "$f" || true)"
    done
    echo
  done
} > "$EV/e1_pruning.txt"
block "$LOGS/group_quad_spin/L/m1__plain.smt2" "qm.rs:" > "$EV/e1_plain_query_block.smt2"

###############################################################################
echo "E2 query splitting and Z3 processes"
{
  echo "# E2: every (check-sat) in every log of the group_quad run"
  echo "# columns: log file, check-sat index in that file, section, span comment, labels declared for it"
  "${A[@]}" queries "$LOGS/group_quad"/L/*.smt2
  echo
  echo "# Z3 launches, counted by a wrapper (scripts/z3wrap.sh) given as VERUS_Z3_PATH"
  for cfg in "t1:--num-threads 1" "t8:--num-threads 8" "t1_spinoff_all:--num-threads 1 -V spinoff-all"; do
    name=${cfg%%:*}; read -r -a args <<< "${cfg#*:}"
    : > "$LOGS/z3_$name.txt"
    rc=0
    (cd "$LOGS/group_quad" && VERUS_Z3_PATH="$HERE/scripts/z3wrap.sh" Z3WRAP_REAL="$VERUS_Z3" \
      Z3WRAP_LOG="$LOGS/z3_$name.txt" "$VERUS" qm.rs --crate-type=lib "${args[@]}" > /dev/null 2>&1) || rc=$?
    echo "$name (verus exit $rc): $(wc -l < "$LOGS/z3_$name.txt" | tr -d ' ') Z3 processes; args: $(cut -d' ' -f4- "$LOGS/z3_$name.txt" | sort -u | tr '\n' ' ')"
  done
} > "$EV/e2_queries.txt"
block "$LOGS/group_quad/L/m3.smt2" "qm.rs:106:" > "$EV/e2_m3_body_query_block.smt2"
block "$LOGS/group_quad/L/m3.smt2" "qm.rs:124:" > "$EV/e2_m3_loop_query_block.smt2"
cp "$LOGS/group_quad/L/m3qm!m3.split_queries._04.smt2" "$EV/e2_m3_bitvector_usize64_query.smt2"
awk '/^\(push\)/ {on=1} on' "$LOGS/group_quad/L/m3qm!m3.split_queries._01.smt2" > "$EV/e2_m3_nonlinear_query_block.smt2"

###############################################################################
echo "E3 shared session vs -V spinoff-all"
variant spinall group quad
rc=$(verus_in spinall --log smt --log-dir L --output-json -V spinoff-all)
mkdir -p "$LOGS/extract"
for m in lemmas m1 m2 m3 m4; do "${A[@]}" extract "$LOGS/group_quad/L/$m.smt2" "$LOGS/extract"; done
{
  echo "# E3: queries extracted from the shared-session logs (every top-level command before the"
  echo "# query's (push), then the block) against the files Verus writes with -V spinoff-all"
  echo "# (verus exit $rc). Comparison after removing comments, (push) and (pop)."
  for pair in "lemmas.q01 lemmasqm!lemmas.lemma_triple_gt._01" "lemmas.q02 lemmasqm!lemmas.lemma_quad_gt._01" \
              "lemmas.q03 lemmasqm!lemmas.lemma_lonely._01" "m1.q01 m1qm!m1.uses_triple._01" \
              "m1.q02 m1qm!m1.mentions_quad._01" "m1.q03 m1qm!m1.plain._01" "m2.q01 m2qm!m2.calls_plain._01" \
              "m3.q01 m3qm!m3.sum_to._01" "m3.q02 m3qm!m3.split_queries._05" "m3.q03 m3qm!m3.split_queries._06" \
              "m4.q01 m4qm!m4.ok._01"; do
    read -r q s <<< "$pair"
    "${A[@]}" normalize "$LOGS/extract/$q.smt2" | grep -vE '^\((push|pop)\)$' > "$LOGS/extract/$q.norm"
    "${A[@]}" normalize "$LOGS/spinall/L/$s.smt2" | grep -vE '^\((push|pop)\)$' > "$LOGS/extract/$q.spin.norm"
    if cmp -s "$LOGS/extract/$q.norm" "$LOGS/extract/$q.spin.norm"; then
      echo "identical  $q  $s  ($(wc -l < "$LOGS/extract/$q.norm" | tr -d ' ') commands)"
    else
      echo "DIFFERENT  $q  $s"; diff "$LOGS/extract/$q.norm" "$LOGS/extract/$q.spin.norm" | head -5
    fi
  done
  echo
  echo "# rlimit-count deltas (init, run) per query: the shared-session log replayed as one Z3"
  echo "# process, against each query replayed alone in a fresh Z3 process"
  for m in m1 m3; do "${A[@]}" rlimit "$LOGS/group_quad/L/$m.smt2" "$VERUS_Z3"; done
  verus_in group_quad --log smt-transcript --log-dir T > /dev/null
  echo "# rlimit-count values Verus itself read in that run (--log smt-transcript), for comparison:"
  for m in m1 m3; do
    echo "$m.smt_transcript: $(grep -o ':rlimit-count *[0-9]*' "$LOGS/group_quad/T/$m.smt_transcript" | awk '{print $2}' | tr '\n' ' ')"
  done
  for m in m1 m3; do
    echo "$m.smt2 replayed:   $("$VERUS_Z3" -smt2 "$LOGS/group_quad/L/$m.smt2" | grep -o ':rlimit-count *[0-9]*' | awk '{print $2}' | tr '\n' ' ')"
  done
  for s in m1qm!m1.uses_triple._01 m1qm!m1.mentions_quad._01 m1qm!m1.plain._01 \
           m3qm!m3.sum_to._01 m3qm!m3.split_queries._05 m3qm!m3.split_queries._06; do
    "${A[@]}" rlimit "$LOGS/spinall/L/$s.smt2" "$VERUS_Z3"
  done
} > "$EV/e3_extraction.txt"

###############################################################################
echo "E4 thread count, repeated runs, --verify-function"
variant threads group quad
for cfg in "L1:--num-threads 1" "L8:--num-threads 8" "L8b:--num-threads 8"; do
  name=${cfg%%:*}; read -r -a args <<< "${cfg#*:}"
  verus_in threads "${args[@]}" --log smt --log air --log-dir "$name" > /dev/null
done
variant vf group quad
rc=$(verus_in vf --verify-only-module m1 --verify-function plain --log smt --log-dir L)
mkdir -p "$LOGS/vf/ex"
"${A[@]}" extract "$LOGS/vf/L/m1.smt2" "$LOGS/vf/ex"
{
  echo "# E4: SMT and AIR logs with --num-threads 1 vs 8, and two runs with 8"
  if diff -r "$LOGS/threads/L1" "$LOGS/threads/L8" > /dev/null; then echo "L1 vs L8: identical ($(ls "$LOGS/threads/L1" | wc -l | tr -d ' ') files)"; else echo "L1 vs L8: DIFFERENT"; fi
  if diff -r "$LOGS/threads/L8" "$LOGS/threads/L8b" > /dev/null; then echo "L8 vs L8b: identical"; else echo "L8 vs L8b: DIFFERENT"; fi
  echo
  echo "# --verify-only-module m1 --verify-function plain (verus exit $rc):"
  "${A[@]}" queries "$LOGS/vf/L/"*.smt2
  "${A[@]}" normalize "$LOGS/vf/ex/m1.q01.smt2" > "$LOGS/vf/a.norm"
  "${A[@]}" normalize "$LOGS/extract/m1.q03.smt2" > "$LOGS/vf/b.norm"
  if cmp -s "$LOGS/vf/a.norm" "$LOGS/vf/b.norm"; then echo "plain's query is identical to plain's query in the full run"; else echo "plain's query DIFFERS from the full run"; fi
} > "$EV/e4_threads_and_filters.txt"

###############################################################################
echo "E5 retries"
variant fail group fail
variant rlimit group rlimit
variant recommends group recommends
{
  echo "# E5: re-checks. m4::three_failures has three failing asserts; m4::expandable one failing conjunction."
  for me in 0 1 2 10; do
    rc=$(verus_in fail --multiple-errors $me --log smt --log-dir "L$me")
    echo; echo "== --multiple-errors $me (verus exit $rc): $(grep -c '^error: assertion failed' "$LOGS/fail/err.txt" || true) assertion errors reported (three_failures + expandable)"
    "${A[@]}" queries "$LOGS/fail/L$me/m4.smt2"
  done
  rc=$(verus_in fail --expand-errors --log smt --log-dir LX)
  echo; echo "== --expand-errors (verus exit $rc)"
  "${A[@]}" queries "$LOGS/fail/LX/m4.smt2"
  rc=$(verus_in rlimit --log smt --log-dir L)
  echo; echo "== #[verifier::rlimit(0.0001)] on m4::starved (verus exit $rc)"
  "${A[@]}" queries "$LOGS/rlimit/L/"m4*.smt2
  grep '^error' "$LOGS/rlimit/err.txt" || true
  rc=$(verus_in rlimit --profile --log smt --log-dir LP)
  echo; echo "== the same with --profile (verus exit $rc)"
  "${A[@]}" queries "$LOGS/rlimit/LP/"m4*.smt2
  grep -E '^(error|thread|assertion)' "$LOGS/rlimit/err.txt" || true
  rc=$(verus_in recommends --log smt --log-dir L --output-json)
  echo; echo "== spec(checked) fn in a verifying run (verus exit $rc)"
  "${A[@]}" queries "$LOGS/recommends/L/m4.smt2"
} > "$EV/e5_retries.txt"

###############################################################################
echo "E6 duplicate options"
variant dup
{
  echo "# E6: Verus's reaction to an option given twice (with --no-verify)"
  for a in "--num-threads 1 --num-threads 2" "--multiple-errors 0 --multiple-errors 2" \
           "--output-json --output-json" "--log-dir a --log-dir b" "--rlimit 5 --rlimit 6" \
           "--no-auto-recommends-check --no-auto-recommends-check" \
           "-V spinoff-all -V spinoff-all" "--log smt --log smt" \
           "--smt-option smt.random_seed=1 --smt-option smt.random_seed=2"; do
    read -r -a args <<< "$a"
    rc=$(verus_in dup "${args[@]}" --no-verify)
    echo "$a => exit $rc $(head -1 "$LOGS/dup/err.txt")"
  done
} > "$EV/e6_duplicate_options.txt"

###############################################################################
echo "E7 cost of -V spinoff-all and --num-threads 1 (Verus examples, median of 5)"
mkdir -p "$LOGS/bench"
for f in syntax.rs power_of_2.rs doubly_linked.rs; do cp "$VERUS_SRC/examples/$f" "$LOGS/bench/"; done
{
  echo "# E7: wall-clock medians of 5 runs on this machine (timings vary; ratios are the point)"
  for f in syntax.rs power_of_2.rs doubly_linked.rs; do
    (cd "$LOGS/bench" && python3 "$HERE/scripts/timeit.py" "$f")
  done
} > "$EV/e7_cost.txt"

echo "done; evidence in $EV"
