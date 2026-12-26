#!/usr/bin/env python3
"""macOS workflow for Space on sketch regions and named box faces."""

import math
from pathlib import Path
import tempfile

from edge_checks import absent, click, event, item, key, project, run, selection, tap


with tempfile.TemporaryDirectory() as work:
    tmp = Path(work)
    model = tmp / 'attached.scadence'
    source = '// scadence-model:1\nconst blank = box({ at: [-20,-15,0], size: [40,30,10] });\n'
    model.write_text(source)
    start = [dict(t=.15, menu='file-open'), event(.35, 'file-dialog', path=str(model))]
    view = run(tmp,'loaded-box',start,1.14)
    rect = item(view, 'preview-surface')['rect']
    fit = math.hypot(20,15,5)
    def world(x,y,z=10):
        return project(rect,(x,y,z),(0,0,5),fit)
    def flat(x,y):
        return project(rect,(x,y,10),(0,0,10),fit,pitch=-math.pi/2,yaw=0)

    select_top = start + [click(1.04,world(10,6))]
    selected = run(tmp,'selected-face',select_top,1.31)
    assert selection(selected) == '1 face'
    attached = select_top + [key(1.38,' ')]
    launched = run(tmp,'new-attachment',attached,1.71)
    assert item(launched,'sketch-active-plane')['text'] == 'New Sketch · top face'
    assert absent(launched,'sketch-plane-xy')
    run(tmp,'exit-empty',attached+[key(1.88,'Escape'),dict(t=2.14,menu='file-save')],2.65)
    assert model.read_text() == source

    draw = attached + [key(1.78,'r'),click(2.07,flat(0,0)),click(2.38,flat(6,4)),
                       tap(2.94,'sketch-exit')]
    done = run(tmp,'draw-on-face',draw+[click(3.28,flat(1,1)),dict(t=3.72,menu='file-save')],4.24)
    assert selection(done) == '1 sketch region' and item(done,'model-extrude')
    saved = model.read_text()
    assert saved.count(' = sketch(')==1 and 'plane: blank.face("top")' in saved, saved
    assert 'size: [12, 8]' in saved, saved

    reopened = run(tmp,'reopen-from-face',select_top+[key(1.38,' ')],1.81)
    assert item(reopened,'sketch-active-plane')['text'] == 'Sketch 01 · top face'
    region = start + [click(1.09,world(1,1)),key(1.45,' ')]
    reopened = run(tmp,'reopen-from-region',region,1.88)
    assert item(reopened,'sketch-active-plane')['text'] == 'Sketch 01 · top face'
    assert model.read_text() == saved

    model.write_text(saved + '''
const alternate = sketch({ plane: blank.face("top"), drawings: {
    tab: rectangle({ at: [-14,3], size: [4,5] })
} });
''')
    extra = model.read_text()
    chooser = run(tmp,'two-attachments',select_top+[key(1.39,' ')],1.85)
    assert item(chooser,'sketch-attached-0')['label'] == 'Sketch 01'
    assert item(chooser,'sketch-attached-1')['label'] == 'Sketch 02'
    other = run(tmp,'choose-second',select_top+[key(1.39,' '),tap(1.83,'sketch-attached-1')],2.25)
    assert item(other,'sketch-active-plane')['text'] == 'Sketch 02 · top face'
    assert model.read_text() == extra

    model.write_text(source)
    editor = run(tmp,'space-in-code',select_top+[tap(1.38,'model-code'),
        dict(t=1.65,focus_key='source-editor'),key(1.88,' ')],2.19)
    assert item(editor,'source-editor') and absent(editor,'sketch-active-plane')

print('Space: lazy face sketch, direct region reentry, chooser, and no interception in Code')
