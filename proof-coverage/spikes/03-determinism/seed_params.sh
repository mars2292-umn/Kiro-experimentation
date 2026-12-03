#!/usr/bin/env bash
# Spike 3: how Z3 4.16.0 declares and parses its seed parameters.
# Usage: seed_params.sh <z3>   (prints to stdout)
set -euo pipefail
Z3="$1"
echo "## z3 -pd: seed and thread parameters per module"
"$Z3" -pd 2>&1 | awk '/^\[module\]/{m=$2} /random_seed|seed \(|threads \(/{print m" "$0}' | sed 's/  */ /g'
echo
echo "## (set-option :<opt> <v>) then (get-option :<opt>) via z3 -smt2 -in"
for opt in smt.random_seed sat.random_seed random-seed; do
  for v in 0 2147483647 2147483648 4294967295 4294967296 4294967297 18446744073709551615 18446744073709551616 -1 +5 7.0 4294967296.0; do
    out=$(printf '(set-option :%s %s)\n(get-option :%s)\n' "$opt" "$v" "$opt" | { "$Z3" -smt2 -in 2>&1 || true; } | tr '\n' ' ')
    echo "$opt=$v -> $out"
  done
done
echo
echo "## :random-seed does not set smt.random_seed / sat.random_seed"
printf '(set-option :random-seed 5)\n(get-option :smt.random_seed)\n(get-option :sat.random_seed)\n(get-option :random-seed)\n' | { "$Z3" -smt2 -in || true; } | tr '\n' ' '; echo
echo
echo "## command-line form: z3 smt.random_seed=<v> sat.random_seed=<v> file"
f=$(mktemp); printf '(get-option :smt.random_seed)(get-option :sat.random_seed)\n' > "$f"
for v in 4294967295 4294967296 -1; do echo "cli $v -> $({ "$Z3" smt.random_seed=$v sat.random_seed=$v "$f" 2>&1 || true; } | tr '\n' ' ')"; done
rm -f "$f"
