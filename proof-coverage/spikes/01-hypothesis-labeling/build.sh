#!/usr/bin/env bash
# Spike 1: build the patched Verus.
#
#   ./build.sh <dir>
#
# Makes a fresh shallow checkout of Verus at $VERUS_COMMIT in <dir> (which must not
# exist), applies verus.patch, and builds it with vargo.  The checkout comes from
# $VERUS_SRC when that is a git checkout at $VERUS_COMMIT (offline, fast), otherwise from
# GitHub.  Z3 is not downloaded: the build uses VERUS_Z3_PATH=$VERUS_Z3 from env.sh.
# Needs the toolchain of rust-toolchain.toml (1.98.1 with rustc-dev and llvm-tools).
# Takes about 5 minutes and 1.1 GB.  At the end it prints the VERUS_PATCHED value for run.sh.
set -euo pipefail
. "$(dirname "$0")/../env.sh"

HERE="$(cd "$(dirname "$0")" && pwd)"
DEST="${1:?usage: build.sh <dir>}"
if [ -e "$DEST" ]; then
    echo "build.sh: $DEST exists; give a new directory" >&2
    exit 1
fi

if [ -d "$VERUS_SRC/.git" ] && [ "$(git -C "$VERUS_SRC" rev-parse HEAD)" = "$VERUS_COMMIT" ]; then
    ORIGIN="file://$VERUS_SRC"
else
    ORIGIN="https://github.com/verus-lang/verus"
fi
mkdir -p "$DEST"
git -C "$DEST" init -q
git -C "$DEST" remote add origin "$ORIGIN"
git -C "$DEST" fetch -q --depth 1 origin "$VERUS_COMMIT"
git -C "$DEST" checkout -q FETCH_HEAD
git -C "$DEST" apply "$HERE/verus.patch"

TOOLCHAIN="$(sed -n 's/^channel = "\(.*\)"/\1/p' "$DEST/rust-toolchain.toml")"
# (rustup component add, not rustup toolchain install, which also tries to self-update)
rustup component add --toolchain "$TOOLCHAIN" rustc-dev llvm-tools rustfmt

cd "$DEST/source"
export VERUS_Z3_PATH="$VERUS_Z3"
# shellcheck disable=SC1091
source ../tools/activate
vargo build --release

echo
echo "VERUS_PATCHED=$DEST/source/target-verus/release/verus"
