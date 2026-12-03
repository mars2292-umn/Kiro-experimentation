#!/usr/bin/env bash
# Spike 7: regenerate the evidence for FINDINGS.md.
# Bulky output goes to logs/ (git-ignored); the small files FINDINGS.md quotes go
# to evidence/. The parser prototype is built outside the repository
# (S7_BUILD_DIR, S7_TARGET_DIR) with the workspace toolchain.
set -euo pipefail
. "$(dirname "$0")/../env.sh"

HERE="$(cd "$(dirname "$0")" && pwd)"
LOGS="$HERE/logs"
EV="$HERE/evidence"
REPRO="$HERE/repro"
S7_BUILD_DIR="${S7_BUILD_DIR:-${TMPDIR:-/tmp}/s7-parse-build}"
S7_TARGET_DIR="${S7_TARGET_DIR:-${TMPDIR:-/tmp}/s7-parse-target}"
TO() { perl -e 'alarm shift; exec @ARGV' "$@"; }
# run Verus; never let a non-zero exit stop the script (the exit code is evidence)
verus() { set +e; TO 600 "$VERUS" "$@"; local rc=$?; set -e; return $rc; }

rm -rf "$LOGS" "$EV"
mkdir -p "$LOGS" "$EV"

echo "== versions"
{
    echo '$ verus --version --output-json'
    "$VERUS" --version --output-json
    echo '$ z3 --version'
    "$VERUS_Z3" --version
    echo '$ echo "(get-info :version)" | z3 -in'
    echo '(get-info :version)' | "$VERUS_Z3" -in
    echo "\$ grep Z3_VERSION \$VERUS_SRC/source/cargo-verus-toolchains/src/external_deps.rs"
    grep -n 'Z3_VERSION' "$VERUS_SRC/source/cargo-verus-toolchains/src/external_deps.rs"
} > "$EV/versions.txt" 2>&1

echo "== main run (with dep-info and smt log)"
cd "$REPRO"
mkdir -p "$LOGS/depinfo"   # rustc does not create the --out-dir for dep-info
rc=0; verus src/lib.rs --crate-type=lib --output-json --emit=dep-info --out-dir "$LOGS/depinfo" \
    --log smt --log-dir "$LOGS/full" > "$LOGS/full.json" 2> "$LOGS/full.err" || rc=$?
rc2=0; verus src/lib.rs --crate-type=lib --output-json --log smt --log-dir "$LOGS/full_nodep" \
    > "$LOGS/full_nodep.json" 2> "$LOGS/full_nodep.err" || rc2=$?
{
    echo "\$ verus src/lib.rs --crate-type=lib --output-json --emit=dep-info --out-dir logs/depinfo --log smt --log-dir logs/full"
    echo "exit=$rc"
    python3 -c "import json;print(json.load(open('$LOGS/full.json'))['verification-results'])"
    echo "\$ cat logs/depinfo/lib.d"
    cat "$LOGS/depinfo/lib.d"
    echo "\$ same run without --emit=dep-info (exit=$rc2); diff of the smt logs:"
    if diff -r "$LOGS/full" "$LOGS/full_nodep" > /dev/null; then echo "identical"; else echo "DIFFERENT"; fi
    echo "\$ grep -h '^;; Function-Def' logs/full/*.smt2 | sort -u"
    grep -h '^;; Function-Def' "$LOGS"/full/*.smt2 | sort -u
    echo "\$ func-details keys of the crate (--output-json)"
    python3 -c "import json;d=json.load(open('$LOGS/full.json'))['func-details'];ks=sorted(d);print(len(ks),'entries,',sum(k.startswith('lib::') for k in ks),'of this crate; first others:',[k for k in ks if not k.startswith('lib::')][:4])"
} > "$EV/main_run.txt" 2>&1

echo "== --no-cheating"
rc=0; verus src/lib.rs --crate-type=lib --no-cheating --no-verify > /dev/null 2> "$LOGS/nocheat1.err" || rc=$?
rc2=0; verus src/lib.rs --crate-type=lib --no-cheating --no-verify --cfg s7_hide_undeclared > /dev/null 2> "$LOGS/nocheat2.err" || rc2=$?
rc3=0; verus src/lib.rs --crate-type=lib --no-cheating --cfg s7_hide_undeclared > /dev/null 2> "$LOGS/nocheat3.err" || rc3=$?
{
    echo "\$ verus src/lib.rs --crate-type=lib --no-cheating --no-verify            (exit=$rc)"
    grep -E '^error' -A1 "$LOGS/nocheat1.err" | grep -v '^--$' | paste - - | sed 's/  */ /g'
    echo "\$ verus src/lib.rs --crate-type=lib --no-cheating --no-verify --cfg s7_hide_undeclared   (exit=$rc2)"
    grep -E '^error' -A1 "$LOGS/nocheat2.err" | grep -v '^--$' | paste - - | sed 's/  */ /g'
    echo "\$ the same without --no-verify (exit=$rc3): same error lines? "
    if diff <(grep -E '^error|-->' "$LOGS/nocheat2.err") <(grep -E '^error|-->' "$LOGS/nocheat3.err") > /dev/null; then echo yes; else echo no; fi
} > "$EV/no_cheating.txt" 2>&1

echo "== exclusion arguments"
run_ex() {
    local name="$1"; shift
    local rc=0
    verus src/lib.rs --crate-type=lib --output-json --log smt --log-dir "$LOGS/ex_$name" "$@" \
        > "$LOGS/ex_$name.json" 2> "$LOGS/ex_$name.err" || rc=$?
    echo "\$ verus src/lib.rs --crate-type=lib --output-json --log smt $*   (exit=$rc)"
    python3 -c "import json;print('  verification-results:',json.load(open('$LOGS/ex_$name.json'))['verification-results'])" || true
    grep '^note: verifying' "$LOGS/ex_$name.err" | sed 's/^/  /' || true
    grep -A5 '^error: more than one' "$LOGS/ex_$name.err" | sed 's/^/  /' || true
    echo "  Function-Def: $(grep -h '^;; Function-Def' "$LOGS"/ex_"$name"/*.smt2 2>/dev/null | sed 's/;; Function-Def lib:://' | sort -u | tr '\n' ' ')"
}
{
    run_ex vroot --verify-root
    run_ex vmod_dir --verify-module dir
    run_ex vonly_dir --verify-only-module dir
    run_ex vfun --verify-root --verify-function loop_assume
    run_ex vfun_star --verify-root --verify-function '*assume*'
    run_ex vfun_sub --verify-only-module modfile --verify-function size
    run_ex noverify --no-verify
} > "$EV/exclusion_runs.txt" 2>&1

echo "== negative cases"
cd "$HERE/neg"
{
    for f in n*.rs; do
        rc=0; verus "$f" > "$LOGS/${f%.rs}.out" 2> "$LOGS/${f%.rs}.err" || rc=$?
        echo "\$ verus neg/$f   (exit=$rc)"
        sed -n '/^\/\/ N/p' "$f" | sed 's/^/  source: /'
        grep -E '^(error|warning)' -A1 "$LOGS/${f%.rs}.err" | grep -v -e '^--$' -e 'aborting due' | sed 's/^/  /' | head -4 || true
    done
} > "$EV/negative_cases.txt" 2>&1

echo "== z3 version check (shim)"
mkdir -p "$LOGS/z3shim"
cd "$LOGS/z3shim"
printf 'use vstd::prelude::*;\nverus! {\nfn f(x: u8) -> (r: u8) ensures r == x { x }\n}\nfn main() {}\n' > one.rs
printf 'use vstd::prelude::*;\nverus! { spec fn s(x: int) -> int { x } }\nfn main() {}\n' > specs_only.rs
SHIM="$HERE/z3_shim.sh"
{
    echo "\$ S7_REAL_Z3=\$VERUS_Z3 z3_shim.sh --version"
    S7_REAL_Z3="$VERUS_Z3" "$SHIM" --version
    echo "\$ echo '(get-info :version)' | S7_REAL_Z3=\$VERUS_Z3 z3_shim.sh -smt2 -in"
    echo '(get-info :version)' | S7_REAL_Z3="$VERUS_Z3" "$SHIM" -smt2 -in
    for case in "one.rs" "one.rs -V no-solver-version-check" "one.rs --no-verify" "specs_only.rs"; do
        rc=0
        # shellcheck disable=SC2086
        S7_REAL_Z3="$VERUS_Z3" VERUS_Z3_PATH="$SHIM" verus $case --output-json > out.json 2> out.err || rc=$?
        echo "\$ VERUS_Z3_PATH=z3_shim.sh verus $case --output-json   (exit=$rc, stdout bytes=$(wc -c < out.json | tr -d ' '))"
        grep -E 'expects z3|expected z3|panicked at' out.err | head -3 | sed 's/^/  /' || true
        python3 -c "import json;print('  verification-results:',json.load(open('out.json'))['verification-results'])" 2>/dev/null || true
    done
    rc=0; VERUS_Z3_PATH=/nonexistent/z3 verus one.rs > out.json 2> out.err || rc=$?
    echo "\$ VERUS_Z3_PATH=/nonexistent/z3 verus one.rs   (exit=$rc)"
    sed 's/\x1b\[[0-9;]*m//g' out.err | head -2 | sed 's/^/  /'
} > "$EV/z3_version_check.txt" 2>&1

echo "== VIR log: what the build sees of a macro-expanded assume"
cd "$REPRO"
verus src/lib.rs --crate-type=lib --no-verify --log vir --log-dir "$LOGS/vir" > /dev/null 2>&1 || true
{
    echo "\$ verus src/lib.rs --crate-type=lib --no-verify --log vir; excerpt for lib::user_macro_assume"
    awk '/:path lib::user_macro_assume\)/{p=1} p&&/AssertAssume/{print; n++} n>=1{exit}' "$LOGS/vir/crate.vir" | cut -c1-160
    grep -n 'my_assume!' src/lib.rs | sed 's/^/  src\/lib.rs:/'
    grep -n 'assume_(\$e)' src/lib.rs | sed 's/^/  src\/lib.rs:/'
    echo "  functions in the VIR log from this crate: $(grep -c '^(@ "src/.*(Function$' "$LOGS/vir/crate.vir")"
} > "$EV/vir_macro_assume.txt" 2>&1

echo "== parser prototype"
mkdir -p "$S7_BUILD_DIR"
sed "s|@VERUS_SRC@|$VERUS_SRC|; s|@PARSER_DIR@|$HERE/parser|" "$HERE/parser/Cargo.toml.in" > "$S7_BUILD_DIR/Cargo.toml"
(cd "$S7_BUILD_DIR" && { CARGO_TARGET_DIR="$S7_TARGET_DIR" cargo build --release --offline -q 2>/dev/null \
    || CARGO_TARGET_DIR="$S7_TARGET_DIR" cargo build --release -q; })
P="$S7_TARGET_DIR/release/s7-parse"
cd "$HERE"
{
    echo "\$ time s7-parse repro/src/lib.rs --known known_attributes.txt --dep-info logs/depinfo/lib.d --text"
    start=$(python3 -c 'import time;print(time.time())')
    "$P" repro/src/lib.rs --known known_attributes.txt --dep-info logs/depinfo/lib.d --text
    python3 -c "import time;print('elapsed %.2fs' % (time.time()-$start))"
} > "$EV/parser_output.txt" 2>&1
"$P" repro/src/lib.rs --known known_attributes.txt --dep-info logs/depinfo/lib.d > "$LOGS/model.json"
"$P" repro/src/lib.rs --known known_attributes.txt --cfg s7_hide_undeclared > "$LOGS/model_hidden.json"
cp "$LOGS/model.json" "$EV/model.json"

{
    echo "\$ compare.py trust (every --no-cheating error against the syntax model)"
    python3 compare.py trust "$LOGS/model.json" "$LOGS/nocheat1.err" "$LOGS/nocheat2.err"
    echo
    echo "\$ compare.py exclusion (parser's kept exec/proof functions vs ;; Function-Def in --log smt)"
    echo "no arguments"
    python3 compare.py exclusion "$LOGS/model.json" "$LOGS/full"
    for spec in "vroot|--verify-root" "vmod_dir|--verify-module dir" "vonly_dir|--verify-only-module dir" \
                "vfun|--verify-root --verify-function loop_assume" "vfun_star|--verify-root --verify-function *assume*" \
                "vfun_sub|--verify-only-module modfile --verify-function size"; do
        name="${spec%%|*}"; args="${spec#*|}"
        echo "$args"
        # shellcheck disable=SC2086
        set -f; "$P" repro/src/lib.rs $args > "$LOGS/model_$name.json"; set +f
        python3 compare.py exclusion "$LOGS/model_$name.json" "$LOGS/ex_$name"
    done
} > "$EV/compare.txt" 2>&1

echo "== column unit (S7-55: a tab, a wide char and a 2-byte char before an assume)"
{
    echo "line: $(grep -n 'S7-55' repro/src/dir/inner.rs | sed 's/\t/<TAB>/')"
    echo "rustc diagnostic (--no-cheating): $(grep -o 'src/dir/inner.rs:19:[0-9]*' "$LOGS/nocheat2.err" | head -1)"
    echo "VIR log span of the assume statement: $(grep -o '"src/dir/inner.rs:19:19: [0-9:]*' "$LOGS/vir/crate.vir" | head -1)"
    echo "s7-parse (proc-macro2 columns + 1): $(python3 -c "import json;d=json.load(open('$LOGS/model.json'));print([s['span'] for f in d['functions'] for s in f['trust_sites'] if s['span'].startswith('src/dir/inner.rs:19')])")"
    python3 -c "l=open('repro/src/dir/inner.rs',encoding='utf-8').read().split(chr(10))[18];i=l.index('assume');print('assume starts at char %d, UTF-8 byte %d, UTF-16 unit %d (1-based)'%(i+1,len(l[:i].encode())+1,len(l[:i].encode('utf-16-le'))//2+1))"
} > "$EV/column_unit.txt" 2>&1

echo "== verus_syn on plain Rust that uses Verus keywords as identifiers"
KW="$LOGS/kw"; mkdir -p "$KW/src"
{
    for kw in spec proof ghost tracked exec requires ensures recommends decreases invariant assume admit \
              open closed uninterp is has broadcast axiom returns matches global layout implies; do
        printf 'pub fn f(a: u32) -> u32 { let %s = a; %s }\npub fn g(%s: u32) -> u32 { %s }\npub struct S { pub %s: u32 }\n' \
            "$kw" "$kw" "$kw" "$kw" "$kw" > "$KW/src/lib.rs"
        r=$("$P" "$KW/src/lib.rs" | python3 -c "import json,sys;d=json.load(sys.stdin);ds=[x for x in d['diagnostics'] if x['kind']=='parse_fallback'];print('verus_syn FAILS (fallback to syn used)' if ds else 'ok')")
        echo "$kw: $r"
    done
} > "$EV/keyword_identifiers.txt" 2>&1

echo "done; evidence in $EV"
du -sh "$EV"
