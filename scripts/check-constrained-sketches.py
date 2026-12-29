#!/usr/bin/env python3
"""Native constrained bracket, dimension conflict, save, and reopen checks."""

import math
from pathlib import Path
import tempfile

from edge_checks import click, event, item, key, project, run, tap


def texts(tree):
    return [e['text'] for e in tree if e.get('text')]


def field(t, name, value):
    return [tap(t, name), key(t + .10, 'a', cmd=True),
            event(t + .20, 'paste', text=value), key(t + .36, 'Enter')]


def opening(path):
    return [dict(t=.15, menu='file-open'), event(.35, 'file-dialog', path=str(path))]


with tempfile.TemporaryDirectory() as work:
    tmp = Path(work)
    board = tmp / 'bracket.scadence'
    source = Path('examples/constrained-bracket.scadence').read_text()
    initial = source.replace('    matchRadius: equal({refs:["h1","h2"]}),\n', '')
    board.write_text(initial)
    begin = opening(board)
    enter = begin + [tap(.92, 'model-item-sketch'), tap(1.27, 'sketch-constraints-mode')]
    probe = run(tmp, 'constraint-mode', enter, 1.65, size=(1440, 900))
    assert any('Under-constrained' in t for t in texts(probe)), texts(probe)
    rect = item(probe, 'preview-surface')['rect']

    def xy(x, y):
        return project(rect, (x, y, 0), (30, 17.5, 2.5), math.hypot(30, 17.5, 2.5),
                       pitch=-math.pi / 2, yaw=0)

    holes = [click(1.75, xy(12, 19)), dict(t=1.96, hold='shift'),
             click(2.12, xy(48, 19)), dict(t=2.24, hold='')]
    bound = run(tmp, 'equal-holes', enter + holes + [tap(2.52, 'add-constraint-equal'),
                dict(t=3.10, menu='file-save')], 3.65, size=(1440, 900))
    assert any('Fully constrained' in t for t in texts(bound)), texts(bound)
    saved = board.read_text()
    assert 'equal({ refs: ["h1", "h2"] })' in saved, saved
    board.write_text(initial)
    undone = run(tmp, 'one-undo', enter + holes + [tap(2.52, 'add-constraint-equal'),
                 key(3.00, 'z', cmd=True), dict(t=3.45, menu='file-save')], 3.98, size=(1440, 900))
    assert board.read_text() == initial
    assert any('Under-constrained' in t for t in texts(undone)), texts(undone)
    board.write_text(saved)

    params = begin + [tap(1.12, 'model-parameters-toggle')]
    changed = run(tmp, 'resize-parameter', params + field(1.55, 'model-parameter-width', '84') +
                  [dict(t=2.65, menu='file-save')], 3.25, size=(1440, 900))
    assert any(t.startswith('Rendered ') for t in texts(changed)), texts(changed)
    after = board.read_text()
    assert 'width = parameter(84,' in after and 'value:width' in after and 'extrude(profile.face' in after, after
    reopened = run(tmp, 'reopen-model', enter, 1.8, size=(1440, 900))
    assert any('Fully constrained' in t for t in texts(reopened)), texts(reopened)
    assert any(t.startswith('Rendered ') for t in texts(reopened)), texts(reopened)

    # The width is already driven by Parameters. A second incompatible width must not commit.
    conflict_rect = item(reopened, 'preview-surface')['rect']
    bottom = project(conflict_rect, (42, 0, 0), (42, 17.5, 2.5), math.hypot(42, 17.5, 2.5),
                     pitch=-math.pi / 2, yaw=0)
    rejected = run(tmp, 'reject-conflict', enter + [click(1.75, bottom), tap(2.10, 'add-constraint-length')]
                   + field(2.43, 'constraint-value', '50') + [dict(t=3.15, menu='file-save')],
                   3.66, size=(1440, 900))
    error = item(rejected, 'constraint-error')['text']
    assert 'did not solve' in error and 'width' in error, error
    assert board.read_text() == after

    # Make the next parameter change conflict with an otherwise redundant width.
    guarded = after.replace('constraints: {', 'constraints: {\n    checkWidth: length({refs:["bottom"],value:84}),', 1)
    board.write_text(guarded)
    fail_width = params + field(1.55, 'model-parameter-width', '85')
    stale = run(tmp, 'retain-last-good', fail_width, 2.85, size=(1440, 900))
    assert any('Last good preview (stale)' in t for t in texts(stale)), texts(stale)
    repaired = run(tmp, 'repair-conflict', fail_width + [tap(2.42, 'model-item-sketch'),
                   tap(2.79, 'sketch-constraints-mode'), tap(3.13, 'constraint-row-checkWidth'),
                   tap(3.47, 'constraint-remove'), dict(t=4.14, menu='file-save')],
                   4.72, size=(1440, 900))
    assert any('Fully constrained' in t for t in texts(repaired)), texts(repaired)
    assert any(t.startswith('Rendered ') for t in texts(repaired)), texts(repaired)
    assert 'checkWidth' not in board.read_text() and 'parameter(85,' in board.read_text()

    curve = tmp / 'arc.scadence'
    curve.write_text('''// scadence-model:1
const radius = parameter(5, { label: "Radius" });
const profile = sketch({drawings:{
    base:line({from:[-10,0],to:[10,0],construction:true}),
    shoulder:arc({at:[0,5],from:[0,0],to:[5,5]}),
},constraints:{
    a:fixed({refs:["base.from"]}), b:fixed({refs:["base.to"]}),
    x:offsetX({refs:["base.from","shoulder.center"],value:10}),
    start:vertical({refs:["shoulder.center","shoulder.from"]}),
    end:horizontal({refs:["shoulder.center","shoulder.to"]}),
    radius:radius({refs:["shoulder"],value:radius}),
    tangent:tangent({refs:["base","shoulder"]}),
}});
''')
    arc = opening(curve)
    # With no solid the sketch framing is centered on the plane origin at radius 50.
    draw = arc + [tap(.91, 'model-item-sketch')]
    drawing_board = run(tmp, 'sketch-tool-framing', draw, 1.31, size=(1440, 900))
    draw_rect = item(drawing_board, 'preview-surface')['rect']

    def sketch_xy(x, y):
        return project(draw_rect, (x, y, 0), (0, 0, 0), 50, pitch=-math.pi / 2, yaw=0)

    tool_source = curve.read_text()
    run(tmp, 'draw-curves', draw + [tap(1.37, 'model-circle'), click(1.63, sketch_xy(-17, 15)),
        click(1.90, sketch_xy(-12, 15)), tap(2.22, 'model-arc'), click(2.49, sketch_xy(15, 15)),
        click(2.76, sketch_xy(21, 15)), click(3.03, sketch_xy(15, 21)),
        dict(t=3.45, menu='file-save')], 4.12, size=(1440, 900))
    assert 'circle_1: circle(' in curve.read_text() and 'arc_1: arc(' in curve.read_text(), curve.read_text()
    curve.write_text(tool_source)
    curved = run(tmp, 'tangent-arc', arc + [tap(1.03, 'model-parameters-toggle')]
                 + field(1.42, 'model-parameter-radius', '8') + [tap(2.27, 'model-item-sketch'),
                 tap(2.64, 'sketch-constraints-mode'), dict(t=3.10, menu='file-save')],
                 3.63, size=(1440, 900))
    assert any('Fully constrained' in t for t in texts(curved)), texts(curved)
    assert 'parameter(8,' in curve.read_text() and 'tangent({refs:' in curve.read_text()

    # Queue edits in a previously valid tab, then open a separate constrained sketch.
    # Its active report must come from its own model, not the previous bracket revision.
    board.write_text(guarded)
    second_tab = run(tmp, 'switch-during-solve', params + field(1.44, 'model-parameter-width', '85')
                     + [dict(t=1.98, menu='file-open'), event(2.15, 'file-dialog', path=str(curve)),
                        tap(2.80, 'model-item-sketch'), tap(3.12, 'sketch-constraints-mode')],
                     3.80, size=(1440, 900))
    messages = texts(second_tab)
    assert any('Fully constrained' in t for t in messages), messages
    assert not any('checkWidth' in t or 'Last good preview (stale)' in t for t in messages), messages

print('Constrained sketch: equal holes, parameter resize, save/reopen, conflict repair, and tangent arc')
