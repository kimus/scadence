#!/usr/bin/env python3
"""Native proof: apply a circular rim treatment and batch all 50 slot rims."""

import math
from pathlib import Path
import tempfile

from edge_checks import click, event, field, item, key, project, run, selection, tap


with tempfile.TemporaryDirectory() as work:
    tmp = Path(work)
    board = tmp / 'board.scadence'
    board.write_text(Path('examples/pegboard-ui.scadence').read_text())
    start = [dict(t=.15, menu='file-open'), event(.35, 'file-dialog', path=str(board))]
    shape = run(tmp, 'board', start, 1.12)
    rect = item(shape, 'preview-surface')['rect']
    top = event(.83, 'drag', x=1000, y=700, dx=50, dy=-94, dur=.22)
    slot = project(rect, (-87.5,-90,4), (0,0,2), math.hypot(100,100,2), pitch=-math.pi/2, yaw=0)
    all_slots = start + [top, click(1.13, slot), tap(1.56, 'model-select-all-slot-rims')]
    picked = run(tmp, '50-rims', all_slots, 2.45)
    assert selection(picked) == '200 edges' and item(picked, 'model-chamfer') and item(picked, 'model-fillet')
    apply = all_slots + [tap(2.40, 'model-chamfer')] + field(2.83, 'chamfer-distance', '0.6')
    # The committed 50-rim Boolean can outlast the other fixtures in a debug build.
    done = run(tmp, 'batch-chamfer', apply + [dict(t=4.10, menu='file-save')], 12.)
    code = board.read_text()
    assert code.count(' = chamfer(')==1 and code.count('cut: result_')==50, code
    assert any((e.get('text') or '').startswith('Rendered ') for e in done), [e.get('text') for e in done if 'render' in (e.get('text') or '').lower()]
    reversed_batch = run(tmp, 'batch-history', start + [tap(1.10, 'model-history-toggle'),
                        tap(1.46, 'history-body-body_4')], 2.24)
    assert any(e.get('text') == '50 opening rims' for e in reversed_batch)

    circle = tmp / 'circle.scadence'
    circle.write_text('''// scadence-model:1
const blank = box({ at: [0,0,0], size: [40,30,6] });
const cutter = cylinder({ at: [12,12,-1], radius: 4, height: 8 });
const drilled = subtract(blank, cutter);
view({ items: { cutter: { visible: false } } });
''')
    opened = [dict(t=.15, menu='file-open'), event(.35, 'file-dialog', path=str(circle))]
    r = item(run(tmp, 'circle', opened, 1.11), 'preview-surface')['rect']
    arc = project(r, (12,8,6), (20,15,3), math.hypot(20,15,3), pitch=-math.pi/2, yaw=0)
    pick = opened + [top, click(1.13, arc)]
    picked = run(tmp, 'one-circular-edge', pick, 1.56)
    assert selection(picked)=='1 edge' and item(picked,'model-fillet')
    result = run(tmp, 'fillet-hole', pick + [tap(1.57,'model-fillet')] + field(2.05,'fillet-radius','1')
                 + [dict(t=3.12, menu='file-save')], 3.93)
    assert 'fillet(drilled, { rim: { cut: drilled, index: [0, 0] }, radius: 1 })' in circle.read_text()
    assert any((e.get('text') or '').startswith('Rendered ') for e in result)
    before = circle.read_text()
    open_edit = opened + [tap(1.02,'model-item-blank'), tap(1.31,'model-edit-edge-treatment')]
    result = run(tmp,'edit-from-viewport',open_edit + field(1.71,'fillet-radius','1.4')
                 + [dict(t=2.76,menu='file-save')],3.45)
    assert circle.read_text()==before.replace('radius: 1 });','radius: 1.4 });')
    assert any((e.get('text') or '').startswith('Rendered ') for e in result)

print('Opening treatments: one circular bore and one operation across 50 slot rims')
