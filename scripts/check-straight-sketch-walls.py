#!/usr/bin/env python3
"""Extrude a triangle, move its diagonal wall, and treat its edge after Subtract."""

import math
import tempfile
from pathlib import Path

from edge_checks import absent, click, event, field, item, key, project, run, selection, tap


with tempfile.TemporaryDirectory() as work:
    tmp = Path(work)
    project_dir = tmp / "project"
    project_dir.mkdir()
    model = project_dir / "triangle.scadence"
    model.write_text('''// scadence-model:1
const outline = sketch({ drawings: {
    left: line({ from: [0,0], to: [0,-20] }),
    diagonal: line({ from: [0,-20], to: [20,0] }),
    base: line({ from: [20,0], to: [0,0] })
} });
''')
    opened = [dict(t=.15, menu="file-open"), event(.35, "file-dialog", path=str(model))]
    initial = run(tmp, "triangle", opened, 1.15)
    rect = item(initial, "preview-surface")["rect"]
    inside = project(rect, (4,-4,0), (0,0,0), 50)
    run(tmp, "sketch-extrude", opened + [click(1.05, inside), tap(1.33, "model-extrude"),
        key(1.65, "Enter"), dict(t=2.05, menu="file-save")], 2.55)
    original = model.read_text()
    assert 'const body_1 = extrude(outline.face(' in original, original

    prism = run(tmp, "prism", opened, 1.15)
    rect = item(prism, "preview-surface")["rect"]
    diagonal = project(rect, (10,-10,5), (10,-10,5), 15)
    pick = opened + [click(1.03, diagonal), tap(1.30, "model-extrude")]
    before = run(tmp, "wall-draft", pick, 1.92, "target/straight-sketch-wall.png")
    assert item(before, "model-extrude-arrow") and absent(before, "model-extrude-face-hint")
    assert absent(before, "model-extrude-results") and model.read_text() == original

    for name, distance in [("pull", "4"), ("push", "-3")]:
        model.write_text(original)
        result = run(tmp, name, pick + [dict(t=1.88, focus_key="input"), key(2.0, "a", cmd=True),
            event(2.16, "paste", text=distance), dict(t=2.34, focus_key="preview-surface"),
            key(2.83, "Enter"), dict(t=3.10, menu="file-save")], 3.65)
        saved = model.read_text()
        assert 'extrude(body_1.wall(["diagonal.line"' in saved and f'distance: {distance}' in saved, saved
        assert item(result, "model-item-body") and absent(result, "model-item-body_2")
        assert absent(result, "model-extrude-distance")

    drilled = original + '''const cutter = box({ at: [3,-7,-1], size: [3,3,12] });
const drilled = subtract(body_1, cutter);
view({ items: { cutter: { visible: false } } });
'''
    edge = project(rect, (10,-10,10), (10,-10,5), 15)
    edge_pick = opened + [click(1.03, edge)]
    model.write_text(drilled)
    picked = run(tmp, "diagonal-after-subtract", edge_pick, 1.49)
    assert selection(picked) == "1 edge" and item(picked, "model-fillet") and item(picked, "model-chamfer")
    for kind, prop in [("chamfer","distance"), ("fillet","radius")]:
        model.write_text(drilled)
        apply = edge_pick + [tap(1.56, f"model-{kind}")] + field(2.06, f"{kind}-{prop}", "1")
        done = run(tmp, f"{kind}-diagonal", apply + [dict(t=3.10, menu="file-save")], 3.65)
        assert f'{kind}(drilled, {{ seam: ["top", ["diagonal.line"' in model.read_text()
        assert any((e.get("text") or "").startswith("Rendered ") for e in done)
        reopened = run(tmp, f"reopen-{kind}", opened + [
            tap(1.06, "model-history-toggle"), tap(1.37, "history-body-body_2")], 1.95)
        assert item(reopened, f"history-{prop}-body_2")

    top = event(.83, "drag", x=1000, y=700, dx=50, dy=-94, dur=.22)
    lip = project(rect, (4.5,-7,10), (10,-10,5), 15, pitch=-math.pi/2, yaw=0)
    lip_pick = opened + [top, click(1.16, lip)]
    model.write_text(drilled)
    picked = run(tmp, "hole-lip", lip_pick, 1.53)
    assert selection(picked) == "1 edge" and item(picked, "model-fillet") and item(picked, "model-chamfer")
    for kind, prop in [("chamfer","distance"), ("fillet","radius")]:
        model.write_text(drilled)
        apply = lip_pick + [tap(1.60, f"model-{kind}")] + field(2.10, f"{kind}-{prop}", "1")
        done = run(tmp, f"{kind}-hole-lip", apply + [dict(t=3.10, menu="file-save")], 3.65)
        assert f'{kind}(drilled, {{ seam: ["top", {{ cut: drilled, face: "front" }}], {prop}: 1 }})' in model.read_text(), model.read_text()
        assert any((e.get("text") or "").startswith("Rendered ") for e in done)
        reopened = run(tmp, f"reopen-{kind}-hole", opened + [
            tap(1.06, "model-history-toggle"), tap(1.37, "history-body-body_2")], 1.95)
        assert any(e.get("text") == "top · drilled / front" for e in reopened)

    model.write_text(drilled)
    back_lip = project(rect, (4.5,-4,10), (10,-10,5), 15, pitch=-math.pi/2, yaw=0)
    two = lip_pick + [dict(t=1.48,hold="shift"),click(1.63,back_lip),dict(t=1.84,hold="")]
    picked = run(tmp,"two-hole-lips",two,2.1)
    assert selection(picked)=="2 edges" and item(picked,"model-chamfer")
    run(tmp,"two-lips-one-step",two+[tap(2.12,"model-chamfer")]+field(2.55,"chamfer-distance","1")
        +[dict(t=3.64,menu="file-save")],4.24)
    code = model.read_text()
    assert code.count(" = chamfer(")==1 and 'seams: [' in code and 'face: "front"' in code and 'face: "back"' in code, code

print("Sketch walls: push/pull plus Fillet/Chamfer on diagonal seams and rectangular hole edges")
