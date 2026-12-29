#!/usr/bin/env bash
set -euo pipefail

version=${1:-}
if [[ ! "$version" =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]]; then
    echo 'Release tag must use MAJOR.MINOR.PATCH without a v prefix.' >&2
    exit 1
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cargo metadata --locked --no-deps --format-version 1 > "$work/metadata.json"
old=$(jq -er '[.packages[].version] | unique | if length == 1 then .[0] else error("Workspace package versions differ") end' "$work/metadata.json")
names=$(jq -er '[.packages[].name] | join(" ")' "$work/metadata.json")

awk -v old="$old" -v version="$version" '
    /^\[/ { workspace = ($0 == "[workspace.package]") }
    workspace && $0 == "version = \"" old "\"" {
        $0 = "version = \"" version "\""
        stamped++
    }
    { print }
    END { if (stamped != 1) exit 1 }
' Cargo.toml > "$work/Cargo.toml"

# Cargo lock packages are blank-line separated; never change registry/git entries.
awk -v old="$old" -v version="$version" -v names="$names" '
    BEGIN {
        RS = ""; FS = "\n"
        count = split(names, fields, " ")
        for (i = 1; i <= count; i++) workspace[fields[i]] = 1
    }
    NR > 1 { print "" }
    $1 == "[[package]]" {
        name = substr($2, 9, length($2) - 9)
        remote = 0
        for (i = 3; i <= NF; i++) if ($i ~ /^source = /) remote = 1
        if (name in workspace && !remote) {
            if (seen[name]++ || $3 != "version = \"" old "\"") exit 1
            $3 = "version = \"" version "\""
            stamped++
        }
    }
    { for (i = 1; i <= NF; i++) print $i }
    END { if (stamped != count) exit 1 }
' Cargo.lock > "$work/Cargo.lock"

cp "$work/Cargo.toml" Cargo.toml
cp "$work/Cargo.lock" Cargo.lock
cargo metadata --locked --no-deps --format-version 1 |
    jq -e --arg version "$version" '(.packages | length > 0) and all(.packages[]; .version == $version)' >/dev/null
printf 'Stamped workspace packages for %s\n' "$version"
