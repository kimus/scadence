#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
if [[ $(uname -s) != Darwin || $(uname -m) != arm64 ]]; then
    echo 'The release archive currently requires an Apple silicon Mac.' >&2
    exit 1
fi

target=${CARGO_TARGET_DIR:-target}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cargo build --locked --release -p scadence --message-format json-render-diagnostics > "$work/build.jsonl"
bash scripts/bundle-macos.sh
app="$target/Scadence.app"
if [[ $(lipo -archs "$app/Contents/MacOS/Scadence") != arm64 ]]; then
    echo 'Expected an arm64 app binary.' >&2
    exit 1
fi
notices="$app/Contents/Resources/Licenses"
mkdir -p "$notices"
cp LICENSE "$notices/Scadence-MIT.txt"
cargo about generate --locked --fail --manifest-path crates/app/Cargo.toml \
    --config scripts/macos-release-licenses.toml --format json -o "$work/rust-licenses.json"
cargo metadata --locked --format-version 1 --filter-platform aarch64-apple-darwin > "$work/metadata.json"

jq -e '.licenses | length > 0' "$work/rust-licenses.json" >/dev/null
jq -r '.licenses[] | .name, (.used_by[] | "  \(.crate.name) \(.crate.version)"), .text, ""' \
    "$work/rust-licenses.json" > "$notices/Rust dependencies.txt"

font_manifest=$(jq -er '.packages[] | select(.name == "rune-text-fonts") | .manifest_path' "$work/metadata.json")
font_dir=$(dirname "$font_manifest")
cp "$font_dir/../../THIRD_PARTY_NOTICES.md" "$notices/Rune-THIRD_PARTY_NOTICES.md"
cp "$font_dir/assets/Inter-LICENSE.txt" "$font_dir/assets/IBMPlexMono-LICENSE.txt" "$notices/"

solidcraft_manifest=$(jq -er '.packages[] | select(.name == "solidcraft-engine") | .manifest_path' "$work/metadata.json")
solidcraft_root="$(dirname "$solidcraft_manifest")/../.."
for license in LICENSE-APACHE LICENSE-MIT NOTICE THIRD-PARTY-LICENSES.txt; do
    cp "$solidcraft_root/$license" "$notices/SolidCraft-$license"
done

out_dir=$(jq -ser --slurpfile metadata "$work/metadata.json" '
    ($metadata[0].packages | map(select(.name == "manifold-csg-sys") | .id)) as $ids
    | first(.[] | select(.reason == "build-script-executed")
        | select(.package_id as $id | $ids | index($id)) | .out_dir)
' "$work/build.jsonl")
cp "$out_dir/manifold-src/LICENSE" "$notices/Manifold-LICENSE.txt"
# CMake can fetch native source deps that do not appear in Cargo's package graph.
for vendor in "$out_dir"/build/_deps/*-src; do
    for notice in "$vendor"/LICENSE* "$vendor"/NOTICE*; do
        if [[ -f "$notice" ]]; then
            cp "$notice" "$notices/$(basename "$vendor")-$(basename "$notice")"
        fi
    done
done

codesign --force --sign - "$app"
codesign --verify --strict "$app"
archive="$target/Scadence-macOS-arm64.zip"
rm -f "$archive"
ditto -c -k --sequesterRsrc --keepParent "$app" "$archive"
printf '%s\n' "$archive"
