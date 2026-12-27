#!/usr/bin/env python3
"""Move flat and round handles without leaving the old finishes behind."""

import math
from pathlib import Path
import tempfile

from edge_checks import absent, click, event, item, key, project, run, selection, tap


def value(steps, t, distance, button='model-move-face'):
    return steps + [tap(t, button), dict(t=t+.35, focus_key='input'),
                    key(t+.46,'a',cmd=True), event(t+.56,'paste',text=str(distance)),
                    key(t+1.10,'Enter')]


def save(t):
    return dict(t=t, menu='file-save')


with tempfile.TemporaryDirectory() as work:
    tmp = Path(work)
    model = tmp / 'block.scadence'
    source = Path('examples/move-face-block.scadence').read_text()
    model.write_text(source)
    start = [dict(t=.15, menu='file-open'), event(.35, 'file-dialog', path=str(model))]
    opened = run(tmp,'open',start,1.15)
    rect = item(opened,'preview-surface')['rect']
    def projected(point, center=(20,10,9)):
        return project(rect,point,center,math.hypot(*center))

    for label, point, selector in [
        ('top',(8,12,18),'"top"'),
        ('inner-wall',(20,15,14),'{ slot: "opening", side: "left" }'),
        ('round-end',(10,10,16),'{ slot: "opening", side: "start" }'),
    ]:
        steps = start + [click(1.25,projected(point))]
        moved = run(tmp,label,value(steps,1.75,2) + [save(3.21)],3.72)
        assert absent(moved,'model-extrude-distance'), label
        assert f'moveFace(finished, {{ faces: [{selector}], distance: 2 }})' in model.read_text(), model.read_text()
        assert 'const thickness = 18;' in model.read_text() and 'distance: thickness' in model.read_text()
        reopened = run(tmp,label+'-reopen',start,1.60)
        assert any((e.get('text') or '').startswith('Rendered ') for e in reopened)
        if label == 'top':
            edit_history = start + [tap(1.03,'model-history-toggle'),tap(1.38,'history-body-body_1'),
                dict(t=1.69,focus_key='history-distance'),key(1.81,'a',cmd=True),
                event(1.94,'paste',text='3'),key(2.18,'Enter'),save(2.59)]
            run(tmp,'edit-move-history',edit_history,3.06)
            assert 'moveFace(finished, { faces: ["top"], distance: 3 })' in model.read_text(), model.read_text()
        model.write_text(source)

    bad = start + [click(1.25,projected((8,12,18)))]
    invalid = run(tmp,'finish-no-longer-fits',value(bad,1.77,-17.5)+[save(3.21)],3.7)
    assert 'rebuild outside' in item(invalid,'model-extrude-status')['text'] and model.read_text() == source

    right = projected((40,10,9))
    side = start + [click(1.25,right)]
    selected = run(tmp,'drag-start',side,1.65)
    arrow = item(selected,'model-extrude-arrow')
    assert arrow['label'] == 'Drag to Move Face'
    x,y,w,h = arrow['rect']
    a,b = projected((44,10,9))
    drag = event(1.76,'drag',x=x+w/2,y=y+h/2,dx=a-right[0],dy=b-right[1],dur=.28)
    run(tmp,'cancel',side+[drag,key(2.40,'Escape'),save(2.79)],3.15)
    assert model.read_text() == source
    run(tmp,'drag-commit',side+[drag,key(2.51,'Enter'),save(2.98)],3.48)
    assert 'moveFace(finished, { faces: ["right"], distance: ' in model.read_text()
    model.write_text(source)
    run(tmp,'drag-undo',side+[drag,key(2.51,'Enter'),key(3.07,'z',cmd=True),save(3.46)],3.91)
    assert model.read_text() == source
    two = side + [dict(t=1.48,hold='shift'), click(1.58,projected((20,0,9))), dict(t=1.72,hold='')]
    both = run(tmp,'two-sides',two,1.94)
    assert selection(both) == '2 faces' and item(both,'model-move-face')
    run(tmp,'two-sides-save',value(two,2.0,2)+[save(3.48)],3.90)
    assert 'moveFace(finished, { faces: ["right", "front"], distance: 2 })' in model.read_text()

    model.write_text(source)
    center = (20,10,9)
    opposite = project(rect,(0,10,9),center,math.hypot(*center),yaw=-.5+math.pi)
    orbit = event(1.50,'drag',x=900,y=690,dx=100*math.pi,dy=0,dur=.29)
    pair = side + [orbit, dict(t=1.89,hold='shift'), click(2.07,opposite), dict(t=2.24,hold='')]
    run(tmp,'opposing-sides',value(pair,2.52,2)+[save(4.0)],4.45)
    assert 'moveFace(finished, { faces: ["right", "left"], distance: 2 })' in model.read_text()

    attached = '''// scadence-model:1
const blank = box({ size: [20,10,5] });
const drawing = sketch({ plane: blank.face("top"), drawings: { small: rectangle({ at: [1,1], size: [3,2] }) } });
'''
    model.write_text(attached)
    top = start + [click(1.25,projected((16,7,5),(10,5,2.5)))]
    run(tmp,'follow-attached',value(top,1.78,2)+[save(3.31)],3.77)
    saved = model.read_text()
    assert 'const body_1 = moveFace(blank, { faces: ["top"], distance: 2 });' in saved, saved
    assert 'plane: body_1.face("top"), drawings: { small: rectangle({ at: [1,1], size: [3,2] }) }' in saved, saved
    assert saved.index('const body_1') < saved.index('const drawing')

    rounded = '''// scadence-model:1
const outline = rectangle({ at: [0,0], size: [20,10], cornerRadius: 2 });
const blank = extrude(outline, { distance: 5 });
'''
    model.write_text(rounded)
    corner = start + [click(1.25,projected((18+math.sqrt(2),2-math.sqrt(2),3),(10,5,2.5)))]
    axes = run(tmp,'round-corner-axes',corner,1.66)
    assert item(axes,'model-move-face-X') and item(axes,'model-move-face-Y')
    arrow = item(axes,'model-move-face-arrow-X')
    assert item(axes,'model-move-face-arrow-Y')
    x,y,w,h = arrow['rect']
    p = projected((18+math.sqrt(2),2-math.sqrt(2),3),(10,5,2.5))
    q = projected((22+math.sqrt(2),2-math.sqrt(2),3),(10,5,2.5))
    drag_x = event(1.82,'drag',x=x+w/2,y=y+h/2,dx=q[0]-p[0],dy=q[1]-p[1],dur=.28)
    corner_drag = run(tmp,'drag-corner',corner+[drag_x,key(2.55,'Enter'),save(3.0)],3.51)
    assert absent(corner_drag,'model-extrude-distance') and 'faces: ["right"]' in model.read_text()
    model.write_text(rounded)
    run(tmp,'move-corner',value(corner,1.8,2,'model-move-face-X')+[save(3.35)],3.81)
    assert 'moveFace(blank, { faces: ["right"], distance: 2 })' in model.read_text()
    assert 'cornerRadius: 2' in model.read_text()

    boss = '''// scadence-model:1
const outline = sketch({ drawings: { oblong: slot({ at: [10,5], width: 4, length: 10, angle: 0 }) } });
const blank = extrude(outline, { distance: 5 });
'''
    model.write_text(boss)
    end = start + [click(1.25,projected((15,5,3),(10,5,2.5)))]
    run(tmp,'move-positive-slot-end',value(end,1.8,2)+[save(3.35)],3.81)
    assert 'moveFace(blank, { faces: [{ slot: "oblong", side: "end" }], distance: 2 })' in model.read_text()

print('Move Face: outer, cap, slot wall and rounded end, shared move, cancel, undo, reopen, attached sketch')
