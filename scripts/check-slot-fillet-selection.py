#!/usr/bin/env python3
"""Select a slot's rounded lip, edit its Fillet, and move the underlying slot."""

import math
from pathlib import Path
import tempfile

from edge_checks import absent, click, event, field, item, project, run, selection, tap

source = Path('examples/move-face-block.scadence').read_text().replace(
    'chamfer(outside, { rim:', 'fillet(outside, { rim:').replace(
    'drawing: "opening" }, distance: 1', 'drawing: "opening" }, radius: 1')

with tempfile.TemporaryDirectory() as work:
    tmp = Path(work)
    model = tmp / 'slot-fillet.scadence'
    model.write_text(source)
    opened = [dict(t=.15, menu='file-open'), event(.35, 'file-dialog', path=str(model))]
    rect = item(run(tmp,'open',opened,1.15),'preview-surface')['rect']
    top = opened + [event(.83,'drag',x=1000,y=700,dx=50,dy=-94,dur=.22)]

    def pick(x, y, height=18):
        center = (20,10,height/2)
        point = project(rect,(x,y,height),center,math.hypot(*center),pitch=-math.pi/2,yaw=0)
        return top + [click(1.25,point)]

    straight = pick(20,15.48)
    end = pick(9.48,10)
    for name,picked in [('straight',straight),('round-end',end)]:
        view = run(tmp,name,picked,1.72)
        assert selection(view) == '1 face'
        assert item(view,'model-edit-edge-treatment')['label'] == 'Edit Fillet'
        assert item(view,'model-move-face')
    edit = straight+[tap(1.78,'model-edit-edge-treatment')]+field(2.12,'fillet-radius','0.75')
    run(tmp,'edit',edit+[dict(t=2.91,menu='file-save')],3.4)
    assert model.read_text() == source.replace('radius: 1','radius: 0.75')
    model.write_text(source)
    resize = end+[tap(1.78,'model-move-face'),dict(t=2.19,focus_key='input'),
                  event(2.30,'key',name='a',cmd=True),event(2.43,'paste',text='2'),
                  event(3.0,'key',name='Enter'),dict(t=3.40,menu='file-save')]
    run(tmp,'resize',resize,3.98)
    assert 'moveFace(finished, { faces: [{ slot: "opening", side: "start" }], distance: 2 })' in model.read_text()

    model.write_text(source.replace('view(', 'const raised = moveFace(finished, { faces: ["top"], distance: 2 });\n\nview('))
    carried = run(tmp,'carried-fillet',pick(20,15.48,20),1.85)
    assert selection(carried) == '1 face' and item(carried,'model-edit-edge-treatment')['label'] == 'Edit Fillet'
    unchanged = run(tmp,'plain-cap',pick(20,18,20),1.85)
    assert selection(unchanged) == '1 face' and absent(unchanged,'model-edit-edge-treatment')

    model.write_text('''// scadence-model:1
const outline = sketch({ drawings: { oblong: slot({ at: [20,15], width: 8, length: 20, angle: 0 }) } });
const boss = extrude(outline, { distance: 8 });
const rounded = fillet(boss, { rim: { face: "top", loop: "outer" }, radius: 1 });
''')
    fr = (20,15,4)
    outer = top + [click(1.25,project(rect,(29.47,15,8),fr,math.hypot(10,4,4),pitch=-math.pi/2,yaw=0))]
    view = run(tmp,'raised-slot-fillet',outer,1.85)
    assert selection(view) == '1 face' and item(view,'model-edit-edge-treatment')['label'] == 'Edit Fillet'
    assert item(view,'model-move-face')

print('Slot fillet: straight and round face picks, exact Fillet edit, slot-end move, and selection after cap resize')
