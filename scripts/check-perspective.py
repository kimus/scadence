#!/usr/bin/env python3
"""macOS projection regression; run after cargo build -p scadence."""

from functools import partial
import math
from pathlib import Path
import tempfile

from edge_checks import absent, click, event, item, key, project, run as run_fixture, selection, tap

run = partial(run_fixture, orthographic=False)


def open_model(path):
    return [dict(t=.15, menu="file-open"), event(.35, "file-dialog", path=str(path))]


def appearance():
    return [tap(.98, "appearance-toggle"), dict(t=1.22, focus_key="projection-slider")]


with tempfile.TemporaryDirectory() as directory:
    tmp = Path(directory)
    project_dir = tmp / "project"
    project_dir.mkdir()
    model = project_dir / "perspective.scadence"
    source = ('// scadence-model:1\nconst body_1 = box({ at: [-38, -7, 0], size: [23, 16, 16] });\n'
              'const other = box({ at: [10, -7, 0], size: [23, 16, 16] });\n')
    model.write_text(source)
    start = open_model(model)
    opened = run(tmp, "default", start, 1.24)
    orbit = [event(.86, "drag", x=1000, y=560, dx=90, dy=-20, dur=.23)]
    turned = run(tmp, "cube-orbit", start + orbit, 1.25)
    assert item(turned, "view-cube")["label"] != item(opened, "view-cube")["label"]
    reset = run(tmp, "cube-reset", start + orbit + [
        event(1.20, "double-click", key="view-cube")], 1.66)
    assert item(reset, "view-cube")["label"] == item(opened, "view-cube")["label"]
    shown = run(tmp, "appearance", start + appearance(), 1.55)
    value = item(shown, "projection-value")
    assert value["text"] == "50°"
    x, y, w, _ = item(shown, "appearance-panel")["rect"]
    assert abs(y - item(shown, "preview-fit")["rect"][1]) < 1
    vx, vy, vw, _ = value["rect"]
    left = item(shown, "projection-orthographic-label")["rect"]
    right = item(shown, "projection-perspective-label")["rect"]
    assert abs(vx + vw/2 - x - w/2) < 1 and left[0] < vx < right[0]
    assert abs(left[1] - vy) < 1 and abs(right[1] - vy) < 1
    for element in ("view-cube", "appearance-toggle", "preview-surface"):
        assert item(opened, element)["rect"] == item(shown, element)["rect"], element
    rect = item(shown, "preview-surface")["rect"]
    toggled = run(tmp, "toggle-close", start + appearance() + [tap(1.53, "appearance-toggle")], 1.84)
    assert absent(toggled, "appearance-panel")
    inside = run(tmp, "inside-click", start + appearance() + [tap(1.55, "projection-slider")], 1.88)
    assert item(inside, "appearance-panel")
    rotated = run(tmp, "perspective-zoom", start + appearance()
                  + [event(1.96, "wheel", x=750, y=455, dy=60), event(2.15, "move", x=100, y=710)],
                  2.43, "target/perspective-boxes.png")
    assert item(rotated, "projection-value")["text"] == "50°"
    p = project(rect, [-26.5, 1, 16], fov=50, zoom=math.exp(.30))
    picked = run(tmp, "perspective-pick", start + appearance() + [event(1.96, "wheel", x=750, y=455, dy=60),
                 click(2.28, p), dict(t=2.58, menu="file-save")], 2.94)
    assert selection(picked) == "1 face" and absent(picked, "appearance-panel")
    assert model.read_text() == source

    edge = project(rect, [-26.5, -7, 16], fov=50)
    picked_edge = run(tmp, "perspective-edge", start + appearance() + [click(2.15, edge)], 2.50)
    assert selection(picked_edge) == "1 edge" and item(picked_edge, "model-chamfer")

    widest = start + appearance() + [key(1.97, "End")]
    ninety = run(tmp, "wide-angle", widest, 2.30)
    assert item(ninety, "projection-value")["text"] == "90°"
    zero = run(tmp, "return-to-zero", widest + [key(2.23, "Home")], 2.62)
    assert item(zero, "projection-value")["text"] == "0°"

    sketch = project_dir / "sketch.scadence"
    sketch.write_text('// scadence-model:1\nconst layout = sketch({ drawings: { outline: rectangle({ at: [-20,-10], size: [40,20] }) } });\n')
    start_sketch = open_model(sketch)
    frame = (0, 0, 0)
    a = project(rect, [-20, 0, 0], frame, 50, pitch=-math.pi / 2, yaw=0)
    b = project(rect, [0, 0, 0], frame, 50, fov=50)
    c = project(rect, [25, 16, 0], frame, 50, pitch=-math.pi / 2, yaw=0)
    region = run(tmp, "perspective-region", start_sketch + appearance() + [click(2.13, b)], 2.51)
    assert selection(region) == "1 sketch region" and item(region, "model-extrude")
    placed = run(tmp, "line-after-perspective", start_sketch + appearance() + [
                 tap(2.09, "model-item-sketch"), tap(2.30, "model-sketch"), tap(2.48, "model-sketch-line"),
                 click(2.67, a), click(2.90, c), tap(3.20, "sketch-exit"), dict(t=3.42, menu="file-save")], 3.85)
    assert absent(placed, "sketch-tool-hint")
    code = sketch.read_text()
    assert 'from: { edge: "outline.left", t: 0.5 }' in code, code
    assert 'to: [26,16]' in code, code

    # The square extends far beyond the small solid used for framing. At wide
    # zoom the previously near/clipped corner must be visible and pickable.
    distant = project_dir / "distant-square.scadence"
    distant.write_text('// scadence-model:1\nconst small = box({ size: [10,10,10] });\n'
                       'const square = sketch({ drawings: [rectangle({ at: [0,0], size: [70,70] })] });\n')
    zoom_out = .05
    wide_point = project(rect, [48,10,0], (5,5,5), math.sqrt(75), fov=50, zoom=zoom_out)
    wide = run(tmp, "distant-square", open_model(distant) + [
        event(1., "wheel", x=750, y=435, dy=200*math.log(zoom_out)), click(1.48, wide_point)],
        1.95, "target/perspective-zoom-out.png")
    assert selection(wide) == "1 sketch region"
    old_limit_point = project(rect, [48,10,0], (5,5,5), math.sqrt(75), fov=50, zoom=.15)
    blank = run(tmp, "past-old-zoom-limit", open_model(distant) + [
        event(1., "wheel", x=750, y=435, dy=200*math.log(zoom_out)), click(1.48, old_limit_point)],
        1.95)
    assert absent(blank, "model-solid-selection")

    pegboard = Path(".data/example/skadis-pegboard.scadence").resolve()
    first_tab = next(e["key"] for e in opened if e.get("role") == "tab")
    opened_two = run(tmp, "second-tab", start + appearance() + [dict(t=1.65, menu="file-open"),
                     event(1.89, "file-dialog", path=str(pegboard)), tap(2.32, first_tab)], 2.7)
    assert absent(opened_two, "appearance-panel")
    result = run(tmp, "perspective-pegboard", open_model(pegboard) + appearance(), 2.1, "target/perspective-pegboard.png")
    assert item(result, "projection-value")["text"] == "50°"
    assert any((e.get("text") or "").startswith("Rendered ") for e in result)

print("Perspective: floating Appearance, 0°/50°/90°, zoom, solid and sketch picks, and linked Line placement")
