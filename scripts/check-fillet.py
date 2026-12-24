#!/usr/bin/env python3
"""macOS Fillet regression; run after cargo build -p scadence."""

import math
from pathlib import Path
import tempfile

from edge_checks import absent, click, event, field, item, key, project, run, selection, tap


with tempfile.TemporaryDirectory() as directory:
    tmp = Path(directory)
    project_dir = tmp / "project"
    project_dir.mkdir()
    model = project_dir / "fillet.scadence"
    original = ('// scadence-model:1\nconst body_1 = box({ at: [-38, -7, 0], size: [23, 16, 16] });\n'
                'const other = box({ at: [10, -7, 0], size: [23, 16, 16] });\n'
                'view({ items: { body_1: { name: "Fixture" } } });\n')
    model.write_text(original)
    start = [dict(t=.15, menu="file-open"), event(.35, "file-dialog", path=str(model))]
    opened = run(tmp, "open", start, 1.15)
    rect = item(opened, "preview-surface")["rect"]
    front = project(rect, [-26.5, -7, 16])
    right = project(rect, [-15, 1, 16])
    other = project(rect, [21.5, 1, 16])
    pan = event(.83, "drag", x=front[0], y=front[1], dx=82, dy=-56, dur=.26, button="secondary")
    a, b, control = [(x+82, y-56) for x, y in (front, right, other)]
    one = start + [pan, click(1.34, a)]
    chosen = run(tmp, "select", one, 1.75)
    assert selection(chosen) == "1 edge" and item(chosen, "model-fillet") and item(chosen, "model-chamfer")

    two = one + [dict(t=1.65, hold="shift"), click(1.75, b), dict(t=1.9, hold="")]
    blocked = run(tmp, "blocked", two + [tap(2.16, "model-fillet"), key(2.57, "Enter"),
                  dict(t=2.90, menu="file-save")], 3.35)
    assert "right · front · top" in item(blocked, "fillet-error")["text"]
    assert selection(blocked) == "2 edges" and model.read_text() == original

    draft = one + [tap(1.85, "model-fillet")]
    invalid = run(tmp, "invalid", draft + field(2.22, "fillet-radius", "8")
                  + [dict(t=2.89, menu="file-save")], 3.23)
    assert "Radius must be positive" in item(invalid, "fillet-error")["text"]
    assert model.read_text() == original
    canceled = run(tmp, "cancel", draft + [key(2.23, "Escape"), dict(t=2.65, menu="file-save")], 3.01)
    assert absent(canceled, "fillet-radius") and selection(canceled) == "1 edge"
    assert model.read_text() == original

    apply = draft + field(2.22, "fillet-radius", "3")
    undo = key(3.15, "z", cmd=True)
    run(tmp, "undo", apply + [undo, dict(t=3.65, menu="file-save")], 4.05)
    assert model.read_text() == original
    applied = run(tmp, "redo", apply + [undo, key(3.72, "z", cmd=True, shift=True),
                  click(4.44, control), dict(t=4.68, menu="file-save")], 5.12, "target/fillet.png")
    saved = model.read_text()
    statement = 'const body_2 = fillet(body_1, { edges: [body_1.edge("top", "front")], radius: 3 });'
    assert saved == original.replace('view(', statement + '\n\nview(')
    assert item(applied, "model-item-body")["label"] == "Fixture"
    assert selection(applied) == "1 face", "camera shifted after Fillet"
    assert any((e.get("text") or "").startswith("Rendered ") for e in applied)

    history = start + [tap(1.02, "model-history-toggle"), tap(1.32, "history-body-body_2")]
    assert item(run(tmp, "reopen", history, 1.79), "model-item-body")["label"] == "Fixture"
    edited = run(tmp, "resize-and-edit", history + field(1.62, "history-radius-body_2", "4")
                 + [tap(2.23, "history-body-body_1")] + field(2.55, "history-width", "28")
                 + [dict(t=3.43, menu="file-save")], 3.89)
    assert model.read_text() == saved.replace("radius: 3", "radius: 4").replace("size: [23,", "size: [28,", 1)
    assert absent(edited, "history-radius-body_2") and not any(e.get("text") == "top · front" for e in edited)
    assert any((e.get("text") or "").startswith("Rendered ") for e in edited)

    example = Path(".data/example/fillet-box.scadence").resolve()
    open_round = [dict(t=.15, menu="file-open"), event(.35, "file-dialog", path=str(example))]
    rounded_box = run(tmp, "all-edges", open_round, 1.7, "target/fillet-box.png")
    assert item(rounded_box, "model-item-block")["label"] == "Rounded box"
    assert any((e.get("text") or "").startswith("Rendered ") for e in rounded_box)
    round_rect = item(rounded_box, "preview-surface")["rect"]
    def on_round_box(point):
        return project(round_rect, point, (15, 10, 5), math.hypot(15, 10, 5))

    flat = run(tmp, "round-box-flat-face", open_round + [click(1.05, on_round_box((15, 10, 10)))], 1.55)
    assert selection(flat) == "1 face"
    band = run(tmp, "round-box-curved-face", open_round
               + [click(1.05, on_round_box((15, 2-math.sqrt(2), 8+math.sqrt(2))))],
               1.55, "target/fillet-face-selection.png")
    assert selection(band) == "1 face" and item(band, "model-extrude")
    assert absent(band, "model-extrude-face-hint")
    offset = 2 / math.sqrt(3)
    corner = (28 + offset, 2 - offset, 8 + offset)
    combined = run(tmp, "round-box-band-and-corner", open_round
                   + [click(1.05, on_round_box((15, 2-math.sqrt(2), 8+math.sqrt(2)))),
                      dict(t=1.35, hold="shift"), click(1.46, on_round_box(corner)), dict(t=1.61, hold="")],
                   1.95, "target/fillet-corner-selection.png")
    assert selection(combined) == "2 faces"

    # The tangent seams of the finished band are selectable, but are not new Fillet targets.
    a = on_round_box((15, 2, 10))
    b = on_round_box((15, 0, 8))
    seam_pick = open_round + [click(1.05, a)]
    seam = run(tmp, "round-box-seam", seam_pick, 1.52, "target/fillet-seam-selection.png")
    assert selection(seam) == "1 edge" and item(seam, "model-item-block")
    assert absent(seam, "model-fillet") and absent(seam, "model-chamfer")
    assert absent(seam, "model-edge-treatment-hint")
    pair = run(tmp, "round-box-two-seams", seam_pick + [dict(t=1.38, hold="shift"),
               click(1.52, b), dict(t=1.67, hold="")], 1.98)
    assert selection(pair) == "2 edges"

print("Fillet: shared edge picking, corner and radius diagnostics, cancel, undo/redo, fixed camera, History, resize and reopen")
