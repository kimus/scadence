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

python3 - "$work" "$notices" <<'PY'
import json
from pathlib import Path
import shutil
import sys

work, notices = map(Path, sys.argv[1:])
report = json.loads((work / 'rust-licenses.json').read_text())
licenses = report['licenses']
if not licenses:
    raise SystemExit('No runtime licenses were resolved')
with (notices / 'Rust dependencies.txt').open('w', encoding='utf-8') as out:
    for license in licenses:
        print(license['name'], file=out)
        for entry in license['used_by']:
            package = entry['crate']
            print(f"  {package['name']} {package['version']}", file=out)
        print(license['text'], '\n', file=out)

packages = json.loads((work / 'metadata.json').read_text())['packages']
font_manifest = Path(next(p['manifest_path'] for p in packages if p['name'] == 'rune-text-fonts'))
shutil.copyfile(font_manifest.parents[2] / 'THIRD_PARTY_NOTICES.md', notices / 'Rune-THIRD_PARTY_NOTICES.md')
for name in ['Inter-LICENSE.txt', 'IBMPlexMono-LICENSE.txt']:
    shutil.copyfile(font_manifest.parent / 'assets' / name, notices / name)

manifold = {p['id'] for p in packages if p['name'] == 'manifold-csg-sys'}
messages = (json.loads(line) for line in (work / 'build.jsonl').read_text().splitlines())
out_dir = next(Path(m['out_dir']) for m in messages if m.get('reason') == 'build-script-executed' and m['package_id'] in manifold)
shutil.copyfile(out_dir / 'manifold-src' / 'LICENSE', notices / 'Manifold-LICENSE.txt')
# CMake can fetch native source deps that do not appear in Cargo's package graph.
for vendor in sorted((out_dir / 'build' / '_deps').glob('*-src')):
    for notice in sorted(vendor.glob('LICENSE*')) + sorted(vendor.glob('NOTICE*')):
        if notice.is_file():
            shutil.copyfile(notice, notices / f'{vendor.name}-{notice.name}')
PY

codesign --force --sign - "$app"
codesign --verify --strict "$app"
archive="$target/Scadence-macOS-arm64.zip"
rm -f "$archive"
ditto -c -k --sequesterRsrc --keepParent "$app" "$archive"
printf '%s\n' "$archive"
