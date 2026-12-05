#!/usr/bin/env bash
# Build the patched Verus that the primary Verus_Driver runs (task 22.6).
#
#   crates/verus-cov-verus/primary-patch/build.sh [--prepare-only]
#
# 1. Fetches the pinned Verus commit into .tools/verus-src (git-ignored).
#    VERUS_ORIGIN overrides the remote, e.g. a local clone, to build offline.
#    An existing checkout is reset to the commit first: local changes there
#    are discarded (build artifacts are kept, so rebuilds are incremental).
# 2. Applies verus.patch from this directory.
# 3. Builds with the toolchain the commit names in rust-toolchain.toml
#    (installing it, with rustc-dev and llvm-tools, through rustup), using
#    Verus's own `vargo build --release`.
# 4. Copies the release directory to .tools/verus-cov-patched/ and records
#    the SHA-256 of the patch it was built from in PATCH_SHA256 there.
#
# --prepare-only stops after step 2. To change the patch, edit the checkout,
# mark any new file with `git -C .tools/verus-src add -N <file>`, then
# `git -C .tools/verus-src diff > crates/verus-cov-verus/primary-patch/verus.patch`
# before running this script again (it resets the checkout).
#
# The patched Verus depends on crates/verus-cov-model by a relative path
# from .tools/verus-src, so the checkout must stay where this script puts it.
# A cold build takes about 5 minutes and 1.1 GB in .tools/verus-src; the
# installed release directory is about 100 MB. Verus reports its version
# with a `.dirty` suffix (vargo marks any modified tree), while the commit
# stays the pinned one.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../../.." && pwd)"
COMMIT=426d8b01e7ffb910a36c15e1f870ff985bb61eef
# port.sh builds a ported patch on another commit with these overrides
COMMIT="${VERUS_COV_COMMIT:-$COMMIT}"
ORIGIN="${VERUS_ORIGIN:-https://github.com/verus-lang/verus.git}"
SRC="${VERUS_COV_SRC:-$ROOT/.tools/verus-src}"
OUT="${VERUS_COV_OUT:-$ROOT/.tools/verus-cov-patched}"
PATCH="${VERUS_COV_PATCH:-$HERE/verus.patch}"
export PATH="$HOME/.cargo/bin:$PATH"

if [ -d "$SRC/.git" ]; then
    if ! git -C "$SRC" cat-file -e "$COMMIT^{commit}" 2>/dev/null; then
        git -C "$SRC" fetch -q --depth 1 origin "$COMMIT"
    fi
    git -C "$SRC" checkout -q -f "$COMMIT"
    git -C "$SRC" reset -q --hard "$COMMIT"
    git -C "$SRC" clean -q -fd
else
    mkdir -p "$SRC"
    git -C "$SRC" init -q
    git -C "$SRC" remote add origin "$ORIGIN"
    git -C "$SRC" fetch -q --depth 1 origin "$COMMIT"
    git -C "$SRC" checkout -q FETCH_HEAD
fi
test "$(git -C "$SRC" rev-parse HEAD)" = "$COMMIT"
# --intent-to-add: the patch's new files show in `git diff`, so the patch can
# be regenerated from the checkout (see --prepare-only)
git -C "$SRC" apply --intent-to-add "$PATCH"
echo "patched Verus source: $SRC"
if [ "${1:-}" = "--prepare-only" ]; then
    exit 0
fi

TOOLCHAIN="$(sed -n 's/^channel = "\(.*\)"/\1/p' "$SRC/rust-toolchain.toml")"
rustup toolchain install --profile minimal "$TOOLCHAIN" >/dev/null
rustup component add --toolchain "$TOOLCHAIN" rustc-dev llvm-tools rustfmt >/dev/null

# vargo checks for a Z3 at build time; the one installed beside the release
# Verus in .tools (see .tools/env.sh) is the pinned one.
if [ -z "${VERUS_Z3_PATH:-}" ] && [ -x "$ROOT/.tools/verus/z3" ]; then
    export VERUS_Z3_PATH="$ROOT/.tools/verus/z3"
fi
(
    cd "$SRC/source"
    # shellcheck disable=SC1091
    source ../tools/activate
    vargo build --release
)

# The release layout: the top-level files of the release directory (the
# executables, builtin and vstd libraries, vstd.vir, z3 and the verus-root
# marker), without the build directories.
rm -rf "$OUT"
mkdir -p "$OUT"
find "$SRC/source/target-verus/release" -maxdepth 1 -type f -exec cp -p {} "$OUT/" \;
shasum -a 256 "$PATCH" | cut -d' ' -f1 >"$OUT/PATCH_SHA256"
echo "patched Verus: $OUT/verus"
