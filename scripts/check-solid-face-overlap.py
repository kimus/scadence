#!/usr/bin/env python3
"""macOS viewport check for contextual Boolean results of solid face movement."""

import math
import tempfile
from pathlib import Path

from edge_checks import absent, click, event, item, key, project, run, tap

SOURCE = '''// scadence-model:1
const plate = box({ size: [10,10,10] });
const neighbor = box({ at: [12,6,0], size: [6,4,10] });
view({ items: { plate: { name: "Plate" }, neighbor: { name: "Neighbor" } } });
'''


def typed(t, value):
    return [dict(t=t, focus_key="input"), key(t + .10, "a", cmd=True),
            event(t + .20, "paste", text=value), dict(t=t + .31, focus_key="preview-surface")]


with tempfile.TemporaryDirectory() as work:
    tmp = Path(work)
    project_dir = tmp / "project"
    project_dir.mkdir()
    model = project_dir / "overlap.scadence"
    model.write_text(SOURCE)
    start = [dict(t=.15, menu="file-open"), event(.35, "file-dialog", path=str(model))]
    opened = run(tmp, "open", start, 1.0)
    rect = item(opened, "preview-surface")["rect"]
    right = project(rect, (10, 2, 5), (9, 5, 5), math.sqrt(131))
    draft = start + [click(.88, right), tap(1.13, "model-extrude")]
    overlap = run(tmp, "overlap-group", draft, 1.85, "target/solid-face-overlap.png")
    assert item(overlap, "model-extrude-neighbor")["text"] == "Overlaps Neighbor"
    for suffix, label in [("new", "New Body"), ("union", "Union"), ("intersect", "Intersect"), ("subtract", "Subtract")]:
        assert item(overlap, "model-extrude-result-" + suffix)["label"] == label
    assert model.read_text() == SOURCE

    for name, distance in [("touch", "2"), ("push", "-3")]:
        result = run(tmp, name, draft + typed(1.65, distance), 2.45)
        assert item(result, "model-extrude-distance") and absent(result, "model-extrude-results")
        assert model.read_text() == SOURCE

    for mode, call, neighbor_kept in [
        ("union", 'union(body_1, neighbor);', False),
        ("intersect", 'intersect(body_1, neighbor, { keepCutter: false });', False),
        ("subtract", 'subtract(body_1, neighbor);', True),
        ("new", '', True),
    ]:
        model.write_text(SOURCE)
        choose = [] if mode == "union" else [tap(1.90, "model-extrude-result-" + mode)]
        commit = key(2.42, "Tab") if mode == "new" else key(2.42, "Enter")
        result = run(tmp, mode, draft + choose + [commit, dict(t=2.84, menu="file-save")], 3.32)
        saved = model.read_text()
        assert 'extrude(plate.face("right"), { distance: 10 });' in saved, saved
        if call:
            assert 'const overlap_1 = ' + call in saved, saved
        else:
            assert 'const overlap_1' not in saved and 'result:' not in saved, saved
        assert item(result, "model-item-plate")["label"] == "Plate"
        assert absent(result, "model-item-neighbor") != neighbor_kept
        assert absent(result, "model-item-body") and absent(result, "model-extrude-results")
        if mode == "subtract":
            reopened = run(tmp, "reopen-subtract", start, 1.15)
            assert item(reopened, "model-item-plate")["label"] == "Plate"
            assert item(reopened, "model-item-neighbor")["label"] == "Neighbor"

    model.write_text(SOURCE)
    run(tmp, "undo", draft + [key(1.90, "Enter"), key(2.39, "z", cmd=True),
        dict(t=2.75, menu="file-save")], 3.2)
    assert model.read_text() == SOURCE

    run(tmp, "cancel", draft + [tap(1.90, "model-extrude-result-subtract"), key(2.22, "Escape"),
        dict(t=2.61, menu="file-save")], 3.1)
    assert model.read_text() == SOURCE

    extra = SOURCE.replace('view(', 'const another = box({ at: [14,6,0], size: [2,3,7] });\nview(')
    model.write_text(extra)
    several = run(tmp, "several", draft, 1.85)
    assert absent(several, "model-extrude-results")
    assert "Several bodies overlap" in item(several, "model-extrude-status")["text"]
    assert model.read_text() == extra
    finished = run(tmp, "several-resize-only", draft + [key(1.95, "Enter"), dict(t=2.35, menu="file-save")], 2.85)
    assert 'body_1 = extrude(plate.face("right"), { distance: 10 });' in model.read_text()
    assert 'overlap_1' not in model.read_text()
    assert item(finished, "model-item-neighbor") and item(finished, "model-item-another")

print("Face overlap: true shared volume, no group on contact or push, four results, stable IDs, one-step Undo, and Escape")
