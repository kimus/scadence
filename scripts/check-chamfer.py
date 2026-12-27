#!/usr/bin/env python3
"""macOS Chamfer regression; run after cargo build -p scadence."""

import math
from pathlib import Path
import tempfile

from edge_checks import absent, click, event, field, item, key, project, run, selection, tap


with tempfile.TemporaryDirectory() as directory:
    tmp = Path(directory)
    model = tmp / "chamfer.scadence"
    original = ('// scadence-model:1\nconst body_1 = box({ at: [-38, -7, 0], size: [23, 16, 16] });\n'
                'const other = box({ at: [10, -7, 0], size: [23, 16, 16] });\n'
                'view({ items: { body_1: { name: "Fixture" } } });\n')
    model.write_text(original)
    start = [dict(t=.15, menu="file-open"), event(.35, "file-dialog", path=str(model))]
    opened = run(tmp, "open", start, 1.15)
    rect = item(opened, "preview-surface")["rect"]
    front = project(rect, [-26.5, -7, 16])
    right = project(rect, [-15, 1, 16])
    other = project(rect, [21.5, -7, 16])
    pan = event(.83, "drag", x=front[0], y=front[1], dx=82, dy=-56, dur=.26, button="secondary")
    a, b = [(x+82, y-56) for x, y in (front, right)]
    two = start + [pan, click(1.34, a), dict(t=1.65, hold="shift"), click(1.75, b), dict(t=1.9, hold="")]
    picked = run(tmp, "multi-edge", two + [dict(t=2.1, menu="file-save")], 2.45,
                 "target/chamfer-edges.png")
    assert selection(picked) == "2 edges" and item(picked, "model-chamfer")
    assert absent(picked, "model-extrude") and absent(picked, "model-split")
    assert model.read_text() == original

    toggled = run(tmp, "toggle-edge", two + [dict(t=2.39, hold="shift"), click(2.49, b),
                 dict(t=2.64, hold="")], 2.90)
    assert selection(toggled) == "1 edge" and item(toggled, "model-chamfer")
    mixed = run(tmp, "mixed-edge-bodies", start + [click(.90, front), dict(t=1.25, hold="shift"),
                click(1.35, other), dict(t=1.47, hold="")], 1.85)
    assert selection(mixed) == "2 edges" and absent(mixed, "model-chamfer")
    double = run(tmp, "double-edge", start + [click(.90, front), click(1.05, front)], 1.5)
    assert selection(double) == "1 body" and absent(double, "model-chamfer")

    draft = two + [tap(2.13, "model-chamfer")]
    invalid = run(tmp, "invalid", draft + field(2.49, "chamfer-distance", "8")
                  + [dict(t=3.12, menu="file-save")], 3.55)
    assert "less than half" in item(invalid, "chamfer-error")["text"]
    assert absent(invalid, "chamfer-apply") and absent(invalid, "chamfer-cancel")
    assert model.read_text() == original
    canceled = run(tmp, "cancel", draft + [key(2.56, "Escape"), dict(t=2.90, menu="file-save")], 3.3)
    assert absent(canceled, "chamfer-distance") and selection(canceled) == "2 edges"
    assert model.read_text() == original

    back_tab = run(tmp, "back-tab", draft + [key(2.53, "Tab", shift=True),
                   dict(t=2.90, menu="file-save")], 3.3)
    assert item(back_tab, "chamfer-distance") and model.read_text() == original

    apply = draft + [key(2.53, "Tab")]
    undone = run(tmp, "undo", apply + [key(3.21, "z", cmd=True), dict(t=3.82, menu="file-save")], 4.25)
    assert model.read_text() == original and absent(undone, "chamfer-error")
    x, y = project(rect, [-26.5, -6, 15])
    applied = run(tmp, "apply-and-pick-bevel", apply + [click(3.35, (x+82, y-56)),
                  dict(t=3.68, menu="file-save")], 4.12, "target/chamfer.png")
    assert selection(applied) == "1 face"
    saved = model.read_text()
    assert saved.count(" = chamfer(") == 1 and "distance: 2" in saved
    assert all(f'body_1.edge("top", "{side}")' in saved for side in ("front", "right"))
    assert saved.index(" = chamfer(") < saved.index("view(")
    assert item(applied, "model-item-body")["label"] == "Fixture"

    opened_history = start + [tap(1.03, "model-history-toggle"), tap(1.31, "history-body-body_2")]
    reopened = run(tmp, "edit-history", opened_history + field(1.59, "history-distance-body_2", "3")
                   + [dict(t=2.54, menu="file-save")], 3.0)
    assert model.read_text() == saved.replace("distance: 2", "distance: 3")
    assert item(reopened, "model-item-body")["label"] == "Fixture"
    assert any(e.get("text") == "top · front" for e in reopened)
    assert any(e.get("text") == "top · right" for e in reopened)
    assert any((e.get("text") or "").startswith("Rendered ") for e in reopened)

    # The upper box completely covers the projected front edge of the lower one in Top view.
    model.write_text('// scadence-model:1\nconst body_1 = box({ at: [-10, -10, 0], size: [20, 20, 8] });\n'
                     'const other = box({ at: [-15, -15, 12], size: [30, 30, 8] });\n')
    top = start + [event(.85, "drag", x=rect[0]+rect[2]/2+130, y=rect[1]+rect[3]/2+100,
                         dx=0, dy=-105, dur=.24)]
    covered_edge = project(rect, [0, -10, 8], (0, 0, 10), math.hypot(15, 15, 10), -math.pi/2)
    covered = run(tmp, "covered-edge", top + [click(1.44, covered_edge)], 1.88)
    assert selection(covered) == "1 face" and absent(covered, "model-chamfer")
    revealed = run(tmp, "revealed-edge", top + [tap(1.42, "model-item-eye-other"), click(1.94, covered_edge)], 2.36)
    assert selection(revealed) == "1 edge" and item(revealed, "model-chamfer")

print("Chamfer: oblique and panned edge picking, multi-select, occlusion, invalid/cancel, undo, History and reopen")
