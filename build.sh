#!/usr/bin/env bash

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

# cargo build/test are identical on Linux, macOS and Windows
# (Git Bash/MSYS2); run.sh handles the platform binary name.
case "${1:-}" in
    "" )
        cargo build --release
        ;;
    -d|--debug )
        cargo build
        ;;
    -f|--fast )
        cargo build --profile release-fast
        ;;
    -t|--test )
        cargo test
        ;;
    * )
        echo "Usage: $0 [-d|--debug] [-f|--fast] [-t|--test]" >&2
        exit 2
        ;;
esac
