#!/usr/bin/env bash

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# Optional first flag selects the build profile; the rest is passed
# through to the binary unchanged:
#   ./run.sh            release binary (target/release), built if missing
#   ./run.sh -d|--debug debug binary  (target/debug),   built if missing
PROFILE="release"
case "${1:-}" in
    -d|--debug)
        PROFILE="debug"
        shift
        ;;
esac

# Pick the binary name for this platform: Windows (Git Bash/MSYS2/Cygwin)
# produces adhan-cli.exe, Linux/macOS/WSL produce adhan-cli.
case "$(uname -s 2>/dev/null || echo unknown)" in
    MINGW*|MSYS*|CYGWIN*) BIN="$SCRIPT_DIR/target/$PROFILE/adhan-cli.exe" ;;
    *) BIN="$SCRIPT_DIR/target/$PROFILE/adhan-cli" ;;
esac

if [[ ! -x "$BIN" ]]; then
    if [[ "$PROFILE" == "debug" ]]; then
        "$SCRIPT_DIR/build.sh" -d
    else
        "$SCRIPT_DIR/build.sh"
    fi
fi

exec "$BIN" "$@"
