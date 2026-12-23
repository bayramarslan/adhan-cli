#!/usr/bin/env bash
# Publish a new GitHub Release for the current Cargo.toml version via gh CLI.
#
# Binaries are NOT uploaded by this script: creating the vX.Y.Z tag on
# GitHub triggers .github/workflows/release.yml, which builds every
# platform asset and attaches them to the release via
# softprops/action-gh-release. No .sha256 sidecars: checksums come
# from the API asset digest.
#
# Checks before creating the release:
#   1. Working tree is clean (no staged, unstaged, or untracked files).
#   2. Current branch is 'main' (never publish from develop/feature branches),
#      has an upstream, and no unpushed or unpulled commits.
#   3. Cargo.toml version (X.Y.Z) is strictly newer than the latest v*.*.* tag.
#   4. Tag and GitHub release vX.Y.Z do not already exist.
#
# Usage: scripts/publish-release.sh [--dry-run] [--notes-file FILE] [--watch] [--bump] [--skip-tests]
#
# --bump runs scripts/bump-version.sh first (which commits the bump as
# 'chore(release): bump version to X.Y.Z'), pushes the branch, and only
# then continues: a clean, fully pushed tree is required below.
# Unless --skip-tests is given, 'cargo test --locked' must pass before
# the release is created (also in --dry-run).

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
START_DIR="$(pwd)"
cd "$SCRIPT_DIR/.."
# shellcheck source=utils.sh
source "$SCRIPT_DIR/utils.sh"

DRY_RUN=0
WATCH=0
BUMP=0
SKIP_TESTS=0
NOTES_FILE=""

usage() {
    cat <<'EOF'
Usage: scripts/publish-release.sh [OPTIONS]

Options:
  --dry-run          Run checks and print the gh command without releasing.
  --notes-file FILE  Use FILE for release notes instead of --generate-notes.
  --watch            Watch the triggered GitHub Actions release workflow.
  --bump             Run bump-version.sh, commit and push the bump first.
  --skip-tests       Do not run 'cargo test --locked' before releasing.
  -h, --help         Show this help message and exit.
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --dry-run) DRY_RUN=1; shift ;;
        --watch) WATCH=1; shift ;;
        --bump) BUMP=1; shift ;;
        --skip-tests) SKIP_TESTS=1; shift ;;
        --notes-file)
            if [[ $# -lt 2 || -z "$2" ]]; then
                echo "Error: --notes-file requires a path." >&2
                exit 2
            fi
            NOTES_FILE="$2"
            shift 2
            ;;
        -h|--help) usage; exit 0 ;;
        *)
            echo "Unknown option: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

if [[ -n "$NOTES_FILE" && "$NOTES_FILE" != /* ]]; then
    NOTES_FILE="$START_DIR/$NOTES_FILE"
fi
if [[ -n "$NOTES_FILE" && ! -f "$NOTES_FILE" ]]; then
    echo "Error: notes file not found: $NOTES_FILE" >&2
    exit 2
fi

require_cmd() {
    if ! command -v "$1" >/dev/null 2>&1; then
        echo "Error: required command '$1' is not installed." >&2
        exit 1
    fi
}

require_cmd git
require_cmd gh
if [[ "$SKIP_TESTS" != "1" ]]; then
    require_cmd cargo
fi

ERRORS=0
fail_or_note() {
    echo "Error: $1" >&2
    if [[ "$DRY_RUN" == "1" ]]; then
        ERRORS=$((ERRORS + 1))
    else
        exit 1
    fi
}

# 0. Optional: bump version (commits + pushes), so the checks below see a clean pushed tree.
if [[ "$BUMP" == "1" ]]; then
    if ! git diff --quiet || ! git diff --cached --quiet || [[ -n "$(git ls-files --others --exclude-standard)" ]]; then
        echo "Error: --bump requires a clean working tree." >&2
        exit 1
    fi
    BEFORE="$(cargo_version)"
    if [[ "$DRY_RUN" == "1" ]]; then
        "$SCRIPT_DIR/bump-version.sh" --dry-run
    else
        "$SCRIPT_DIR/bump-version.sh"
        AFTER="$(cargo_version)"
        if [[ "$AFTER" == "$BEFORE" ]]; then
            echo "Error: bump-version.sh made no change ($BEFORE); nothing to release." >&2
            exit 1
        fi
        UPSTREAM_NOW="$(git rev-parse --abbrev-ref --symbolic-full-name '@{u}')"
        git push "${UPSTREAM_NOW%%/*}" "$(git symbolic-ref --short HEAD)"
    fi
fi

# 1. Check gh authentication.
if ! gh auth status >/dev/null 2>&1; then
    fail_or_note "GitHub CLI is not authenticated. Run: gh auth login"
fi

# 2. Check clean working tree (uncommitted / untracked non-ignored files).
if ! git diff --quiet || ! git diff --cached --quiet; then
    fail_or_note "Working tree has uncommitted changes. Commit or stash them before releasing."
fi

UNTRACKED="$(git ls-files --others --exclude-standard)"
if [[ -n "$UNTRACKED" ]]; then
    fail_or_note "Working tree has untracked files (commit them or add them to .gitignore):"
    printf '%s\n' "$UNTRACKED" >&2
fi

# 3. Verify branch, upstream tracking, and sync with remote.
BRANCH="$(git symbolic-ref --quiet --short HEAD || true)"
if [[ -z "$BRANCH" ]]; then
    fail_or_note "HEAD is detached. Switch to a branch before releasing."
elif [[ "$BRANCH" != "main" ]]; then
    fail_or_note "Releases must be published from 'main' (current branch: '$BRANCH'). Merge into main first."
fi

UPSTREAM=""
if [[ -n "$BRANCH" ]]; then
    UPSTREAM="$(git rev-parse --abbrev-ref --symbolic-full-name '@{u}' 2>/dev/null || true)"
    if [[ -z "$UPSTREAM" ]]; then
        fail_or_note "Branch '$BRANCH' has no upstream tracking branch."
    fi
fi

REMOTE="origin"
if [[ -n "$UPSTREAM" ]]; then
    REMOTE="${UPSTREAM%%/*}"
fi

if [[ "$DRY_RUN" == "1" ]]; then
    if ! git fetch --tags --quiet "$REMOTE" 2>/dev/null; then
        echo "Warning: could not fetch '$REMOTE' (offline?); using local refs." >&2
    fi
else
    git fetch --tags --quiet "$REMOTE"
fi

if [[ -n "$UPSTREAM" ]]; then
    read -r BEHIND AHEAD <<< "$(git rev-list --left-right --count "$UPSTREAM...HEAD")"
    if (( BEHIND > 0 )); then
        fail_or_note "Branch '$BRANCH' is behind '$UPSTREAM' by $BEHIND commit(s). Pull/rebase first."
    fi
    if (( AHEAD > 0 )); then
        fail_or_note "Branch '$BRANCH' has $AHEAD unpushed commit(s). Wait/push them before releasing (git push $REMOTE $BRANCH)."
    fi
fi

# 4. Verify Cargo.toml version is strictly bumped above the latest vX.Y.Z tag.
VERSION="$(cargo_version)"
VERSION_VALID=1
if [[ ! "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    VERSION_VALID=0
    fail_or_note "invalid or missing version in Cargo.toml: '${VERSION:-<empty>}'"
fi
TAG="v$VERSION"

LATEST_TAG="$(git describe --tags --abbrev=0 --match 'v[0-9]*.[0-9]*.[0-9]*' HEAD 2>/dev/null || true)"
if [[ "$VERSION_VALID" == "1" && -n "$LATEST_TAG" ]]; then
    PREV_VERSION="${LATEST_TAG#v}"
    if ! semver_gt "$VERSION" "$PREV_VERSION"; then
        fail_or_note "Cargo.toml version ($VERSION) is not greater than latest tag ($LATEST_TAG). Run scripts/bump-version.sh first."
    fi
fi

# 5. Ensure tag and release do not already exist.
if [[ "$VERSION_VALID" == "1" ]] && git rev-parse -q --verify "refs/tags/$TAG" >/dev/null; then
    fail_or_note "Git tag '$TAG' already exists locally."
fi

if [[ "$VERSION_VALID" == "1" ]] && git ls-remote --exit-code --tags "$REMOTE" "refs/tags/$TAG" >/dev/null 2>&1; then
    fail_or_note "Git tag '$TAG' already exists on '$REMOTE'."
fi

if [[ "$VERSION_VALID" == "1" ]] && gh release view "$TAG" >/dev/null 2>&1; then
    fail_or_note "GitHub release '$TAG' already exists."
fi

# 6. Sanity check workflow file that builds and attaches release assets.
if [[ ! -f ".github/workflows/release.yml" ]]; then
    echo "Warning: .github/workflows/release.yml not found; assets will not be uploaded automatically." >&2
fi

# 7. Local verification before tagging (a tag is hard to retract afterwards).
if [[ "$SKIP_TESTS" != "1" ]]; then
    echo "Running: cargo test --locked"
    if ! cargo test --locked; then
        fail_or_note "cargo test failed; fix tests or re-run with --skip-tests."
    fi
fi

HEAD_SHA="$(git rev-parse HEAD)"
CMD=(gh release create "$TAG" --target "$HEAD_SHA" --title "$TAG")
if [[ -n "$NOTES_FILE" ]]; then
    CMD+=(--notes-file "$NOTES_FILE")
else
    CMD+=(--generate-notes)
fi

echo "Release summary:"
echo "  Branch      : ${BRANCH:-<detached>} -> ${UPSTREAM:-<none>}"
echo "  Target      : $HEAD_SHA"
echo "  Latest tag  : ${LATEST_TAG:-<none>}"
echo "  New release : $TAG"
echo "  Assets      : built & uploaded automatically by .github/workflows/release.yml"
echo "  Command     : ${CMD[*]}"

if [[ "$DRY_RUN" == "1" ]]; then
    if (( ERRORS > 0 )); then
        echo "(dry run finished with $ERRORS blocking check(s))" >&2
        exit 1
    fi
    echo "(dry run, no changes)"
    exit 0
fi

"${CMD[@]}"

echo
echo "Release $TAG created. GitHub Actions (.github/workflows/release.yml) will build and attach binaries (checksums via API digest)."

if [[ "$WATCH" == "1" ]]; then
    echo "Waiting for release workflow run to register (polling up to 60s)..."
    RUN_ID=""
    for _ in {1..12}; do
        RUN_ID="$(gh run list --workflow release.yml --limit 20 --json databaseId,headSha --jq '[.[] | select(.headSha == "'"$HEAD_SHA"'")] | first | .databaseId // empty' 2>/dev/null || true)"
        [[ -n "$RUN_ID" ]] && break
        sleep 5
    done
    if [[ -n "$RUN_ID" ]]; then
        gh run watch "$RUN_ID"
    else
        echo "Could not find workflow run yet. Check manually: gh run list --workflow release.yml"
    fi
else
    echo "Monitor asset build with: gh run list --workflow release.yml"
fi
