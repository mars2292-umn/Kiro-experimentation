#!/bin/bash
# Stand-in for Z3 that records each launch (pid, parent pid, arguments) and then runs
# the real Z3. Use: VERUS_Z3_PATH=scripts/z3wrap.sh Z3WRAP_LOG=file Z3WRAP_REAL=z3 verus ...
echo "start pid=$$ ppid=$PPID args=$*" >> "$Z3WRAP_LOG"
exec "$Z3WRAP_REAL" "$@"
