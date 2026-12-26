#!/usr/bin/env python3
"""Treat four outside top edges without touching the extruded slot opening."""

import math
from pathlib import Path
import tempfile

from edge_checks import click, event, field, item, key, project, run, selection, tap

SOURCE = '''// scadence-model:1
const sketch = sketch({ drawings: {
    plate: rectangle({ at: [0,0], size: [40,25] }),
    opening: slot({ at: [20,12], width: 6, length: 18, angle: 0 }),
} });
const body = extrude(sketch.face({ paths: [
    [["plate.bottom","plate.bottom@0","plate.bottom@1"],
     ["plate.right","plate.bottom@1","plate.right@1"],
     ["plate.top","plate.right@1","plate.top@1"],
     ["plate.left","plate.top@1","plate.bottom@0"]],
    [["opening.end","opening.end@0","opening.end@1"],
     ["opening.upper","opening.end@1","opening.start@0"],
     ["opening.start","opening.start@0","opening.lower@0"],
     ["opening.lower","opening.lower@0","opening.end@0"]],
] }), { distance: 6 });
'''

with tempfile.TemporaryDirectory() as work:
    tmp = Path(work)
    model = tmp / 'slotted.scadence'
    model.write_text(SOURCE)
    start = [dict(t=.15, menu='file-open'), event(.35, 'file-dialog', path=str(model))]
    view = run(tmp, 'open', start, 1.15)
    assert any((e.get('text') or '').startswith('Rendered ') for e in view)
    rect = item(view, 'preview-surface')['rect']
    points = [project(rect, (x, y, 6), (20, 12.5, 3), math.hypot(20, 12.5, 3),
                      pitch=-math.pi/2, yaw=0)
              for x, y in [(20, 0), (40, 12.5), (20, 25), (0, 12.5)]]
    picked = start + [event(.83, 'drag', x=1000, y=700, dx=50, dy=-94, dur=.22),
                      click(1.13, points[0]), dict(t=1.36, hold='shift')]
    picked += [click(1.53 + i*.27, p) for i, p in enumerate(points[1:])]
    picked += [dict(t=2.21, hold='')]
    tools = run(tmp, 'outside-edges', picked, 2.45)
    assert selection(tools) == '4 edges', selection(tools)
    assert item(tools, 'model-chamfer') and item(tools, 'model-fillet')
    for kind, prop in [('chamfer', 'distance'), ('fillet', 'radius')]:
        model.write_text(SOURCE)
        done = run(tmp, kind, picked + [tap(2.42, f'model-{kind}')] +
                   field(2.85, f'{kind}-{prop}', '1') + [dict(t=3.96, menu='file-save')], 4.65)
        treatment = model.read_text().split(f'{kind}(body,', 1)[1]
        assert all(f'plate.{side}' in treatment for side in ['bottom', 'right', 'top', 'left'])
        assert 'opening.' not in treatment
        assert any((e.get('text') or '').startswith('Rendered ') for e in done)

        inside = project(rect, (20, 15, 6), (20, 12.5, 3), math.hypot(20, 12.5, 3),
                         pitch=-math.pi/2, yaw=0)
        pick_inside = start + [event(.83, 'drag', x=1000, y=700, dx=50, dy=-94, dur=.22),
                              click(1.13, inside), tap(1.57, 'model-select-slot-rim')]
        selected = run(tmp, f'{kind}-inside-selected', pick_inside, 1.99)
        assert selection(selected) == '4 edges', selection(selected)
        assert item(selected, 'model-chamfer') and item(selected, 'model-fillet')
        done = run(tmp, f'{kind}-inside', pick_inside + [tap(2.07, f'model-{kind}')] +
                   field(2.48, f'{kind}-{prop}', '0.6') + [dict(t=3.55, menu='file-save')], 4.25)
        finished = model.read_text()
        assert 'rim: { extrusion: body, drawing: "opening" }' in finished, finished
        assert any((e.get('text') or '').startswith('Rendered ') for e in done)

        corner = project(rect, (40, 0, 2), (20, 12.5, 3), math.hypot(20, 12.5, 3))
        corner_pick = start + [click(1.40, corner)]
        chosen = run(tmp, f'{kind}-corner-selected', corner_pick, 1.77)
        assert selection(chosen) == '1 edge', selection(chosen)
        assert item(chosen, 'model-chamfer') and item(chosen, 'model-fillet')
        rounded = run(tmp, f'{kind}-corner', corner_pick + [tap(1.81, f'model-{kind}')] +
                      field(2.24, f'{kind}-{prop}', '0.75') + [dict(t=3.25, menu='file-save')], 3.95)
        assert 'seam: ["corner", ["plate.bottom"' in model.read_text(), model.read_text()
        assert any((e.get('text') or '').startswith('Rendered ') for e in rounded)
        model.write_text(finished)

        cap = project(rect, (7, 5, 6), (20, 12.5, 3), math.hypot(20, 12.5, 3),
                      pitch=-math.pi/2, yaw=0)
        pull = start + [event(.83, 'drag', x=1000, y=700, dx=50, dy=-94, dur=.22),
                        click(1.13, cap), tap(1.61, 'model-extrude')]
        draft = run(tmp, f'extrude-after-{kind}-draft', pull, 2.15)
        assert item(draft, 'model-extrude-distance')
        submit = pull + [dict(t=2.22, focus_key='input'), key(2.32, 'a', cmd=True),
                         event(2.42, 'paste', text='3'), dict(t=2.56, focus_key='preview-surface'),
                         key(2.91, 'Enter'), dict(t=3.45, menu='file-save')]
        pulled = run(tmp, f'extrude-after-{kind}', submit, 4.12)
        saved = model.read_text()
        binding = next(line.split()[1] for line in finished.splitlines() if 'rim: { extrusion:' in line)
        assert f'extrude({binding}.face("top"), {{ distance: 3 }})' in saved, saved
        assert finished.strip() in saved and any((e.get('text') or '').startswith('Rendered ') for e in pulled)

        model.write_text(finished)
        wall = project(rect, (40, 12.5, 2.4), (20, 12.5, 3), math.hypot(20, 12.5, 3))
        wall_pick = start + [click(1.33, wall)]
        selected_wall = run(tmp, f'extrude-wall-after-{kind}-pick', wall_pick, 1.65)
        assert selection(selected_wall) == '1 face' and item(selected_wall, 'model-extrude-arrow')
        wall_draft = wall_pick + [tap(1.78, 'model-extrude')]
        moved = run(tmp, f'extrude-wall-after-{kind}', wall_draft + [
            dict(t=2.26, focus_key='input'), key(2.36, 'a', cmd=True),
            event(2.46, 'paste', text='3'), dict(t=2.62, focus_key='preview-surface'),
            key(2.98, 'Enter'), dict(t=3.48, menu='file-save')], 4.20)
        saved = model.read_text()
        assert f'extrude({binding}.face("right"), {{ distance: 3 }})' in saved, saved
        assert finished.strip() in saved and any((e.get('text') or '').startswith('Rendered ') for e in moved)

    # Refine the exact kind of signed straight-edge draft used on a slotted block.
    model.write_text(SOURCE)
    front = project(rect, (40,0,2), (20,12.5,3), math.hypot(20,12.5,3))
    back = project(rect, (40,25,2), (20,12.5,3), math.hypot(20,12.5,3))
    outward = project(rect, (41,-1,2), (20,12.5,3), math.hypot(20,12.5,3))
    corners = start + [click(1.33,front)]
    picked = run(tmp,'signed-corner-start',corners,1.79)
    x,y,w,h = item(picked,'model-edge-treatment-handle')['rect']
    draft = corners + [event(1.83,'drag',x=x+w/2,y=y+h/2,
                 dx=front[0]-outward[0],dy=front[1]-outward[1],dur=.26), click(2.69,back)]
    pending = run(tmp,'signed-second-corner',draft,3.33)
    assert selection(pending) == '2 edges' and item(pending,'chamfer-distance'), selection(pending)
    assert model.read_text() == SOURCE
    run(tmp,'apply-both-corners',draft+[key(3.43,'Enter'),dict(t=3.91,menu='file-save')],4.49)
    assert model.read_text().count('["corner",') == 2, model.read_text()

print('Slotted sketch extrusion: outside rim, inside lip, signed corners, and finished cap and wall pulls')
