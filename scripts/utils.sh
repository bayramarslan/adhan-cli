# Version helpers shared by scripts/*.sh and release.yml. Source, do not execute.
# shellcheck shell=bash

# Print the [package] version from Cargo.toml (first ^version = "..." line).
cargo_version() {
    sed -n 's/^version = "\([^"]*\)".*/\1/p' Cargo.toml | head -n1
}

# Returns 0 if $1 > $2 (both strictly X.Y.Z).
semver_gt() {
    local a1 a2 a3 b1 b2 b3
    IFS='.' read -r a1 a2 a3 <<< "$1"
    IFS='.' read -r b1 b2 b3 <<< "$2"
    if (( 10#$a1 != 10#$b1 )); then
        (( 10#$a1 > 10#$b1 ))
    elif (( 10#$a2 != 10#$b2 )); then
        (( 10#$a2 > 10#$b2 ))
    else
        (( 10#$a3 > 10#$b3 ))
    fi
}
