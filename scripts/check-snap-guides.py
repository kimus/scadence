#!/usr/bin/env python3
"""macOS workflow: acquire, combine, and clear temporary sketch guides."""

import math
from pathlib import Path
import re
import tempfile

from edge_checks import absent, click, event, item, key, project, run, tap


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

    def move(t,x,y):
        x,y = xy(x,y)
        return event(t, 'move', x=x, y=y)

    finish = [click(2.76,xy(12,14)),dict(t=3.12,menu='file-save')]
    run(tmp,'guides-off',start+[click(2.13,xy(12,3.8))]+finish,3.43)
    assert 'line_1: line({ from: [12,4]' in model.read_text(), model.read_text()

    model.write_text(source)
    guide = start + [tap(1.52,'model-snap-toggle'), tap(1.79,'sketch-guide-snap')]
    run(tmp,'quick-pass',guide+[move(1.98,2.5,3), move(2.08,12,3.8),
                                click(2.44,xy(12,3.8))]+finish,3.55)
    assert 'line_1: line({ from: [12,4]' in model.read_text(), model.read_text()

    model.write_text(source)
    far = xy(34,3.8)
    assert math.dist(xy(5,3),far) > 80
    run(tmp,'guide-without-magnet',guide+[move(1.98,2.5,3), click(2.44,far)]+finish,3.55)
    saved = model.read_text()
    start_value = re.search(r'line_1: line\(\{ from: \[([^,]+),([^]]+)\]', saved)
    assert start_value and abs(float(start_value[1])-34) < 1e-4 and float(start_value[2]) == 3, saved
    assert 'to: [12,14]' in saved and 'edge:' not in saved, saved

    model.write_text(source)
    run(tmp,'linked-real-edge-with-guides-off',start+[click(2.13,xy(2,3.4))]+finish,3.43)
    assert 'from: { edge: "base.line", t:' in model.read_text(), model.read_text()

    model.write_text(source)
    run(tmp,'disable-clears',guide+[move(1.98,2.5,3), tap(2.30,'sketch-guide-snap'),
                                   tap(2.55,'sketch-guide-snap'), click(2.77,xy(12,3.8)),
                                   click(3.05,xy(12,14)),dict(t=3.45,menu='file-save')],3.9)
    assert 'line_1: line({ from: [12,4]' in model.read_text(), model.read_text()

    crossing = source.replace(' }) }', ' }), side: line({ from: [8,9], to: [14,9] }) }')
    model.write_text(crossing)
    two_refs = guide+[move(1.98,0,3), move(2.35,8,9)]
    view = run(tmp,'guide-crossing-tooltip',two_refs+[move(2.75,8.35,3.65)],3.12)
    assert item(view,'model-snap-kind')['text'] == 'Intersection'
    assert absent(view,'model-snap-markers')
    run(tmp,'crossing-and-chain-reset',two_refs+[
        click(2.75,xy(8.35,3.65)), click(3.10,xy(10,3.75)),
        click(3.46,xy(12,3.8)),dict(t=3.82,menu='file-save')],4.22)
    saved = model.read_text()
    assert 'line_1: line({ from: [8,3], to: [10,4]' in saved, saved
    assert 'line_2: line({ from: { edge: "line_1.line", t: 1 }, to: [12,4]' in saved, saved

    model.write_text(crossing)
    run(tmp,'diagonal-from-two-dots',guide+[move(1.98,0,3), move(2.35,8,9),
        click(2.75,xy(20,18.8)), click(3.10,xy(11,14)),
        dict(t=3.46,menu='file-save')],3.9)
    saved = model.read_text()
    first = re.search(r'line_1: line\(\{ from: \[([^,]+),([^]]+)\]', saved)
    assert first, saved
    x, y = map(float, first.groups())
    assert 20.25 < x < 20.55 and math.isclose(y, 3 + .75*x, abs_tol=1e-8), saved

    mixed = source.replace(' }) }', ' }), wall: line({ from: [14,-5], to: [14,15] }) }')
    for prefix in [start + [tap(1.79,'sketch-guide-snap')], guide]:
        model.write_text(mixed)
        picked = prefix+[move(1.98,2.5,3)]
        view = run(tmp,'guide-line-tooltip',picked+[move(2.75,14.35,3.55)],3.12)
        assert item(view,'model-snap-kind')['text'] == 'Intersection'
        run(tmp,'guide-line-crossing',picked+[
            click(2.75,xy(14.35,3.55)), click(3.10,xy(11,14)),
            dict(t=3.46,menu='file-save')],3.9)
        saved = model.read_text()
        assert 'line_1: line({ from: [14,3]' in saved, saved

    model.write_text(crossing)
    run(tmp,'real-snap-wins',start+[tap(1.79,'sketch-guide-snap'), move(1.98,0,3),
        move(2.35,8,9), click(2.75,xy(5.2,3.2)), click(3.10,xy(11,14)),
        dict(t=3.46,menu='file-save')],3.9)
    assert 'line_1: line({ from: { edge: "base.line", t: 1 }' in model.read_text(), model.read_text()

print('Sketch guides: hover dwell, independent toggles, guide/guide and guide/line crossings, two-point angle, literal coordinates, chain reset, direct-snap priority')
