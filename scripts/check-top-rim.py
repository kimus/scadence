#!/usr/bin/env python3
"""Select the rounded pegboard's complete outside rim and treat it in the UI."""

import math
from pathlib import Path
import tempfile

from edge_checks import absent, click, event, field, item, project, run, selection, tap


source = Path('.data/example/pegboard-ui.scadence').read_text()
with tempfile.TemporaryDirectory() as directory:
    work = Path(directory)
    model = work / 'rim.scadence'
    model.write_text(source)
    start = [dict(t=.15, menu='file-open'), event(.35, 'file-dialog', path=str(model))]
    view = run(work, 'open', start, 1.15)
    rect = item(view, 'preview-surface')['rect']
    corner = 94 + 6 / math.sqrt(2)
    points = [(0,-100), (100,0), (0,100), (-100,0)]
    points += [(x*corner,y*corner) for x in (-1,1) for y in (-1,1)]
    pixels = [project(rect, (x,y,4), (0,0,2), math.hypot(100,100,2), pitch=-math.pi/2, yaw=0)
              for x,y in points]
    top = event(.83, 'drag', x=1000, y=700, dx=50, dy=-94, dur=.22)
    one = start + [top, click(1.13, pixels[0])]
    partial_view = run(work, 'partial', one, 1.51)
    assert selection(partial_view) == '1 edge' and item(partial_view, 'model-chamfer')
    assert item(partial_view, 'model-fillet') and item(partial_view, 'model-select-outer-rim')
    for kind, prop in [('chamfer', 'distance'), ('fillet', 'radius')]:
        treat_one = one + [tap(1.59, f'model-{kind}')] + field(2.06, f'{kind}-{prop}', '1')
        treated = run(work, f'one-straight-seam-{kind}', treat_one + [dict(t=3.09, menu='file-save')], 3.8)
        assert f'{kind}(result_2, {{ seam: ["top", "front"], {prop}: 1 }})' in model.read_text()
        assert any((e.get('text') or '').startswith('Rendered ') for e in treated)
        reopened = run(work, f'reopen-straight-seam-{kind}',
                       start + [tap(1.02, 'model-history-toggle'), tap(1.30, 'history-body-body_4')], 1.94)
        assert any(e.get('text') == 'Top · front' for e in reopened)
        assert item(reopened, f'history-{prop}-body_4')
        model.write_text(source)
    oblique = project(rect, (0,-100,4), (0,0,2), math.hypot(100,100,2))
    assisted = start + [click(1.13, oblique), tap(1.54, 'model-select-outer-rim')]
    completed = run(work, 'complete-from-oblique', assisted, 2.3)
    assert selection(completed) == '8 edges'
    assert item(completed, 'model-chamfer') and item(completed, 'model-fillet')
    assert absent(completed, 'model-select-outer-rim')
    assert model.read_text() == source
    slot = project(rect, (-87.5,-90,4), (0,0,2), math.hypot(100,100,2), pitch=-math.pi/2, yaw=0)
    slot_pick = start + [top, click(1.13, slot)]
    opening = run(work, 'slot-is-not-outer-rim', slot_pick, 1.51)
    assert selection(opening) == '1 edge' and absent(opening, 'model-select-outer-rim')
    assert item(opening, 'model-select-slot-rim')
    full_slot = slot_pick + [tap(1.54, 'model-select-slot-rim')]
    selected_slot = run(work, 'full-slot', full_slot, 2.2)
    assert selection(selected_slot) == '4 edges' and item(selected_slot, 'model-chamfer')
    end = project(rect, (-90,-82.5,4), (0,0,2), math.hypot(100,100,2), pitch=-math.pi/2, yaw=0)
    end_pick = start + [top, click(1.13, end)]
    end_selected = run(work, 'one-curved-edge', end_pick, 1.53)
    assert selection(end_selected) == '1 edge' and item(end_selected, 'model-select-slot-rim')
    assert item(end_selected, 'model-fillet') and item(end_selected, 'model-chamfer')
    full = one + [dict(t=1.42, hold='shift')]
    full += [click(1.56+i*.30, p) for i,p in enumerate(pixels[1:])]
    full += [dict(t=3.55, hold='')]
    picked = run(work, 'full-rim', full, 3.78)
    assert selection(picked) == '8 edges', selection(picked)
    assert item(picked, 'model-chamfer') and item(picked, 'model-fillet')
    for kind, prop in [('chamfer','distance'), ('fillet','radius')]:
        model.write_text(source)
        apply = full + [tap(3.84, f'model-{kind}')] + field(4.24, f'{kind}-{prop}', '1')
        done = run(work, kind, apply + [dict(t=5.37, menu='file-save')], 6.4)
        assert f'{kind}(result_2, {{ rim: "top", {prop}: 1 }})' in model.read_text()
        assert any((e.get('text') or '').startswith('Rendered ') for e in done)
        model.write_text(source)
        apply_slot = full_slot + [tap(2.17, f'model-{kind}')] + field(2.66, f'{kind}-{prop}', '0.6')
        done = run(work, f'{kind}-slot', apply_slot + [dict(t=3.64, menu='file-save')], 4.65)
        assert f'{kind}(result_2, {{ rim: {{ cut: result_2, index: [0, 0] }}, {prop}: 0.6 }})' in model.read_text()
        assert any((e.get('text') or '').startswith('Rendered ') for e in done)

        model.write_text(source)
        apply_end = end_pick + [tap(1.57, f'model-{kind}')] + field(2.06, f'{kind}-{prop}', '0.6')
        done = run(work, f'{kind}-one-arc', apply_end + [dict(t=3.12, menu='file-save')], 4.12)
        assert f'{kind}(result_2, {{ rim: {{ cut: result_2, index: [0, 0], end: "end" }}, {prop}: 0.6 }})' in model.read_text()
        assert any((e.get('text') or '').startswith('Rendered ') for e in done)
        reopened = run(work, f'reopen-{kind}-one-arc', start + [
            tap(1.02, 'model-history-toggle'), tap(1.30, 'history-body-body_4')], 1.94)
        assert any(e.get('text') == 'Rounded slot end' for e in reopened)

print('Top edges: fillet or chamfer a straight seam, the outer rim, a slot rim, or one curved slot end')
