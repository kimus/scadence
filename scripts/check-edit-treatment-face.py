#!/usr/bin/env python3
"""macOS: edit the earlier treatment that created the picked face."""

import math
from pathlib import Path
import tempfile

from edge_checks import absent, click, event, field, item, project, run, selection, tap


SOURCE = '''// scadence-model:1
const blank = box({ at: [-30,-20,0], size: [60,40,12] });
const curved = fillet(blank, { edges: [blank.edge("front","left"), blank.edge("front","right"), blank.edge("back","left"), blank.edge("back","right")], radius: 4 });
const bevel = chamfer(curved, { seam: ["top", "front"], distance: 3 });
const rounded = fillet(bevel, { seam: ["top", "right"], radius: 3 });
'''

with tempfile.TemporaryDirectory() as work:
    tmp = Path(work)
    model = tmp / 'treatments.scadence'
    model.write_text(SOURCE)
    opened = [dict(t=.15, menu='file-open'), event(.35, 'file-dialog', path=str(model))]
    view = run(tmp, 'open', opened, 1.15)
    rect = item(view, 'preview-surface')['rect']
    fr = (0,0,6)
    radius = math.hypot(30,20,6)

    def at(point):
        return project(rect, point, fr, radius)

    old = opened + [click(1.13, at((0,-18.5,10.5)))]
    picked = run(tmp, 'earlier-bevel', old, 1.62)
    assert selection(picked) == '1 face'
    assert item(picked, 'model-edit-edge-treatment')['label'] == 'Edit Chamfer'
    edit = old + [tap(1.67,'model-edit-edge-treatment')] + field(2.06,'chamfer-distance','2.5')
    finished = run(tmp,'changed-only-the-bevel',edit+[dict(t=3.09,menu='file-save')],3.84)
    assert model.read_text() == SOURCE.replace('distance: 3','distance: 2.5')
    assert any((e.get('text') or '').startswith('Rendered ') for e in finished)

    model.write_text(SOURCE)
    run(tmp, 'undo-earlier-edit', edit + [event(3.12,'key',name='z',cmd=True),
        dict(t=3.55,menu='file-save')],4.15)
    assert model.read_text() == SOURCE
    model.write_text(SOURCE.replace('distance: 3','distance: 2.5'))

    arc = 3*(1-1/math.sqrt(2))
    latest = run(tmp, 'newer-fillet', opened+[click(1.13, at((30-arc,0,12-arc)))], 1.63)
    assert selection(latest) == '1 face'
    assert item(latest, 'model-edit-edge-treatment')['label'] == 'Edit Fillet'

    unchanged = run(tmp, 'untreated-top', opened + [click(1.13,at((0,0,12)))], 1.62)
    assert selection(unchanged) == '1 face' and absent(unchanged, 'model-edit-edge-treatment')

print('Treatment face editing: earlier bevel, later fillet, no guess on untreated face')
