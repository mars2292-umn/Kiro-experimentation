# Source this file before running any spike reproducer:  . spikes/env.sh
# Every path can be overridden by setting it before sourcing.
#
# VERUS      the Verus executable of the release under study
# VERUS_Z3   the Z3 that release ships with (Verus finds it through VERUS_Z3_PATH)
# VERUS_SRC  a checkout of the Verus source at the release's commit, read only
#            (git clone https://github.com/verus-lang/verus; git checkout $VERUS_COMMIT)
export VERUS_COMMIT="${VERUS_COMMIT:-426d8b01e7ffb910a36c15e1f870ff985bb61eef}"
export VERUS_DIR="${VERUS_DIR:-$HOME/.local/opt/verus-dl/verus-arm64-macos}"
export VERUS="${VERUS:-$VERUS_DIR/verus}"
export VERUS_Z3="${VERUS_Z3:-$VERUS_DIR/z3}"
export VERUS_Z3_PATH="${VERUS_Z3_PATH:-$VERUS_Z3}"
export VERUS_SRC="${VERUS_SRC:-$HOME/.local/opt/verus-src}"
export PATH="$HOME/.cargo/bin:$PATH"
