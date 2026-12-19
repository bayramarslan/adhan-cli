#!/usr/bin/env bash
# Bump the package version from Conventional Commits since the last
# version bump (or the last version tag when no bump commit exists):
# BREAKING CHANGE / "!" -> major, feat -> minor, fix/perf -> patch,
# anything else -> no change. Commits that are not pushed yet are
# always considered: the range starts at the last bump commit, which
# is itself unpushed until released, so everything after it (pushed
# or not) counts toward the next bump. Usage: bump-version.sh [--dry-run]

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR/.."

DRY_RUN=0
case "${1:-}" in
    --dry-run) DRY_RUN=1 ;;
    "") ;;
    *) echo "Usage: $0 [--dry-run]" >&2; exit 2 ;;
esac

CURRENT="$(sed -n 's/^version = "\([^"]*\)".*/\1/p' Cargo.toml | head -n1)"
LAST_BUMP="$(git log -1 --pretty=%H --grep='^chore(release): bump version to ' 2>/dev/null || true)"
LAST_TAG="$(git describe --tags --abbrev=0 --match 'v[0-9]*.[0-9]*.[0-9]*' 2>/dev/null || true)"
if [[ -n "$LAST_BUMP" ]]; then
    # Base is the current (possibly unreleased/unpushed) version; the
    # range covers every commit since that bump, pushed or not.
    BASE="$CURRENT"
    RANGE="$LAST_BUMP..HEAD"
    LAST_TAG="last bump ${LAST_BUMP:0:7}"
elif [[ -n "$LAST_TAG" ]]; then
    BASE="${LAST_TAG#v}"
    RANGE="$LAST_TAG..HEAD"
else
    BASE="$CURRENT"
    RANGE="HEAD"
fi

MESSAGES="$(git log "$RANGE" --pretty=%B)"

BUMP=""
if printf '%s\n' "$MESSAGES" | grep -qE '^[a-z]+(\([^)]*\))?!:|BREAKING CHANGE:'; then
    BUMP="major"
elif printf '%s\n' "$MESSAGES" | grep -qE '^feat(\([^)]*\))?:'; then
    BUMP="minor"
elif printf '%s\n' "$MESSAGES" | grep -qE '^(fix|perf)(\([^)]*\))?:'; then
    BUMP="patch"
fi

if [[ -z "$BUMP" ]]; then
    echo "No releasable commits since ${LAST_TAG:-start} (base $BASE); version unchanged."
    exit 0
fi

IFS='.' read -r MAJOR MINOR PATCH <<< "$BASE"
case "$BUMP" in
    major) MAJOR=$((MAJOR + 1)); MINOR=0; PATCH=0 ;;
    minor) MINOR=$((MINOR + 1)); PATCH=0 ;;
    patch) PATCH=$((PATCH + 1)) ;;
esac
NEW="$MAJOR.$MINOR.$PATCH"

echo "$BASE -> $NEW ($BUMP)"
if [[ "$DRY_RUN" == "1" ]]; then
    echo "(dry run, no changes)"
    exit 0
fi

perl -pi -e "BEGIN {\$done = 0} if (!\$done && s/^version = \"[^\"]*\"/version = \"$NEW\"/) { \$done = 1 }" Cargo.toml
cargo update --workspace
echo "Bumped to $NEW"
