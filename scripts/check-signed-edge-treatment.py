#!/usr/bin/env python3
"""macOS signed drag regression for a selected box edge."""

import math
from pathlib import Path
import struct
import subprocess
import tempfile

from edge_checks import absent, click, event, item, key, project, run, selection, tap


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
    fillet_frame = tmp / 'fillet-draft.png'
    pending = run(tmp,'pull-draft',pull+[dict(t=2.44,menu='file-save')],2.96,
                  str(fillet_frame), size=(1280,800))
    assert item(pending,'fillet-radius') and absent(pending,'chamfer-distance')
    assert absent(pending,'fillet-apply') and absent(pending,'fillet-cancel')
    assert any(e.get('text') == 'Rendered 12 triangles' for e in pending)
    assert model.read_text()==source
    px,py,_,_ = item(pending,'model-edge-treatment-controls')['rect']
    assert abs(px-hx) < 200 and abs(py-hy) < 45
    assert item(pending,'fillet-radius-down') and item(pending,'fillet-radius-up')
    stepped = run(tmp,'step-fillet',pull+[tap(2.44,'fillet-radius-up')],2.96)
    value = lambda view: float(next(e['text'] for e in view if e.get('label') == 'Fillet Radius' and e.get('key') == 'input'))
    assert math.isclose(value(stepped), value(pending)+.1) and model.read_text()==source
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

    model.write_text(source)
    second = project(rect, (30,15,10), fr, radius)
    face = project(rect, (15,12,10), fr, radius)
    def handle(view, name='model-edge-treatment-handle'):
        x,y,w,h = item(view,name)['rect']
        return x+w/2,y+h/2

    # Right then front: the handle follows the latest pick, not the edge sort order.
    multi = run(tmp, 'latest-edge', start + [click(1.05, second), dict(t=1.28, hold='shift'),
                click(1.42, edge), dict(t=1.62, hold='')], 1.94)
    assert selection(multi) == '2 edges'
    assert math.dist(handle(multi), (hx,hy)) < 1

    edit = reverse + [click(3.43, face), click(3.77, second)]
    frame = tmp / 'selected-edges.png'
    pending = run(tmp, 'add-edge-with-draft', edit + [dict(t=4.28,menu='file-save')],
                  4.77, str(frame), size=(1280,800))
    assert selection(pending) == '2 edges', selection(pending)
    assert math.dist(handle(pending), second) < 23
    assert absent(pending, 'chamfer-apply') and absent(pending, 'chamfer-cancel')
    assert model.read_text() == source

    def colors(image, point, radius=2):
        bmp = image.with_suffix('.bmp')
        if not bmp.exists():
            subprocess.run(['sips', '-s', 'format', 'bmp', str(image), '--out', str(bmp)],
                           capture_output=True, check=True)
        pixels = bmp.read_bytes()
        offset, = struct.unpack_from('<I', pixels, 10)
        w, h, _, bpp = struct.unpack_from('<iiHH', pixels, 18)
        assert bpp == 32
        x,y = round(point[0]*w/1280),round(point[1]*abs(h)/800)
        if h > 0:
            y = h-1-y
        indexes = [offset+4*((y+j)*w+x+i) for j in range(-radius,radius+1)
                   for i in range(-radius,radius+1)]
        return [tuple(reversed(pixels[i:i+3])) for i in indexes]

    def check_neutral(image, point):
        neutral = colors(image, point, 1)
        assert all(max(rgb)-min(rgb)<45 and min(rgb)>45 for rgb in neutral), neutral

    def check_border(image, point):
        samples = colors(image, point, 2)
        # Dark feature strokes against neutral gray, not the cyan selection highlight.
        assert min(max(rgb) for rgb in samples) < 24 and max(min(rgb) for rgb in samples) > 48, samples

    corner = project(rect, (30,0,5), fr, radius)
    check_border(fillet_frame, corner)
    check_neutral(frame, face)
    check_border(frame, corner)
    accent = colors(frame, second, 4)
    assert any(g-r>30 and b-r>50 for r,g,b in accent), accent

    remove = edit + [click(4.51,second)]
    single = run(tmp, 'remove-edge-with-draft', remove, 5.02)
    assert selection(single) == '1 edge' and item(single, 'chamfer-distance'), selection(single)
    assert math.dist(handle(single), (hx,hy)) < 1
    applied = run(tmp, 'apply-latest-edge-set', remove + [click(5.24,second),
                  key(5.94,'Enter'),dict(t=6.36,menu='file-save')],6.96)
    assert absent(applied,'chamfer-distance')
    assert 'edges: [blank.edge("top", "front"), blank.edge("top", "right")]' in model.read_text(), model.read_text()

    model.write_text(source)
    face_pick = start + [click(1.05,face)]
    selected_face = run(tmp, 'selected-face', face_pick, 1.45)
    assert absent(selected_face, 'model-extrude-distance')
    ax,ay = handle(selected_face, 'model-extrude-arrow')
    one_mm = project(rect, (15,15,11), fr, radius)
    zero_mm = project(rect, (15,15,10), fr, radius)
    delta = [3*(b-a) for a,b in zip(zero_mm,one_mm)]
    drag_face = event(1.58,'drag',x=ax,y=ay,dx=delta[0],dy=delta[1],dur=.28)
    direct = run(tmp, 'drag-selected-face', face_pick + [drag_face], 2.45)
    assert item(direct,'model-extrude-distance') and model.read_text() == source
    applied = run(tmp, 'commit-dragged-face', face_pick + [drag_face, key(2.42,'Enter'),
                  dict(t=2.79,menu='file-save')], 3.32)
    assert absent(applied,'model-extrude-distance')
    saved = model.read_text()
    prefix = 'moveFace(blank, { faces: ["top"], distance: '
    assert prefix in saved and 0 < float(saved.split(prefix)[1].split(' ')[0]) < 8, saved
    model.write_text(source)
    pull_frame = tmp / 'neutral-solid-extrude.png'
    extrusion = run(tmp, 'neutral-solid-extrude', start + [click(1.05, face),
                    dict(t=1.56, type='tap', key='model-extrude')], 2.45,
                    str(pull_frame), size=(1280,800))
    assert item(extrusion, 'model-extrude-distance') and model.read_text() == source
    assert any(e.get('text') == 'Rendered 12 triangles' for e in extrusion)
    check_neutral(pull_frame, project(rect, (15,12,20), fr, radius))
    check_border(pull_frame, project(rect, (30,0,15), fr, radius))

print('Edge drag: edit the draft edge set, highlight only edges, explicitly apply or cancel; neutral solid Extrude')
