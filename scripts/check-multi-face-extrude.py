#!/usr/bin/env python3
"""Extrude compatible faces together before and during a draft."""

import math
from pathlib import Path
import tempfile

from edge_checks import absent, click, event, item, key, project, run, selection, tap


with tempfile.TemporaryDirectory() as work:
    tmp = Path(work)
    model = tmp / 'block.scadence'
    source = '// scadence-model:1\nconst blank = box({ size: [30,30,10] });\n'
    model.write_text(source)
    start = [dict(t=.15, menu='file-open'), event(.35, 'file-dialog', path=str(model))]
    rect = item(run(tmp, 'open', start, 1.15), 'preview-surface')['rect']
    center = (15, 15, 5)
    radius = math.hypot(*center)
    top = project(rect, (15, 14, 10), center, radius)
    right = project(rect, (30, 13, 4), center, radius)
    pick = start + [click(1.05, top)]
    preselect = pick + [dict(t=1.28, hold='shift'), click(1.41, right), dict(t=1.59, hold='')]
    picked = run(tmp, 'preselect', preselect, 1.85)
    assert selection(picked) == '2 faces' and item(picked, 'model-extrude-arrow')
    both_source = ['extrude(blank.face("top"), { distance: 10 })',
                   'extrude(body_1.face("right"), { distance: 10 })']
    run(tmp, 'extrude-both', preselect + [tap(1.91, 'model-extrude'), key(2.56, 'Enter'),
        dict(t=2.91, menu='file-save')], 3.32)
    assert all(step in model.read_text() for step in both_source), model.read_text()

    model.write_text(source)
    draft = pick + [tap(1.46, 'model-extrude'), click(2.16, right)]
    pending = run(tmp, 'add-face', draft + [dict(t=2.85, menu='file-save')], 3.28)
    assert selection(pending) == '2 faces' and item(pending, 'model-extrude-distance')
    assert model.read_text() == source

    moved_right = project(rect, (40, 13, 4), center, radius)
    removed = run(tmp, 'remove-face', draft + [click(2.87, moved_right)], 3.47)
    assert selection(removed) == '1 face' and item(removed, 'model-extrude-distance')
    applied = run(tmp, 'apply-and-save', draft + [key(2.85, 'Enter'),
                  dict(t=3.19, menu='file-save')], 3.66)
    assert absent(applied, 'model-extrude-distance')
    assert all(step in model.read_text() for step in both_source), model.read_text()

    model.write_text(source)
    run(tmp, 'undo-both', draft + [key(2.85, 'Enter'), key(3.35, 'z', cmd=True),
        dict(t=3.75, menu='file-save')], 4.18)
    assert model.read_text() == source

print('Extrude: preselect, add and remove faces in a live draft, one distance and one undo')
