#!/usr/bin/env python3
"""macOS workflow: temporary guide extensions are independent of grid and magnet."""

import math
from pathlib import Path
import re
import tempfile

from edge_checks import click, event, item, key, project, run, tap


with tempfile.TemporaryDirectory() as work:
    tmp = Path(work)
    model = tmp / 'guides.scadence'
    source = '// scadence-model:1\nconst outline = sketch({ drawings: { base: line({ from: [-5,3], to: [5,3] }) } });\n'
    model.write_text(source)
    start = [dict(t=.15, menu='file-open'), event(.35, 'file-dialog', path=str(model)),
             tap(.83, 'model-item-sketch'), key(1.11, 'l')]
    view = run(tmp,'loaded',start,1.43)
    rect = item(view, 'preview-surface')['rect']
    assert item(view,'sketch-guide-snap')['label'] == 'Snap to Guides'

    def xy(x,y):
        return project(rect,(x,y,0),(0,0,0),50,pitch=-math.pi/2,yaw=0)

    finish = [click(2.42,xy(12,14)),dict(t=2.86,menu='file-save')]
    run(tmp,'guides-off',start+[click(2.13,xy(12,3.8))]+finish,3.43)
    assert 'line_1: line({ from: [12,4]' in model.read_text(), model.read_text()

    model.write_text(source)
    guide = start + [tap(1.52,'model-snap-toggle'), tap(1.79,'sketch-guide-snap')]
    run(tmp,'guide-without-magnet',guide+[click(2.13,xy(12,3.8))]+finish,3.43)
    saved = model.read_text()
    start_value = re.search(r'line_1: line\(\{ from: \[([^,]+),([^]]+)\]', saved)
    assert start_value and abs(float(start_value[1])-12) < 1e-4 and float(start_value[2]) == 3, saved
    assert 'to: [12,14]' in saved and 'edge:' not in saved, saved

    model.write_text(source)
    run(tmp,'linked-real-edge-with-guides-off',start+[click(2.13,xy(2,3.4))]+finish,3.43)
    assert 'from: { edge: "base.line", t:' in model.read_text(), model.read_text()

print('Sketch guides: off by default, literal guide placement with the magnet off, real-edge links unchanged')
