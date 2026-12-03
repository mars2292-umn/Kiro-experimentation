#!/bin/bash
# A stand-in for z3 that reports a different version. Point VERUS_Z3_PATH at it.
#   S7_REAL_Z3          the real z3 executable
#   S7_FAKE_Z3_VERSION  the version string to report (default 4.15.9)
# `--version` prints Z3's usual banner with the fake version; in SMT mode every
# `(:version "...")` reply to (get-info :version) is rewritten line by line.
fake="${S7_FAKE_Z3_VERSION:-4.15.9}"
if [ "${1:-}" = "--version" ] || [ "${1:-}" = "-version" ]; then
    echo "Z3 version $fake - 64 bit"
    exit 0
fi
"$S7_REAL_Z3" "$@" | sed -l -E "s/^\(:version \"[^\"]*\"\)/(:version \"$fake\")/"
