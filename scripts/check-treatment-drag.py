#!/usr/bin/env python3
"""A treated-face handle changes the whole step, not the shape's extents."""

import math
from pathlib import Path
import struct
import subprocess
import tempfile

from edge_checks import absent, click, event, item, key, project, run, tap


def colors(image, points):
    bmp = image.with_suffix('.bmp')
    subprocess.run(['sips', '-s', 'format', 'bmp', str(image), '--out', str(bmp)],
                   capture_output=True, check=True)
    pixels = bmp.read_bytes()
    offset, = struct.unpack_from('<I', pixels, 10)
    width, height, _, bpp = struct.unpack_from('<iiHH', pixels, 18)
    assert bpp == 32
    def rgb(p):
        x,y = round(p[0]*width/1280),round(p[1]*abs(height)/800)
        if height > 0:
            y = height-1-y
        i = offset+4*(y*width+x)
        return tuple(reversed(pixels[i:i+3]))
    return [rgb(p) for p in points]


with tempfile.TemporaryDirectory() as work:
    tmp = Path(work)
    model = tmp / 'block.scadence'
    opened = [dict(t=.15, menu='file-open'), event(.35, 'file-dialog', path=str(model))]
    overhead = opened + [event(.83,'drag',x=1000,y=700,dx=50,dy=-94,dur=.22)]
    frame = (10,5,2.5)
    for kind, prop in [('chamfer','distance'), ('fillet','radius')]:
        source = f'''// scadence-model:1
const blank = box({{ size: [20,10,5] }});
const eased = {kind}(blank, {{ edges: [blank.edge("top","front"), blank.edge("top","back")], {prop}: 1 }});
'''
        model.write_text(source)
        rect = item(run(tmp,'open-'+kind,opened,1.15),'preview-surface')['rect']
        points = [project(rect,(10,y,5),frame,math.hypot(*frame),pitch=-math.pi/2,yaw=0) for y in (.5,9.5,5)]
        picked = overhead+[click(1.25,points[0])]
        neutral, selected = tmp/f'{kind}-neutral.png', tmp/f'{kind}-selected.png'
        run(tmp,'neutral-'+kind,overhead,1.67,str(neutral),size=(1280,800))
        view = run(tmp,'picked-'+kind,picked,1.67,str(selected),size=(1280,800))
        handle = item(view,'model-edge-treatment-handle')
        assert handle['label'] == f'Drag to edit {kind.title()}' and absent(view,'model-extrude-arrow')
        before, after = colors(neutral,points), colors(selected,points)
        assert before[2] == after[2]
        assert all(a[2]-a[0] > b[2]-b[0]+25 for b,a in zip(before[:2],after[:2])), (before,after)
        x,y,w,h = handle['rect']
        drag = event(1.8,'drag',x=x+w/2,y=y+h/2,dx=0,dy=-22,dur=.28)
        draft = run(tmp,'draft-'+kind,picked+[drag],2.42)
        assert item(draft,f'{kind}-{prop}') and absent(draft,'model-extrude-distance')
        assert model.read_text() == source
        run(tmp,'cancel-'+kind,picked+[drag,key(2.48,'Escape'),dict(t=2.86,menu='file-save')],3.40)
        assert model.read_text() == source
        run(tmp,'commit-'+kind,picked+[drag,key(2.48,'Enter'),dict(t=2.86,menu='file-save')],3.40)
        saved = model.read_text()
        prefix, suffix = source.split(f'{prop}: 1 }});')
        assert saved.startswith(prefix + f'{prop}: ') and saved.endswith(' });'+suffix), saved
        value = float(saved[len(prefix + f'{prop}: '):].split(' }',1)[0])
        assert 1 < value < 5, saved
        if kind == 'chamfer':
            model.write_text(source)
            run(tmp,'undo',picked+[drag,key(2.48,'Enter'),key(3.0,'z',cmd=True),
                    dict(t=3.35,menu='file-save')],3.8)
            assert model.read_text() == source

print('Treatment drag: highlights both faces, adjusts existing Chamfer/Fillet, cancel and undo')
