#!/usr/bin/env bash

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# Pick the binary name for this platform: Windows (Git Bash/MSYS2/Cygwin)
# produces adhan-cli.exe, Linux/macOS/WSL produce adhan-cli.
case "$(uname -s 2>/dev/null || echo unknown)" in
    MINGW*|MSYS*|CYGWIN*) BIN="$SCRIPT_DIR/target/release/adhan-cli.exe" ;;
    *) BIN="$SCRIPT_DIR/target/release/adhan-cli" ;;
esac

if [[ ! -x "$BIN" ]]; then
    "$SCRIPT_DIR/build.sh"
fi

exec "$BIN" "$@"
