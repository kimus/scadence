#!/usr/bin/env python3
"""Native sketch edits, source safety, and downstream extrusion."""

import math
from pathlib import Path
import tempfile

from edge_checks import click, event, item, key, project, run, tap


def sketch(drawings):
    return '// scadence-model:1\nconst layout = sketch({ drawings: { ' + drawings + ' } });\n'


with tempfile.TemporaryDirectory() as work:
    tmp = Path(work)
    model = tmp / 'lines.scadence'
    source = sketch('bottom: line({ from: [-15,-10], to: [23,-10] }), '
                    'right: line({ from: [15,-10], to: [15,6] }), '
                    'top: line({ from: [15,10], to: [-15,10] }), '
                    'left: line({ from: [-15,10], to: [-15,-10] })')
    model.write_text(source)
    opened = [dict(t=.15, menu='file-open'), event(.35, 'file-dialog', path=str(model))]
    editing = opened + [tap(.83, 'model-item-sketch')]
    rect = item(run(tmp, 'open', editing, 1.14), 'preview-surface')['rect']

    def xy(x, y):
        return project(rect, (x, y, 0), (0, 0, 0), 50, pitch=-math.pi/2, yaw=0)

    def hover(t, x, y):
        x, y = xy(x, y)
        return event(t, 'move', x=x, y=y)

    def hint(view):
        return item(view, 'sketch-tool-hint')['text']

    extending = editing + [tap(1.23, 'model-sketch-extend'), hover(1.53, 15, 5)]
    assert 'Click to add' in hint(run(tmp, 'preview-extend', extending, 1.9))
    assert model.read_text() == source
    repaired = extending + [click(1.8, xy(15, 5)), key(2.36, 't'), hover(2.64, 21, -10)]
    assert 'Click to trim' in hint(run(tmp, 'preview-trim', repaired, 2.94))
    extruded = run(tmp, 'extend-trim-extrude', repaired + [click(2.92, xy(21, -10)),
        tap(3.50, 'sketch-exit'), click(3.76, xy(0, 0)), tap(4.01, 'model-extrude'),
        key(4.56, 'Enter'), dict(t=5.0, menu='file-save')], 5.55)
    saved = model.read_text()
    assert 'right: line({ from: [15,-10], to: [15,10]' in saved, saved
    assert 'bottom: line({ from: [-15,-10], to: [15,-10]' in saved, saved
    assert 'extrude(layout.face(' in saved and item(extruded, 'model-item-body'), saved

    model.write_text(source)
    run(tmp, 'escape', extending + [key(1.88, 'Escape'), dict(t=2.2, menu='file-save')], 2.6)
    assert model.read_text() == source
    run(tmp, 'undo', extending + [click(1.83, xy(15, 5)), key(2.38, 'z', cmd=True),
        dict(t=2.8, menu='file-save')], 3.2)
    assert model.read_text() == source

    split_source = sketch('probe: line({ from: [-22,0], to: [22,0] }), '
        'panel: rectangle({ at: [-7,-5], size: [14,10] })')
    model.write_text(split_source)
    trim_middle = editing + [key(1.23, 't'), hover(1.53, 0, 0)]
    run(tmp, 'split', trim_middle + [click(1.83, xy(0, 0)), dict(t=2.38, menu='file-save')], 2.8)
    saved = model.read_text()
    assert 'probe: line({ from: [-22,0], to: [-7,0] })' in saved, saved
    assert 'line_1: line({ from: [7,0], to: [22,0] })' in saved, saved
    assert 'panel: rectangle({ at: [-7,-5], size: [14,10] })' in saved

    dependent = split_source.replace(' } });', ', linked: line({ from: { edge: "probe.line", t: 0.1 }, to: [-18,8] }) } });')
    model.write_text(dependent)
    view = run(tmp, 'dependent', trim_middle + [click(1.83, xy(0, 0)), dict(t=2.38, menu='file-save')], 2.8)
    assert 'linked links to this line' in hint(view)
    assert model.read_text() == dependent

    model.write_text(sketch('probe: line({ from: [-16,0], to: [-10,0] }), '
        'opening: slot({ at: [0,0], width: 4, length: 10, angle: 0 })'))
    run(tmp, 'slot-boundary', editing + [tap(1.23, 'model-sketch-extend'),
        click(1.75, xy(-10.5, 0)), dict(t=2.3, menu='file-save')], 2.8)
    saved = model.read_text()
    assert 'probe: line({ from: [-16,0], to: [-5,0] })' in saved, saved
    assert 'opening: slot({ at: [0,0], width: 4, length: 10, angle: 0 })' in saved

print('Sketch Trim and Extend: preview, close and extrude, split, undo, Escape, dependent guard, rectangle and slot boundaries')
