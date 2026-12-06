#!/usr/bin/env bash
# Build z3fork, the optional Check solver that parses a query once and forks
# per Check (see README.md here).
#
#   crates/verus-cov-solver/fork-helper/build.sh
#
# 1. Takes Z3's static library and headers from the Z3 4.16.0 release
#    archive: downloads it into .tools/z3-release (git-ignored) and checks
#    its SHA-256, or uses the extracted release that Z3_RELEASE_DIR names
#    (a directory with bin/libz3.a and include/z3.h).
# 2. Checks that the release's bin/z3 is byte-identical to the Z3 that Verus
#    runs (VERUS_Z3_PATH, else .tools/verus/z3), so that the library is the
#    same Z3 build. Skipped with Z3FORK_SKIP_IDENTITY=1.
# 3. Compiles z3fork.c against the library into .tools/verus-cov-z3fork/z3fork.
#
# Then: export VERUS_COV_Z3_FORK=$PWD/.tools/verus-cov-z3fork/z3fork
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../../.." && pwd)"
OUT="$ROOT/.tools/verus-cov-z3fork"
VERSION=4.16.0

sha256() { shasum -a 256 "$1" | cut -d' ' -f1; }

if [ -z "${Z3_RELEASE_DIR:-}" ]; then
    case "$(uname -s)-$(uname -m)" in
        Darwin-arm64)
            NAME=z3-$VERSION-arm64-osx-15.7.3
            SHA=41828fa07d5cb77bfaee326e8e6dac074f26329c09c633f9e66012bb917cf8ae
            ;;
        *)
            echo "no pinned Z3 $VERSION release for $(uname -s)-$(uname -m):" >&2
            echo "extract the release for this platform and set Z3_RELEASE_DIR" >&2
            exit 2
            ;;
    esac
    DL="$ROOT/.tools/z3-release"
    mkdir -p "$DL"
    if [ ! -f "$DL/$NAME.zip" ]; then
        curl -fsSL -o "$DL/$NAME.zip" \
            "https://github.com/Z3Prover/z3/releases/download/z3-$VERSION/$NAME.zip"
    fi
    if [ "$(sha256 "$DL/$NAME.zip")" != "$SHA" ]; then
        echo "$DL/$NAME.zip does not have the pinned SHA-256" >&2
        exit 1
    fi
    rm -rf "${DL:?}/$NAME"
    unzip -q "$DL/$NAME.zip" -d "$DL"
    Z3_RELEASE_DIR="$DL/$NAME"
fi
test -f "$Z3_RELEASE_DIR/bin/libz3.a"
test -f "$Z3_RELEASE_DIR/include/z3.h"

if [ -z "${Z3FORK_SKIP_IDENTITY:-}" ]; then
    VERUS_Z3="${VERUS_Z3_PATH:-$ROOT/.tools/verus/z3}"
    if [ "$(sha256 "$Z3_RELEASE_DIR/bin/z3")" != "$(sha256 "$VERUS_Z3")" ]; then
        echo "$Z3_RELEASE_DIR/bin/z3 is not the Z3 that Verus runs ($VERUS_Z3)" >&2
        exit 1
    fi
fi

mkdir -p "$OUT"
case "$(uname -s)" in
    Darwin) LIBS="-lc++" ;;
    *) LIBS="-lstdc++ -lm -lpthread" ;;
esac
# shellcheck disable=SC2086
"${CC:-cc}" -O2 -Wall -Wextra -I"$Z3_RELEASE_DIR/include" "$HERE/z3fork.c" \
    "$Z3_RELEASE_DIR/bin/libz3.a" $LIBS -o "$OUT/z3fork"
echo "z3fork: $OUT/z3fork"
