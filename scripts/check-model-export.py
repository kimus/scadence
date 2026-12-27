#!/usr/bin/env python3
"""Run on macOS after cargo build -p scadence, with stock OpenSCAD for verification."""

import json
import math
import os
from pathlib import Path
from struct import iter_unpack, unpack_from
import subprocess
import tempfile
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from edge_checks import event, key, tap


BIN = Path('target/debug/scadence').resolve()
PEGBOARD = Path('examples/pegboard-finished.scadence').resolve()
OPENSCAD = os.environ.get('SCADENCE_TEST_OPENSCAD', 'openscad')
NS = {'m': 'http://schemas.microsoft.com/3dmanufacturing/core/2015/02'}


def scadence(*args):
    # The exporter itself must not need a third-party command on PATH.
    result = subprocess.run([BIN, *args], env={**os.environ, 'PATH': ''},
                            capture_output=True, timeout=60)
    assert result.returncode == 0, result.stderr.decode()
    return result.stdout.decode()


def desktop(work, actions, document=None, frames=240):
    script = work / 'actions.json'
    tree = work / 'elements.json'
    script.write_text(json.dumps(actions))
    scadence(*([document] if document else []), '--script', script, '--realtime',
             '--frames', str(frames), '--tree', tree)
    return json.loads(tree.read_text())['elements']


def read_stl(path):
    data = path.read_bytes()
    count, = unpack_from('<I', data, 80)
    assert len(data) == 84 + 50 * count
    return [(row[3:6], row[6:9], row[9:12]) for row in iter_unpack('<12fH', data[84:])]


def read_3mf(path):
    with ZipFile(path) as archive:
        part = '3D/3dmodel.model'
        assert ('/' + part).encode() in archive.read('_rels/.rels')
        assert b'3dmanufacturing-3dmodel+xml' in archive.read('[Content_Types].xml')
        model = ET.fromstring(archive.read(part))
    assert model.attrib['unit'] == 'millimeter'
    objects = model.findall('m:resources/m:object', NS)
    assert len(objects) == 1, 'hidden or intermediate body in package'
    assert [item.attrib['objectid'] for item in model.findall('m:build/m:item', NS)] == [objects[0].attrib['id']]
    vertices = [tuple(float(point.attrib[axis]) for axis in 'xyz')
                for point in objects[0].findall('m:mesh/m:vertices/m:vertex', NS)]
    return [tuple(vertices[int(face.attrib[f'v{i}'])] for i in (1, 2, 3))
            for face in objects[0].findall('m:mesh/m:triangles/m:triangle', NS)]


def read_stock_scad(path):
    stl = path.with_suffix('.stock.stl')
    result = subprocess.run([OPENSCAD, '--backend=CGAL', '--export-format', 'binstl',
                             '-o', stl, path], capture_output=True, timeout=90)
    assert result.returncode == 0, result.stderr.decode()
    return read_stl(stl)


def check_pegboard(mesh):
    points = [point for triangle in mesh for point in triangle]
    for i, expected in enumerate(((-100, 100), (-100, 100), (0, 4))):
        positions = [p[i] for p in points]
        assert math.isclose(min(positions), expected[0], abs_tol=.001)
        assert math.isclose(max(positions), expected[1], abs_tol=.001)

    def cross(a, b, x, y):
        return (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])

    triangles = [(a, b, c) for a, b, c in mesh if abs(cross(a, b, c[0], c[1])) > 1e-8]

    def passes_through(x, y):
        for a, b, c in triangles:
            if not (min(a[0], b[0], c[0]) <= x <= max(a[0], b[0], c[0])
                    and min(a[1], b[1], c[1]) <= y <= max(a[1], b[1], c[1])):
                continue
            signs = [cross(a, b, x, y), cross(b, c, x, y), cross(c, a, x, y)]
            if min(signs) >= -1e-7 or max(signs) <= 1e-7:
                return False
        return True

    assert not passes_through(0, 0), 'missing plate material'
    for column in range(5):
        for row in range(10):
            point = (-90 + 40 * column + 20 * (row % 2), -90 + 20 * row)
            assert passes_through(*point), f'blocked slot at {point}'


with tempfile.TemporaryDirectory() as directory:
    work = Path(directory)
    original = PEGBOARD.read_bytes()
    for index, (extension, read) in enumerate((('stl', read_stl), ('3mf', read_3mf), ('scad', read_stock_scad))):
        cli = work / f'cli.{extension}'
        scadence('export', PEGBOARD, '--output', cli)
        check_pegboard(read(cli))
        menu = work / f'menu.{extension}'
        view = desktop(work, [dict(t=.55, menu='file-export'),
                              event(.9, 'file-dialog', path=str(menu), filter_index=index)], PEGBOARD)
        assert any((e.get('text') or '').startswith('Exported geometry to ') for e in view)
        check_pegboard(read(menu))
    assert PEGBOARD.read_bytes() == original

    previous = work / 'previous.stl'
    previous.write_bytes(b'old output')
    desktop(work, [dict(t=.5, menu='file-export'), event(.8, 'file-dialog-cancel')], PEGBOARD, 120)
    desktop(work, [dict(t=.5, menu='file-export'), event(.8, 'file-dialog', path=str(previous)),
                   tap(1., 'export-cancel')], PEGBOARD, 120)
    assert previous.read_bytes() == b'old output'
    generated = work / 'generated.scadence'
    exported_scad = work / 'cli.scad'
    message = scadence('export', exported_scad, '--output', generated)
    assert 'No editable feature history' in message
    exported_scad.unlink()
    (work / 'cli.stock.stl').unlink()
    detached = work / 'moved'
    detached.mkdir()
    native = generated.rename(detached / 'portable.scadence')
    assert list(detached.iterdir()) == [native]
    view = desktop(work, [tap(.7, 'model-history-toggle'), tap(1., 'model-item-imported')], native)
    texts = [e.get('text') or '' for e in view]
    assert 'Embedded mesh · no editable feature history' in texts
    assert any(e.get('key') == 'model-item-imported' for e in view)
    assert not any(e.get('key') == 'model-extrude' for e in view)
    stl = work / 'reopened.stl'
    scadence('export', native, '--output', stl)
    check_pegboard(read_stl(stl))

    source = work / 'custom.scad'
    code = 'wide = false;\ndepth = 5;\ncube([wide ? 12 : 8, depth, 4]);\n'
    source.write_text(code)
    imported = work / 'desktop-import.scadence'
    actions = [dict(t=.25, menu='file-open'), event(.55, 'file-dialog', path=str(source)),
               dict(t=.9, focus_key='source-editor'), key(1., 'a', cmd=True),
               event(1.15, 'paste', text=code.replace('depth = 5', 'depth = 7')),
               tap(1.55, 'customize-toggle'), tap(1.85, 'parameter-wide'),
               dict(t=2.15, menu='file-export'), event(2.5, 'file-dialog', path=str(imported))]
    view = desktop(work, actions, frames=260)
    assert any('No editable feature history' in (e.get('text') or '') for e in view)
    assert any('custom.scad*' in (e.get('text') or '') for e in view)
    assert source.read_text() == code
    customized_stl = work / 'customized.stl'
    scadence('export', imported, '--output', customized_stl)
    points = [point for triangle in read_stl(customized_stl) for point in triangle]
    assert [max(point[i] for point in points) for i in range(3)] == [12, 7, 4]
    assert not list(work.glob('.scadence-export-*'))

print('CLI and desktop exports passed: STL, 3MF, stock OpenSCAD, all 50 slots, and cancellation.')
print('OpenSCAD import passed: portable pegboard, unsaved edits, and Customize overrides.')
