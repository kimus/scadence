#!/usr/bin/env python3
"""Treatment face, exact boundary, and safe resize picking use the same rules."""

import math
from pathlib import Path
import tempfile

from edge_checks import absent, click, event, field, item, project, run, selection, tap


with tempfile.TemporaryDirectory() as work:
    tmp = Path(work)
    model = tmp / 'treatment.scadence'
    opened = [dict(t=.15, menu='file-open'), event(.35, 'file-dialog', path=str(model))]
    overhead = opened + [event(.83,'drag',x=1000,y=700,dx=50,dy=-94,dur=.22)]
    box = '''// scadence-model:1
const blank = box({ size: [20,10,5] });
const eased = chamfer(blank, { edges: [blank.edge("top","front")], distance: 0.2 });
'''
    model.write_text(box)
    rect = item(run(tmp,'open',opened,1.15),'preview-surface')['rect']

    def overhead_point(point, frame, radius=None):
        return project(rect, point, frame, radius or math.hypot(*frame), pitch=-math.pi/2, yaw=0)

    # The bevel is narrower than the normal edge-pick window.
    frame = (10,5,2.5)
    thin = overhead + [click(1.25, overhead_point((10,.10,4.90),frame))]
    pick = run(tmp,'thin-box-chamfer',thin,1.72)
    assert selection(pick) == '1 face' and item(pick,'model-edit-edge-treatment')['label'] == 'Edit Chamfer'
    assert item(pick,'model-move-face-Y') and item(pick,'model-move-face-Z')
    boundary = run(tmp,'exact-boundary',overhead + [click(1.25,overhead_point((10,.20,5),frame))],1.72)
    assert selection(boundary) == '1 edge' and absent(boundary,'model-edit-edge-treatment')

    slot = '''// scadence-model:1
const outline = sketch({ drawings: { oblong: slot({ at: [20,15], width: 8, length: 20, angle: 0 }) } });
const boss = extrude(outline, { distance: 8 });
const eased = chamfer(boss, { rim: { face: "top", loop: "outer" }, distance: 1 });
'''
    model.write_text(slot)
    end = overhead + [click(1.25,overhead_point((29.55,15,8),(20,15,4),math.hypot(10,4,4)))]
    picked = run(tmp,'slot-chamfer',end,1.72)
    assert selection(picked) == '1 face' and item(picked,'model-edit-edge-treatment')['label'] == 'Edit Chamfer'
    assert item(picked,'model-move-face')
    run(tmp,'edit-oblong-chamfer',end+[tap(1.79,'model-edit-edge-treatment')]+field(2.12,'chamfer-distance','0.75')+
        [dict(t=2.96,menu='file-save')],3.4)
    assert model.read_text() == slot.replace('distance: 1','distance: 0.75')

    later = '''// scadence-model:1
const blank = box({ size: [20,10,8] });
const rounded = fillet(blank, { edges: [blank.edge("front","left"), blank.edge("front","right"), blank.edge("back","left"), blank.edge("back","right")], radius: 2 });
const widened = moveFace(rounded, { faces: ["right"], distance: 4 });
const finished = chamfer(widened, { rim: { face: "top", loop: "outer" }, distance: 0.75 });
'''
    model.write_text(later)
    center = (12,5,4)
    round_corner = project(rect,(22+math.sqrt(2),2-math.sqrt(2),3),center,math.hypot(*center))
    corner = opened + [click(1.25,round_corner)]
    view = run(tmp,'previous-fillet-after-resize',corner,1.75)
    assert selection(view) == '1 face' and item(view,'model-edit-edge-treatment')['label'] == 'Edit Fillet'
    assert item(view,'model-treatment-pick-hint') and absent(view,'model-move-face')
    run(tmp,'edit-previous-fillet',corner+[tap(1.79,'model-edit-edge-treatment')]+field(2.13,'fillet-radius','2.5')+
        [dict(t=2.97,menu='file-save')],3.43)
    assert model.read_text() == later.replace('radius: 2','radius: 2.5')

print('Treatment picking: thin chamfer vs exact edge, slot chamfer, and the earlier fillet after resize and another finish')
