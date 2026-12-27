#!/usr/bin/env python3
"""Run from the root on macOS after cargo build -p scadence."""

import json
import os
from pathlib import Path
from struct import unpack
import subprocess
import tempfile
from time import monotonic

from edge_checks import event, key, tap


BIN = Path('target/debug/scadence').resolve()
PEGBOARD = Path('examples/pegboard-movie.scadence').resolve()
HEADER = '// scadence-model:1\n'
BOX = 'const first = box({ size: [10, 10, 4] });\n'


def run(*args, timeout=60, **kwargs):
    # Both entry points must work without any commands on PATH.
    return subprocess.run([BIN, *args], capture_output=True, timeout=timeout,
                          env={**os.environ, 'PATH': ''}, **kwargs)


def find_box(file, end, name):
    while file.tell() < end:
        start = file.tell()
        size, kind = unpack('>I4s', file.read(8))
        if size == 1:
            size, = unpack('>Q', file.read(8))
        elif size == 0:
            size = end - start
        boundary = start + size
        assert file.tell() <= boundary <= end, kind
        if kind == name:
            return boundary
        file.seek(boundary)
    raise AssertionError(f'Missing MP4 box {name!r}')


def frame_count(path):
    with path.open('rb') as file:
        end = path.stat().st_size
        for name in (b'moov', b'trak', b'mdia', b'minf', b'stbl'):
            end = find_box(file, end, name)
        table = file.tell()
        find_box(file, end, b'stsd')
        file.read(8)  # Version, flags, and sample description count.
        _, codec = unpack('>I4s', file.read(8))
        assert codec == b'avc1', codec
        file.seek(table)
        find_box(file, end, b'stsz')
        _, _, samples = unpack('>III', file.read(12))
        return samples


def require_success(result):
    assert result.returncode == 0, result.stderr.decode()


with tempfile.TemporaryDirectory() as work:
    tmp = Path(work)

    def desktop(document, actions, seconds, expect_disabled=False):
        script = tmp / 'menu.json'
        script.write_text(json.dumps(actions))
        tree = tmp / 'menu.tree'
        result = run(document, '--script', script, '--realtime', '--frames', str(seconds * 60),
                     '--tree', tree, timeout=max(60, seconds + 15))
        if expect_disabled:
            assert result.returncode and b'menu item is disabled: file-export-build-movie' in result.stderr
            return
        require_success(result)
        return json.loads(tree.read_text())['elements']

    source = PEGBOARD.read_bytes()
    cli = tmp / 'pegboard-cli.mp4'
    started = monotonic()
    require_success(run('animate', PEGBOARD, '--output', cli, timeout=120))
    desktop_seconds = max(18, int((monotonic() - started) * 1.6) + 6)
    frames = frame_count(cli)
    assert frames > 300
    out = tmp / 'pegboard-menu.mp4'
    view = desktop(PEGBOARD, [dict(t=.6, menu='file-export-build-movie'),
                              event(.9, 'file-dialog', path=str(out))], desktop_seconds)
    assert any((e.get('text') or '').startswith('Build movie saved to ') for e in view)
    assert frame_count(out) == frames and PEGBOARD.read_bytes() == source

    small = tmp / 'small.scadence'
    small.write_text(HEADER + BOX)
    before = small.read_bytes()
    existing = tmp / 'existing.mp4'
    existing.write_bytes(b'previous movie')
    duplicate = run('animate', small, '--output', existing)
    assert duplicate.returncode and b'already exists' in duplicate.stderr
    assert existing.read_bytes() == b'previous movie'

    disabled = tmp / 'empty.scadence'
    disabled.write_text(HEADER)
    desktop(disabled, [dict(t=.6, menu='file-export-build-movie')], 1, expect_disabled=True)

    edited = HEADER + BOX + 'const next = box({ at: [20, 0, 0], size: [5, 5, 3] });\n'
    edited_file = tmp / 'edited.scadence'
    edited_file.write_text(edited)
    expected = tmp / 'edited.mp4'
    require_success(run('animate', edited_file, '--output', expected))
    view = desktop(small, [tap(.5, 'model-code'), dict(t=.72, focus_key='source-editor'),
                           key(.81, 'a', cmd=True), event(.9, 'paste', text=edited),
                           dict(t=1.3, menu='file-export-build-movie'),
                           event(1.6, 'file-dialog', path=str(existing)), tap(1.9, 'movie-replace')], 10)
    assert any((e.get('text') or '').startswith('Build movie saved to ') for e in view)
    assert any((e.get('text') or '').find('small.scadence*') != -1 for e in view)
    assert frame_count(existing) == frame_count(expected) and small.read_bytes() == before

    broken = HEADER + 'const first = box({ size: [1, 10, 10] });\n' + (
        'const eased = chamfer(first, { edges: [first.edge("top", "right")], distance: 2 });\n')
    prior_movie = existing.read_bytes()
    failure = run('--movie-worker', small, existing, 'replace', input=broken.encode())
    assert failure.returncode and b'Chamfer eased:' in failure.stderr
    assert existing.read_bytes() == prior_movie

    bad_destination = small / 'impossible.mp4'
    failure = run('animate', small, '--output', bad_destination)
    assert failure.returncode and b'Cannot record in' in failure.stderr and not bad_destination.exists()
    assert not list(tmp.glob('.scadence-movie-*'))

print('Movie CLI and menu passed: pegboard, unsaved edits, replacement, and failed exports.')
