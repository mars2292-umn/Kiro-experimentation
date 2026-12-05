#!/usr/bin/env bash
# Make a second patched Verus root whose vstd is built without the `std`
# and `alloc` features (the default vstd has both).
#
#   crates/verus-cov-verus/primary-patch/build-nostd-root.sh [--alloc]
#
# A direct `verus` run always takes vstd from its own root. A crate whose
# Cargo.toml depends on vstd with `default-features = false` is verified by
# `cargo verus` against that smaller vstd, and its proofs can depend on it:
# the extra lemmas and broadcast groups of a `std` vstd change the SMT
# context, so a proof that holds under `cargo verus` can fail under a direct
# `verus` run, or the other way round. Run verus-cov on such a crate with
# this root first on PATH.
#
# Needs .tools/verus-cov-patched (build.sh). Copies it to
# .tools/verus-cov-patched-nostd and replaces libvstd.rlib and vstd.vir there
# by a build of the checkout's vstd with neither feature, as
# `default-features = false` gives, or, with --alloc, to
# .tools/verus-cov-patched-alloc with `alloc` only (as
# `default-features = false, features = ["alloc"]` gives). `cargo verus-cov`
# picks the root by the features of vstd in the package's graph. It builds vstd
# the way Verus's vstd_build does, without verifying it (the release build
# verified the same source). Takes under a minute.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../../.." && pwd)"
SRC="$ROOT/.tools/verus-src"
BASE="$ROOT/.tools/verus-cov-patched"
OUT="$ROOT/.tools/verus-cov-patched-nostd"
export PATH="$HOME/.cargo/bin:$PATH"

ALLOC=0
case "${1:-}" in
    "") ;;
    --alloc) ALLOC=1; OUT="$ROOT/.tools/verus-cov-patched-alloc" ;;
    *) echo "usage: $0 [--alloc]" >&2; exit 2 ;;
esac

test -x "$BASE/rust_verify" || { echo "no patched Verus at $BASE: run build.sh first" >&2; exit 1; }
TOOLCHAIN="$(sed -n 's/^channel = "\(.*\)"/\1/p' "$SRC/rust-toolchain.toml")"
SYSROOT="$(rustup run "$TOOLCHAIN" rustc --print sysroot)"
DL=so
if [ "$(uname)" = Darwin ]; then
    DL=dylib
fi

rm -rf "$OUT"
cp -Rp "$BASE" "$OUT"
rm -f "$OUT/libvstd.rlib" "$OUT/vstd.vir" "$OUT/.vstd-fingerprint"

features=(--cfg 'feature="nonzero_internals"')
if [ "$ALLOC" = 1 ]; then
    features+=(--cfg 'feature="alloc"')
fi
(
    cd "$SRC/source"
    DYLD_LIBRARY_PATH="$SYSROOT/lib" LD_LIBRARY_PATH="$SYSROOT/lib" \
        RUST_MIN_STACK=$((10 * 1024 * 1024)) VSTD_KIND=IsVstd \
        VERUS_Z3_PATH="${VERUS_Z3_PATH:-$OUT/z3}" \
        "$OUT/rust_verify" --internal-test-mode \
        --extern "verus_builtin=$OUT/libverus_builtin.rlib" \
        --extern "verus_builtin_macros=$OUT/libverus_builtin_macros.$DL" \
        --extern "verus_state_machines_macros=$OUT/libverus_state_machines_macros.$DL" \
        --crate-type=lib --export "$OUT/vstd.vir" --out-dir "$OUT" \
        --is-vstd --compile --no-verify --no-lifetime --no-trait-conflicts \
        -C opt-level=3 "${features[@]}" vstd/vstd.rs
)
echo "patched Verus, vstd without std$([ "$ALLOC" = 1 ] && echo ', with alloc'): $OUT/verus"
