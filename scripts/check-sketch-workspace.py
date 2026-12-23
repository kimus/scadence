#!/usr/bin/env python3
"""Exercise the XY sketch workspace without opening Code (macOS, debug app)."""

import math
import tempfile
from pathlib import Path

from edge_checks import absent, click, event, item, key, project, run, tap


with tempfile.TemporaryDirectory() as directory:
    tmp = Path(directory)
    empty = tmp / "empty.scadence"
    start = [dict(t=.15, menu="file-new"), tap(.62, "model-sketch")]
    chooser = run(tmp, "choose", start, 1.0)
    item(chooser, "sketch-plane-xy")
    assert item(chooser, "app-title")["text"] == "Scadence — Untitled.scadence"
    align = start + [key(.98, "Enter")]
    aligned = run(tmp, "aligned", align, 1.35)
    rect = item(aligned, "preview-surface")["rect"]
    assert item(aligned, "model-snap-markers")
    assert absent(aligned, "model-extrude")

    def xy(x, y):
        return project(rect, (x, y, 0), (0, 0, 0), 50, pitch=-math.pi / 2, yaw=0)

    def save(t, path):
        return [dict(t=t, menu="file-save"), event(t + .2, "file-dialog", path=str(path))]

    exited = run(tmp, "exit-empty", align + [key(1.20, "Escape")] + save(1.50, empty), 2.0)
    assert empty.read_text() == "// scadence-model:1\n"
    assert absent(exited, "model-snap-markers")
    direct = run(tmp, "direct", align + [key(1.20, "Escape"), tap(1.52, "model-sketch")], 1.9)
    assert absent(direct, "sketch-plane-xy") and item(direct, "sketch-exit")

    model = tmp / "rectangle.scadence"
    draft = align + [key(1.25, "r"), click(1.54, xy(.3, -.3))]
    rectangle = draft + [key(1.80, "Tab"), event(1.98, "paste", text="26"),
                         key(2.15, "Tab"), event(2.33, "paste", text="14"), key(2.55, "Enter")]
    drawn = run(tmp, "exact", rectangle + save(2.95, model), 3.5, "target/sketch-workspace.png")
    assert "rectangle({ at: [-13, -7], size: [26, 14] })" in model.read_text(), model.read_text()
    assert absent(drawn, "source-editor") and item(drawn, "model-snap-markers")
    assert item(drawn, "sketch-tool-hint")["text"] == "Click the center."
    undone = tmp / "undone.scadence"
    run(tmp, "undo-first", rectangle + [key(2.88, "z", cmd=True)] + save(3.12, undone), 3.7)
    assert undone.read_text() == "// scadence-model:1\n"

    finished = run(tmp, "extrude", rectangle + [key(2.95, "Escape"), click(3.20, xy(4, 3)),
                   tap(3.55, "model-extrude"), tap(3.95, "model-apply-extrude")], 4.65)
    assert item(finished, "model-item-body") and absent(finished, "model-snap-markers")

    lines = tmp / "lines.scadence"
    run(tmp, "repeat-and-cancel", rectangle + [key(2.86, "l"), click(3.08, xy(-20, 1)),
        click(3.30, xy(-23, 8)), click(3.72, xy(20, 1)), click(3.94, xy(23, 8)),
        click(4.30, xy(25, 16)), key(4.51, "Escape"), key(4.75, "Escape")] + save(5.0, lines), 5.55)
    source = lines.read_text()
    assert source.count(" = sketch(") == 1 and source.count(": line(") == 2, source

    offset = tmp / "offset.scadence"
    offset.write_text('''// scadence-model:1
const profile = sketch({ plane: plane({ origin: [14, 8, 7], directions: XY_DIRECTIONS }),
  drawings: [rectangle({ at: [3, 5], size: [15, 20] })] });
''')
    reopened = [dict(t=.15, menu="file-open"), event(.35, "file-dialog", path=str(offset)),
                tap(.85, "model-item-sketch"), tap(1.14, "model-sketch"), key(1.42, "l")]
    editing = run(tmp, "offset", reopened, 1.75)
    assert item(editing, "sketch-active-plane")["text"].endswith(" · XY")
    assert absent(editing, "sketch-plane-xy")
    assert item(editing, "model-snap-markers")
    offset_rect = item(editing, "preview-surface")["rect"]
    start_point = project(offset_rect, (14.2, 8.3, 7), (0, 0, 0), 50, pitch=-math.pi / 2, yaw=0)
    end_point = project(offset_rect, (26, 8, 7), (0, 0, 0), 50, pitch=-math.pi / 2, yaw=0)
    run(tmp, "offset-placement", reopened + [click(1.72, start_point), click(2.03, end_point),
        dict(t=2.38, menu="file-save")], 2.85)
    code = offset.read_text()
    assert code.count(" = sketch(") == 1 and "from: [0,0], to: [12,0]" in code, code

print("Sketch workspace: XY choice, exact centered rectangle, origin snap, Undo, Extrude, repeated Line, Escape, offset edit")
