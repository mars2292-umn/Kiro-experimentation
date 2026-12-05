#!/usr/bin/env bash
# Try verus.patch on another Verus commit and report what does not apply.
#
#   crates/verus-cov-verus/primary-patch/port.sh <commit-or-ref> [--build]
#
# 1. Fetches the pinned commit (build.sh's COMMIT) and the target into
#    .tools/verus-port (git-ignored; a checkout of its own, so the pinned
#    build in .tools/verus-src is left alone). VERUS_ORIGIN overrides the
#    remote, as in build.sh.
# 2. Checks the target out (discarding local changes there) and applies
#    verus.patch with `git apply --3way`: hunks whose context moved apply by
#    merge, the rest are left as conflict markers.
# 3. Prints the commits between the two, the files the patch touches that
#    upstream also changed, and the conflict hunks per file. Exits 1 if any
#    hunk conflicts, 0 if the patch merged cleanly.
#
# With --build and a clean merge, it then writes the merged patch to
# .tools/verus-port.patch and runs build.sh on the target with that patch,
# installing to .tools/verus-cov-port/ (the pinned install is left alone).
#
# After resolving conflicts by hand in .tools/verus-port, regenerate the patch
# with `git -C .tools/verus-port diff <target> > <file>` (new files need
# `git add -N` first, which --3way already does for the patch's own) and
# build it the same way:
#
#   VERUS_COV_COMMIT=<sha> VERUS_COV_PATCH=<file> \
#   VERUS_COV_SRC=.tools/verus-port VERUS_COV_OUT=.tools/verus-cov-port \
#   crates/verus-cov-verus/primary-patch/build.sh
#
# PORTING.md lists what else changes when the pinned version moves.
set -euo pipefail

if [ $# -lt 1 ]; then
    sed -n '2,4p' "$0" | sed 's/^# //'
    exit 2
fi
TARGET="$1"
BUILD="${2:-}"
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../../.." && pwd)"
PINNED="$(sed -n 's/^COMMIT=\([0-9a-f]\{40\}\)$/\1/p' "$HERE/build.sh")"
ORIGIN="${VERUS_ORIGIN:-https://github.com/verus-lang/verus.git}"
SRC="$ROOT/.tools/verus-port"
PATCH="$HERE/verus.patch"

if [ ! -d "$SRC/.git" ]; then
    mkdir -p "$SRC"
    git -C "$SRC" init -q
    git -C "$SRC" remote add origin "$ORIGIN"
fi
git -C "$SRC" fetch -q --update-shallow origin "$PINNED"
git -C "$SRC" fetch -q --update-shallow origin "$TARGET"
SHA="$(git -C "$SRC" rev-parse FETCH_HEAD)"
git -C "$SRC" checkout -q -f "$SHA"
git -C "$SRC" reset -q --hard "$SHA"
git -C "$SRC" clean -q -fd

echo "pinned: $PINNED"
echo "target: $SHA ($(git -C "$SRC" log -1 --format=%cs "$SHA"))"
if git -C "$SRC" merge-base --is-ancestor "$PINNED" "$SHA" 2>/dev/null; then
    echo "commits since the pinned one: $(git -C "$SRC" rev-list --count "$PINNED..$SHA")"
fi

touched="$(sed -n 's|^diff --git a/\([^ ]*\) b/.*|\1|p' "$PATCH")"
echo "files of the patch that upstream changed:"
for f in $touched; do
    if git -C "$SRC" cat-file -e "$PINNED:$f" 2>/dev/null; then
        n="$(git -C "$SRC" diff --numstat "$PINNED" "$SHA" -- "$f" | awk '{print $1+$2}')"
        [ -n "$n" ] && echo "  $f: $n lines"
    fi
done

status=0
git -C "$SRC" apply --3way "$PATCH" 2>"$SRC/.port-apply.log" || status=$?
conflicted="$(git -C "$SRC" diff --name-only --diff-filter=U)"
if [ -n "$conflicted" ]; then
    total=0
    echo "conflicts (hunks per file):"
    for f in $conflicted; do
        n="$(grep -c '^<<<<<<<' "$SRC/$f" || true)"
        total=$((total + n))
        echo "  $f: $n"
    done
    echo "$total conflict hunks in $(echo "$conflicted" | wc -l | tr -d ' ') files; resolve them in $SRC"
    exit 1
fi
if [ "$status" -ne 0 ]; then
    cat "$SRC/.port-apply.log" >&2
    exit 1
fi
echo "the patch merges cleanly onto $SHA"

if [ "$BUILD" = "--build" ]; then
    # --3way stages what it merged; the patch is the staged and new files
    git -C "$SRC" diff --cached "$SHA" >"$ROOT/.tools/verus-port.patch"
    git -C "$SRC" reset -q
    VERUS_COV_COMMIT="$SHA" VERUS_COV_PATCH="$ROOT/.tools/verus-port.patch" \
        VERUS_COV_SRC="$SRC" VERUS_COV_OUT="$ROOT/.tools/verus-cov-port" \
        "$HERE/build.sh"
fi
