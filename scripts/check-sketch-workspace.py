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
    tile = item(chooser, "sketch-plane-xy")["rect"]
    assert item(chooser, "app-title")["text"] == "Scadence — Untitled.scadence"
    outside = run(tmp, "outside-plane", start + [click(.98, (tile[0] + 3, tile[1] + tile[3] - 3))], 1.34)
    assert absent(outside, "sketch-active-plane")
    rotated = run(tmp, "orbit-plane", start + [event(.98, "drag", x=960, y=575, dx=30, dy=20, dur=.22)], 1.5)
    assert item(rotated, "sketch-plane-xy")["rect"] != tile
    clicked = run(tmp, "pick-plane", start + [tap(.98, "sketch-plane-xy")], 1.34)
    assert item(clicked, "sketch-active-plane")["text"] == "New Sketch · XY"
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
                   tap(3.55, "model-extrude"), key(3.95, "Enter")], 4.65)
    assert item(finished, "model-item-body") and absent(finished, "model-snap-markers")

    lines = tmp / "lines.scadence"
    chain = rectangle + [key(2.86, "l"), click(3.08, xy(-20, 2)), click(3.34, xy(-26, 10)),
                         click(3.65, xy(-18, 14)), click(4.22, xy(-20, 2))]
    finished_chain = chain + [key(4.53, "Escape"),
        click(4.79, xy(20, 2)), click(5.07, xy(24, 8)), key(5.35, "Escape"), key(5.60, "Escape")]
    chained = run(tmp, "select-line-chain", finished_chain + [click(5.85, xy(-21, 9))], 6.18)
    assert item(chained, "model-solid-selection")["text"] == "1 sketch region"
    run(tmp, "save-line-chain", finished_chain + save(5.9, lines), 6.5)
    source = lines.read_text()
    assert source.count(" = sketch(") == 1 and source.count(": line(") == 4, source
    assert 'line_2: line({ from: { edge: "line_1.line", t: 1 }' in source, source
    assert 'line_3: line({ from: { edge: "line_2.line", t: 1 }, to: { edge: "line_1.line", t: 0 }' in source, source
    assert 'line_4: line({ from: [20,2], to: [24,8]' in source, source

    offset = tmp / "offset.scadence"
    offset.write_text('''// scadence-model:1
const profile = sketch({ plane: plane({ origin: [14, 8, 7], directions: XY_DIRECTIONS }),
  drawings: [rectangle({ at: [3, 5], size: [15, 20] })] });
''')
    reopened = [dict(t=.15, menu="file-open"), event(.35, "file-dialog", path=str(offset)),
                tap(.85, "model-item-sketch"), key(1.42, "l")]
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

    offset.write_text(code + """
const vertical = sketch({ plane: plane({ origin: [0,0,0], directions: XZ_DIRECTIONS }),
  drawings: [rectangle({ at: [-4,-4], size: [8,8] })] });
""")
    switched = run(tmp, "switch-sketch", reopened + [tap(1.63, "model-item-vertical")], 2.0)
    assert item(switched, "sketch-active-plane")["text"].endswith(" · XZ")
    assert item(switched, "sketch-exit")

print("Sketch workspace: XY choice, exact centered rectangle, origin snap, Undo, Extrude, connected Line chains, Escape, offset edit")
