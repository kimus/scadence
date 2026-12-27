#!/usr/bin/env python3
"""Treat the outer rim of a raised slot from its actual contour."""

import math
from pathlib import Path
import tempfile

from edge_checks import absent, click, event, item, key, project, run, selection, tap

SOURCE = '''// scadence-model:1
const outline = sketch({ drawings: {
    boss_profile: slot({ at: [20,15], width: 8, length: 20, angle: 0 }),
} });
const boss = extrude(outline, { distance: 8 });
'''

with tempfile.TemporaryDirectory() as work:
    tmp = Path(work)
    model = tmp / 'raised-slot.scadence'
    model.write_text(SOURCE)
    start = [dict(t=.15, menu='file-open'), event(.35, 'file-dialog', path=str(model))]
    view = run(tmp, 'open', start, 1.15)
    rect = item(view, 'preview-surface')['rect']
    fr = (20, 15, 4)
    radius = math.hypot(10, 4, 4)
    points = [project(rect, (x, y, 8), fr, radius, pitch=-math.pi/2, yaw=0)
              for x, y in [(10,15), (20,11), (30,15), (20,19)]]
    first = start + [event(.83,'drag',x=1000,y=700,dx=50,dy=-94,dur=.22), click(1.13, points[0])]
    completed = run(tmp, 'finish-selection', first + [tap(1.59, 'model-select-outer-rim')], 1.94)
    assert selection(completed) == '4 edges' and item(completed, 'model-chamfer')
    select = first + [dict(t=1.36,hold='shift')]
    select += [click(1.53 + .27*i, p) for i,p in enumerate(points[1:])]
    select += [dict(t=2.21, hold='')]
    picked = run(tmp, 'outer-loop', select, 2.45)
    assert selection(picked) == '4 edges', selection(picked)
    assert item(picked, 'model-chamfer') and item(picked, 'model-fillet')
    assert item(picked, 'model-edge-treatment-handle')
    for kind, field in [('chamfer','distance'), ('fillet','radius')]:
        model.write_text(SOURCE)
        draft = select + [tap(2.42, f'model-{kind}'), dict(t=2.86, focus_key=f'{kind}-{field}'),
                          key(2.98, 'a', cmd=True), event(3.08, 'paste', text='1')]
        preview = run(tmp, f'{kind}-preview', draft, 3.55)
        assert item(preview, f'{kind}-{field}') and absent(preview, f'{kind}-error')
        assert model.read_text() == SOURCE
        applied = run(tmp, f'{kind}-applied', draft + [key(3.62,'Enter'),
                      dict(t=4.0,menu='file-save')], 4.55)
        assert absent(applied, f'{kind}-{field}') and absent(applied, f'{kind}-error')
        assert f'{kind}(boss, {{ rim: {{ face: "top", loop: "outer" }}, {field}: 1 }});' in model.read_text()

print('Planar rims: pick all four slot edges, preview Chamfer and Fillet, and commit a stable outer rim')
