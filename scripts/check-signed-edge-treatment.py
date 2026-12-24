#!/usr/bin/env python3
"""macOS signed drag regression for a selected box edge."""

import math
from pathlib import Path
import tempfile

from edge_checks import absent, click, event, item, key, project, run, selection


with tempfile.TemporaryDirectory() as work:
    tmp = Path(work)
    model = tmp / 'edge.scadence'
    source = '// scadence-model:1\nconst blank = box({ at: [0,0,0], size: [30,30,10] });\n'
    model.write_text(source)
    start = [dict(t=.15, menu='file-open'), event(.35, 'file-dialog', path=str(model))]
    opened = run(tmp, 'open', start, 1.15)
    rect = item(opened, 'preview-surface')['rect']
    fr = (15,15,5)
    radius = math.hypot(*fr)
    edge = project(rect, (15,0,10), fr, radius)
    outward = project(rect, (15,-1,11), fr, radius)
    dx,dy = (outward[0]-edge[0],outward[1]-edge[1])
    selected = start + [click(1.05, edge)]
    picked = run(tmp,'selected',selected,1.52)
    assert selection(picked)=='1 edge'
    x,y,w,h = item(picked,'model-edge-treatment-handle')['rect']
    hx,hy=x+w/2,y+h/2

    def drag(t, sign):
        return event(t,'drag',x=hx,y=hy,dx=dx*sign,dy=dy*sign,dur=.26)

    pull = selected+[drag(1.54,1)]
    pending = run(tmp,'pull-draft',pull+[dict(t=2.44,menu='file-save')],2.96)
    assert item(pending,'fillet-radius') and absent(pending,'chamfer-distance')
    assert model.read_text()==source
    cancelled = run(tmp,'cancel',pull+[key(2.40,'Escape'),dict(t=2.78,menu='file-save')],3.24)
    assert absent(cancelled,'fillet-radius') and model.read_text()==source
    committed = run(tmp,'pull-applied',pull+[key(2.48,'Enter'),dict(t=2.88,menu='file-save')],3.55)
    assert 'fillet(blank, { edges: [blank.edge("top", "front")], radius:' in model.read_text(),model.read_text()
    assert absent(committed,'fillet-radius')

    model.write_text(source)
    reverse = pull+[drag(2.51,-2)]
    pushed = run(tmp,'cross-zero',reverse,3.38)
    assert item(pushed,'chamfer-distance') and absent(pushed,'fillet-radius')
    applied = run(tmp,'push-applied',reverse+[key(3.43,'Enter'),dict(t=3.88,menu='file-save')],4.49)
    assert 'chamfer(blank, { edges: [blank.edge("top", "front")], distance:' in model.read_text(),model.read_text()
    assert absent(applied,'chamfer-distance')

print('Edge drag: pull to fillet, cross zero to chamfer, verify preview before applying, Escape cancels')
