#!/usr/bin/env python3
"""macOS sketch snap regression; run after cargo build -p scadence."""

from functools import partial
import math
from pathlib import Path
import re
import tempfile

from edge_checks import absent, click, event, item, project, run as fixture, selection, tap

run = partial(fixture, orthographic=False)
SOURCE = '''// scadence-model:1
const layout = sketch({ drawings: {
    panel: rectangle({ at: [-4,-3], size: [26,18] }),
    opening: slot({ at: [-9,0], width: 18, length: 30, angle: 0 }),
    tail: line({ from: [22,-3], to: [30,-5] }),
    tip: line({ from: [30,-5], to: [30,-12] })
} });
'''

with tempfile.TemporaryDirectory() as directory:
    tmp = Path(directory)
    project_dir = tmp / "model"
    project_dir.mkdir()
    model = project_dir / "overlapping-sketch.scadence"
    model.write_text(SOURCE)
    start = [dict(t=.15, menu="file-open"), event(.35, "file-dialog", path=str(model))]
    opened = run(tmp, "default-on", start, 1.15)
    rect = item(opened, "preview-surface")["rect"]
    assert item(opened, "model-snap-toggle")["label"] == "Snap"
    assert absent(opened, "model-snap-markers")

    def point(p, editing=True):
        return project(rect, (*p, 0), (0, 0, 0), 50,
                       pitch=-math.pi / 2 if editing else -.65,
                       yaw=0 if editing else -.5, fov=0 if editing else 50)

    def move(t, p):
        x, y = point(p)
        return event(t, "move", x=x, y=y)

    region = run(tmp, "direct-region-selection", start + [click(.92, point((0,2), editing=False))], 1.32)
    assert selection(region) == "1 sketch region" and absent(region, "model-snap-markers")
    path = run(tmp, "unfilled-open-path", start + [click(.92, point((30,-8), editing=False))], 1.32)
    assert absent(path, "model-solid-selection")

    enter = [tap(.62, "model-item-sketch"), tap(.76, "model-sketch")]
    drawing = start + enter + [tap(.94, "model-sketch-line")]
    for kind, at in [("Endpoint", (22,-3)), ("Midpoint", (22,6)), ("Center", (-9,0)),
                     ("Intersection", (-4,9))]:
        result = run(tmp, f"hover-{kind}", drawing + [move(1.17, at)], 1.52,
                     "target/sketch-snap-dots.png" if kind == "Intersection" else None)
        assert item(result, "model-snap-kind")["text"] == kind

    begin_midpoint = drawing + [click(1.16, point((22,6)))]
    disabled = begin_midpoint + [tap(1.53, "model-snap-toggle"), move(1.79, (-8.6,.2))]
    off = run(tmp, "off-mid-line", disabled, 2.12)
    assert absent(off, "model-snap-markers") and absent(off, "model-snap-kind")
    assert item(off, "sketch-tool-hint")["text"] == "Click the end point."
    restored = run(tmp, "restore-while-drawing", disabled + [tap(2.16, "model-snap-toggle"),
                   move(2.43, (-8.6,.2))], 2.80)
    assert item(restored, "model-snap-kind")["text"] == "Center"
    assert model.read_text() == SOURCE

    run(tmp, "grid-after-magnet-off", disabled + [click(2.08, point((-8.6,.2))),
                 dict(t=2.51, menu="file-save")], 2.91)
    assert 'from: { edge: "panel.right", t: 0.5 }, to: [-8,0]' in model.read_text()
    model.write_text(SOURCE)
    run(tmp, "linked-center", begin_midpoint + [click(1.52, point((-9,0))),
                 dict(t=1.99, menu="file-save")], 2.41)
    assert 'from: { edge: "panel.right", t: 0.5 }, to: { center: "opening" }' in model.read_text()
    resized = model.read_text().replace("size: [26,18]", "size: [24,20]").replace("at: [-9,0]", "at: [-11,0]")
    model.write_text(resized)
    moved = run(tmp, "reopen-resized", start + enter, 1.62)
    assert item(moved, "model-snap-markers") and model.read_text() == resized

    model.write_text(SOURCE)
    run(tmp, "linked-intersection", drawing + [click(1.16, point((-4,9))),
                 click(1.52, point((0,19))), dict(t=1.99, menu="file-save")], 2.41)
    assert 'from: { intersection: ["opening.upper", "panel.left"] }' in model.read_text()

    multi = SOURCE.replace("tip: line(", "probe: line({ from: [2,-12], to: [2,12], construction: true }),\n    tip: line(")
    model.write_text(multi)
    crossing = (2, math.sqrt(56))
    fixed = run(tmp, "fixed-intersection-hover", drawing + [move(1.17, crossing)], 1.52)
    assert item(fixed, "model-snap-kind")["text"] == "Intersection (fixed)"
    run(tmp, "fixed-intersection-source", drawing + [click(1.16, point(crossing)),
                 click(1.52, point((17,-10))), dict(t=1.99, menu="file-save")], 2.41)
    match = re.search(r'line_1: line\(\{ from: \[([^,]+),([^\]]+)\]', model.read_text())
    assert match and math.dist(tuple(map(float, match.groups())), crossing) < 1e-8

print("Snap: four hover types, direct regions, default-on magnet, mid-line toggle, persistence, and grid or linked endpoints")
